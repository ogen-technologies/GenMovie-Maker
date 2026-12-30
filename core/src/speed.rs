//! La valeur de source_in est l'ancre de la droite à 100 % précédant la
//! première clé. Les changements de pente ajoutent des corrections continues.
//! Une coupe translate l'ancre et les temps locaux en sens opposés, sans
//! arrondir la position source de la nouvelle entrée.
use crate::project::MAX_EXACT;
use crate::{Clip, Format};
use serde::de::{Deserializer, Error, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::ops::Range;

pub const MAX_SPEED_KEYS: usize = 256;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SpeedKey {
    pub at: i64,
    pub rate: i32,
}

impl Default for SpeedKey {
    fn default() -> Self {
        Self { at: 0, rate: 100 }
    }
}

pub(crate) fn read_keys<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<SpeedKey>, D::Error> {
    struct Bounded;
    impl<'de> Visitor<'de> for Bounded {
        type Value = Vec<SpeedKey>;
        fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
            out.write_str("au plus 256 clés de vitesse")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut keys = Vec::new();
            while let Some(k) = seq.next_element()? {
                if keys.len() == MAX_SPEED_KEYS {
                    return Err(A::Error::custom("Plus de 256 clés de vitesse"));
                }
                keys.push(k);
            }
            Ok(keys)
        }
    }
    d.deserialize_seq(Bounded)
}

#[derive(Clone, Copy)]
struct Point {
    position: i128,
    rate: i32,
    next: Option<i128>,
}

impl Point {
    /// Le mouvement inverse commence juste avant la borne supérieure.
    fn first(self) -> i128 {
        self.position - i128::from(self.rate < 0)
    }
}

impl Clip {
    pub(crate) fn check_speed(&self) -> Result<(), String> {
        if self.speed.len() > MAX_SPEED_KEYS {
            return Err("Au plus 256 clés de vitesse par plan".into());
        }
        let mut previous = None;
        for key in &self.speed {
            if key.at.unsigned_abs() > MAX_EXACT
                || previous.is_some_and(|p| p >= key.at)
                || !(-400..=400).contains(&key.rate)
            {
                return Err("Clés de vitesse hors limites, répétées ou désordonnées".into());
            }
            previous = Some(key.at);
        }
        Ok(())
    }

    /// Intégrale de la vitesse dans l'unité de l'horloge donnée, au centième.
    /// Les dates absolues de clés restent signées après un déplacement.
    fn integrate(&self, at: i128, linear: i128, clock: impl Fn(i64) -> i128) -> Point {
        let mut p = Point {
            position: 100 * linear,
            rate: 100,
            next: None,
        };
        for key in &self.speed {
            if p.rate == key.rate {
                continue;
            }
            let time = clock(key.at);
            if time > at {
                p.next = Some(time);
                break;
            }
            p.position += (at - time) * (i128::from(key.rate) - i128::from(p.rate));
            p.rate = key.rate;
        }
        p
    }

    fn image_point(&self, frame: u64) -> Point {
        let local = i128::from(frame) - i128::from(self.start);
        self.integrate(local, i128::from(self.source_in) + local, i128::from)
    }

    /// Numéro d'image du média pour une image absolue de la séquence.
    pub fn picture_at(&self, frame: u64) -> Result<u64, String> {
        if !(self.start..self.end).contains(&frame) {
            return Err("Image hors de la pose vidéo".into());
        }
        self.picture_in_reserve(frame)
    }

    /// Les réserves de fondu sont évaluées par la même loi hors de la pose.
    pub(crate) fn picture_in_reserve(&self, frame: u64) -> Result<u64, String> {
        self.check_speed()?;
        u64::try_from(self.image_point(frame).first().div_euclid(100))
            .map_err(|_| "Position de lecture hors du média".into())
    }

    pub(crate) fn validate_path(&self, span: Range<u64>, frames: u64) -> Result<(), String> {
        self.check_speed()?;
        if self.source_in > MAX_EXACT || span.start >= span.end {
            return Err("Ancre ou durée de remappage invalide".into());
        }
        let max = i128::from(frames) * 100;
        let mut p = self.image_point(span.start);
        let mut now = i128::from(span.start) - i128::from(self.start);
        let end = i128::from(span.end) - i128::from(self.start);
        // Une branche est affine. Ses extrémités suffisent à la borner,
        // y compris si le parcours se retourne avant la fin de la pose.
        let mut advance = |to: i128, p: &mut Point| -> Result<(), String> {
            if !(0..max).contains(&p.first()) {
                return Err("Vitesse ou maintien hors des images de l’original".into());
            }
            p.position += (to - now) * i128::from(p.rate);
            if !(0..=max).contains(&p.position) {
                return Err("Réserves de l’original insuffisantes pour cette vitesse".into());
            }
            now = to;
            Ok(())
        };
        let begin = i128::from(span.start) - i128::from(self.start);
        for key in &self.speed {
            let at = i128::from(key.at);
            if at > begin && at < end {
                advance(at, &mut p)?;
                p.rate = key.rate;
            }
        }
        advance(end, &mut p)
    }
}

pub(crate) struct SoundPiece {
    pub start: u64,
    pub end: u64,
    pub source: u64,
    pub rate: i32,
    pub phase: u8,
}

impl Clip {
    pub(crate) fn rebase_keys(&mut self, delta: i128) -> Result<(), String> {
        crate::property::rebase(&mut self.curves, delta)?;
        for k in &mut self.speed {
            k.at = i64::try_from(i128::from(k.at) - delta)
                .map_err(|_| "Décalage des clés de vitesse hors limites")?;
        }
        Ok(())
    }

    /// Une seule horloge pour l'automation et les changements de vitesse.
    pub(crate) fn key_sample(&self, format: &Format, at: i64, offset: i128) -> i128 {
        let absolute = i128::from(self.start) + i128::from(at) + offset;
        audio_tick(format, absolute) + i128::from(self.audio_offset)
    }

    /// Renvoie la première frontière à traiter ensuite, indépendamment du
    /// silence éventuel de la partie courante. L'horloge de sortie ne dérive
    /// jamais de la fin d'un bloc précédent.
    pub(crate) fn sound_piece(
        &self,
        format: &Format,
        frames: u64,
        span: Range<u64>,
        offset: i128,
    ) -> Result<(u64, Option<SoundPiece>), String> {
        let at = i128::from(span.start);
        let origin = audio_tick(
            format,
            i128::from(self.start) - i128::from(self.source_in) + offset,
        );
        let p = self.integrate(at, at - i128::from(self.audio_offset) - origin, |n| {
            self.key_sample(format, n, offset)
        });
        let stop = p
            .next
            .map_or(span.end, |n| n.min(i128::from(span.end)) as u64);
        if p.rate == 0 {
            return Ok((stop, None));
        }
        let first = p.first();
        let limit = i128::from(format.sample_at(frames)?) * 100;
        let rate = i128::from(p.rate);
        let length = i128::from(stop - span.start);
        // Les arrondis absolus d'une cadence fractionnaire peuvent dépasser
        // d'une trame la borne du média. Intersecter 0 ≤ first + i*rate < limit,
        // sans décaler le reste de la lecture ni réclamer de trames négatives.
        let (lo, hi) = if rate > 0 {
            (-first.div_euclid(rate), -(first - limit).div_euclid(rate))
        } else {
            (
                (first - limit).div_euclid(-rate) + 1,
                first.div_euclid(-rate) + 1,
            )
        };
        let (lo, hi) = (lo.max(0), hi.min(length));
        if lo >= hi {
            return Ok((stop, None));
        }
        let pos = first + lo * rate;
        Ok((
            stop,
            Some(SoundPiece {
                start: span.start + lo as u64,
                end: span.start + hi as u64,
                source: pos.div_euclid(100) as u64,
                phase: pos.rem_euclid(100) as u8,
                rate: p.rate,
            }),
        ))
    }
}

// Format est validé avant la projection. Une abscisse signée en images
// (65 bits), la base (32 bits) et 48 kHz (16 bits) tiennent dans i128.
pub(crate) fn audio_tick(format: &Format, frame: i128) -> i128 {
    let [n, d] = format.fps;
    (frame * i128::from(d) * i128::from(format.audio_hz)).div_euclid(i128::from(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Action, AudioSpan, ClipId, Controller, EditProperty, Mode, Project, PropertyKind,
        PropertyRef, TrackId,
    };

    const A: ClipId = ClipId(3);
    const B: ClipId = ClipId(5);
    type Test = Result<(), String>;

    fn keys(points: &[(i64, i32)]) -> Vec<SpeedKey> {
        points
            .iter()
            .map(|&(at, rate)| SpeedKey { at, rate })
            .collect()
    }

    fn pcm(s: &AudioSpan, q: u64) -> u64 {
        let delta =
            (i128::from(s.phase) + i128::from(q - s.start) * i128::from(s.rate)).div_euclid(100);
        u64::try_from(i128::from(s.source_sample) + delta).unwrap()
    }

    #[test]
    fn unchanged_speed_matches_original_projection_and_deserializes_legacy_spans() -> Test {
        let mut p = Project::multitrack();
        p.format.fps = [30_000, 1001];
        let mut altered = p.clone();
        for c in &mut altered.clips {
            c.speed = keys(&[(0, 100), (10, 100), (99, 100)]);
        }
        altered.validate()?;
        for i in 0..p.format.frames {
            assert_eq!(p.plan(i)?, altered.plan(i)?);
        }
        let span = p.plan(50)?.audio[0];
        let mut wire = serde_json::to_value(span).unwrap();
        wire.as_object_mut().unwrap().remove("rate");
        wire.as_object_mut().unwrap().remove("phase");
        assert_eq!(serde_json::from_value::<AudioSpan>(wire).unwrap(), span);
        assert!(p.clips[0].picture_at(100).is_err());
        assert!(p.clips[1].picture_at(99).is_err());
        Ok(())
    }

    #[test]
    fn fractional_turnarounds_never_request_pcm_outside_the_original() -> Test {
        let mut p = Project::demo();
        p.format.fps = [30_000, 1001];
        p.clips.truncate(1);
        p.assets[0].frames = 6;
        p.clips[0].end = 6;
        let limit = p.format.sample_at(6)?;
        for (anchor, speed) in [
            (6, keys(&[(0, -100)])),
            (
                0,
                keys(&[(0, 400), (1, 200), (2, -400), (3, -100), (4, 50)]),
            ),
            (0, keys(&[(0, 200), (3, -200)])),
        ] {
            p.clips[0].source_in = anchor;
            p.clips[0].speed = speed;
            let mut c = Controller::new(p.clone())?;
            c.apply(Action::Split(A, 2))?;
            for n in 0..6 {
                let old = p.plan(n)?;
                let new = c.project().plan(n)?;
                assert_eq!(old.source_frame, new.source_frame);
                assert!(old.source_frame < 6);
                let s = &new.audio[0];
                let r = &old.audio[0];
                assert_eq!(
                    (s.start, s.end, s.source_sample, s.phase, s.rate),
                    (r.start, r.end, r.source_sample, r.phase, r.rate)
                );
                assert!(s.source_sample < limit);
                assert!(pcm(s, s.end - 1) < limit);
            }
        }
        Ok(())
    }

    #[test]
    fn simple_reverse_group_resets_to_original_in_one_transaction() -> Test {
        let initial = Project::demo();
        let mut c = Controller::new(initial.clone())?;
        c.apply(Action::Group(vec![
            Action::Slip(B, 110),
            Action::Speed(B, keys(&[(0, -100)])),
        ]))?;
        let reversed = c.project().clone();
        assert_eq!(reversed.format, initial.format);
        for f in 100..200 {
            let at = reversed.plan(f)?;
            let span = &at.audio[0];
            assert_eq!(at.source_frame, 209 - f);
            assert_eq!(span.rate, -100);
            assert_eq!(span.source_sample, (210 - f) * 1920 - 1);
            assert_eq!(pcm(span, span.end - 1), (209 - f) * 1920);
        }
        c.apply(Action::Split(B, 137))?;
        assert_eq!(c.project().clips[2].speed, keys(&[(-37, -100)]));
        for f in 100..200 {
            let now = c.project().plan(f)?;
            let old = reversed.plan(f)?;
            assert_eq!(
                (now.source_frame, now.source_sample),
                (old.source_frame, old.source_sample)
            );
        }
        c.undo()?;
        assert!(c.apply(Action::Speed(B, vec![])).is_err());
        c.apply(Action::Group(vec![
            Action::Slip(B, reversed.clips[1].picture_at(199)?),
            Action::Speed(B, vec![]),
        ]))?;
        assert_eq!(c.project().clips, initial.clips);
        c.undo()?;
        assert_eq!(c.project().clips, reversed.clips);
        c.undo()?;
        assert_eq!(c.project().clips, initial.clips);
        Ok(())
    }

    fn variable(delay: i64) -> Result<Controller, String> {
        let mut p = Project::motion();
        p.format.fps = [30_000, 1001];
        p.clips.truncate(1);
        p.clips[0].audio_offset = delay;
        let mut c = Controller::new(p)?;
        let gain = |at, v| {
            Action::EditProperty(
                PropertyRef {
                    owner: A,
                    kind: PropertyKind::Gain,
                },
                EditProperty::Set(at, v, Mode::Linear),
            )
        };
        c.apply(Action::Group(vec![
            Action::Speed(
                A,
                keys(&[(0, 50), (20, 200), (42, 0), (50, -75), (82, 135)]),
            ),
            gain(0, 0.25),
            gain(73, 1.),
        ]))?;
        Ok(c)
    }

    fn check_pcm(p: &Project, delay: i64) -> Test {
        let f = p.format;
        // Référence indépendante par accumulation d'un pas entier par
        // échantillon, y compris les intervalles non audibles et les silences.
        let mut source = 0i64;
        let mut expected = Vec::new();
        let [first, hold, back, up, end] = [20, 42, 50, 82, 100].map(|n| f.sample_at(n).unwrap());
        for q in 0..end {
            let rate = if q < first {
                50
            } else if q < hold {
                200
            } else if q < back {
                0
            } else if q < up {
                -75
            } else {
                135
            };
            expected
                .push((rate != 0).then_some((source - i64::from(rate < 0)).div_euclid(100) as u64));
            source += rate;
        }
        let gain_end = f.sample_at(73)?;
        for n in (0..101).rev() {
            let v = p.plan(n)?;
            assert!(v.audio.len() <= 2);
            for s in &v.audio {
                assert!(s.phase < 100);
                assert_ne!(s.rate, 0);
                assert!(s.start < s.end && s.end <= v.audio_end && s.start >= v.audio_start);
                assert!(pcm(s, s.end - 1).abs_diff(s.source_sample) <= 4 * (s.end - s.start - 1));
            }
            for q in v.audio_start..v.audio_end {
                let t = q.checked_add_signed(-delay);
                let reference = t.and_then(|m| expected.get(m as usize)).copied().flatten();
                let span = v.audio.iter().find(|s| (s.start..s.end).contains(&q));
                assert_eq!(span.map(|s| pcm(s, q)), reference, "trame {q}");
                if let Some(s) = span {
                    let gain = 0.25 + 0.75 * t.unwrap().min(gain_end) as f64 / gain_end as f64;
                    assert!((s.gain_at(q) - gain).abs() < 1e-12);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn fractional_ramp_hold_reverse_delay_gain_and_reopened_cuts_match_every_sample() -> Test {
        for delay in [-127, 240] {
            let mut c = variable(delay)?;
            let reference = c.project().clone();
            for (f, n) in [
                (0, 0),
                (1, 0),
                (19, 9),
                (20, 10),
                (41, 52),
                (42, 54),
                (49, 54),
                (50, 53),
                (51, 53),
                (52, 52),
                (81, 30),
                (82, 30),
                (99, 52),
            ] {
                assert_eq!(reference.plan(f)?.source_frame, n);
            }
            check_pcm(&reference, delay)?;
            for frame in [91, 61, 45, 33, 7] {
                c.apply(Action::Split(A, frame))?;
            }
            let bytes = serde_json::to_vec(c.project()).unwrap();
            let reopened: Project = serde_json::from_slice(&bytes).unwrap();
            reopened.validate()?;
            check_pcm(&reopened, delay)?;
            for f in 0..100 {
                let a = reference.plan(f)?;
                let b = reopened.plan(f)?;
                assert_eq!((b.source_frame, b.look), (a.source_frame, a.look));
            }
        }
        Ok(())
    }

    #[test]
    fn trim_and_roll_preserve_the_signed_origin_and_effect_phase() -> Test {
        let mut c = variable(0)?;
        let reference = c.project().clone();
        c.apply(Action::Trim(A, 33, 96))?;
        assert_eq!(c.project().clips[0].speed[0].at, -33);
        for n in 33..96 {
            let now = c.project().plan(n)?;
            let old = reference.plan(n)?;
            assert_eq!(
                (now.source_frame, now.look, now.audio),
                (old.source_frame, old.look, old.audio)
            );
        }
        c.apply(Action::Trim(A, 0, 100))?;
        assert_eq!(reference.clips, c.project().clips);
        c.apply(Action::Split(A, 61))?;
        c.apply(Action::Roll(A, 37))?;
        check_pcm(c.project(), 0)?;
        c.apply(Action::Roll(A, 84))?;
        check_pcm(c.project(), 0)?;
        c.apply(Action::Move(c.project().clips[1].id, 100))?;
        for n in 100..116 {
            assert_eq!(
                c.project().plan(n)?.source_frame,
                reference.plan(n - 16)?.source_frame
            );
        }
        Ok(())
    }

    #[test]
    fn every_branch_source_bound_transition_handle_and_lock_is_validated() -> Test {
        let mut c = Controller::new(Project::multitrack())?;
        let before = c.project().clone();
        let too_many: Vec<_> = (0..257).map(|at| SpeedKey { at, rate: 50 }).collect();
        let mut wire = serde_json::to_value(&before.clips[0]).unwrap();
        wire["speed"] = serde_json::to_value(&too_many).unwrap();
        assert!(serde_json::from_value::<Clip>(wire).is_err());
        for v in [
            too_many,
            keys(&[(2, 0), (2, 100)]),
            keys(&[(1, 100), (0, 50)]),
            keys(&[(0, -401)]),
            keys(&[(5, 401)]),
            keys(&[(i64::MIN, 100)]),
            keys(&[(0, -100)]),
            // La branche dépasse l'original avant de revenir dans ses bornes.
            keys(&[(0, 400), (32, -100)]),
            // Le plan tient exactement, mais pas les six images du raccord.
            keys(&[(0, 125)]),
        ] {
            assert!(c.apply(Action::Speed(A, v)).is_err());
            assert_eq!(c.project(), &before);
        }
        c.apply(Action::Speed(A, keys(&[(0, 50)])))?;
        assert_eq!(c.project().plan(105)?.video[0].source_frame, 52);
        c.apply(Action::Transition(A, 0))?;
        c.apply(Action::Speed(A, keys(&[(0, 125)])))?;
        assert!(c.apply(Action::Transition(A, 2)).is_err());
        assert!(
            c.apply(Action::Group(vec![
                Action::Slip(A, 125),
                Action::Speed(A, keys(&[(0, 0)]))
            ]))
            .is_err()
        );
        for part in 0..=1 {
            c.apply(Action::Lock(part, true))?;
            assert!(c.apply(Action::Speed(A, vec![])).is_err());
            c.undo()?;
        }
        assert!(
            c.apply(Action::OnTrack(
                TrackId(2),
                Box::new(Action::Speed(A, vec![]))
            ))
            .is_err()
        );
        Ok(())
    }
}

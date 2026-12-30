//! cargo test --offline --locked -p gm-media --test ten_minutes -- --nocapture
//! Horloge et raccords du témoin de dix minutes en CPU. Aucun fichier, aucun
//! affichage. Chaque bloc PCM et chaque image de 24 × 18 pixels sont
//! calculés, vérifiés puis libérés avant l'image suivante.
//! Le premier bloc entier couvrant 600 s finit après 17 983 images. Les
//! 1 572 dernières trames stéréo débordant de la fenêtre doivent être muettes.
use gm_core::{
    Action, ClipId, Controller, Key, KeyId, Mode, Project, PropertyKind, Track, TrackId,
};
use gm_media::Renderer;

const RATE: u64 = 48_000;
const PERIOD: u64 = 10 * RATE;
const LIMIT: u64 = 600 * RATE;
const FRAMES: u64 = 17_983;
const DELAY: u64 = 240;
const OFFSET: u64 = 7;
// Sur B, le premier bip est à 0,4 s de la source. Ajouter sept images
// sur la piste de montage puis 5 ms sur le seul canal lié.
const SECOND: u64 = 19_200 + 11_211 + DELAY;

fn at(sample: u64) -> u64 {
    sample * 30_000 / (RATE * 1_001)
}

fn hold(next: &mut u64, frame: u64, value: f64) -> Key {
    let id = KeyId(*next);
    *next += 1;
    Key {
        id,
        at: frame as i64,
        value,
        mode: Mode::Hold,
    }
}

fn project() -> Result<Controller, String> {
    let mut p = Project::demo();
    p.format.width = 24;
    p.format.height = 18;
    p.format.fps = [30_000, 1_001];
    p.format.frames = FRAMES;
    p.tracks.push(Track {
        id: TrackId(2),
        ..Default::default()
    });
    for asset in &mut p.assets {
        asset.frames = FRAMES;
    }
    let mut cuts = Vec::new();
    for (i, c) in p.clips.iter_mut().enumerate() {
        let second = i == 1;
        c.track = TrackId(i as u64 + 1);
        c.start = if second { OFFSET } else { 0 };
        c.end = FRAMES;
        c.source_in = 0;
        c.audio_offset = if second { DELAY as i64 } else { 0 };
        c.opacity = if second { 0.4 } else { 1. };
        // La source de contrôle bat chaque seconde. Le gain ne l'ouvre
        // que deux images par période, pour conserver les 48 trames du bip.
        let mut keys = Vec::new();
        if second {
            keys.push(hold(&mut p.next_id, 0, 0.));
        }
        for tick in 0..60 {
            let time = tick * PERIOD + if second { SECOND - DELAY } else { 0 };
            let local = at(time) - c.start;
            keys.push(hold(&mut p.next_id, local, if second { 0.5 } else { 1. }));
            keys.push(hold(&mut p.next_id, local + 2, 0.));
        }
        c.curves.insert(PropertyKind::Gain, keys);
        // Les 150 coupes de chaque paire passent par le contrôleur, en
        // remontant la piste pour continuer à viser le fragment de gauche.
        for n in (1..=150).rev() {
            let frame = c.start + (FRAMES - c.start) * n / 151;
            cuts.push(Action::Split(c.id, frame));
        }
    }

    let template = p.titles.remove(0);
    for block in 0..20 {
        let mut title = template.clone();
        title.id = ClipId(p.next_id);
        p.next_id += 1;
        title.text = "I".into();
        title.graphic.fill = [0, 255, 0];
        title.size = 12.;
        title.x = 6.;
        title.y = 9.;
        title.start = at(block * 3 * PERIOD);
        title.end = if block == 19 {
            FRAMES
        } else {
            at((block + 1) * 3 * PERIOD)
        };
        title.curves.clear();
        let mut opacity = Vec::new();
        let mut x = Vec::new();
        for tick in block * 3..block * 3 + 3 {
            for (shift, position) in [(0, 6.), (SECOND, 18.)] {
                let frame = at(tick * PERIOD + shift);
                let local = frame - title.start;
                opacity.push(hold(&mut p.next_id, local, 1.));
                opacity.push(hold(&mut p.next_id, local + 1, 0.));
                x.push(hold(&mut p.next_id, local, position));
            }
        }
        title.curves.insert(PropertyKind::Opacity, opacity);
        title.curves.insert(PropertyKind::X, x);
        p.titles.push(title);
    }
    let mut editor = Controller::new(p)?;
    editor.apply(Action::Group(cuts))?;
    Ok(editor)
}

#[test]
fn markers_and_audio_cross_three_hundred_cuts_without_drift() -> Result<(), String> {
    let editor = project()?;
    let p = editor.project();
    assert_eq!(
        (p.clips.len(), p.tracks.len(), p.titles.len()),
        (302, 2, 20)
    );
    let mut player = Renderer::new();
    let mut cursor = 0;
    let mut peaks = [0; 2];
    let mut markers = [0; 2];
    let mut peak_offset = 0;
    for frame in 0..FRAMES {
        let plan = p.plan(frame)?;
        // Oracle indépendant des clés et du calcul des bornes du moteur.
        let end = (frame + 1) * 8_008 / 5;
        assert_eq!((plan.audio_start, plan.audio_end), (cursor, end));
        assert_eq!(plan.video.len(), 1 + usize::from(frame >= OFFSET));
        assert_eq!(plan.video[0].source_frame, frame);
        if frame >= OFFSET {
            assert_eq!(plan.video[1].source_frame, frame - OFFSET);
        }
        let block = player.audio(p, &plan)?;
        assert_eq!(block.len() as u64, (end - cursor) * 2);
        let mut expected_marker = [false; 2];
        for &[left, right] in block.as_chunks::<2>().0 {
            let phase = cursor % PERIOD;
            let expected = if cursor >= LIMIT {
                0
            } else if phase < 48 {
                (48 - phase as i16) * 20
            } else if (SECOND..SECOND + 48).contains(&phase) {
                -((SECOND + 48 - phase) as i16) * 10
            } else {
                0
            };
            if left != expected || right != expected {
                return Err(format!(
                    "Trame {cursor} à l'image {frame}, attendu {expected}, reçu [{left}, {right}]"
                ));
            }
            if left == 960 || left == -480 {
                let i = usize::from(left < 0);
                peaks[i] += 1;
                expected_marker[i] = true;
                peak_offset = peak_offset.max(cursor - plan.audio_start);
            }
            cursor += 1;
        }
        assert_eq!(plan.layers.len(), 1);
        assert_eq!(
            plan.layers[0].opacity > 0.,
            expected_marker.contains(&true),
            "repère {frame}"
        );
        let image = player.render(p, &plan)?;
        let mut shown = [false; 2];
        for (i, &[b, g, r, _]) in image.as_chunks::<4>().0.iter().enumerate() {
            if g > 200 && b < 95 && r < 95 {
                shown[usize::from(i % 24 >= 12)] = true;
            }
        }
        assert_eq!(shown, expected_marker, "repère rendu à l'image {frame}");
        for i in 0..2 {
            markers[i] += usize::from(shown[i]);
        }
    }
    assert_eq!(cursor, LIMIT + 1_572);
    assert_eq!(peaks, [60, 60]);
    assert_eq!(markers, [60, 60]);
    assert!(peak_offset < 1_602);
    eprintln!(
        "{FRAMES} images CPU, {cursor} trames PCM, 2 × 60 repères, écart maximal au début de l'image {peak_offset} trames"
    );
    Ok(())
}

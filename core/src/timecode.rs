//! Numérotation de présentation. Les PTS, clés, bornes et échantillons
//! restent sur la grille rationnelle du projet.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Timecode {
    nominal: u128,
    skipped: u128,
}

impl Timecode {
    /// La compensation DF saute deux numéros à 29,97 et quatre à 59,94,
    /// au début de chaque minute sauf les multiples de dix.
    pub fn new(fps: [u32; 2], drop_frame: bool) -> Option<Self> {
        let [n, d] = fps.map(u128::from);
        if d == 0 || n < d || n > 240 * d {
            return None;
        }
        let nominal = (n + d / 2) / d;
        let skipped = if !drop_frame {
            0
        } else if matches!(nominal, 30 | 60) && n * 1001 == nominal * 1000 * d {
            nominal / 15
        } else {
            return None;
        };
        Some(Self { nominal, skipped })
    }

    /// L'heure est cumulative, y compris au-delà de 24 h. Le séparateur
    /// avant le numéro d'image signale le mode de numérotation.
    pub fn format(self, frame: u64) -> String {
        let mut count = u128::from(frame);
        let step = self.skipped;
        if step != 0 {
            let minute = self.nominal * 60 - step;
            let block = 10 * minute + step;
            let within = (count % block).saturating_sub(step) / minute;
            count += step * (9 * (count / block) + within);
        }
        let seconds = count / self.nominal;
        let separator = if step == 0 { ':' } else { ';' };
        let digits = if self.nominal > 100 { 3 } else { 2 };
        format!(
            "{:02}:{:02}:{:02}{separator}{:0digits$}",
            seconds / 3600,
            (seconds / 60) % 60,
            seconds % 60,
            count % self.nominal
        )
    }

    /// Refuser les numéros sautés et les écritures ambiguës, sans arrondi
    /// ni déplacement silencieux vers l'image la plus proche.
    pub fn parse(self, code: &str) -> Option<u64> {
        if !(11..=30).contains(&code.len()) {
            return None;
        }
        let mut fields = code.split([':', ';']);
        let mut number = || fields.next()?.parse::<u64>().ok().map(u128::from);
        let minutes = number()? * 60 + number()?;
        let label = (minutes * 60 + number()?) * self.nominal + number()?;
        let skipped = self.skipped * (minutes - minutes / 10);
        let frame = u64::try_from(label.checked_sub(skipped)?).ok()?;
        (self.format(frame) == code).then_some(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntsc_minute_boundaries_are_reversible_without_changing_the_index() {
        let df = Timecode::new([30_000, 1001], true).unwrap();
        let ndf = Timecode::new([30_000, 1001], false).unwrap();
        for (frame, continuous, compensated) in [
            (0, "00:00:00:00", "00:00:00;00"),
            (1799, "00:00:59:29", "00:00:59;29"),
            (1800, "00:01:00:00", "00:01:00;02"),
            (3598, "00:01:59:28", "00:02:00;02"),
            (17_981, "00:09:59:11", "00:09:59;29"),
            (17_982, "00:09:59:12", "00:10:00;00"),
            (107_892, "00:59:56:12", "01:00:00;00"),
            (2_589_408, "23:58:33:18", "24:00:00;00"),
        ] {
            assert_eq!(ndf.format(frame), continuous);
            assert_eq!(df.format(frame), compensated);
            assert_eq!(ndf.parse(continuous), Some(frame));
            assert_eq!(df.parse(compensated), Some(frame));
            assert_eq!(df.parse(continuous), None);
            assert_eq!(ndf.parse(compensated), None);
        }
        for invalid in [
            "00:01:00;00",
            "00:09:00;01",
            "00:00:60;00",
            "00:60:00;00",
            "00:00:00;30",
            "000:00:00;00",
            "00:00:00;01 ",
            "18446744073709551615:00:00;00",
        ] {
            assert_eq!(df.parse(invalid), None);
        }
    }

    #[test]
    fn frame_rates_are_exact_and_long_counters_do_not_wrap() {
        assert_eq!(Timecode::new([0, 0], false), None);
        assert_eq!(Timecode::new([241, 1], false), None);
        for fps in [[24_000, 1001], [2997, 100], [30, 1], [25, 1]] {
            assert_eq!(Timecode::new(fps, true), None);
        }
        let df = Timecode::new([120_000, 2002], true).unwrap();
        assert_eq!(df.format(3600), "00:01:00;04");
        assert_eq!(df.parse("00:01:00;03"), None);
        assert_eq!(df.parse("00:10:00;00"), Some(35_964));
        for clock in [
            df,
            Timecode::new([1, 1], false).unwrap(),
            Timecode::new([25, 1], false).unwrap(),
            Timecode::new([240, 1], false).unwrap(),
        ] {
            for frame in [0, 1, 1799, 1800, 17_982, u64::MAX - 1, u64::MAX] {
                assert_eq!(clock.parse(&clock.format(frame)), Some(frame));
            }
        }
    }
}

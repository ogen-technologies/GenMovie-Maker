use crate::Format;
use std::{cmp::Ordering, num::NonZeroU32};

/// Secondes signées, toujours sous forme irréductible.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Time {
    num: i64,
    den: NonZeroU32,
}

impl Time {
    pub fn new(num: i64, den: u32) -> Result<Self, String> {
        Self::reduce(num.into(), den.into())
    }

    fn reduce(num: i128, den: i128) -> Result<Self, String> {
        if den <= 0 {
            return Err("Base de temps invalide".into());
        }
        let (mut d, mut r) = (den, num.rem_euclid(den));
        while r != 0 {
            (d, r) = (r, d % r);
        }
        let num = i64::try_from(num / d).map_err(|_| "Temps hors limites")?;
        let den = u32::try_from(den / d).map_err(|_| "Base de temps hors limites")?;
        Ok(Self {
            num,
            den: NonZeroU32::new(den).ok_or("Base de temps nulle")?,
        })
    }

    pub fn parts(self) -> (i64, u32) {
        (self.num, self.den.get())
    }

    pub fn checked_add(self, rhs: Self) -> Result<Self, String> {
        self.combine(rhs, 1)
    }

    pub fn checked_sub(self, rhs: Self) -> Result<Self, String> {
        self.combine(rhs, -1)
    }

    fn combine(self, rhs: Self, sign: i128) -> Result<Self, String> {
        let a = i128::from(self.den.get());
        let b = i128::from(rhs.den.get());
        // Deux produits signés sur 96 bits au maximum.
        Self::reduce(
            i128::from(self.num) * b + sign * i128::from(rhs.num) * a,
            a * b,
        )
    }

    pub fn samples(self, hz: u32) -> Result<i64, String> {
        if hz == 0 {
            return Err("Fréquence audio nulle".into());
        }
        i64::try_from((i128::from(self.num) * i128::from(hz)).div_euclid(self.den.get().into()))
            .map_err(|_| "Position audio hors limites".into())
    }
}

impl Ord for Time {
    fn cmp(&self, rhs: &Self) -> Ordering {
        (i128::from(self.num) * i128::from(rhs.den.get()))
            .cmp(&(i128::from(rhs.num) * i128::from(self.den.get())))
    }
}

impl PartialOrd for Time {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}

impl Format {
    pub fn time_at(&self, frame: u64) -> Result<Time, String> {
        if self.fps[1] == 0 {
            return Err("Cadence nulle".into());
        }
        Time::reduce(
            i128::from(frame) * i128::from(self.fps[1]),
            self.fps[0].into(),
        )
    }

    /// Borne absolue. La taille d'un bloc se déduit de deux bornes successives.
    pub fn sample_at(&self, frame: u64) -> Result<u64, String> {
        let [n, d] = self.fps;
        if n == 0 || d == 0 || self.audio_hz == 0 {
            return Err("Cadence ou fréquence audio nulle".into());
        }
        let ticks = u128::from(frame) * u128::from(d) * u128::from(self.audio_hz);
        u64::try_from(ticks / u128::from(n)).map_err(|_| "Position audio hors limites".into())
    }

    /// Décalage constant entre les grilles d'échantillons de la pose et de
    /// l'original. Ne jamais arrondir à nouveau depuis le début d'un fragment.
    pub(crate) fn source_sample(
        &self,
        position: u64,
        start: i128,
        source_in: u64,
    ) -> Result<u64, String> {
        let [n, d] = self.fps;
        if n == 0 || d == 0 || self.audio_hz == 0 {
            return Err("Cadence ou fréquence audio nulle".into());
        }
        let delta = (start - i128::from(source_in))
            .checked_mul(i128::from(d) * i128::from(self.audio_hz))
            .ok_or("Décalage audio hors limites")?
            .div_euclid(i128::from(n));
        i128::from(position)
            .checked_sub(delta)
            .and_then(|v| u64::try_from(v).ok())
            .ok_or_else(|| "Trame source hors limites".into())
    }
}

/// Index de présentation trié. En cas d'égalité, garder le dernier PTS stable.
pub fn frame_at(pts: &[i64], end: i64, at: i64) -> Option<usize> {
    if at >= end {
        return None;
    }
    pts.partition_point(|&p| p <= at).checked_sub(1)
}

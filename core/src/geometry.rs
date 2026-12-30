//! Bases des calques de la piste T. L'axe Y descend à l'écran.
use crate::Graphic;

pub(crate) const fn identity() -> [f64; 4] {
    [1., 0., 0., 1.]
}

/// Vérifie les coefficients de la base monde et de son inverse, dans
/// l'ordre des lignes. Le compositeur et les poignées partagent les limites.
pub fn inverse_basis(basis: [f64; 4]) -> Result<[f64; 4], String> {
    let [a, b, c, d] = basis;
    let det = a * d - b * c;
    if !det.is_finite() || det <= 0. {
        return Err("Base graphique non inversible ou de sens inversé".into());
    }
    let inverse = [d / det, -b / det, -c / det, a / det];
    if !basis.into_iter().chain(inverse).all(|v| v.abs() <= 256.) {
        return Err("Échelle graphique cumulée ou inverse hors limites".into());
    }
    Ok(inverse)
}

#[derive(Clone, Copy)]
pub(crate) struct Basis(pub [f64; 4]);

impl Default for Basis {
    fn default() -> Self {
        Self(identity())
    }
}

impl Basis {
    pub fn local(g: Graphic) -> Self {
        // Les quarts de tour exacts ne doivent pas introduire de résidu.
        let (s, c) = match g.rotation.rem_euclid(360.) {
            0. => (0., 1.),
            90. => (1., 0.),
            180. => (0., -1.),
            270. => (-1., 0.),
            _ => g.rotation.to_radians().sin_cos(),
        };
        Self([c * g.scale_x, -s * g.scale_y, s * g.scale_x, c * g.scale_y])
    }

    pub fn map(self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [a, b, c, d] = self.0;
        [a * x + b * y, c * x + d * y]
    }

    /// Extrêmes par ligne, en tenant compte du signe des coefficients.
    pub fn bounds(
        self,
        [(x0, x1), (y0, y1)]: [(f64, f64); 2],
        [x, y]: [f64; 2],
    ) -> [(f64, f64); 2] {
        let [a, b, c, d] = self.0;
        let axis = |u: f64, v: f64| {
            let (lo_x, hi_x) = if u < 0. { (x1, x0) } else { (x0, x1) };
            let (lo_y, hi_y) = if v < 0. { (y1, y0) } else { (y0, y1) };
            (
                u * (lo_x - x) + v * (lo_y - y),
                u * (hi_x - x) + v * (hi_y - y),
            )
        };
        [axis(a, b), axis(c, d)]
    }

    pub fn compose(self, Self([a, b, c, d]): Self) -> Result<Self, String> {
        let [x, y] = self.map([a, c]);
        let [u, v] = self.map([b, d]);
        let basis = [x, u, y, v];
        inverse_basis(basis)?;
        Ok(Self(basis))
    }
}

//! Contours vectoriels fermés. Une ligne d'anticrénelage 8 × 8 est réutilisée
//! sur la hauteur du tracé. Les caches alpha ne conservent qu'un octet
//! par pixel de l'intersection entre la cible, la forme et l'image.
use super::{IDENTITY, linear_bgr, project, transfer, validate_layer};
use ab_glyph::{Outline, OutlineCurve, PxScaleFactor};
use gm_core::{GraphicKind, Layer};

type Point = [f64; 2];
type Coverage = [u64; 2]; // Intérieur et trait, 64 sous-pixels chacun.
const GRID: usize = 8;

struct Path {
    vertices: Vec<Point>,
    // Rectangle de pixels avant rognage, contour compris.
    bounds: [f64; 4],
    radius: f64,
}

fn midpoint(a: Point, b: Point) -> Point {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
}

fn flatten(points: [Point; 4], depth: u8, out: &mut Vec<Point>) {
    let [a, b, c, d] = points;
    // L'erreur par axe est bornée par max |B''| / 8. Le contrôle
    // des deux différences secondes couvre aussi les cubiques en S.
    let flat = (0..2).all(|i| {
        (a[i] - 2. * b[i] + c[i]).abs() <= 1. / 6. && (b[i] - 2. * c[i] + d[i]).abs() <= 1. / 6.
    });
    if depth == 14 || flat {
        out.push(d);
        return;
    }
    let ab = midpoint(a, b);
    let bc = midpoint(b, c);
    let cd = midpoint(c, d);
    let left = midpoint(ab, bc);
    let right = midpoint(bc, cd);
    let m = midpoint(left, right);
    flatten([a, ab, left, m], depth + 1, out);
    flatten([m, right, cd, d], depth + 1, out);
}

impl Path {
    fn new(layer: &Layer) -> Result<Self, String> {
        validate_layer(layer)?;
        let g = layer.graphic;
        let h = layer.size;
        let w = h * g.aspect;
        let point = |[u, v]: Point| project(layer, [(u - 0.5) * w, (v - 0.5) * h]);
        let vertices = match g.kind {
            GraphicKind::Rectangle => vec![
                point([0., 0.]),
                point([1., 0.]),
                point([1., 1.]),
                point([0., 1.]),
            ],
            GraphicKind::Ellipse => {
                // Diamètre du grand axe projeté (première valeur singulière).
                // Erreur de corde sous 1/8 de pixel même après agrandissement.
                let [a, b, c, d] = layer.basis;
                let diameter = if layer.basis == IDENTITY {
                    w.max(h)
                } else {
                    ((a * w + d * h).hypot(c * w - b * h) + (a * w - d * h).hypot(c * w + b * h))
                        * 0.5
                };
                let count = ((std::f64::consts::PI * (2. * diameter).sqrt()).ceil() as usize)
                    .next_multiple_of(4)
                    .clamp(16, 16_384);
                (0..count)
                    .map(|i| {
                        let (s, c) = (std::f64::consts::TAU * i as f64 / count as f64).sin_cos();
                        project(layer, [c * w * 0.5, s * h * 0.5])
                    })
                    .collect()
            }
            GraphicKind::Bezier => {
                let points = g.path.map(point);
                let mut out = vec![points[0]];
                flatten(points, 0, &mut out);
                out
            }
            _ => return Err("Type de forme invalide.".into()),
        };
        let radius = g.stroke_width * 0.5;
        let bounds = pixel_bounds(vertices.iter().copied(), radius);
        Ok(Self {
            vertices,
            bounds,
            radius,
        })
    }
}

fn pixel_bounds(vertices: impl Iterator<Item = Point>, radius: f64) -> [f64; 4] {
    let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
    let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for [x, y] in vertices {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    [
        (x0 - radius).floor(),
        (y0 - radius).floor(),
        (x1 + radius).ceil(),
        (y1 + radius).ceil(),
    ]
}

pub(super) fn bounds(layer: &Layer) -> Option<[f64; 4]> {
    let [x, y, right, bottom] = Path::new(layer).ok()?.bounds;
    (x < right && y < bottom).then_some([x, y, right - x, bottom - y])
}

// Le trait est la réunion des capsules sur les segments. Pour une ligne
// horizontale, les deux extrémités proviennent des disques ou des flancs.
struct Edge {
    a: Point,
    b: Point,
    normal: Point,
}

impl Edge {
    fn new(a: Point, b: Point, r: f64) -> Self {
        if r == 0. {
            return Self {
                a,
                b,
                normal: [0.; 2],
            };
        }
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy);
        let k = if len == 0. { 0. } else { r / len };
        Self {
            a,
            b,
            normal: [-dy * k, dx * k],
        }
    }

    fn crossing(&self, y: f64) -> Option<f64> {
        let [x0, y0] = self.a;
        let [x1, y1] = self.b;
        if (y0 > y) == (y1 > y) {
            return None;
        }
        Some(x0 + (x1 - x0) * ((y - y0) / (y1 - y0)))
    }

    fn stroke(&self, y: f64, r: f64) -> Option<[f64; 2]> {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for [x0, y0] in [self.a, self.b] {
            let d = y - y0;
            if d.abs() <= r {
                let dx = (r * r - d * d).max(0.).sqrt();
                lo = lo.min(x0 - dx);
                hi = hi.max(x0 + dx);
            }
        }
        let [nx, ny] = self.normal;
        for sign in [-1., 1.] {
            if let Some(x0) = self.crossing(y - sign * ny) {
                let x = x0 + sign * nx;
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
        (lo < hi).then_some([lo, hi])
    }
}

fn cover(row: &mut [Coverage], start: f64, end: f64, sub: usize, kind: usize) {
    // Les coordonnées reçues sont relatives au bord gauche de la ligne.
    let limit = row.len() * GRID;
    let quantize = |x: f64| ((x * GRID as f64 - 0.5).ceil() as usize).min(limit);
    let from = quantize(start);
    let to = quantize(end);
    if from >= to {
        return;
    }
    let first = from / GRID;
    let last = (to - 1) / GRID;
    for (i, pixel) in row[first..=last].iter_mut().enumerate() {
        let offset = (first + i) * GRID;
        let lo = from.saturating_sub(offset);
        let hi = (to - offset).min(GRID);
        pixel[kind] |= ((1_u64 << hi) - (1_u64 << lo)) << (GRID * sub);
    }
}

#[derive(Clone, Copy)]
struct Area {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Area {
    fn clipped(bounds: [f64; 4], w: usize, h: usize) -> Self {
        let [left, top, right, bottom] = bounds;
        Self {
            x0: (left as usize).min(w),
            y0: (top as usize).min(h),
            x1: (right as usize).min(w),
            y1: (bottom as usize).min(h),
        }
    }

    fn width(self) -> usize {
        self.x1.saturating_sub(self.x0)
    }
    fn height(self) -> usize {
        self.y1.saturating_sub(self.y0)
    }
}

/// Un glyphe est constitué de plusieurs contours orientés, déjà fermés
/// par la police. Sa mémoire dépend du tracé et de la largeur visible.
pub(super) struct Glyph {
    edges: Vec<Edge>,
    pub(super) bounds: [f64; 4],
}

impl Glyph {
    pub(super) fn new(
        layer: &Layer,
        pen: ab_glyph::Point,
        scale: PxScaleFactor,
        outline: Outline,
    ) -> Result<Self, String> {
        let map = |p: ab_glyph::Point| {
            project(
                layer,
                [
                    f64::from(pen.x) + f64::from(p.x) * f64::from(scale.horizontal),
                    f64::from(pen.y) - f64::from(p.y) * f64::from(scale.vertical),
                ],
            )
        };
        let mut edges = Vec::new();
        let mut points = Vec::new();
        for curve in outline.curves {
            // Une quadratique s'élève exactement au degré trois.
            let control = |a: Point, b: Point| [(a[0] + 2. * b[0]) / 3., (a[1] + 2. * b[1]) / 3.];
            points.clear();
            let mut start = match curve {
                OutlineCurve::Line(a, b) => {
                    points.push(map(b));
                    map(a)
                }
                OutlineCurve::Quad(a, b, c) => {
                    let [a, b, c] = [a, b, c].map(map);
                    flatten([a, control(a, b), control(c, b), c], 0, &mut points);
                    a
                }
                OutlineCurve::Cubic(a, b, c, d) => {
                    let p = [a, b, c, d].map(map);
                    flatten(p, 0, &mut points);
                    p[0]
                }
            };
            if edges.len() + points.len() > 65_536 {
                return Err("Contour du glyphe transformé trop complexe.".into());
            }
            for &end in &points {
                edges.push(Edge::new(start, end, 0.));
                start = end;
            }
        }
        let bounds = pixel_bounds(edges.iter().flat_map(|edge| [edge.a, edge.b]), 0.);
        Ok(Self { edges, bounds })
    }

    pub(super) fn draw(self, w: usize, h: usize, mut sample: impl FnMut(usize, usize, f32)) {
        let area = Area::clipped(self.bounds, w, h);
        scan_edges(self.edges, area, 0., Fill::NonZero, |x, y, inside, _| {
            sample(x, y, inside as f32 / (GRID * GRID) as f32);
        });
    }
}

enum Fill {
    EvenOdd,
    NonZero,
}

fn rasterize(path: &Path, area: Area, sample: impl FnMut(usize, usize, u32, u32)) {
    if area.width() == 0 || area.height() == 0 {
        return;
    }
    let r = path.radius;
    let points = &path.vertices;
    // La dernière arête ferme le tracé par sa corde.
    let edges: Vec<_> = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&a, &b)| Edge::new(a, b, r))
        .collect();
    scan_edges(edges, area, r, Fill::EvenOdd, sample);
}

fn scan_edges(
    mut edges: Vec<Edge>,
    area: Area,
    r: f64,
    fill: Fill,
    mut sample: impl FnMut(usize, usize, u32, u32),
) {
    if area.width() == 0 || area.height() == 0 {
        return;
    }
    let Area { x0, y0, x1, y1 } = area;
    // Garder uniquement les arêtes actives. Une ellipse très agrandie
    // peut comporter des milliers de segments hors de la zone visible.
    let top = |edge: &Edge| edge.a[1].min(edge.b[1]) - r;
    edges.sort_unstable_by(|a, b| top(a).total_cmp(&top(b)));
    let mut pending = edges.as_slice();
    let mut active = Vec::new();
    let mut crossings = Vec::new();
    let mut row = vec![[0u64; 2]; x1 - x0];
    for y in y0..y1 {
        row.fill([0; 2]);
        for sub in 0..GRID {
            let scan = y as f64 + (sub as f64 + 0.5) / GRID as f64;
            crossings.clear();
            while let Some((edge, rest)) = pending.split_first()
                && top(edge) <= scan
            {
                active.push(edge);
                pending = rest;
            }
            active.retain(|e| scan <= e.a[1].max(e.b[1]) + r);
            for edge in &active {
                if let Some(x) = edge.crossing(scan) {
                    let direction = if edge.a[1] < edge.b[1] { 1 } else { -1 };
                    crossings.push((x, direction));
                }
                if r > 0.
                    && let Some([a, b]) = edge.stroke(scan, r)
                {
                    cover(&mut row, a - x0 as f64, b - x0 as f64, sub, 1);
                }
            }
            crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let (mut previous, mut winding) = (0., 0);
            for &(x, direction) in &crossings {
                if winding != 0 {
                    cover(&mut row, previous - x0 as f64, x - x0 as f64, sub, 0);
                }
                match fill {
                    Fill::EvenOdd => winding ^= 1,
                    Fill::NonZero => winding += direction,
                }
                previous = x;
            }
        }
        for (i, &[inside, line]) in row.iter().enumerate() {
            if inside | line == 0 {
                continue;
            }
            // Le contour recouvre le remplissage sans doubler l'opacité.
            sample(x0 + i, y, (inside & !line).count_ones(), line.count_ones());
        }
    }
}

/// Une seule forme évaluée, sans appel récursif. Tous les 65 niveaux de
/// couverture sont conservés sans arrondi, puis pondérés par son opacité.
pub(super) struct Matte {
    area: Area,
    coverage: Vec<u8>,
    scale: f32,
}

impl Matte {
    pub(super) fn new(layer: &Layer, w: usize, h: usize) -> Result<Option<Self>, String> {
        let Some(matte) = layer.matte.as_deref() else {
            return Ok(None);
        };
        if !matte.graphic.kind.is_shape()
            || matte.matte.is_some()
            || matte.graphic.matte.is_some()
            || layer.id == matte.id
            || layer.graphic.matte.is_some_and(|id| id != matte.id)
        {
            return Err("Cache alpha du calque invalide.".into());
        }
        let path = Path::new(matte)?;
        let mut area = Area::clipped(path.bounds, w, h);
        if layer.opacity > 0.
            && matte.opacity > 0.
            && let Some([x, y, width, height]) = super::title_bounds(layer, w as u32)
        {
            area.x0 = area.x0.max(x as usize);
            area.y0 = area.y0.max(y as usize);
            area.x1 = area.x1.min((x + width) as usize);
            area.y1 = area.y1.min((y + height) as usize);
        } else {
            area.x1 = area.x0;
        }
        let size = area
            .width()
            .checked_mul(area.height())
            .filter(|n| *n <= 16_777_216)
            .ok_or("Dimensions du cache alpha invalides.")?;
        let mut coverage = Vec::new();
        coverage
            .try_reserve_exact(size)
            .map_err(|_| "Mémoire insuffisante pour le cache alpha.")?;
        coverage.resize(size, 0);
        rasterize(&path, area, |x, y, inside, line| {
            coverage[(y - area.y0) * area.width() + x - area.x0] = (inside + line) as u8;
        });
        Ok(Some(Self {
            area,
            coverage,
            scale: matte.opacity as f32 / (GRID * GRID) as f32,
        }))
    }

    pub(super) fn at(&self, x: usize, y: usize) -> f32 {
        let a = self.area;
        if x < a.x0 || x >= a.x1 || y < a.y0 || y >= a.y1 {
            return 0.;
        }
        f32::from(self.coverage[(y - a.y0) * a.width() + x - a.x0]) * self.scale
    }
}

pub(super) fn draw(
    image: &mut [u8],
    w: usize,
    h: usize,
    layer: &Layer,
    matte: Option<&Matte>,
) -> Result<(), String> {
    let path = Path::new(layer)?;
    if layer.opacity == 0. {
        return Ok(());
    }
    // L'intersection du cache tient déjà compte des bornes de la cible.
    let area = matte.map_or_else(|| Area::clipped(path.bounds, w, h), |m| m.area);
    let table = transfer();
    let fill = linear_bgr(layer.graphic.fill);
    let stroke = linear_bgr(layer.graphic.stroke);
    let scale = layer.opacity as f32 / (GRID * GRID) as f32;
    rasterize(&path, area, |x, y, inside, line| {
        let weight = scale * matte.map_or(1., |m| m.at(x, y));
        if weight == 0. {
            return;
        }
        let a = inside as f32 * weight;
        let b = line as f32 * weight;
        let index = (y * w + x) * 4;
        for k in 0..3 {
            let dst = &mut image[index + k];
            let v = table.decode[*dst as usize] * (1. - a - b) + fill[k] * a + stroke[k] * b;
            *dst = table.encode[(v.clamp(0., 1.) * 65535.).round() as usize];
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{paint, title_bounds};
    use gm_core::{FramePlan, Graphic, Project, TextAlign};

    fn title(kind: GraphicKind) -> FramePlan {
        let mut plan = Project::demo().plan(0).unwrap();
        plan.format.width = 128;
        plan.format.height = 96;
        plan.asset = None;
        plan.video.clear();
        let layer = &mut plan.layers[0];
        layer.x = 64.;
        layer.y = 48.;
        layer.size = 32.;
        layer.graphic = Graphic {
            kind,
            fill: [255, 0, 0],
            stroke: [0, 0, 255],
            ..Default::default()
        };
        plan
    }

    fn image(plan: &FramePlan) -> Vec<[u8; 4]> {
        let mut image = vec![[0; 4]; 128 * 96];
        paint(plan, image.as_flattened_mut()).unwrap();
        image
    }

    #[test]
    fn rectangle_stroke_order_bgra_and_single_opacity() {
        let mut plan = title(GraphicKind::Rectangle);
        let l = &mut plan.layers[0];
        l.graphic.aspect = 2.;
        l.graphic.stroke_width = 4.;
        l.opacity = 0.5;
        assert_eq!(title_bounds(l, 128), Some([30., 30., 68., 36.]));
        let pixels = image(&plan);
        let at = |x: usize, y: usize| pixels[y * 128 + x];
        assert_eq!(at(29, 48), [0, 0, 0, 255]);
        assert_eq!(at(30, 48), [180, 0, 0, 255]);
        assert_eq!(at(33, 48), [180, 0, 0, 255]);
        assert_eq!(at(34, 48), [0, 0, 180, 255]);
        assert_eq!(at(97, 48), [180, 0, 0, 255]);
        assert_eq!(at(98, 48), [0, 0, 0, 255]);
    }

    fn with_matte(kind: GraphicKind) -> FramePlan {
        let mut plan = title(kind);
        let l = &mut plan.layers[0];
        let mut matte = l.clone();
        matte.id = gm_core::ClipId(42);
        matte.graphic.kind = GraphicKind::Rectangle;
        matte.graphic.fill = [0; 3];
        matte.x = 32.;
        matte.size = 64.;
        l.graphic.matte = Some(matte.id);
        l.matte = Some(Box::new(matte));
        plan
    }

    #[test]
    fn only_the_resolved_basis_and_centre_affect_pixels() {
        for kind in [
            GraphicKind::Text,
            GraphicKind::Caption,
            GraphicKind::Rectangle,
            GraphicKind::Ellipse,
            GraphicKind::Bezier,
        ] {
            let mut plan = title(kind);
            plan.layers[0].text = "Étoile".into();
            assert_eq!(plan.layers[0].basis, IDENTITY);
            let reference = image(&plan);
            let bounds = title_bounds(&plan.layers[0], 128);
            let g = &mut plan.layers[0].graphic;
            g.rotation = 90.;
            g.anchor_x = 25.;
            g.anchor_y = -80.;
            g.scale_x = 2.;
            g.scale_y = 0.5;
            assert_eq!(bounds, title_bounds(&plan.layers[0], 128));
            assert!(reference == image(&plan));
        }
    }

    #[test]
    fn rotated_shape_keeps_output_stroke_width_and_composed_shear() {
        let mut plan = title(GraphicKind::Rectangle);
        let l = &mut plan.layers[0];
        l.basis = [0., -0.5, 2., 0.];
        l.graphic.stroke_width = 4.;
        l.opacity = 0.5;
        assert_eq!(title_bounds(l, 128), Some([54., 14., 20., 68.]));
        let pixels = image(&plan);
        assert_eq!(pixels[48 * 128 + 53], [0, 0, 0, 255]);
        assert_eq!(pixels[48 * 128 + 54], [180, 0, 0, 255]);
        assert_eq!(pixels[48 * 128 + 57], [180, 0, 0, 255]);
        assert_eq!(pixels[48 * 128 + 58], [0, 0, 180, 255]);
        assert_eq!(pixels[14 * 128 + 64], [180, 0, 0, 255]);

        let l = &mut plan.layers[0];
        l.graphic.stroke_width = 0.;
        l.basis = [1., 0.5, 0., 1.];
        assert_eq!(title_bounds(l, 128), Some([40., 32., 48., 32.]));
        let pixels = image(&plan);
        assert_eq!(pixels[32 * 128 + 41], [0, 0, 180, 255]);
        assert_eq!(pixels[63 * 128 + 41], [0, 0, 0, 255]);
        assert_eq!(pixels[63 * 128 + 86], [0, 0, 180, 255]);
    }

    #[test]
    fn rotated_matte_has_its_own_basis_and_fractional_alpha() {
        let mut plan = with_matte(GraphicKind::Rectangle);
        let l = &mut plan.layers[0];
        l.basis = [0., -1., 2., 0.];
        l.opacity = 0.5;
        let m = l.matte.as_mut().unwrap();
        m.x = 64.;
        m.y = 48.25;
        m.size = 16.;
        m.opacity = 0.5;
        m.basis = [0., -2., 0.5, 0.];
        let alpha = Matte::new(l, 128, 96).unwrap().unwrap();
        assert_eq!(alpha.coverage.len(), 32 * 9);
        assert_eq!(alpha.at(64, 43), 0.);
        assert_eq!(alpha.at(64, 44), 0.375);
        assert_eq!(alpha.at(64, 45), 0.5);
        assert_eq!(alpha.at(64, 52), 0.125);
        let pixels = image(&plan);
        assert_eq!(pixels[45 * 128 + 48], [0, 0, 125, 255]);
        assert_eq!(pixels[45 * 128 + 47], [0, 0, 0, 255]);
    }

    #[test]
    fn projected_noto_ink_holes_bounds_and_matte_agree() {
        let mut plan = with_matte(GraphicKind::Caption);
        let l = &mut plan.layers[0];
        l.text = "O".into();
        let [left, top, width, height] = title_bounds(l, 128).unwrap();
        l.basis = [0., -1., 1.5, 0.];
        let [x, y, w, h] = title_bounds(l, 128).unwrap();
        // Rotation de 90° autour de (64,48) après étirement horizontal.
        // La boîte de référence de Noto est arrondie avant étirement.
        let predicted = [
            64. - (top + height - 48.),
            48. + 1.5 * (left - 64.),
            height,
            1.5 * width,
        ];
        for (actual, expected) in [x, y, w, h].into_iter().zip(predicted) {
            assert!((actual - expected).abs() <= 3.);
        }
        let m = l.matte.as_mut().unwrap();
        m.basis = [0., -2., 1., 0.];
        m.x = 64.;
        m.y = 16.;
        let clipped = image(&plan);
        plan.layers[0].matte = None;
        plan.layers[0].graphic.matte = None;
        let ink = image(&plan);
        let mut marks = [false; 2];
        for (index, &pixel) in ink.iter().enumerate() {
            let col = index % 128;
            let row = index / 128;
            assert_eq!(
                clipped[index],
                if row < 48 { pixel } else { [0, 0, 0, 255] }
            );
            if pixel[2] > 0 {
                assert!((x..x + w).contains(&(col as f64)));
                assert!((y..y + h).contains(&(row as f64)));
                marks[usize::from(row >= 48)] = true;
            }
        }
        assert!(marks[0] && marks[1]);
        assert_eq!(ink[48 * 128 + 64], [0, 0, 0, 255]);
        assert!(ink.iter().any(|pixel| (1..=254).contains(&pixel[2])));
        // Un agrandissement extrême ne réserve jamais la surface du glyphe.
        plan.layers[0].basis = [256., 0., 0., 256.];
        assert!(title_bounds(&plan.layers[0], 128).unwrap()[2] > 4096.);
        assert!(image(&plan).iter().all(|pixel| *pixel == [0, 0, 0, 255]));
    }

    #[test]
    fn invalid_projection_rejected_for_text_shape_and_matte() {
        let mut pixels = vec![0; 128 * 96 * 4];
        for matrix in [
            [f64::NAN, 0., 0., 1.],
            [1., 2., 2., 4.],
            [-1., 0., 0., 1.],
            [257., 0., 0., 1.],
            [1., 0., 0., 0.001],
        ] {
            for kind in [GraphicKind::Text, GraphicKind::Ellipse] {
                let mut plan = title(kind);
                plan.layers[0].basis = matrix;
                assert!(title_bounds(&plan.layers[0], 128).is_none());
                assert!(paint(&plan, &mut pixels).is_err());
            }
            let mut plan = with_matte(GraphicKind::Text);
            plan.layers[0].matte.as_mut().unwrap().basis = matrix;
            assert!(paint(&plan, &mut pixels).is_err());
        }
    }

    #[test]
    fn a_rotated_line_can_enter_the_frame_from_above() {
        let mut plan = title(GraphicKind::Text);
        let l = &mut plan.layers[0];
        l.text = "BONJOUR".into();
        l.size = 16.;
        l.graphic.align = TextAlign::Left;
        l.y = -48.;
        assert!(image(&plan).iter().all(|pixel| pixel[2] == 0));
        plan.layers[0].basis = [0., -1., 1., 0.];
        let [_, y, _, h] = title_bounds(&plan.layers[0], 128).unwrap();
        assert!(y < 0. && y + h > 0.);
        assert!(image(&plan).iter().any(|pixel| pixel[2] == 255));
    }

    #[test]
    fn nested_parent_rotation_and_anchor_are_resolved_once() -> Result<(), String> {
        use gm_core::{Action, ClipId, Controller};
        let mut p = Project::empty();
        p.format.width = 128;
        p.format.height = 96;
        let mut c = Controller::new(p)?;
        let parent = ClipId(1);
        let rect = ClipId(2);
        c.apply(Action::Group(vec![
            Action::AddTitle(String::new(), 0, 8),
            Action::AddTitle(String::new(), 0, 8),
            Action::Graphic(
                parent,
                Graphic {
                    kind: GraphicKind::Null,
                    rotation: 90.,
                    scale_x: 2.,
                    ..Default::default()
                },
            ),
            Action::Style(parent, 64., 8., 1.),
            Action::SetY(parent, 48.),
            Action::Graphic(
                rect,
                Graphic {
                    kind: GraphicKind::Rectangle,
                    parent: Some(parent),
                    scale_y: 2.,
                    aspect: 2.,
                    anchor_x: 2.,
                    anchor_y: 1.,
                    ..Default::default()
                },
            ),
            Action::Style(rect, 72., 8., 1.),
            Action::SetY(rect, 52.),
        ]))?;
        let plan = c.project().plan(0)?;
        assert_eq!(plan.layers.len(), 1);
        let l = &plan.layers[0];
        assert_eq!([l.x, l.y], [62., 60.]);
        assert_eq!(l.basis, [0., -2., 2., 0.]);
        assert_eq!(title_bounds(l, 128), Some([54., 44., 16., 32.]));
        let pixels = image(&plan);
        assert_eq!(pixels[44 * 128 + 54], [255; 4]);
        assert_eq!(pixels[75 * 128 + 69], [255; 4]);
        assert_eq!(pixels[76 * 128 + 69], [0, 0, 0, 255]);
        c.apply(Action::Nest(vec![parent, rect]))?;
        assert!(pixels == image(&c.project().plan(0)?));
        Ok(())
    }

    #[test]
    fn alpha_matte_combines_coverage_and_opacity_with_bounded_storage() {
        let mut plan = with_matte(GraphicKind::Rectangle);
        let scale = Matte::new(&plan.layers[0], 128, 96).unwrap().unwrap();
        // Intersection entre la moitié gauche et le rectangle cible.
        assert_eq!(scale.coverage.len(), 16 * 32);
        assert_eq!(scale.at(63, 48), 1.);
        assert_eq!(scale.at(64, 48), 0.);
        plan.layers[0].matte.as_mut().unwrap().x += 0.5;
        let pixels = image(&plan);
        assert_eq!(pixels[48 * 128 + 63], [0, 0, 255, 255]);
        assert_eq!(pixels[48 * 128 + 64], [0, 0, 180, 255]);
        assert_eq!(pixels[48 * 128 + 65], [0, 0, 0, 255]);
        plan.layers[0].matte.as_mut().unwrap().opacity = 0.5;
        let pixels = image(&plan);
        assert_eq!(pixels[48 * 128 + 63], [0, 0, 180, 255]);
        // 255 × (1,099 × 0,25^0,45 − 0,099) = 124,935.
        assert_eq!(pixels[48 * 128 + 64], [0, 0, 125, 255]);
        // Élargir le cache ne doit jamais couvrir plus que la pose.
        let m = plan.layers[0].matte.as_mut().unwrap();
        m.x = 64.;
        m.size = 2048.;
        m.graphic.aspect = 10.;
        let scale = Matte::new(&plan.layers[0], 128, 96).unwrap().unwrap();
        assert_eq!(scale.coverage.len(), 32 * 32);
    }

    #[test]
    fn clipped_glyphs_null_and_missing_matte_are_not_printed() {
        let mut plan = with_matte(GraphicKind::Text);
        plan.layers[0].text = "HH".into();
        plan.layers[0].size = 20.;
        let clipped = image(&plan);
        plan.layers[0].matte = None;
        assert!(image(&plan).iter().all(|p| *p == [0, 0, 0, 255]));
        plan.layers[0].graphic.matte = None;
        let full = image(&plan);
        let mut ink = [false; 2];
        for (i, p) in full.iter().enumerate() {
            let right = i % 128 >= 64;
            ink[usize::from(right)] |= p[2] > 0;
            assert_eq!(clipped[i], if right { [0, 0, 0, 255] } else { *p });
        }
        assert!(ink[0] && ink[1]);
        plan.layers[0].graphic.kind = GraphicKind::Null;
        assert!(title_bounds(&plan.layers[0], 128).is_none());
        assert!(image(&plan).iter().all(|p| *p == [0, 0, 0, 255]));
    }

    #[test]
    fn matte_rejects_recursive_graphics_and_includes_stroke() {
        let mut plan = with_matte(GraphicKind::Ellipse);
        let mut pixels = vec![0; 128 * 96 * 4];
        let m = plan.layers[0].matte.as_mut().unwrap();
        m.graphic.stroke_width = 4.;
        assert_eq!(image(&plan)[48 * 128 + 65], [0, 0, 255, 255]);
        let nested = plan.layers[0].matte.clone();
        plan.layers[0].matte.as_mut().unwrap().matte = nested;
        assert!(paint(&plan, &mut pixels).is_err());
        let m = plan.layers[0].matte.as_mut().unwrap();
        m.matte = None;
        m.graphic.kind = GraphicKind::Text;
        assert!(paint(&plan, &mut pixels).is_err());
    }

    #[test]
    fn parented_matte_projects_only_target_with_local_time_after_nesting() -> Result<(), String> {
        use gm_core::{Action, ClipId, Controller, Mode};
        let mut p = Project::empty();
        p.format.width = 128;
        p.format.height = 96;
        let mut c = Controller::new(p)?;
        let parent = ClipId(1);
        let matte = ClipId(2);
        let target = ClipId(3);
        c.apply(Action::Group(vec![
            Action::AddTitle(String::new(), 0, 8),
            Action::AddTitle(String::new(), 2, 6),
            Action::AddTitle(String::new(), 0, 8),
            Action::Graphic(
                parent,
                Graphic {
                    kind: GraphicKind::Null,
                    ..Default::default()
                },
            ),
            Action::SetKey(parent, 0, 48., Mode::Linear),
            Action::SetKey(parent, 4, 64., Mode::Hold),
            Action::Graphic(
                matte,
                Graphic {
                    kind: GraphicKind::Rectangle,
                    parent: Some(parent),
                    ..Default::default()
                },
            ),
            Action::Style(matte, 64., 8., 1.),
            Action::SetY(matte, 48.),
            Action::Graphic(
                target,
                Graphic {
                    kind: GraphicKind::Rectangle,
                    matte: Some(matte),
                    fill: [255, 0, 0],
                    ..Default::default()
                },
            ),
            Action::Style(target, 64., 64., 1.),
            Action::SetY(target, 48.),
        ]))?;
        let sample = |p: &Project, at: u64| p.plan(at).map(|plan| image(&plan));
        assert!(sample(c.project(), 1)?.iter().all(|p| *p == [0, 0, 0, 255]));
        assert!(sample(c.project(), 6)?.iter().all(|p| *p == [0, 0, 0, 255]));
        let near = sample(c.project(), 2)?;
        let far = sample(c.project(), 4)?;
        assert_eq!(near[56 * 128 + 64], [0, 0, 255, 255]);
        assert_eq!(near[64 * 128 + 64], [0, 0, 0, 255]);
        assert_eq!(far[56 * 128 + 64], [0, 0, 0, 255]);
        assert_eq!(far[64 * 128 + 64], [0, 0, 255, 255]);
        c.apply(Action::Nest(vec![parent, matte, target]))?;
        c.apply(Action::DuplicateInstance(c.project().instances[0].id, 10))?;
        c.apply(Action::MakeIndependent(c.project().instances[1].id))?;
        assert!(near == sample(c.project(), 12)? && far == sample(c.project(), 14)?);
        c.undo()?;
        assert!(near == sample(c.project(), 12)? && far == sample(c.project(), 14)?);
        Ok(())
    }

    #[test]
    fn closed_bezier_ellipse_antialiasing_and_unclipped_bounds() {
        let mut plan = title(GraphicKind::Bezier);
        assert_eq!(
            title_bounds(&plan.layers[0], 128),
            Some([48., 40., 32., 24.])
        );
        let curve = image(&plan);
        assert_eq!(curve[39 * 128 + 64], [0, 0, 0, 255]);
        assert_eq!(curve[63 * 128 + 64], [0, 0, 255, 255]);
        assert_eq!(curve[64 * 128 + 64], [0, 0, 0, 255]);
        assert!(curve.iter().any(|p| (1..=254).contains(&p[2])));
        let l = &mut plan.layers[0];
        l.graphic.kind = GraphicKind::Ellipse;
        l.x = 0.;
        l.y = 0.;
        l.opacity = 0.;
        assert_eq!(title_bounds(l, 128), Some([-16., -16., 32., 32.]));
        l.opacity = 1.;
        let circle = image(&plan);
        assert_eq!(circle[0], [0, 0, 255, 255]);
        assert_eq!(circle[15 * 128 + 15], [0, 0, 0, 255]);
        assert!(circle.iter().any(|p| (1..=254).contains(&p[2])));
        let l = &mut plan.layers[0];
        l.graphic.aspect = 10.;
        l.size = 2048.;
        l.x = -1e7;
        assert_eq!(
            title_bounds(l, 128),
            Some([-10010240., -1024., 20480., 2048.])
        );
        assert!(image(&plan).iter().all(|p| *p == [0, 0, 0, 255]));
    }

    #[test]
    fn text_align_tracking_and_caption_paint_share_bounds() {
        let mut plan = title(GraphicKind::Caption);
        let l = &mut plan.layers[0];
        l.text = "ABC\nB".into();
        l.size = 14.;
        let center = title_bounds(l, 128).unwrap();
        l.graphic.align = TextAlign::Left;
        let left = title_bounds(l, 128).unwrap();
        l.graphic.align = TextAlign::Right;
        let right = title_bounds(l, 128).unwrap();
        assert!(left[0] > center[0] && right[0] < center[0]);
        l.graphic.tracking = 0.25;
        let [x, y, w, h] = title_bounds(l, 128).unwrap();
        assert!(w > right[2] + 5.);
        let pixels = image(&plan);
        assert!(pixels.iter().any(|p| p[2] > 0));
        for (i, p) in pixels.iter().enumerate() {
            if p[2] > 0 {
                assert_eq!([p[0], p[1], p[3]], [0, 0, 255]);
                assert!((x..x + w).contains(&((i % 128) as f64)));
                assert!((y..y + h).contains(&((i / 128) as f64)));
            }
        }
        plan.layers[0].graphic.kind = GraphicKind::Text;
        assert_eq!(pixels, image(&plan));
    }
}

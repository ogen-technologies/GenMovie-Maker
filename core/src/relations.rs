//! Références de la piste T, locales à une seule définition de composition.
//! Même résolution pour le moniteur, la trajectoire de l'inspecteur et l'export.
use crate::geometry::Basis;
use crate::project::{MAX_EXACT, MAX_TITLES};
use crate::{ClipId, GraphicKind, Layer, PropertyKind, Title, inverse_basis};
use std::collections::{BTreeMap, VecDeque};

const MAX_DEPTH: usize = 16;

#[derive(Default, Clone, Copy)]
struct Links {
    parent: Option<usize>,
    matte: Option<usize>,
    used_as_matte: bool,
    transformed: bool,
    basis: Basis,
    /// Centre monde au début de la pose, sous les seules translations.
    initial: [f64; 2],
}

pub struct TitleRelations<'a> {
    titles: &'a [Title],
    indices: BTreeMap<ClipId, usize>,
    links: Vec<Links>,
}

pub(crate) fn has_links(titles: &[Title]) -> bool {
    titles.iter().any(|t| {
        t.graphic.parent.is_some() || t.graphic.matte.is_some() || t.graphic.is_transformed()
    })
}

impl<'a> TitleRelations<'a> {
    /// Indexation une fois par composition. Les deux sortes de liens
    /// participent au même contrôle des cycles et de la profondeur.
    pub fn new(titles: &'a [Title]) -> Result<Self, String> {
        if titles.len() > MAX_TITLES {
            return Err("Trop de calques pour le graphe graphique".into());
        }
        let mut indices = BTreeMap::new();
        for (i, t) in titles.iter().enumerate() {
            t.graphic.validate()?;
            if t.id.0 == 0
                || indices.insert(t.id, i).is_some()
                || t.start >= t.end
                || t.end > MAX_EXACT
            {
                return Err("Identité ou bornes du calque invalides".into());
            }
        }
        let mut links = vec![Links::default(); titles.len()];
        let mut pending = vec![0_usize; titles.len()];
        let mut ready = VecDeque::new();
        for (i, t) in titles.iter().enumerate() {
            let g = t.graphic;
            if let Some(id) = g.parent {
                let &p = indices
                    .get(&id)
                    .ok_or("Parent absent de cette composition")?;
                links[i].parent = Some(p);
            }
            if let Some(id) = g.matte {
                let &m = indices
                    .get(&id)
                    .ok_or("Cache alpha absent de cette composition")?;
                let mask = titles[m].graphic;
                if !mask.kind.is_shape() || g.kind == GraphicKind::Null {
                    return Err(
                        "Le cache doit être une forme et sa cible un calque imprimable".into(),
                    );
                }
                if mask.matte.is_some() {
                    return Err("Un cache alpha ne peut pas porter un autre cache".into());
                }
                links[i].matte = Some(m);
                links[m].used_as_matte = true;
            }
        }
        // Parcourir des cibles vers les sources. Chaque sommet a au plus
        // deux arêtes sortantes. Les dépendances partagées sont visitées une fois.
        let edges = |i: usize| [links[i].parent, links[i].matte].into_iter().flatten();
        for i in 0..titles.len() {
            for j in edges(i) {
                pending[j] += 1;
            }
        }
        for (i, &n) in pending.iter().enumerate() {
            if n == 0 {
                ready.push_back((i, 1));
            }
        }
        let mut order = Vec::with_capacity(titles.len());
        while let Some((i, depth)) = ready.pop_front() {
            if depth > MAX_DEPTH {
                return Err("Chaîne de relations graphiques trop profonde".into());
            }
            order.push(i);
            for j in edges(i) {
                pending[j] -= 1;
                if pending[j] == 0 {
                    ready.push_back((j, depth + 1));
                }
            }
        }
        if order.len() != titles.len() {
            return Err("Cycle de parents ou de caches alpha interdit".into());
        }
        let mut graph = Self {
            titles,
            indices,
            links,
        };
        // Chaque base est statique. Précalculer les produits des ancêtres
        // et les pivots neutres dans l'ordre des parents vers les enfants.
        if titles.iter().any(|t| t.graphic.is_transformed()) {
            for i in order.into_iter().rev() {
                let t = &titles[i];
                let parent = graph.parent(i);
                let [x, y] = t.position(t.start)?;
                let [dx, dy] = graph.inherited(i, t.start)?;
                let link = &mut graph.links[i];
                link.initial = [x + dx, y + dy];
                link.transformed = parent.transformed || t.graphic.is_transformed();
                if link.transformed {
                    link.basis = parent.basis.compose(Basis::local(t.graphic))?;
                }
            }
        }
        Ok(graph)
    }

    fn parent(&self, i: usize) -> Links {
        self.links[i]
            .parent
            .map(|p| self.links[p])
            .unwrap_or_default()
    }

    fn index(&self, id: ClipId) -> Result<usize, String> {
        self.indices
            .get(&id)
            .copied()
            .ok_or_else(|| "Calque graphique introuvable".into())
    }

    /// Position du centre peint à l'image locale de la définition.
    /// Maintenir la première et la dernière pose hors de l'intervalle.
    pub fn world_center(&self, id: ClipId, frame: u64) -> Result<[f64; 2], String> {
        self.center(self.index(id)?, frame)
    }

    /// Pose sans cache pour le moniteur, y compris les nuls et sources de cache.
    pub fn world_layer(&self, id: ClipId, frame: u64) -> Result<Layer, String> {
        self.layer(self.index(id)?, frame)
    }

    /// Repère à appliquer au delta du pointeur. Le mouvement de l'ancre
    /// dépend uniquement de la base des ancêtres, actuellement statique.
    pub fn parent_inverse(&self, id: ClipId, _frame: u64) -> Result<[f64; 4], String> {
        inverse_basis(self.parent(self.index(id)?).basis.0)
    }

    fn center(&self, i: usize, frame: u64) -> Result<[f64; 2], String> {
        let t = &self.titles[i];
        let frame = frame.clamp(t.start, t.end - 1);
        let [x, y] = t.position(frame)?;
        let link = self.links[i];
        let center = if link.transformed {
            // T(parent) · B(parent) · T(position - pivot) · R · S · T(-ancre).
            // La profondeur a été vérifiée à la construction du graphe.
            let [u, v] = if let Some(p) = link.parent {
                let [px, py] = self.center(p, frame)?;
                let [ox, oy] = self.links[p].initial;
                let [dx, dy] = self.links[p].basis.map([x - ox, y - oy]);
                [px + dx, py + dy]
            } else {
                [x, y]
            };
            let [ax, ay] = link.basis.map([t.graphic.anchor_x, t.graphic.anchor_y]);
            [u - ax, v - ay]
        } else {
            // Conserver l'ordre des additions des projets en translation.
            let [dx, dy] = self.inherited(i, frame)?;
            [x + dx, y + dy]
        };
        if !PropertyKind::X.accepts(center[0]) || !PropertyKind::Y.accepts(center[1]) {
            return Err("Position monde du calque hors limites".into());
        }
        Ok(center)
    }

    fn layer(&self, i: usize, frame: u64) -> Result<Layer, String> {
        let t = &self.titles[i];
        let frame = frame.clamp(t.start, t.end - 1);
        t.layer(frame, self.center(i, frame)?, self.links[i].basis)
    }

    /// Déplacement hérité à ajouter aux valeurs X/Y du calque, en pixels.
    /// L'image est exprimée sur la grille de la composition parente du calque.
    /// Les objets nuls et les formes de cache sont également interrogeables.
    pub fn offset(&self, id: ClipId, frame: u64) -> Result<[f64; 2], String> {
        let i = self.index(id)?;
        if !self.links[i].transformed {
            return self.inherited(i, frame);
        }
        let t = &self.titles[i];
        let [x, y] = t.position(frame.clamp(t.start, t.end - 1))?;
        let [u, v] = self.center(i, frame)?;
        Ok([u - x, v - y])
    }

    fn inherited(&self, i: usize, mut frame: u64) -> Result<[f64; 2], String> {
        let mut delta = [0.; 2];
        let mut parent = self.links[i].parent;
        let mut first = parent.map_or(0, |p| self.titles[p].start);
        // Une différence de positions monde se réduit à une différence
        // locale par ancêtre. Propager les deux dates sans appel récursif.
        while let Some(p) = parent {
            let t = &self.titles[p];
            first = first.clamp(t.start, t.end - 1);
            frame = frame.clamp(t.start, t.end - 1);
            if first == frame {
                break;
            }
            for (slot, kind) in delta.iter_mut().zip([PropertyKind::X, PropertyKind::Y]) {
                let c = t.curve(kind).ok_or("Position de parent introuvable")?;
                *slot +=
                    c.value_at((frame - t.start) as i64) - c.value_at((first - t.start) as i64);
            }
            parent = self.links[p].parent;
        }
        Ok(delta)
    }

    /// Chaque propriété contribue au déplacement monde selon la base de
    /// son parent. Borner les deux axes après projection, y compris les
    /// extrema de Bézier et les clés hors pose, sans échantillonner le film.
    pub(crate) fn validate_positions(&self) -> Result<(), String> {
        if self
            .links
            .iter()
            .all(|l| l.parent.is_none() && !l.transformed)
        {
            return Ok(());
        }
        let bounds = self
            .titles
            .iter()
            .map(|t| {
                let axis = |kind| {
                    t.curve(kind)
                        .map(|c| c.bounds())
                        .ok_or("Courbe de position absente")
                };
                Ok([axis(PropertyKind::X)?, axis(PropertyKind::Y)?])
            })
            .collect::<Result<Vec<_>, String>>()?;
        for (i, link) in self.links.iter().enumerate() {
            if link.parent.is_none() && !link.transformed {
                continue;
            }
            // Le parent contribue par sa pose initiale transformée, puis
            // par sa variation depuis cette pose. Propager cet instant
            // de référence dans toute la chaîne des ancêtres.
            let mut first = link.parent.map_or(0, |p| self.titles[p].start);
            let mut limits = if link.transformed {
                let g = self.titles[i].graphic;
                let anchor = link.basis.map([g.anchor_x, g.anchor_y]);
                let base = match link.parent {
                    Some(p) => self.center(p, first)?,
                    None => [0.; 2],
                };
                let parent = self.parent(i);
                let mut limits = parent.basis.bounds(bounds[i], parent.initial);
                for axis in 0..2 {
                    limits[axis].0 = (base[axis] + limits[axis].0) - anchor[axis];
                    limits[axis].1 = (base[axis] + limits[axis].1) - anchor[axis];
                }
                limits
            } else {
                bounds[i]
            };
            let mut ancestor = link.parent;
            while let Some(p) = ancestor {
                let t = &self.titles[p];
                first = first.clamp(t.start, t.end - 1);
                let movement = self.parent(p).basis.bounds(bounds[p], t.position(first)?);
                for (out, (lo, hi)) in limits.iter_mut().zip(movement) {
                    out.0 += lo;
                    out.1 += hi;
                }
                ancestor = self.links[p].parent;
            }
            for (kind, (lo, hi)) in [PropertyKind::X, PropertyKind::Y].into_iter().zip(limits) {
                if !kind.accepts(lo) || !kind.accepts(hi) {
                    return Err(format!(
                        "Amplitude combinée hors limites pour la {}",
                        kind.label()
                    ));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn matte_sources(&self) -> impl Iterator<Item = &Title> {
        self.links
            .iter()
            .filter_map(|l| l.matte.map(|m| &self.titles[m]))
    }

    pub(crate) fn printed(&self, i: usize) -> bool {
        !self.links[i].used_as_matte && self.titles[i].graphic.kind != GraphicKind::Null
    }

    pub(crate) fn resolve(&self, i: usize, frame: u64) -> Result<Option<Layer>, String> {
        if !self.printed(i) {
            return Ok(None);
        }
        let matte = if let Some(m) = self.links[i].matte {
            let mask = &self.titles[m];
            if !(mask.start..mask.end).contains(&frame) {
                return Ok(None);
            }
            Some(Box::new(self.layer(m, frame)?))
        } else {
            None
        };
        let mut layer = self.layer(i, frame)?;
        layer.matte = matte;
        Ok(Some(layer))
    }
}

impl Title {
    fn evaluate(&self, kind: PropertyKind, frame: u64) -> Result<f64, String> {
        self.curve(kind)
            .map(|c| c.value_at((frame - self.start) as i64))
            .filter(|&v| kind.accepts(v))
            .ok_or_else(|| "Paramètre de calque graphique hors limites".into())
    }

    fn position(&self, frame: u64) -> Result<[f64; 2], String> {
        Ok([
            self.evaluate(PropertyKind::X, frame)?,
            self.evaluate(PropertyKind::Y, frame)?,
        ])
    }

    pub(crate) fn projected(&self, frame: u64) -> Result<Layer, String> {
        self.graphic.validate()?;
        self.layer(frame, self.position(frame)?, Basis::default())
    }

    fn layer(&self, frame: u64, [x, y]: [f64; 2], basis: Basis) -> Result<Layer, String> {
        Ok(Layer {
            id: self.id,
            text: self.text.clone(),
            graphic: self.graphic,
            matte: None,
            basis: basis.0,
            x,
            y,
            size: self.evaluate(PropertyKind::Size, frame)?,
            opacity: self.evaluate(PropertyKind::Opacity, frame)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Action, Controller, EditProperty, Format, FramePlan, Graphic, Mode, Project, PropertyRef,
        Submit,
    };

    type Test = Result<(), String>;
    const TARGET: ClipId = ClipId(1);
    const NULL: ClipId = ClipId(2);
    const MASK: ClipId = ClipId(3);

    fn key(owner: ClipId, kind: PropertyKind, at: i64, v: f64) -> Action {
        Action::EditProperty(
            PropertyRef { owner, kind },
            EditProperty::Set(at, v, Mode::Linear),
        )
    }

    fn rig() -> Result<Controller, String> {
        use PropertyKind::*;
        let mut c = Controller::new(Project::empty())?;
        c.apply(Action::Group(vec![
            Action::AddTitle("Cible".into(), 20, 120),
            Action::AddTitle("Repère".into(), 30, 51),
            Action::AddTitle("Cache".into(), 35, 45),
            Action::Graphic(
                TARGET,
                Graphic {
                    parent: Some(NULL),
                    matte: Some(MASK),
                    ..Default::default()
                },
            ),
            Action::Graphic(
                NULL,
                Graphic {
                    kind: GraphicKind::Null,
                    ..Default::default()
                },
            ),
            Action::Graphic(
                MASK,
                Graphic {
                    kind: GraphicKind::Ellipse,
                    parent: Some(NULL),
                    ..Default::default()
                },
            ),
            Action::Style(MASK, 100., 80., 1.),
            Action::SetY(MASK, 200.),
            key(NULL, X, 0, 100.),
            key(NULL, X, 20, 140.),
            key(NULL, Y, 0, 120.),
            key(NULL, Y, 20, 100.),
            key(NULL, Size, 0, 10.),
            key(NULL, Opacity, 0, 0.),
            key(MASK, Opacity, 0, 0.25),
            key(MASK, Opacity, 8, 0.75),
        ]))?;
        Ok(c)
    }

    #[test]
    fn null_parent_and_matte_use_local_ranges_and_appear_only_on_the_target() -> Test {
        let c = rig()?;
        let p = c.project();
        let links = TitleRelations::new(&p.titles)?;
        assert_eq!(links.offset(TARGET, 0)?, [0., 0.]);
        assert_eq!(links.offset(MASK, 40)?, [20., -10.]);
        assert_eq!(links.offset(TARGET, 95)?, [40., -20.]);
        assert_eq!(links.offset(NULL, 40)?, [0., 0.]);
        assert!(links.offset(ClipId(99), 40).is_err());
        for n in 0..120 {
            let frame = p.plan(n)?;
            assert_eq!(frame.layers.len(), usize::from((35..45).contains(&n)));
        }
        let plan = p.plan(39)?;
        let target = &plan.layers[0];
        let mask = target.matte.as_ref().unwrap();
        assert_eq!(
            (target.id, target.x, target.y, target.size, target.opacity),
            (TARGET, 978., 531., 134., 1.)
        );
        assert_eq!(
            (mask.id, mask.x, mask.y, mask.size, mask.opacity),
            (MASK, 118., 191., 80., 0.5)
        );
        assert!(mask.matte.is_none());
        let json = serde_json::to_value(&plan).unwrap();
        assert_eq!(serde_json::from_value::<FramePlan>(json).unwrap(), plan);
        Ok(())
    }

    #[test]
    fn world_basis_anchor_and_pose_match_the_nested_matte_and_pointer() -> Test {
        let mut c = rig()?;
        let [target, null, mask] = std::array::from_fn(|i| c.project().titles[i].graphic);
        c.apply(Action::Group(vec![
            Action::Graphic(
                NULL,
                Graphic {
                    rotation: 90.,
                    scale_x: 2.,
                    scale_y: 0.5,
                    anchor_x: 10.,
                    ..null
                },
            ),
            Action::Graphic(
                TARGET,
                Graphic {
                    rotation: -90.,
                    scale_x: 0.5,
                    scale_y: 2.,
                    anchor_x: 8.,
                    anchor_y: -2.,
                    ..target
                },
            ),
            Action::Graphic(
                MASK,
                Graphic {
                    anchor_x: -4.,
                    anchor_y: 6.,
                    ..mask
                },
            ),
            key(TARGET, PropertyKind::X, 0, 940.),
            key(TARGET, PropertyKind::X, 20, 960.),
            key(TARGET, PropertyKind::X, 40, 980.),
            key(TARGET, PropertyKind::Y, 20, 540.),
            key(TARGET, PropertyKind::Y, 40, 498.),
        ]))?;
        let graph = TitleRelations::new(&c.project().titles)?;
        assert_eq!(graph.world_center(NULL, 40)?, [120., 90.]);
        assert_eq!(graph.world_center(TARGET, 0)?, [-112., 1788.]);
        assert_eq!(graph.world_center(TARGET, 40)?, [-92., 1818.]);
        assert_eq!(graph.world_center(TARGET, 60)?, [-51., 1848.]);
        assert_eq!(graph.offset(TARGET, 40)?, [-1052., 1278.]);
        assert_eq!(graph.parent_inverse(TARGET, 40)?, [0., 0.5, -2., 0.]);
        assert_eq!(graph.parent_inverse(NULL, 40)?, [1., 0., 0., 1.]);
        let mut target = graph.world_layer(TARGET, 40)?;
        assert_eq!(target.basis, [0.25, 0., 0., 4.]);
        assert!(target.matte.is_none());
        let mask = graph.world_layer(MASK, 40)?;
        assert_eq!([mask.x, mask.y], [83., 98.]);
        assert_eq!(mask.basis, graph.world_layer(NULL, 40)?.basis);
        target.matte = Some(Box::new(mask));
        assert_eq!(
            c.project().plan(40)?.layers.as_slice(),
            std::slice::from_ref(&target)
        );
        c.apply(Action::Nest(vec![TARGET, NULL, MASK]))?;
        let instance = c.project().instances[0];
        c.apply(Action::DuplicateInstance(instance.id, 130))?;
        assert_eq!(c.project().plan(150)?.layers, [target]);
        c.apply(Action::SetFormat(960, 540))?;
        let half = c.project().plan(150)?.layers.remove(0);
        assert_eq!([half.x, half.y], [-46., 909.]);
        let mask = half.matte.unwrap();
        assert_eq!([mask.x, mask.y], [41.5, 49.]);
        Ok(())
    }

    #[test]
    fn neutral_world_pivot_includes_motion_before_the_parent_starts() -> Test {
        let mut c = rig()?;
        let null = c.project().titles[1].graphic;
        let root = ClipId(c.project().next_id);
        c.apply(Action::Group(vec![
            Action::AddTitle("Ancêtre".into(), 0, 200),
            Action::Graphic(root, null),
            Action::Graphic(
                NULL,
                Graphic {
                    parent: Some(root),
                    ..null
                },
            ),
            Action::Style(TARGET, 130., 12., 1.),
            Action::SetY(TARGET, 120.),
            Action::SetY(root, 0.),
            key(root, PropertyKind::X, 0, 0.),
            key(root, PropertyKind::X, 100, 100.),
        ]))?;
        let before = c.project().plan(40)?.layers;
        assert_eq!([before[0].x, before[0].y], [160., 110.]);
        c.apply(Action::Graphic(
            root,
            Graphic {
                rotation: 90.,
                scale_x: 2.,
                ..null
            },
        ))?;
        let graph = TitleRelations::new(&c.project().titles)?;
        // À 30, le parent a pour centre initial neutre (100 + 30, 120).
        for (frame, center) in [(20, [-90., 200.]), (40, [-70., 240.]), (110, [-50., 280.])] {
            assert_eq!(graph.world_center(NULL, frame)?, center);
            assert_eq!(graph.world_center(TARGET, frame)?, center);
        }
        c.undo()?;
        assert_eq!(c.project().plan(40)?.layers, before);
        c.redo()?;
        assert_eq!(c.project().plan(40)?.layers[0].x, -70.);
        Ok(())
    }

    #[test]
    fn invalid_and_cumulative_transforms_refuse_the_whole_transaction() -> Test {
        let mut c = rig()?;
        let initial = c.project().clone();
        let [a, b] = std::array::from_fn(|i| initial.titles[i].graphic);
        for invalid in [
            Graphic {
                rotation: f64::NAN,
                ..b
            },
            Graphic { scale_y: 0., ..b },
            Graphic {
                scale_x: 16.001,
                ..b
            },
            Graphic {
                anchor_x: 8193.,
                ..b
            },
            Graphic {
                anchor_y: -f64::INFINITY,
                ..b
            },
        ] {
            assert!(c.apply(Action::Graphic(NULL, invalid)).is_err());
            assert_eq!(c.project(), &initial);
        }
        let root = ClipId(initial.next_id);
        for scale_x in [0.01, 16.] {
            let action = Action::Group(vec![
                Action::AddTitle("Ancêtre".into(), 0, 200),
                Action::Graphic(root, Graphic { scale_x, ..b }),
                Action::Graphic(
                    NULL,
                    Graphic {
                        parent: Some(root),
                        scale_x,
                        ..b
                    },
                ),
                Action::Graphic(TARGET, Graphic { scale_x, ..a }),
            ]);
            assert!(c.apply(action).unwrap_err().contains("cumulée"));
            assert_eq!(c.project(), &initial);
        }
        assert!(inverse_basis([1., 1., 1., 1.]).is_err());
        assert!(inverse_basis([1., 0., 0., -1.]).is_err());
        assert!(inverse_basis([1., f64::NAN, 1., 1.]).is_err());
        Ok(())
    }

    #[test]
    fn transformed_bounds_include_solo_anchors_and_cross_axis_bezier_extrema() -> Test {
        let mut c = Controller::new(Project::empty())?;
        c.apply(Action::AddTitle("Cible".into(), 0, 120))?;
        let initial = c.project().clone();
        let action = Action::Group(vec![
            Action::Style(TARGET, 1e7, 100., 1.),
            Action::Graphic(
                TARGET,
                Graphic {
                    anchor_x: -1.,
                    ..Default::default()
                },
            ),
        ]);
        assert!(c.apply(action).unwrap_err().contains("position X"));
        let action = Action::Group(vec![
            Action::AddTitle("Parent".into(), 0, 120),
            Action::Style(NULL, 0., 80., 1.),
            Action::SetY(NULL, 0.),
            Action::Graphic(
                NULL,
                Graphic {
                    kind: GraphicKind::Null,
                    rotation: 90.,
                    scale_x: 2.,
                    ..Default::default()
                },
            ),
            Action::Graphic(
                TARGET,
                Graphic {
                    parent: Some(NULL),
                    ..Default::default()
                },
            ),
            Action::EditProperty(
                PropertyRef {
                    owner: TARGET,
                    kind: PropertyKind::X,
                },
                EditProperty::Set(
                    0,
                    4_999_950.,
                    Mode::Bezier {
                        x1: 0.2,
                        y1: 2.,
                        x2: 0.8,
                        y2: 2.,
                    },
                ),
            ),
            key(TARGET, PropertyKind::X, 80, 4_999_990.),
        ]);
        assert!(c.apply(action).unwrap_err().contains("position Y"));
        assert_eq!(c.project(), &initial);
        Ok(())
    }

    #[test]
    fn nested_copy_remaps_forward_refs_and_target_cut_keeps_both_relations() -> Test {
        let mut c = rig()?;
        let reference = c.project().clone();
        c.apply(Action::Split(TARGET, 40))?;
        let b = c.project().titles[1].id;
        assert_eq!(c.project().titles[1].graphic, reference.titles[0].graphic);
        c.apply(Action::Nest(vec![TARGET, b, MASK, NULL]))?;
        let first = c.project().instances[0];
        assert_eq!(first.start, 20);
        c.apply(Action::DuplicateInstance(first.id, 130))?;
        let second = c.project().instances[1];
        for f in 20..120 {
            let plan = c.project().plan(f)?;
            assert_eq!(plan.layers, c.project().plan(f + 110)?.layers);
            if let Some(t) = plan.layers.first() {
                let before = reference.plan(f)?;
                assert_eq!(t.matte, before.layers[0].matte);
                assert_eq!(t.x, before.layers[0].x);
            }
        }
        c.apply(Action::MakeIndependent(second.id))?;
        let copy = c
            .project()
            .composition(c.project().instances[1].composition)
            .unwrap();
        let null = copy.titles[2].id;
        let mask = copy.titles[3].id;
        assert_ne!(null, NULL);
        assert_ne!(mask, MASK);
        for t in &copy.titles[..2] {
            assert_eq!(
                (t.graphic.parent, t.graphic.matte),
                (Some(null), Some(mask))
            );
        }
        assert_eq!(copy.titles[3].graphic.parent, Some(null));
        let local = |action| Action::InSequence(first.composition, Box::new(action));
        c.apply(local(key(NULL, PropertyKind::X, 20, 180.)))?;
        assert_eq!(c.project().plan(40)?.layers[0].x, 1000.);
        assert_eq!(c.project().plan(150)?.layers[0].x, 980.);
        let encoded = serde_json::to_vec(c.project()).unwrap();
        let reopened: Project = serde_json::from_slice(&encoded).unwrap();
        reopened.validate()?;
        assert_eq!(&reopened, c.project());
        let external = Graphic {
            parent: Some(null),
            ..reference.titles[0].graphic
        };
        assert!(c.apply(local(Action::Graphic(TARGET, external))).is_err());
        c.undo()?;
        assert_eq!(c.project().plan(40)?.layers[0].x, 980.);
        c.undo()?;
        assert_eq!(c.project().instances[1], second);
        c.redo()?;
        assert_eq!(c.project().instances, reopened.instances);
        Ok(())
    }

    #[test]
    fn cycles_mixed_chains_and_breaking_source_edits_are_atomic() -> Test {
        let mut c = rig()?;
        let before = c.project().clone();
        let [a, b, m] = std::array::from_fn(|i| before.titles[i].graphic);
        for action in [
            Action::Graphic(
                NULL,
                Graphic {
                    parent: Some(TARGET),
                    ..b
                },
            ),
            Action::Graphic(
                MASK,
                Graphic {
                    parent: Some(TARGET),
                    ..m
                },
            ),
            Action::Graphic(
                NULL,
                Graphic {
                    matte: Some(MASK),
                    ..b
                },
            ),
            Action::Graphic(
                TARGET,
                Graphic {
                    matte: Some(NULL),
                    ..a
                },
            ),
            Action::Graphic(
                TARGET,
                Graphic {
                    parent: Some(ClipId(900)),
                    ..a
                },
            ),
            Action::Graphic(
                MASK,
                Graphic {
                    kind: GraphicKind::Text,
                    ..m
                },
            ),
            Action::Group(vec![
                Action::Graphic(
                    NULL,
                    Graphic {
                        kind: GraphicKind::Rectangle,
                        ..b
                    },
                ),
                Action::Graphic(
                    MASK,
                    Graphic {
                        matte: Some(NULL),
                        ..m
                    },
                ),
            ]),
            Action::Split(NULL, 40),
            Action::Split(MASK, 40),
            Action::Remove(NULL, false),
            Action::Remove(MASK, false),
            Action::Nest(vec![TARGET, NULL]),
        ] {
            assert!(c.apply(action).is_err());
            assert_eq!(c.project(), &before);
        }
        c.apply(Action::Group(vec![
            Action::Graphic(TARGET, Graphic::default()),
            Action::Remove(MASK, false),
            Action::Remove(NULL, false),
        ]))?;
        assert!(c.project().plan(39)?.layers[0].matte.is_none());
        Ok(())
    }

    #[test]
    fn parents_hold_their_world_pose_and_children_extend_dirty_ranges() -> Test {
        let mut c = rig()?;
        c.apply(Action::Group(vec![
            Action::Graphic(
                TARGET,
                Graphic {
                    parent: Some(NULL),
                    ..Default::default()
                },
            ),
            Action::Remove(MASK, false),
        ]))?;
        let base = c.project().revision;
        let applied = c.submit(Submit {
            session: c.session(),
            command_id: 125,
            base_revision: base,
            action: key(NULL, PropertyKind::X, 20, 200.),
        })?;
        assert_eq!(applied.changed_ranges.first(), Some(&(20..120)));
        assert_eq!(c.project().plan(110)?.layers[0].x, 1060.);
        let root = ClipId(c.project().next_id);
        let null = c.project().titles[1].graphic;
        c.apply(Action::Group(vec![
            Action::AddTitle("Ancêtre".into(), 0, 200),
            Action::Graphic(root, null),
            Action::Graphic(
                NULL,
                Graphic {
                    parent: Some(root),
                    ..null
                },
            ),
            key(root, PropertyKind::X, 0, 0.),
            key(root, PropertyKind::X, 100, 100.),
        ]))?;
        let relations = TitleRelations::new(&c.project().titles)?;
        assert_eq!(relations.offset(TARGET, 29)?, [0., 0.]);
        // Le repère commence à 30. L'ancêtre se déplace de 20 px pendant sa pose.
        assert_eq!(relations.offset(TARGET, 110)?, [120., -20.]);
        assert_eq!(c.project().plan(110)?.layers[0].x, 1080.);
        Ok(())
    }

    #[test]
    fn inherited_bezier_overshoot_is_rejected_before_render() -> Test {
        let mut c = rig()?;
        let initial = c.project().clone();
        let overshoot = Mode::Bezier {
            x1: 0.2,
            y1: 2.,
            x2: 0.8,
            y2: 2.,
        };
        let x = PropertyKind::X;
        let result = c.apply(Action::Group(vec![
            Action::Style(TARGET, 1e7 - 45., 100., 1.),
            Action::EditProperty(
                PropertyRef {
                    owner: NULL,
                    kind: x,
                },
                EditProperty::Set(0, 100., overshoot),
            ),
        ]));
        assert!(result.unwrap_err().contains("Amplitude combinée"));
        assert_eq!(c.project(), &initial);
        Ok(())
    }

    #[test]
    fn parent_depth_and_expanded_shared_matte_memory_are_bounded() -> Test {
        let mut p = Project::empty();
        for i in 0..MAX_DEPTH {
            let mut t = Title::new(
                ClipId(p.allocate()?),
                String::new(),
                0,
                10,
                Format::default(),
            );
            t.graphic.parent = (i != 0).then_some(ClipId(i as u64));
            p.titles.push(t);
        }
        p.validate()?;
        let mut last = p.titles.last().unwrap().clone();
        last.graphic.parent = Some(last.id);
        last.id = ClipId(p.allocate()?);
        p.titles.push(last);
        assert!(p.validate().is_err());
        p.titles.clear();
        let mask = ClipId(p.allocate()?);
        let mut shape = Title::new(mask, "x".repeat(8192), 0, 10, p.format);
        shape.graphic.kind = GraphicKind::Rectangle;
        p.titles.push(shape);
        for i in 0..2048 {
            let mut target = Title::new(ClipId(p.allocate()?), String::new(), 0, 10, p.format);
            target.graphic.matte = Some(mask);
            p.titles.push(target);
            if i == 500 {
                p.validate()?;
            }
        }
        assert!(p.validate().is_err());
        assert!(p.plan(0).is_err());
        Ok(())
    }
}

//! Projection de la sélection sur la grille du programme. Une clé invisible
//! reste disponible pour interpoler les bords, jamais pour la sélection.
mod edits;
use super::{compositions::Scope, *};
pub(super) use edits::Gesture;
use gm_core::{Curve, GraphicKind, PropertyKind as Kind, TitleRelations};
use serde_json::Map;

pub(super) fn project_keys(curves: &mut Value, origin: i128) {
    if !curves.is_object() {
        *curves = json!({});
    }
    if origin == 0 {
        return;
    }
    for keys in curves
        .as_object_mut()
        .into_iter()
        .flat_map(|m| m.values_mut())
    {
        for key in keys.as_array_mut().into_iter().flatten() {
            if let Some(at) = key["at"].as_i64() {
                key["at"] = json!(origin + i128::from(at));
            }
        }
    }
}

pub(super) fn projected_clips(scope: &Scope<'_>, format: &gm_core::Format) -> (Value, Value) {
    let mut tails = Vec::new();
    let clips = Value::Array(
        scope
            .clips
            .iter()
            .enumerate()
            .filter_map(|(index, clip)| {
                let origin = scope.offset + i128::from(clip.start);
                // Le retard se calcule avant le recadrage par l'instance.
                // Ces valeurs fractionnaires servent uniquement au tracé.
                let sound = (scope.sequence.is_some() && clip.linked_audio.is_some()).then(|| {
                    let shift = clip.audio_offset as f64 * f64::from(format.fps[0])
                        / (f64::from(format.fps[1]) * f64::from(format.audio_hz));
                    let bound =
                        |v: f64| v.clamp(scope.visible.start as f64, scope.visible.end as f64);
                    let begin = origin as f64 + shift;
                    let start = bound(begin);
                    let end = bound((i128::from(clip.end) + scope.offset) as f64 + shift);
                    (start, end, clip.source_in as f64 + start - begin)
                });
                let Some(span) = scope.projected(clip.start, clip.end) else {
                    // Signaler le son hors champ sans créer un plan vidéo de
                    // durée nulle, qui pourrait être sélectionné ou coupé.
                    if let Some((start, end, _)) = sound
                        && start < end
                    {
                        tails.push(
                            json!({"track":clip.track,"asset":clip.asset,"start":start,"end":end}),
                        );
                    }
                    return None;
                };
                let mut item = json!(clip);
                if scope.sequence.is_some() {
                    let hidden = scope.local(span.start) - clip.start;
                    item["start"] = json!(span.start);
                    item["end"] = json!(span.end);
                    item["hidden_head"] = json!(hidden);
                    let tail = clip.end - scope.local(span.end);
                    item["hidden_tail"] = json!(tail);
                    item["source_in"] = json!(clip.source_in + hidden);
                    item["reverse_from_end"] = json!(
                        clip.speed
                            .first()
                            .is_some_and(|k| k.at <= 0 && k.rate == -100)
                    );
                    let after = scope
                        .clips
                        .partition_point(|other| other.track <= clip.track);
                    item["ripple_count"] = json!(after - index - 1 + usize::from(tail > 0));
                    if let Some(previous) = index.checked_sub(1).map(|i| &scope.clips[i])
                        && previous.track == clip.track
                        && previous.transition > 0
                        && previous.end <= scope.local(scope.visible.start)
                        && previous
                            .transition_range()
                            .is_ok_and(|r| r.end > scope.local(scope.visible.start))
                    {
                        item["transition_in"] = json!(previous.transition);
                    }
                    if let Some((start, end, source)) = sound {
                        item["audio_start"] = json!(start);
                        item["audio_end"] = json!(end);
                        item["sound_in"] = json!(source);
                    }
                    if let Some(keys) = item["speed"].as_array_mut() {
                        for key in keys {
                            key["at"] = json!(key["at"].as_i64()? - hidden as i64);
                        }
                    }
                }
                project_keys(&mut item["curves"], origin);
                Some(item)
            })
            .collect(),
    );
    (clips, Value::Array(tails))
}

fn curve_values<const N: usize>(
    curves: [(&str, Option<Curve<'_>>, f64); N],
    frame: i64,
    fps: [u32; 2],
    values: &mut Value,
    velocities: &mut Value,
) {
    for (name, curve, fallback) in curves {
        values[name] = json!(curve.map_or(fallback, |c| c.value_at(frame)));
        velocities[name] = json!(curve.and_then(|c| c.velocity_at(frame, fps)));
    }
}

// Les courbes et leurs valeurs restent dans le repère du calque. Seuls
// l’affichage programme, la trajectoire et les poignées emploient le monde.
fn trajectory(scope: &Scope<'_>, title: &Title, relations: &TitleRelations<'_>) -> Option<Value> {
    let span = scope.projected(title.start, title.end)?;
    let origin = scope.offset + i128::from(title.start);
    let x = title.curve(Kind::X)?;
    let y = title.curve(Kind::Y)?;
    if x.keys.is_empty() && y.keys.is_empty() && title.graphic.parent.is_none() {
        return None;
    }
    // Le nombre de points transmis est borné même pour une pose de plusieurs heures.
    let mut frames = BTreeMap::new();
    let last = span.end - span.start - 1;
    let steps = last.clamp(1, 120);
    for i in 0..=steps {
        frames.insert(span.start + i * last / steps, false);
    }
    for c in [x, y] {
        let first = c
            .keys
            .partition_point(|k| origin + i128::from(k.at) < i128::from(span.start));
        let end = c
            .keys
            .partition_point(|k| origin + i128::from(k.at) < i128::from(span.end));
        let visible = &c.keys[first..end];
        for key in visible.iter().step_by(visible.len().div_ceil(128).max(1)) {
            frames.insert((origin + i128::from(key.at)) as u64, true);
        }
    }
    let mut points = Vec::with_capacity(frames.len());
    for (frame, key) in frames {
        let [x, y] = relations.world_center(title.id, scope.local(frame)).ok()?;
        points.push(json!({"frame":frame,"x":x,"y":y,"key":key}));
    }
    Some(Value::Array(points))
}

impl Session {
    pub(super) fn presented_project(&self) -> &Project {
        self.gesture
            .as_ref()
            .and_then(Gesture::project)
            .unwrap_or(&self.snapshot)
    }

    pub(super) fn animation_state(&self) -> Map<String, Value> {
        let project = self.presented_project();
        let scope = Scope::new(project, &self.chain);
        let title = scope.titles.iter().find(|t| t.id == self.title);
        let clip = scope.clips.iter().find(|c| c.id == self.clip);
        let mut values = json!({});
        let mut velocities = json!({});
        let tc = |k| title.and_then(|t| t.curve(k));
        let cc = |k| clip.and_then(|c| c.curve(k));
        let time = i128::from(self.frame);
        let title_origin = scope.offset + i128::from(title.map_or(0, |t| t.start));
        let clip_origin = scope.offset + i128::from(clip.map_or(0, |c| c.start));
        let fps = project.format.fps;
        curve_values(
            [
                ("x", tc(Kind::X), 0.),
                ("y", tc(Kind::Y), 0.),
                ("size", tc(Kind::Size), 100.),
                ("opacity", tc(Kind::Opacity), 1.),
            ],
            (time - title_origin) as i64,
            fps,
            &mut values,
            &mut velocities,
        );
        curve_values(
            [
                ("pan_x", cc(Kind::PanX), 0.),
                ("pan_y", cc(Kind::PanY), 0.),
                ("zoom", cc(Kind::Zoom), 1.),
                ("rotation", cc(Kind::Rotation), 0.),
                ("mask_x", cc(Kind::MaskX), 0.5),
                ("mask_y", cc(Kind::MaskY), 0.5),
                ("clip_opacity", cc(Kind::ClipOpacity), 1.),
                ("gain", cc(Kind::Gain), 1.),
            ],
            (time - clip_origin) as i64,
            fps,
            &mut values,
            &mut velocities,
        );
        let local = scope.local(self.frame);
        let relations = title.and_then(|t| {
            // Les définitions sans liens n'ont pas besoin de réindexer les
            // autres titres lors d'un simple déplacement de la tête.
            TitleRelations::new(if t.graphic.parent.is_none() && t.graphic.matte.is_none() {
                std::slice::from_ref(t)
            } else {
                scope.titles
            })
            .ok()
        });
        let layer = relations
            .as_ref()
            .and_then(|r| r.world_layer(self.title, local).ok());
        values["world_x"] = json!(layer.as_ref().map_or(0., |l| l.x));
        values["world_y"] = json!(layer.as_ref().map_or(0., |l| l.y));
        if let Some(l) = &layer {
            let [a, b, c, d] = l.basis;
            values["pivot_x"] = json!(l.x + a * l.graphic.anchor_x + b * l.graphic.anchor_y);
            values["pivot_y"] = json!(l.y + c * l.graphic.anchor_x + d * l.graphic.anchor_y);
        }
        values["parent_inverse"] = json!(
            relations
                .as_ref()
                .and_then(|r| r.parent_inverse(self.title, local).ok())
                .unwrap_or([1., 0., 0., 1.])
        );
        // Les poignées englobent la forme entière, y compris les parties
        // cachées par un cache. L'horloge est celle de cette occurrence.
        let bounds = title.and_then(|t| {
            if t.graphic.kind == GraphicKind::Null
                || !scope.projected(t.start, t.end)?.contains(&self.frame)
            {
                return None;
            }
            gm_composite::title_bounds(layer.as_ref()?, project.format.width)
        });
        let mut result = Map::new();
        let speed = tc(Kind::X)
            .zip(tc(Kind::Y))
            .and_then(|(x, y)| x.speed_at(&y, (time - title_origin) as i64, fps));
        result.insert("speedXY".into(), json!(speed));
        result.insert("y".into(), values["y"].clone());
        result.insert("values".into(), values);
        result.insert("velocities".into(), velocities);
        result.insert("gesturing".into(), json!(self.gesture.is_some()));
        result.insert(
            "bounds".into(),
            bounds.map_or_else(|| json!([]), |b| json!(b)),
        );
        if self.full_update {
            // Les relations sont internes à la définition. Une source peut être
            // masquée par les bornes de l’instance active et rester valide.
            let links = scope
                .titles
                .iter()
                .map(|t| {
                    let name = t.text.chars().take(48).collect::<String>();
                    json!({"id":t.id,"name":name,"kind":t.graphic.kind,
                       "parent":t.graphic.parent,"matte":t.graphic.matte})
                })
                .collect();
            result.insert("relations".into(), Value::Array(links));
        }
        if self.full_update || self.path_update {
            result.insert(
                "trajectory".into(),
                title
                    .and_then(|t| trajectory(&scope, t, relations.as_ref()?))
                    .unwrap_or_else(|| json!([])),
            );
        }
        let preview = self.gesture.as_ref().and_then(|gesture| {
            gesture.project()?;
            let (mut curves, start) = if gesture.owner() == self.title {
                (json!(title?.curves), title_origin)
            } else {
                (json!(clip?.curves), clip_origin)
            };
            project_keys(&mut curves, start);
            Some(curves)
        });
        result.insert("previewCurves".into(), preview.unwrap_or(Value::Null));
        result
    }
}

#[test]
fn parent_moves_the_world_handles_without_rewriting_local_keys() -> Result<(), String> {
    let mut s = Session::new();
    s.dispatch("motion", &json!({}))?;
    s.dispatch("graphic", &json!({"id":7,"graphic":{"kind":"null"}}))?;
    assert_eq!(s.animation_state()["bounds"], json!([]));
    s.dispatch("addShape", &json!({"kind":"ellipse","text":"Enfant"}))?;
    let id = s.title;
    s.dispatch(
        "graphic",
        &json!({"id":id,"graphic":{"kind":"ellipse","parent":7}}),
    )?;
    let state = s.animation_state();
    let local = state["values"]["x"].as_f64().unwrap();
    let world = local + 240.;
    assert_eq!(state["relations"][1]["parent"], 7);
    assert_eq!(state["values"]["world_x"], world);
    assert_eq!(state["trajectory"][0]["x"], world);
    let plan = s.snapshot.plan(50)?;
    assert_eq!(plan.layers.len(), 1);
    assert_eq!(plan.layers[0].x, world);
    let bounds = gm_composite::title_bounds(&plan.layers[0], s.snapshot.format.width);
    assert_eq!(state["bounds"], json!(bounds.unwrap()));
    s.dispatch("beginGesture", &json!({"id":id,"property":"x"}))?;
    s.dispatch(
        "previewGesture",
        &json!({"id":id,"property":"x","op":"set","frame":50,"value":local+30.}),
    )?;
    let preview = s.animation_state();
    assert_eq!(preview["values"]["x"], local + 30.);
    assert_eq!(preview["values"]["world_x"], world + 30.);
    s.dispatch("cancelGesture", &json!({}))?;
    assert_eq!(s.animation_state()["values"]["world_x"], world);
    Ok(())
}

#[cfg(test)]
mod tests;

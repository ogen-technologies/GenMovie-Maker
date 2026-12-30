//! La bibliothèque décrit le domaine à Qt une seule fois. La petite scène
//! d'essai utilise le même contrôleur, les mêmes clés et le même compositeur.
//! Aucun chemin média ni objet de la session n'est accessible au fournisseur.
use gm_core::{Action, Controller, EditEffects, EffectKind, MotionPreset, Project};
use serde_json::{Value, json};
use std::panic::catch_unwind;

const WIDTH: usize = 320;
const HEIGHT: usize = 180;
const FRAMES: u64 = 49;

pub(crate) fn catalog() -> String {
    let moves = MotionPreset::ALL.map(|preset| {
        json!({
            "key":preset, "minFrames":preset.min_frames(),
            "clip":preset.properties(false), "title":preset.properties(true)
        })
    });
    let effects = EffectKind::CATALOG.map(|(kind, initial)| {
        let (lo, hi) = kind.bounds();
        json!({"key":kind, "lo":lo, "hi":hi, "base":kind.neutral(),"initial":initial})
    });
    json!({"moves":moves,"effects":effects,"frames":FRAMES,"capacity":gm_core::MAX_EFFECTS})
        .to_string()
}

// Deux témoins immuables pour toutes les vignettes. Changer d’image dans
// un exemple ne crée aucune nouvelle génération de session.
static SCENES: std::sync::LazyLock<[Option<Controller>; 2]> = std::sync::LazyLock::new(|| {
    [false, true].map(|with_title| {
        let mut p = Project::demo();
        p.format.width = WIDTH as u32;
        p.format.height = HEIGHT as u32;
        if with_title {
            let title = &mut p.titles[0];
            title.curves.clear();
            title.size = 27.;
            title.x = WIDTH as f64 / 2.;
            title.y = HEIGHT as f64 / 2.;
        } else {
            p.titles.clear();
        }
        Controller::new(p).ok()
    })
});

fn sample(request: &str) -> Option<Vec<u8>> {
    // Une requête interne est sample/cible/identifiant/intensité/image.
    if request.len() > 96 || !request.is_ascii() {
        return None;
    }
    let mut parts = request.split('/');
    if parts.next()? != "sample" {
        return None;
    }
    let target = parts.next()?;
    let key = parts.next()?;
    let amount = parts.next()?.parse::<f64>().ok()?;
    let frame = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some()
        || !amount.is_finite()
        || frame >= FRAMES
        || !matches!(target, "clip" | "title" | "effect")
    {
        return None;
    }
    let controller = SCENES[usize::from(target == "title")].as_ref()?;
    let p = controller.project();
    let id = if target == "title" {
        p.titles[0].id
    } else {
        p.clips[0].id
    };
    let plan = if key == "original" {
        p.plan(frame).ok()?
    } else {
        let kind = Value::String(key.into());
        let action = if target == "effect" {
            Action::EditEffects(
                id,
                EditEffects::Add(serde_json::from_value(kind).ok()?, amount),
            )
        } else {
            p.sequence_view(p.sequence)?
                .motion_preset(id, serde_json::from_value(kind).ok()?, 0..FRAMES, 0, false)
                .ok()?
                .0
        };
        controller.preview(&action).ok()?.plan(frame).ok()?
    };
    let mut pixels = vec![0; WIDTH * HEIGHT * 4];
    gm_composite::paint(&plan, &mut pixels).ok()?;
    Some(pixels)
}

// Appel possible depuis le fil asynchrone d'images de Qt. Le seul emprunt
// dure le temps de l'appel. Le vecteur de sortie appartient au pont CXX.
pub(crate) fn library_frame(request: &str) -> Vec<u8> {
    catch_unwind(|| sample(request))
        .ok()
        .flatten()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_renderer_rejects_malformed_or_out_of_range_requests() {
        for request in [
            "sample/foo/grain/1/0",
            "sample/effect/unknown/0/0",
            "sample/effect/grain/2/0",
            "sample/title/rise/1/49",
            "sample/title/pop/nan/1",
            "sample/clip/grain/1/1",
            "sample/title/pop/1/0/bad",
        ] {
            assert!(library_frame(request).is_empty(), "{request}");
        }
    }

    #[test]
    fn catalog_has_renderable_samples_for_every_entry() {
        let spec: Value = serde_json::from_str(&catalog()).unwrap();
        let mut keys = std::collections::BTreeSet::new();
        for group in ["moves", "effects"] {
            for entry in spec[group].as_array().unwrap() {
                let key = entry["key"].as_str().unwrap();
                assert!(keys.insert(key));
                let amount = entry["initial"].as_f64().unwrap_or(0.);
                let target = if group == "moves" { "title" } else { "effect" };
                let pixels = library_frame(&format!("sample/{target}/{key}/{amount}/15"));
                assert_eq!(pixels.len(), WIDTH * HEIGHT * 4, "{key}");
                if group == "moves" {
                    assert_eq!(
                        library_frame(&format!("sample/clip/{key}/0/15")).len(),
                        pixels.len(),
                        "{key}"
                    );
                }
            }
        }
        assert_eq!(keys.len(), 35);
    }
}

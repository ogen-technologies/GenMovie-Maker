use super::*;
use gm_core::{Action, Controller, EditEffects, EffectKind, MAX_EFFECTS, MotionPreset};
use std::sync::atomic::{AtomicU64, Ordering};

type Test = Result<(), String>;

// Sortie de genmovie-render 0.9.0 init --project sur une pose munie de ses
// cinq corrections historiques. Conserver cette référence indépendante
// du sérialiseur courant, y compris les identifiants et le chemin relatif.
const V6: &str = r#"{"schema":6,"id":5079903145772012,"sequence":1,"name":"Le port","revision":5,"next_id":15,"format":{"width":1920,"height":1080,"fps":[25,1],"audio_hz":48000,"frames":100},"variants":[],"active_variant":null,"assets":[{"id":1,"name":"Vue été","path":"Vue été.mkv","frames":125,"has_audio":true,"hdr":false,"fingerprint":null}],"tracks":[{"id":1,"hidden":false,"muted":false,"solo":false,"gain":1.0,"locked_video":false,"locked_audio":false}],"clips":[{"id":3,"track":1,"opacity":1.0,"audio_offset":0,"transition":0,"asset":1,"start":0,"end":100,"source_in":0,"linked_audio":4,"gain":1.0,"look":{"zoom":1.0,"pan_x":0.0,"pan_y":0.0,"rotation":0.0,"anchor_x":0.5,"anchor_y":0.5,"exposure":0.0,"saturation":1.0,"contrast":1.0,"temperature":0.0,"vignette":0.0,"blur":0,"effects":[{"id":10,"kind":"exposure","amount":0.5,"enabled":true},{"id":11,"kind":"temperature","amount":-0.25,"enabled":true},{"id":12,"kind":"contrast","amount":1.25,"enabled":true},{"id":13,"kind":"saturation","amount":0.4,"enabled":false},{"id":14,"kind":"vignette","amount":0.3,"enabled":true}],"mask":"none","mask_x":0.5,"mask_y":0.5,"mask_width":0.75,"mask_height":0.75,"feather":0.0,"invert":false,"blend":"normal","fade_in":0,"fade_out":0,"audio_in":0,"audio_out":0,"start":0,"end":0}}],"titles":[],"compositions":[],"instances":[],"locked":[false,false,false]}"#;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().canonicalize().map_err(io)?;
        let name = format!(
            "gm-library-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = root.join(name);
        fs::create_dir(&path).map_err(io)?;
        Ok(Self(path))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn additions() -> Vec<(EffectKind, f64)> {
    let list: Vec<_> = EffectKind::CATALOG
        .into_iter()
        .filter(|(kind, _)| kind.since_schema() == 7)
        .collect();
    assert_eq!(list.len(), 18);
    list
}

#[test]
fn schema_six_migrates_on_copy_preserving_original_files_and_effect_order() -> Test {
    let dir = Temp::new()?;
    let source = dir.0.join("Ancien projet");
    fs::create_dir(&source).map_err(io)?;
    let manifest = source.join(MANIFEST);
    let media = source.join("Vue été.mkv");
    fs::write(&manifest, V6).map_err(io)?;
    fs::write(&media, b"original").map_err(io)?;

    let (mut original, p) = Store::open(&source)?;
    assert!(original.needs_migration() && original.read_only());
    assert!(original.save(&p).is_err());
    assert!(original.append(&p).is_err());
    assert!(original.discard(&p).is_err());
    assert_eq!(p.schema, PROJECT_SCHEMA);
    assert_eq!(p.assets[0].path.as_ref(), Some(&media));
    let stack = p.clips[0].look.effects;
    assert_eq!(
        stack
            .iter()
            .map(|e| (e.id.0, e.kind, e.amount, e.enabled))
            .collect::<Vec<_>>(),
        [
            (10, EffectKind::Exposure, 0.5, true),
            (11, EffectKind::Temperature, -0.25, true),
            (12, EffectKind::Contrast, 1.25, true),
            (13, EffectKind::Saturation, 0.4, false),
            (14, EffectKind::Vignette, 0.3, true),
        ]
    );

    let destination = dir.0.join("Copie");
    drop(Store::create(&destination, &p)?);
    let (copy, saved) = Store::open(&destination)?;
    assert!(!copy.needs_migration() && !copy.read_only());
    assert_eq!(saved, p);
    assert_eq!(saved.plan(42)?.video[0].look.effects, stack);
    assert_eq!(fs::read_dir(&source).map_err(io)?.count(), 2);
    assert_eq!(fs::read_to_string(manifest).map_err(io)?, V6);
    assert_eq!(fs::read(media).map_err(io)?, b"original");
    Ok(())
}

#[test]
fn schema_six_rejects_each_new_effect_even_if_disabled_in_a_nested_sequence() -> Test {
    let dir = Temp::new()?;
    for (kind, amount) in additions() {
        let mut c = Controller::new(Project::demo())?;
        let clip = c.project().clips[0].id;
        c.apply(Action::EditEffects(clip, EditEffects::Add(kind, amount)))?;
        for nested in [false, true] {
            if nested {
                let id = c.project().clips[0].look.effects.as_slice()[0].id;
                c.apply(Action::EditEffects(clip, EditEffects::Enable(id, false)))?;
                c.apply(Action::NestSequence)?;
            }
            let mut downgraded = c.project().clone();
            downgraded.schema = 6;
            let bytes = encode(&downgraded, &dir.0)?;
            assert!(
                decode(&bytes, &dir.0)
                    .unwrap_err()
                    .contains("Pile d’effets"),
                "{kind:?} · composition imbriquée {nested}"
            );
        }
    }
    Ok(())
}

#[test]
fn all_library_effects_and_preset_keys_survive_recovery_save_and_reopen() -> Test {
    let dir = Temp::new()?;
    let mut c = Controller::new(Project::multitrack())?;
    // Trois plans et neuf titres. Chaque modèle produit ses clés sur une
    // pose distincte, avec les deux paires de pistes et le fondu d’origine.
    c.apply(Action::Group(
        (0..8)
            .map(|i| Action::AddTitle(format!("Carton {i}"), 25 * i, 25 * (i + 1)))
            .collect(),
    ))?;
    let p = c.project();
    let mut store = Store::create(&dir.0, p)?;
    let view = p.sequence_view(p.sequence).unwrap();
    let mut edits = Vec::new();
    for (clip, effects) in view.clips.iter().zip(additions().chunks(MAX_EFFECTS)) {
        for &(kind, amount) in effects {
            edits.push(Action::EditEffects(clip.id, EditEffects::Add(kind, amount)));
        }
    }
    let poses = view
        .clips
        .iter()
        .map(|c| (c.id, c.start..c.end))
        .chain(view.titles.iter().map(|t| (t.id, t.start..t.end)));
    assert_eq!(
        view.clips.len() + view.titles.len(),
        MotionPreset::ALL.len()
    );
    for ((id, visible), preset) in poses.zip(MotionPreset::ALL) {
        let (motion, _) = view.motion_preset(id, preset, visible, 0, true)?;
        edits.push(motion);
    }
    c.apply(Action::Group(edits))?;
    let expected = c.project();
    assert_eq!(
        expected
            .clips
            .iter()
            .flat_map(|c| c.look.effects.iter())
            .map(|e| (e.kind, e.amount))
            .collect::<Vec<_>>(),
        additions()
    );
    assert!(expected.titles.iter().all(|t| !t.curves.is_empty()));
    assert!(expected.clips.iter().all(|c| !c.curves.is_empty()));
    store.append(expected)?;
    drop(store);

    let (mut store, recovered) = Store::open(&dir.0)?;
    assert!(store.needs_save());
    assert_eq!(&recovered, expected);
    store.save(&recovered)?;
    drop(store);
    let (store, saved) = Store::open(&dir.0)?;
    assert!(!store.needs_migration() && !store.needs_save() && !store.read_only());
    assert_eq!(&saved, expected);
    for frame in 0..saved.format.frames {
        assert_eq!(saved.plan(frame)?, expected.plan(frame)?);
    }
    Ok(())
}

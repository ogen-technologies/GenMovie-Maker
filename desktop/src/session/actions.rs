use super::*;
use cxx_qt_lib::QUrl;
use gm_core::{Action, Mode, PropertyKind};
use gm_store::subtitles;

fn number(v: &Value, key: &str) -> Result<u64, String> {
    v[key]
        .as_u64()
        .ok_or_else(|| format!("Indice {key} requis"))
}
fn scalar(v: &Value, key: &str) -> Result<f64, String> {
    v[key]
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("Valeur {key} invalide"))
}
fn text(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| format!("Texte {key} requis"))
}
fn local(v: &Value) -> Result<PathBuf, String> {
    let s = text(v, "url")?;
    if !s.starts_with("file:///") {
        return Err("Choisir un fichier ou un dossier local".into());
    }
    let path = QUrl::from(s.as_str())
        .to_local_file()
        .ok_or("Chemin local incorrect")?
        .to_string();
    if path.contains('\0') || path.contains('\u{fffd}') {
        return Err("Chemin non représentable par le sélecteur Qt".into());
    }
    Ok(path.into())
}

impl Session {
    pub(super) fn dispatch(&mut self, cmd: &str, v: &Value) -> Result<(), String> {
        let id = || number(v, "id").map(ClipId);
        let at = || number(v, "frame");
        match cmd {
            "accelerate" => return self.set_acceleration(v["available"] == true),
            "visibleAssets" => return self.visible_assets(v),
            "cancelOpen" => return self.cancel_open(),
            "acceptOpen" => {
                return self.accept_open(number(v, "candidate")?, v["readOnly"] == true);
            }
            "scrub" | "endScrub" => {
                return self.scrub(number(v, "token")?, Some(at()?), cmd == "endScrub");
            }
            "cancelScrub" => return self.scrub(number(v, "token")?, None, false),
            _ => {}
        }
        if self.opening() {
            return Err("Attendre la fin de l’ouverture ou l’annuler".into());
        }
        let discard = v["discard"].as_bool().unwrap_or(false);
        let target = self.track;
        let track = || match v.get("track") {
            Some(_) => number(v, "track").map(TrackId),
            None => Ok(target),
        };
        // Le repère mémorisé par le pointeur ne doit pas viser une autre
        // révision après un changement de projet ou une mutation asynchrone.
        if (v.get("baseRevision").is_some() || cmd == "playRange" && v.get("baseSession").is_some())
            && (number(v, "baseRevision")? != self.snapshot.revision
                || number(v, "baseSession")? != self.controller.session())
        {
            self.error_code = "stale_revision";
            return Err(
                "Montage modifié pendant le geste. Recommencer sur la sélection actuelle.".into(),
            );
        }
        // Refuser une plage invalide avant d'annuler un geste ou une lecture.
        if cmd == "playRange" {
            let (Some(start), Some(end), Some(looping)) = (
                v["start"].as_u64(),
                v["end"].as_u64(),
                v["looping"].as_bool(),
            ) else {
                self.error_code = "invalid_range";
                return Err("Bornes ou mode de lecture incorrects".into());
            };
            return self.play_range(start..end, looping);
        }
        let ripple = v["ripple"].as_bool().unwrap_or(false);
        if self.gesture.is_some()
            && !matches!(cmd, "previewGesture" | "commitGesture" | "cancelGesture")
        {
            self.cancel_gesture()?;
        }
        let dimensions = || -> Result<[u32; 2], String> {
            Ok([
                u32::try_from(number(v, "width")?).map_err(|_| "Largeur incorrecte")?,
                u32::try_from(number(v, "height")?).map_err(|_| "Hauteur incorrecte")?,
            ])
        };
        let action = match cmd {
            "suggestFormat" => return self.suggest_format(AssetId(number(v, "id")?)),
            "beginGesture" => return self.begin_gesture(v),
            "previewGesture" => return self.preview_gesture(v),
            "commitGesture" => return self.commit_gesture(),
            "cancelGesture" => return self.cancel_gesture(),
            "editProperty" => return self.edit_property(v),
            #[cfg(feature = "native-validation")]
            "measure" => {
                let info =
                    std::fs::read_to_string("/proc/self/status").map_err(|e| e.to_string())?;
                let rss = info
                    .lines()
                    .find(|line| line.starts_with("VmRSS:"))
                    .and_then(|line| line.split_ascii_whitespace().nth(1))
                    .ok_or("RSS indisponible")?;
                let count = |p| {
                    std::fs::read_dir(p)
                        .map(|d| d.count())
                        .map_err(|e| e.to_string())
                };
                eprintln!(
                    "GM_CYCLE {} {} {} {}",
                    number(v, "cycle")?,
                    rss,
                    count("/proc/self/fd")?,
                    count("/proc/self/task")?
                );
                return Ok(());
            }
            "portrait" => return self.replace(Project::portrait(), true, discard),
            "multitrack" => return self.replace(Project::multitrack(), true, discard),
            "motion" => return self.replace(Project::motion(), true, discard),
            "demo" => return self.replace(Project::demo(), true, discard),
            "new" => return self.replace(Project::empty(), false, discard),
            "open" => return self.open(local(v)?, discard),
            "index" => {
                if self.indexing.is_some()
                    || self.importing.is_some()
                    || self.proxy.is_some()
                    || self.portable.is_some()
                    || self.captions.is_some()
                {
                    return Err("Une autre tâche est déjà en cours".into());
                }
                let id = AssetId(number(v, "id")?);
                let asset = self
                    .snapshot
                    .assets
                    .iter()
                    .find(|a| a.id == id)
                    .cloned()
                    .ok_or("Média absent")?;
                let dir = gm_media::index::directory()?;
                let path = asset.path.clone().ok_or("Choisir un fichier local")?;
                let fps = self.snapshot.format.fps;
                let frame = if let Some(value) = v.get("clip") {
                    let clip_id = ClipId(value.as_u64().ok_or("Identifiant de plan invalide")?);
                    self.scope()
                        .clips
                        .iter()
                        .find(|c| c.id == clip_id && c.asset == id)
                        .ok_or("Le plan a changé")?
                        .picture_at(self.scope().local(at()?))?
                } else {
                    at()?
                };
                self.indexing = Some(Task::spawn(move |cancel, _| {
                    let ix = gm_media::index::prepare(&path, &dir, cancel)?;
                    let hit = ix.at(frame, fps)?;
                    Ok((
                        asset.clone(),
                        json!({"index":ix,"hit":hit,"frame":frame,"name":asset.name}),
                    ))
                }));
                self.status = Notice::Indexing;
                return Ok(());
            }
            "scope" => {
                let mode = number(v, "mode")?;
                if mode > 4 {
                    return Err("Instrument inconnu".into());
                }
                self.scope_mode = mode as u8;
                self.scope_serial = 0;
                return self.schedule(true);
            }
            "cancelJob" | "cancelPortable" => {
                if let Some(task) = &self.indexing {
                    task.stop();
                } else if let Some(task) = &self.portable {
                    task.stop();
                } else if let Some(task) = self.importing.as_ref().and_then(|j| j.task.as_ref()) {
                    task.stop();
                } else if let Some(task) = self.proxy.as_ref().and_then(|j| j.task.as_ref()) {
                    task.stop();
                }
                return Ok(());
            }
            "portable" => return self.start_portable(local(v)?),
            "saveAs" => return self.start_write(Some(local(v)?)),
            "save" => return self.start_write(None),
            "discard" => return self.discard_close(),
            "preflight" => {
                self.preflight.start(
                    self.controller.session(),
                    self.snapshot.clone(),
                    local(v)?,
                    number(v, "start")?..number(v, "end")?,
                    &self.renders,
                );
                return Ok(());
            }
            "cancelPreflight" => {
                self.preflight.cancel(number(v, "id")?);
                return Ok(());
            }
            "confirmExport" => {
                return self.preflight.confirm(
                    number(v, "id")?,
                    self.controller.session(),
                    &self.snapshot,
                    &mut self.renders,
                );
            }
            "export" => {
                return self.renders.submit(
                    self.snapshot.clone(),
                    local(v)?,
                    v["start"].as_u64().unwrap_or(0)
                        ..v["end"].as_u64().unwrap_or(self.snapshot.format.frames),
                );
            }
            "cancelExport" => return self.renders.cancel(),
            "resumeRender" | "removeRender" | "pauseRender" | "firstRender" => {
                return self.renders.command(number(v, "id")?, cmd);
            }
            "import" | "relink" => {
                let relink = if cmd == "relink" {
                    Some(AssetId(number(v, "id")?))
                } else {
                    None
                };
                return self.start_import(
                    local(v)?,
                    v["allowHdr"].as_bool().unwrap_or(false),
                    relink,
                    track()?,
                    if v["insert"] == false {
                        Placement::Bin
                    } else if v.get("start").is_some() {
                        Placement::At(number(v, "start")?)
                    } else {
                        Placement::End
                    },
                );
            }
            "proxy" => return self.start_proxy(AssetId(number(v, "id")?)),
            "discardProxy" => {
                let id = AssetId(number(v, "id")?);
                let proxy = self.proxies.get(&id).ok_or("Proxy absent")?;
                gm_media::proxy::discard(&Self::cache_dir()?, proxy)?;
                self.proxies.remove(&id);
                self.auxiliary_update = true;
                self.status = Notice::NoProxy;
                return self.schedule(true);
            }
            "cancelProxy" => {
                if let Some(job) = &self.proxy
                    && let Some(task) = &job.task
                {
                    task.stop();
                }
                return Ok(());
            }
            "play" | "pause" | "loop" | "reverse" => return self.transport(cmd),
            "sourcePlay" => {
                self.playback = None;
                return self.source.start(
                    self.snapshot.clone(),
                    self.controller.session(),
                    AssetId(number(v, "id")?),
                    at()?,
                    number(v, "first")?..number(v, "end")?,
                    v["reverse"].as_bool().unwrap_or(false),
                );
            }
            "source" => {
                return self.source.seek(
                    self.snapshot.clone(),
                    self.controller.session(),
                    AssetId(number(v, "id")?),
                    at()?,
                );
            }
            "closeSource" => {
                self.source.close();
                return Ok(());
            }
            "beginScrub" => return self.begin_scrub(at()?),
            "seek" => return self.seek(at()?),
            "step" => {
                return self
                    .seek(self.frame.saturating_add_signed(
                        v["delta"].as_i64().ok_or("Pas d’image invalide")?,
                    ));
            }
            "selectTrack" => return self.select_track(TrackId(number(v, "id")?)),
            "addTrack" => return self.add_track(),
            "removeTrack" => Action::RemoveTrack(TrackId(number(v, "id")?)),
            "setTrack" => self.track_patch(TrackId(number(v, "id")?), v)?,
            "opacity" => Action::Opacity(id()?, scalar(v, "opacity")?),
            "audioOffset" => Action::AudioOffset(
                id()?,
                v["samples"].as_i64().ok_or("Décalage entier requis")?,
            ),
            "speed" => {
                let target = id()?;
                if !v["keys"]
                    .as_array()
                    .is_some_and(|keys| keys.len() <= gm_core::MAX_SPEED_KEYS)
                {
                    return Err("Indiquer au maximum 256 vitesses".into());
                }
                let mut keys: Vec<gm_core::SpeedKey> = serde_json::from_value(v["keys"].clone())
                    .map_err(|_| "Clés de vitesse invalides")?;
                let clip = self
                    .scope()
                    .clips
                    .iter()
                    .find(|c| c.id == target)
                    .ok_or("Plan introuvable")?;
                let scope = self.scope();
                let hidden = scope.local(scope.visible.start).saturating_sub(clip.start);
                // L'inversion globale vise le début réel, même si la coupe
                // d'instance cache les premières images du plan.
                if v["reverseFromEnd"] != true {
                    for key in &mut keys {
                        key.at = key
                            .at
                            .checked_add(hidden as i64)
                            .ok_or("Clé de vitesse hors limites")?;
                    }
                }
                let duration = clip.end - clip.start;
                let anchor = if v["reverseFromEnd"] == true {
                    if !clip.speed.is_empty()
                        || !matches!(keys.as_slice(), [gm_core::SpeedKey { at: 0, rate: -100 }])
                    {
                        return Err("Réinitialisez la vitesse avant d’inverser tout le plan".into());
                    }
                    Some(
                        clip.source_in
                            .checked_add(duration)
                            .ok_or("Fin du plan hors limites")?,
                    )
                } else if v["restoreFromEnd"] == true {
                    if !keys.is_empty()
                        || !clip
                            .speed
                            .first()
                            .is_some_and(|k| k.at <= 0 && k.rate == -100)
                    {
                        return Err("Inversion initiale absente".into());
                    }
                    Some(if clip.speed.len() == 1 {
                        clip.picture_at(clip.end - 1)?
                    } else {
                        clip.source_in
                            .checked_sub(duration)
                            .ok_or("Début du plan hors limites")?
                    })
                } else {
                    None
                };
                let speed = Action::Speed(target, keys);
                if let Some(frame) = anchor {
                    Action::Group(vec![Action::Slip(target, frame), speed])
                } else {
                    speed
                }
            }
            "transition" => Action::Transition(id()?, number(v, "frames")?),
            "moveToTrack" => Action::MoveToTrack(id()?, track()?, number(v, "start")?),
            "selectClip" => {
                let id = id()?;
                let clip = self
                    .scope()
                    .clips
                    .iter()
                    .find(|c| c.id == id)
                    .ok_or("Plan absent")?;
                self.track = clip.track;
                self.clip = id;
                return Ok(());
            }
            "selectTitle" => {
                let id = id()?;
                if !self.scope().titles.iter().any(|t| t.id == id) {
                    return Err("Titre absent".into());
                }
                self.title = id;
                self.path_update = true;
                return Ok(());
            }
            "undo" | "redo" => return self.commit(None, cmd == "redo"),
            "split" => return self.split_on(track()?, at()?),
            "roll" => Action::Roll(id()?, number(v, "end")?),
            "slide" => Action::Slide(id()?, number(v, "start")?),
            "move" => Action::Move(id()?, number(v, "start")?),
            "trim" if ripple => Action::RippleTrim(id()?, number(v, "start")?, number(v, "end")?),
            "trim" => Action::Trim(id()?, number(v, "start")?, number(v, "end")?),
            "slip" => {
                let target = id()?;
                let scope = self.scope();
                let clip = scope
                    .clips
                    .iter()
                    .find(|c| c.id == target)
                    .ok_or("Plan introuvable")?;
                let hidden = scope.local(scope.visible.start).saturating_sub(clip.start);
                // Seule la saisie de l'inspecteur est projetée. Les actions
                // Slip de la commande de vitesse sont déjà locales.
                let anchor = number(v, "sourceIn")?
                    .checked_sub(hidden)
                    .ok_or("Entrée insuffisante pour la partie masquée du plan")?;
                Action::Slip(target, anchor)
            }
            "remove" => Action::Remove(id()?, ripple),
            "motionPreset" => {
                let id = id()?;
                let scope = self.scope();
                let span = scope
                    .clips
                    .iter()
                    .find(|c| c.id == id && id == self.clip)
                    .map(|c| (c.start, c.end))
                    .or_else(|| {
                        scope
                            .titles
                            .iter()
                            .find(|t| t.id == id && id == self.title)
                            .map(|t| (t.start, t.end))
                    })
                    .ok_or("La sélection a changé")?;
                let visible = scope
                    .projected(span.0, span.1)
                    .ok_or("Objet hors de l’instance active")?;
                let view = self
                    .snapshot
                    .sequence_view(scope.sequence.unwrap_or(self.snapshot.sequence))
                    .ok_or("Séquence introuvable")?;
                let preset =
                    serde_json::from_value(v["kind"].clone()).map_err(|_| "Mouvement inconnu")?;
                let (action, _) = view.motion_preset(
                    id,
                    preset,
                    scope.local(visible.start)..scope.local(visible.end),
                    number(v, "frames")?,
                    v["replace"].as_bool().unwrap_or(false),
                )?;
                action
            }
            "copyEffects" => {
                let id = id()?;
                let stack = self
                    .scope()
                    .clips
                    .iter()
                    .find(|c| c.id == id)
                    .ok_or("Plan introuvable")?
                    .look
                    .effects;
                if stack.is_empty() {
                    return Err("Aucun effet à copier".into());
                }
                self.copied_effects = stack;
                self.clipboard_token += 1;
                return Ok(());
            }
            "effect" => {
                use gm_core::{EditEffects, EffectId, EffectStack};
                let effect = || number(v, "effect").map(EffectId);
                let edit = match v["op"].as_str() {
                    Some("add") => EditEffects::Add(
                        serde_json::from_value(v["kind"].clone()).map_err(|_| "Effet inconnu")?,
                        scalar(v, "amount")?,
                    ),
                    Some("set") => EditEffects::Set(effect()?, scalar(v, "amount")?),
                    Some("enable") => {
                        EditEffects::Enable(effect()?, v["enabled"].as_bool().ok_or("État requis")?)
                    }
                    Some("move") => EditEffects::Move(
                        effect()?,
                        usize::try_from(number(v, "index")?)
                            .map_err(|_| "Position hors limites")?,
                    ),
                    Some("duplicate") => EditEffects::Duplicate(effect()?),
                    Some("remove") => EditEffects::Remove(effect()?),
                    Some("reset") => EditEffects::Replace(EffectStack::default()),
                    Some("paste") => {
                        if self.copied_effects.is_empty()
                            || number(v, "clipboard")? != self.clipboard_token
                            || number(v, "baseRevision")? != self.snapshot.revision
                        {
                            self.error_code = "stale_clipboard";
                            return Err("Copie périmée · Copier à nouveau les effets".into());
                        }
                        let id = id()?;
                        let target = self
                            .scope()
                            .clips
                            .iter()
                            .find(|c| c.id == id)
                            .ok_or("Plan introuvable")?;
                        if !target.look.effects.is_empty() && v["confirmed"] != true {
                            return Err("Confirmer le remplacement des effets".into());
                        }
                        EditEffects::Replace(self.copied_effects)
                    }
                    _ => return Err("Commande d’effet inconnue".into()),
                };
                Action::EditEffects(id()?, edit)
            }
            "look" => {
                let id = id()?;
                let clip = self
                    .scope()
                    .clips
                    .iter()
                    .find(|c| c.id == id)
                    .ok_or("Plan introuvable")?;
                let patch = v["look"].as_object().ok_or("Réglages manquants")?;
                let mut data = if patch.is_empty() {
                    json!({})
                } else {
                    json!(clip.look)
                };
                if let Value::Object(ref mut properties) = data {
                    properties.extend(patch.clone());
                }
                let mut look: gm_core::Look =
                    serde_json::from_value(data).map_err(|_| "Réglages du plan incorrects")?;
                if look.fade_in != clip.look.fade_in
                    || look.fade_out != clip.look.fade_out
                    || look.audio_in != clip.look.audio_in
                    || look.audio_out != clip.look.audio_out
                {
                    look.start = clip.source_in;
                    look.end = clip.source_in + clip.end - clip.start;
                }
                Action::Look(id, look)
            }
            "gain" => Action::Gain(id()?, scalar(v, "gain")?),
            "lock" => Action::Lock(
                number(v, "index")? as usize,
                v["locked"].as_bool().ok_or("État de verrou requis")?,
            ),
            "rename" => Action::Rename(text(v, "name")?),
            "format" => {
                let [w, h] = dimensions()?;
                Action::SetFormat(w, h)
            }
            "variantPreview" => {
                self.variant_preview = v["enabled"].as_bool().ok_or("État du cadrage requis")?;
                if self.variant_preview {
                    return self.seek(self.frame);
                }
                self.original_serial = 0;
                return Ok(());
            }
            "selectVariant" => Action::SelectVariant(
                (v.get("width").is_some() || v.get("height").is_some())
                    .then(dimensions)
                    .transpose()?,
            ),
            "setFraming" => Action::SetFraming(
                at()?,
                gm_core::Framing {
                    x: scalar(v, "x")?,
                    y: scalar(v, "y")?,
                    zoom: scalar(v, "zoom")?,
                },
            ),
            "clearFraming" => Action::ClearFraming(at()?),
            "deleteVariant" => Action::DeleteVariant,
            "subtitles" => {
                if !self.chain.is_empty() {
                    return Err(
                        "Revenir à la séquence principale pour importer les sous-titres".into(),
                    );
                }
                subtitles::import(&local(v)?, &self.snapshot)?
            }
            "exportSrt" => {
                let output = local(v)?;
                if self.captions.is_some() {
                    return Err("Export SRT déjà en cours".into());
                }
                let snapshot = self.snapshot.clone();
                self.captions = Some(Task::spawn(move |_, _| {
                    subtitles::export(&output, &snapshot)
                }));
                self.status = Notice::WritingSrt;
                return Ok(());
            }
            "graphic" => {
                let target = id()?;
                if target != self.title {
                    return Err("Sélection graphique périmée".into());
                }
                let graphic = serde_json::from_value(v["graphic"].clone())
                    .map_err(|_| "Paramètres graphiques invalides")?;
                Action::Graphic(target, graphic)
            }
            "addShape" => {
                let id = ClipId(self.snapshot.next_id);
                let kind = match text(v, "kind")?.as_str() {
                    "rectangle" => gm_core::GraphicKind::Rectangle,
                    "ellipse" => gm_core::GraphicKind::Ellipse,
                    "bezier" => gm_core::GraphicKind::Bezier,
                    "null" => gm_core::GraphicKind::Null,
                    _ => return Err("Forme inconnue".into()),
                };
                let graphic = gm_core::Graphic {
                    kind,
                    fill: [95, 225, 213],
                    ..Default::default()
                };
                self.commit(
                    Some(Action::Group(vec![
                        Action::AddTitle(text(v, "text")?, self.frame, self.snapshot.format.frames),
                        Action::Graphic(id, graphic),
                    ])),
                    false,
                )?;
                self.title = id;
                self.path_update = true;
                return Ok(());
            }
            "insertAssets" => {
                let ids = v["ids"]
                    .as_array()
                    .filter(|a| (1..=512).contains(&a.len()))
                    .ok_or("Choisir de 1 à 512 médias")?;
                let mut start = number(v, "start")?;
                let mut actions = Vec::with_capacity(ids.len());
                for raw in ids {
                    let id = AssetId(raw.as_u64().ok_or("Identifiant de média invalide")?);
                    let asset = self
                        .snapshot
                        .assets
                        .iter()
                        .find(|a| a.id == id)
                        .ok_or("Média absent")?;
                    actions.push(Action::Insert(id, start, 0, asset.frames));
                    start = start
                        .checked_add(asset.frames)
                        .ok_or("Fin de séquence hors limites")?;
                }
                Action::OnTrack(track()?, Box::new(Action::Group(actions)))
            }
            "insert" => {
                let mode = match v["mode"].as_str().unwrap_or("free") {
                    "free" => Action::Insert,
                    "ripple" => Action::RippleInsert,
                    "overwrite" => Action::Overwrite,
                    _ => return Err("Mode d’insertion inconnu".into()),
                };
                Action::OnTrack(
                    track()?,
                    Box::new(mode(
                        AssetId(number(v, "id")?),
                        number(v, "start")?,
                        number(v, "sourceIn")?,
                        number(v, "duration")?,
                    )),
                )
            }
            "nestSequence" => Action::NestSequence,
            "splitInstance" => Action::Split(id()?, at()?),
            "nest" => Action::Nest(
                v["ids"]
                    .as_array()
                    .ok_or("Choisir des titres")?
                    .iter()
                    .map(|n| {
                        n.as_u64()
                            .map(ClipId)
                            .ok_or("Identifiant de titre invalide")
                    })
                    .collect::<Result<_, _>>()?,
            ),
            "openInstance" => return self.open_instance(Some(id()?)),
            "up" => return self.open_instance(None),
            "duplicateInstance" => Action::DuplicateInstance(id()?, number(v, "start")?),
            "independent" => Action::MakeIndependent(id()?),
            "addTitle" => {
                let id = ClipId(self.snapshot.next_id);
                let len = self.snapshot.format.frames;
                self.commit(
                    Some(Action::AddTitle(text(v, "text")?, self.frame, len)),
                    false,
                )?;
                self.title = id;
                self.path_update = true;
                return Ok(());
            }
            "text" => Action::Text(self.title, text(v, "text")?),
            "style" => Action::Style(
                self.title,
                scalar(v, "x")?,
                scalar(v, "size")?,
                scalar(v, "opacity")?,
            ),
            "setKey" => {
                let at = at()?;
                let y = scalar(v, "y")?;
                let local = self.scope().local(at);
                let title = self.title().ok_or("Sélectionnez un titre")?;
                let keys = title.curve(PropertyKind::Y).ok_or("Courbe Y absente")?.keys;
                if keys.is_empty() && v["static"] == true {
                    Action::SetY(self.title, y)
                } else {
                    let mode = if !v["mode"].is_null() {
                        serde_json::from_value(v["mode"].clone())
                            .map_err(|_| "Interpolation non reconnue")?
                    } else {
                        keys.iter()
                            .rev()
                            .find(|k| {
                                i128::from(k.at) + i128::from(title.start) <= i128::from(local)
                            })
                            .map_or(Mode::Smooth, |k| k.mode)
                    };
                    Action::SetKey(self.title, at, y, mode)
                }
            }
            "insertKey" => {
                let title = self.title().ok_or("Sélectionnez un titre")?;
                if !title.curves.contains_key(&PropertyKind::Y) {
                    Action::SetKey(self.title, at()?, title.y, Mode::Smooth)
                } else {
                    Action::InsertKey(self.title, at()?)
                }
            }
            "removeKey" => Action::RemoveKey(self.title, at()?),
            "clearKeys" => Action::ClearKeys(self.title, self.frame),
            _ => return Err(format!("Commande inconnue · {cmd}")),
        };
        self.commit(Some(action), false)
    }
}

#[cfg(test)]
mod effects_tests {
    use super::*;

    #[test]
    fn paste_is_atomic_and_rechecks_confirmation_revision_clipboard_and_lock() -> Result<(), String>
    {
        let mut s = Session::new();
        s.dispatch(
            "effect",
            &json!({"id":3,"op":"add","kind":"saturation","amount":1.1}),
        )?;
        let source = s.snapshot.clips[0].look.effects.as_slice()[0];
        s.dispatch(
            "effect",
            &json!({"id":3,"op":"enable","effect":source.id,"enabled":false}),
        )?;
        s.dispatch("copyEffects", &json!({"id":3}))?;
        let paste = |s: &Session| {
            json!({"id":5,"op":"paste","clipboard":s.clipboard_token,
            "baseSession":s.controller.session(),"baseRevision":s.snapshot.revision})
        };
        let first = paste(&s);
        s.dispatch("effect", &first)?;
        let copy = s.snapshot.clips[1].look.effects.as_slice()[0];
        assert!(!copy.enabled && copy.amount == source.amount && copy.id != source.id);
        assert!(s.dispatch("effect", &first).is_err());
        let mut request = paste(&s);
        assert!(s.dispatch("effect", &request).is_err());
        request["confirmed"] = json!(true);
        s.dispatch("copyEffects", &json!({"id":3}))?;
        assert!(s.dispatch("effect", &request).is_err());
        s.dispatch("undo", &json!({}))?;
        assert!(s.snapshot.clips[1].look.effects.is_empty());
        s.commit(Some(Action::Lock(0, true)), false)?;
        let before = s.snapshot.clone();
        assert!(s.dispatch("effect", &paste(&s)).is_err());
        assert_eq!(s.snapshot, before);
        s.replace(Project::demo(), true, true)?;
        assert!(s.copied_effects.is_empty());
        Ok(())
    }
}

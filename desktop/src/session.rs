mod actions;
mod animation;
mod bin;
mod compositions;
mod jobs;
mod notice;
use notice::Notice;
mod persistence;
mod preflight;
mod preview;
mod renders;
mod source;
pub(super) use source::source_plan;
mod tracks;
mod transport;

use crate::journal::Journal;

use crate::{
    bridge::ffi,
    work::{Preview, PreviewIntent, Stamp, Task, Thumbnail},
};
use gm_core::{Asset, AssetId, ClipId, Controller, Project, Title, TrackId};
use gm_store::Store;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use transport::Playback;

enum ImportOutcome {
    Ready(Asset, Option<[u32; 2]>),
    ConfirmHdr,
}
#[derive(Clone, Copy)]
enum Placement {
    Bin,
    End,
    At(u64),
}
struct Import {
    placement: Placement,
    session: u64,
    revision: u64,
    relink: Option<AssetId>,
    track: TrackId,
    task: Option<Task<ImportOutcome>>,
}
struct Proxy {
    asset: AssetId,
    session: u64,
    task: Option<Task<Asset>>,
}
pub struct Session {
    controller: Controller,
    snapshot: Arc<Project>,
    store: Option<Journal>,
    writing: Option<persistence::Pending>,
    file_result: Option<Value>,
    review_update: Option<Value>,
    missing: BTreeMap<AssetId, Asset>,
    source: source::Source,
    dir: Option<PathBuf>,
    dirty: bool,
    chain: Vec<ClipId>,
    title: ClipId,
    clip: ClipId,
    track: TrackId,
    frame: u64,
    gesture: Option<animation::Gesture>,
    migration: bool,
    path_update: bool,
    playback: Option<Playback>,
    preview: Preview,
    request: Stamp,
    scrub: Option<preview::Scrub>,
    program_intent: PreviewIntent,
    preview_ms: f64,
    serial: u64,
    accepted: u64,
    program_frame: u64,
    variant_preview: bool,
    original_serial: u64,
    scope_mode: u8,
    scope_serial: u64,
    scope_frame: u64,
    full_update: bool,
    assets_update: bool,
    clips_update: bool,
    status: Notice,
    error: String,
    error_code: &'static str,
    renders: renders::Queue,
    preflight: preflight::Check,
    captions: Option<Task<()>>,
    indexing: Option<Task<(Asset, Value)>>,
    index_info: Option<Value>,
    importing: Option<Import>,
    copied_effects: gm_core::EffectStack,
    clipboard_token: u64,
    bin: bin::Cache,
    source_sizes: BTreeMap<AssetId, [u32; 2]>,
    size_query: Option<Task<jobs::SizeQuery>>,
    format_offer: Option<Value>,
    next_size: Option<(AssetId, u64)>,
    offline_query: Option<Task<jobs::CheckedFrame>>,
    offline_frame: Option<u64>,
    offline_id: Option<AssetId>,
    proxy: Option<Proxy>,
    portable: Option<Task<PathBuf>>,
    proxies: BTreeMap<AssetId, Asset>,
    using_proxy: bool,
    mix: Option<f64>,
    provisional_request: bool,
    auxiliary_update: bool,
}

impl Session {
    #[cfg(test)]
    pub fn new() -> Self {
        Self::with_preview(Preview::new())
    }

    pub fn with_preview(preview: Preview) -> Self {
        let mut args = std::env::args_os().skip(1);
        let source = args.find(|arg| {
            arg == "--project"
                || arg == "--motion"
                || arg == "--demo"
                || arg == "--multitrack"
                || arg == "--portrait"
        });
        let demo = if source.as_deref() == Some(std::ffi::OsStr::new("--motion")) {
            Project::motion()
        } else if source.as_deref() == Some(std::ffi::OsStr::new("--multitrack")) {
            Project::multitrack()
        } else if source.as_deref() == Some(std::ffi::OsStr::new("--portrait")) {
            Project::portrait()
        } else {
            Project::demo()
        };
        let status = Notice::Demo(demo.name.clone());
        let mut controller =
            Controller::new(demo.clone()).expect("Démo validée à la compilation par les tests");
        controller.set_validator(|p| gm_store::validate_serialization(p, None));
        let mut s = Self {
            controller,
            snapshot: Arc::new(demo),
            store: None,
            writing: None,
            file_result: None,
            review_update: None,
            missing: BTreeMap::new(),
            source: source::Source::default(),
            dir: None,
            dirty: false,
            chain: Vec::new(),
            title: ClipId(0),
            clip: ClipId(0),
            track: TrackId(1),
            frame: 50,
            gesture: None,
            migration: false,
            path_update: true,
            playback: None,
            preview,
            request: Stamp::default(),
            scrub: None,
            program_intent: PreviewIntent::Exact,
            preview_ms: 0.,
            serial: 0,
            accepted: 0,
            program_frame: 0,
            variant_preview: false,
            original_serial: 0,
            scope_mode: 0,
            scope_serial: 0,
            scope_frame: 0,
            full_update: true,
            assets_update: true,
            clips_update: true,
            status,
            error: String::new(),
            error_code: "",
            renders: renders::Queue::new(),
            preflight: preflight::Check::default(),
            captions: None,
            indexing: None,
            index_info: None,
            importing: None,
            copied_effects: gm_core::EffectStack::default(),
            clipboard_token: 0,
            bin: bin::Cache::default(),
            source_sizes: BTreeMap::new(),
            size_query: None,
            format_offer: None,
            next_size: None,
            offline_query: None,
            offline_frame: None,
            offline_id: None,
            proxy: None,
            portable: None,
            proxies: BTreeMap::new(),
            using_proxy: false,
            mix: None,
            provisional_request: false,
            auxiliary_update: true,
        };
        if source.as_deref() == Some(std::ffi::OsStr::new("--project")) {
            match args
                .next()
                .ok_or_else(|| "Dossier de projet manquant".to_string())
                .and_then(|path| s.open(path.into(), false))
            {
                Ok(()) => return s,
                Err(e) => s.error = e,
            }
        }
        s.reset_view();
        s
    }

    fn reset_view(&mut self) {
        self.assets_update = true;
        self.clips_update = true;
        self.source.close();
        self.variant_preview = false;
        self.original_serial = 0;
        self.chain.clear();
        self.copied_effects = gm_core::EffectStack::default();
        self.bin.reset();
        self.source_sizes.clear();
        self.format_offer = None;
        self.next_size = None;
        self.offline_frame = None;
        self.offline_id = None;
        if let Some(task) = &self.offline_query {
            task.stop()
        }
        if let Some(task) = &self.size_query {
            task.stop()
        }
        self.proxies.clear();
        self.auxiliary_update = true;
        for asset in self.snapshot.assets.iter().take(12).rev() {
            if self.missing.get(&asset.id) != Some(asset) {
                self.bin.request(asset);
            }
        }
        self.title = self.snapshot.titles.first().map_or(ClipId(0), |t| t.id);
        self.track = TrackId(1);
        self.clip = self
            .snapshot
            .clips
            .iter()
            .find(|c| c.track == self.track)
            .map_or(ClipId(0), |c| c.id);
        self.full_update = true;
        self.serial = 0;
        self.mix = None;
        self.scope_serial = 0;
        self.using_proxy = false;
        self.gesture = None;
        self.playback = None;
        ffi::clear_images();
        if let Err(e) = self.schedule(true) {
            self.error = e;
        }
    }

    fn read_only(&self) -> bool {
        self.store.as_ref().is_some_and(Journal::read_only)
    }
    fn title(&self) -> Option<&Title> {
        self.scope().titles.iter().find(|t| t.id == self.title)
    }

    fn commit(&mut self, action: Option<gm_core::Action>, redo: bool) -> Result<(), String> {
        if self.writing.is_some() {
            self.error_code = "saving";
            return Err("Écriture du projet en cours".into());
        }
        if self.read_only() {
            self.error_code = "read_only";
            return Err("Lecture seule · Enregistrez une copie pour modifier le projet".into());
        }
        self.poll_journal();
        if let Some(store) = &self.store {
            store.ready()?;
        }
        let before = self.snapshot.revision;
        let receipt = if let Some(a) = action {
            self.controller.apply_with_receipt(self.route(a)?)?
        } else if redo {
            self.controller.redo_with_receipt()?
        } else {
            self.controller.undo_with_receipt()?
        };
        self.playback = None;
        self.gesture = None;
        if self.controller.project().revision == before {
            return self.schedule(true);
        }
        let next = Arc::new(self.controller.project().clone());
        let keep_surface = self.snapshot.assets == next.assets && self.can_keep_surface(&receipt);
        self.clips_update |= !self.chain.is_empty() || self.snapshot.clips != next.clips;
        let old_format = self.snapshot.format;
        let new_format = next.format;
        if (old_format.width, old_format.height, old_format.fps)
            != (new_format.width, new_format.height, new_format.fps)
        {
            self.proxies.clear();
            self.auxiliary_update = true;
        }
        if self.snapshot.assets != next.assets {
            self.assets_update = true;
            self.auxiliary_update = true;
            let previous: BTreeMap<_, _> = self.snapshot.assets.iter().map(|a| (a.id, a)).collect();
            let current: BTreeMap<_, _> = next.assets.iter().map(|a| (a.id, a)).collect();
            let same = |id| current.contains_key(&id) && previous.get(&id) == current.get(&id);
            self.proxies.retain(|id, _| same(*id));
            self.source_sizes.retain(|id, _| same(*id));
            self.bin.retain(same);
            for asset in next.assets.iter().rev().filter(|a| !same(a.id)).take(12) {
                if self.missing.get(&asset.id) != Some(asset) {
                    self.bin.request(asset);
                }
            }
        }
        if self.snapshot.output_format() != next.output_format() {
            self.serial = 0;
            self.mix = None;
            self.scope_serial = 0;
        }
        self.snapshot = next;
        self.frame = self.frame.min(self.snapshot.format.frames - 1);
        self.chain.truncate(self.scope().depth);
        if self.title().is_none() {
            self.title = ClipId(0);
        }
        self.repair_track_selection();
        self.dirty = true;
        self.full_update = true;
        self.status = Notice::Changed;
        if let Some(store) = &mut self.store {
            if let Err(e) = store.append(self.snapshot.clone()) {
                let _ = self.schedule(true);
                return Err(format!(
                    "Modification en mémoire, journal non synchronisé · {e}"
                ));
            }
            self.status = Notice::Writing(self.snapshot.revision);
        }
        if keep_surface {
            self.request.revision = receipt.revision;
            self.request.epoch += 1;
            return Ok(());
        }
        self.schedule(true)
    }
    fn poll_journal(&mut self) -> bool {
        let Some(store) = &mut self.store else {
            return false;
        };
        let mut changed = false;
        while let Some(ack) = store.poll() {
            match ack {
                Ok(rev)
                    if rev == self.snapshot.revision
                        && matches!(self.status, Notice::Writing(n) if rev == n) =>
                {
                    self.status = Notice::Synced(rev);
                    changed = true;
                }
                Err(message) => {
                    if self.error.is_empty() {
                        self.error = message;
                    }
                    self.status = Notice::Unsaved;
                    changed = true;
                }
                _ => {}
            }
        }
        changed
    }
    fn poll(&mut self) -> bool {
        let mut changed = self.poll_writing();
        if self.writing.is_none() {
            changed |= self.poll_journal();
        }
        changed |= self.full_update || self.auxiliary_update;
        match self.source.poll(self.controller.session(), &self.snapshot) {
            Ok(done) => changed |= done,
            Err(e) => {
                self.error = e;
                changed = true;
            }
        }
        if let Err(e) = self.advance().map(|tick| changed |= tick) {
            self.error = e;
            self.stop_for_seek();
            self.invalidate_preview();
            changed = true;
        }
        changed |= self.poll_preview();
        if self.writing.is_none()
            && let Err(e) = self.poll_jobs().map(|done| changed |= done)
        {
            self.error = e;
            changed = true;
        }
        changed |= self
            .preflight
            .poll(self.controller.session(), &self.snapshot);
        changed || self.auxiliary_update
    }

    fn view(&mut self) -> Value {
        let p = &self.snapshot;
        let progress = self.renders.progress();
        let scope = compositions::Scope::new(p, &self.chain);
        let local = scope.local(self.frame);
        let animation = self.animation_state();
        let status = self
            .renders
            .status(p.revision)
            .unwrap_or_else(|| self.status.clone());
        let job = if self.indexing.is_some() {
            "index"
        } else if self.captions.is_some() {
            "captions"
        } else if self.portable.is_some() {
            "portable"
        } else if self.importing.is_some() {
            "import"
        } else if self.proxy.is_some() {
            "proxy"
        } else {
            ""
        };
        let (source_serial, source_id, source_frame) = self
            .source
            .published
            .map_or((0, 0, 0), |(s, id)| (s.request, id.0, s.frame));
        let framing = p.variant().map(|v| v.at(self.frame)).unwrap_or_default();
        let mut state = json!({
            "offlineId":self.offline_id,"copiedEffects":self.copied_effects.len(), "clipboardToken":self.clipboard_token,
            "framing":framing,"originalSerial":self.original_serial,
            "mixWeight":self.mix, "programFrame":self.program_frame,"scopeMode":self.scope_mode,"scopeSerial":self.scope_serial,"scopeFrame":self.scope_frame,
            "sourcePlaying":self.source.playing(), "sourceCursor":self.source.cursor,
            "sourceAudio":self.source.audio_state(), "sourceSerial":source_serial, "sourceFrame":source_frame, "sourceId":source_id,
            "frame":self.frame, "localFrame":local, "job":job, "playing":self.playback.is_some(),
            "looping":self.playback.as_ref().is_some_and(Playback::looping),
            "rangePlaying":self.playback.as_ref().is_some_and(Playback::range_playing),
            "selectedTitle":self.title.0, "selectedClip":self.clip.0, "activeTrack":self.track.0, "serial":self.serial,
            "status":status, "usingProxy":self.using_proxy, "error":self.error, "errorCode":self.error_code, "dirty":self.dirty, "readOnly":self.read_only(),
            "progress":progress, "busy":!job.is_empty() || self.writing.is_some(), "saving": self.writing.is_some()
        });
        if let Some(result) = self.file_result.take() {
            state["fileResult"] = result;
        }
        self.preview_state(&mut state);
        state.as_object_mut().expect("état JSON").extend(animation);
        if self.full_update {
            let editable = !self.read_only();
            let variants = p
                .variants
                .iter()
                .map(|v| json!({"id": v.id, "width": v.width, "height": v.height}))
                .collect::<Vec<_>>();
            let mut locked = p.locked;
            if let Some(first) = scope.tracks.first() {
                locked[0] = first.locked_video;
                locked[1] = first.locked_audio;
            }
            let fields = json!({
                "variants":variants,"variant":p.variant(),"outputFormat":p.output_format(),
                "session":self.controller.session(),"migration":self.migration,"name":p.name, "revision":p.revision, "canUndo":self.controller.can_undo() && editable,
                "canRedo":self.controller.can_redo() && editable, "format":p.format, "locked":locked, "tracks":scope.tracks, "maxTracks":gm_core::MAX_TRACKS,
                "titles":scope.projected_titles(), "instances":scope.projected_instances(p),
                "breadcrumb":scope.breadcrumb, "scopeStart":scope.visible.start, "scopeEnd":scope.visible.end,
                "path":self.dir.as_deref().map(|p|p.to_string_lossy()).unwrap_or_default()
            });
            self.full_update = false;
            if let (Value::Object(a), Value::Object(b)) = (&mut state, fields) {
                a.extend(b);
            }
        }
        self.path_update = false;
        // Un changement de courbe ne doit ni reconstruire V1/A1, ni refaire
        // une lecture de métadonnées sur tous les originaux.
        if self.clips_update {
            self.clips_update = false;
            let (clips, tails) = animation::projected_clips(&scope, &p.format);
            state["clips"] = clips;
            state["audioOnly"] = tails;
        }
        if self.assets_update {
            self.assets_update = false;
            state["assets"]=Value::Array(p.assets.iter().map(|a|json!({
                "id":a.id, "name":a.name,"dimensions":self.source_sizes.get(&a.id), "frames":a.frames, "has_audio":a.has_audio, "hdr":a.hdr,
                "missing":self.missing.get(&a.id)==Some(a),
                "path":a.path.as_ref().map(|path|path.to_string_lossy())
            })).collect());
        }
        self.bin.view(&mut state, self.auxiliary_update);
        if self.auxiliary_update {
            self.auxiliary_update = false;

            let mut proxies = json!({});
            for id in self.proxies.keys() {
                proxies[id.0.to_string()] = json!("ready");
            }
            if let Some(job) = &self.proxy {
                proxies[job.asset.0.to_string()] = json!("pending");
            }
            state["proxies"] = proxies;
        }
        if let Some(delta) = self.format_offer.take() {
            state["formatOffer"] = delta;
        }
        if let Some(info) = self.index_info.take() {
            state["indexInfo"] = info;
        }
        self.opening_view(&mut state);
        self.renders.update(&mut state);
        self.preflight
            .update(&mut state, self.controller.session(), &self.snapshot);
        state
    }

    pub fn handle(&mut self, name: &str, input: &str) -> String {
        if name == "poll" {
            if !self.poll() {
                return "{}".into();
            }
        } else {
            if !matches!(name, "accelerate" | "visibleAssets") {
                self.error.clear();
                self.error_code = "";
            }
            let result = match serde_json::from_str::<Value>(input) {
                Ok(payload) => self.dispatch(name, &payload),
                Err(_) => {
                    if name != "playRange" {
                        let _ = self.cancel_gesture();
                    }
                    Err("Commande incorrecte".to_string())
                }
            };
            if let Err(e) = result {
                self.error = e;
                if !matches!(name, "previewGesture" | "playRange") {
                    let _ = self.cancel_gesture();
                }
            }
        }
        self.view().to_string()
    }
}

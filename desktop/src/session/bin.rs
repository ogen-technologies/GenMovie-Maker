//! Le cache ne contient que les sources déjà demandées par le chutier ou
//! la tête de lecture. La file d'attente et la mémoire partagent le même quota.
use super::*;
use std::collections::VecDeque;

const PREVIEW_BUDGET: usize = 64 * 1024 * 1024;
const COLUMNS: usize = 512;
// Une vignette BGRA et quatre nombres par colonne en double précision dans Qt.
const PER_SOURCE: usize = 320 * 180 * 4 + COLUMNS * 4 * size_of::<f64>();
const CAPACITY: usize = PREVIEW_BUDGET / PER_SOURCE;
const MAX_VISIBLE: usize = 96;

struct AudioPreview {
    session: u64,
    asset: Asset,
    peaks: Vec<[f32; 4]>,
}

#[derive(Default)]
pub(super) struct Cache {
    recent: VecDeque<AssetId>,
    pictures: VecDeque<Asset>,
    audio: VecDeque<Asset>,
    thumbnail: Option<Task<Thumbnail>>,
    waveform: Option<Task<AudioPreview>>,
    decoding: Option<AssetId>,
    analysing: Option<AssetId>,
    invalidated: Vec<AssetId>,
    thumbs: BTreeMap<u64, u64>,
    wave_update: Option<Value>,
    serial: u64,
}

impl Cache {
    pub(super) fn request(&mut self, asset: &Asset) -> bool {
        let id = asset.id;
        let known = if let Some(index) = self.recent.iter().position(|a| *a == id) {
            self.recent.remove(index);
            true
        } else {
            if self.recent.len() >= CAPACITY
                && let Some(old) = self.recent.pop_back()
            {
                self.forget(old);
            }
            false
        };
        self.recent.push_front(id);
        for (queue, needed) in [
            (&mut self.pictures, true),
            (&mut self.audio, asset.has_audio),
        ] {
            if !needed {
                continue;
            }
            // Promouvoir un travail en attente, sans relancer les décodeurs
            // qui ont déjà pris en charge cette source.
            if let Some(index) = queue.iter().position(|a| a.id == id) {
                queue.remove(index);
            } else if known {
                continue;
            }
            queue.push_front(asset.clone());
        }
        !known
    }

    fn forget(&mut self, id: AssetId) {
        if self.decoding == Some(id)
            && let Some(task) = &self.thumbnail
        {
            task.stop()
        }
        if self.analysing == Some(id)
            && let Some(task) = &self.waveform
        {
            task.stop()
        }
        self.invalidated.push(id);
        self.pictures.retain(|a| a.id != id);
        self.audio.retain(|a| a.id != id);
        if self.thumbs.remove(&id.0).is_some() {
            ffi::remove_thumbnail(id.0);
        }
        if self
            .wave_update
            .as_ref()
            .is_some_and(|update| update["id"] == id.0)
        {
            self.wave_update = None;
        }
    }

    pub(super) fn retain(&mut self, same: impl Fn(AssetId) -> bool) {
        let old = std::mem::take(&mut self.recent);
        for id in old {
            if same(id) {
                self.recent.push_back(id)
            } else {
                self.forget(id);
            }
        }
    }

    pub(super) fn reset(&mut self) {
        // La jointure ne se fait que lorsque le fil a effectivement terminé.
        if let Some(task) = &self.thumbnail {
            task.stop()
        }
        if let Some(task) = &self.waveform {
            task.stop()
        }
        self.invalidated.clear();
        self.recent.clear();
        self.pictures.clear();
        self.audio.clear();
        self.thumbs.clear();
        self.wave_update = None;
    }

    pub(super) fn view(&mut self, state: &mut Value, changed: bool) {
        if changed {
            state["thumbs"] = json!(self.thumbs);
            if !self.invalidated.is_empty() {
                state["invalidatedWaves"] = json!(std::mem::take(&mut self.invalidated));
            }
        }
        if let Some(update) = self.wave_update.take() {
            state["waveUpdate"] = update;
        }
    }

    fn accepts(&self, project: &Project, asset: &Asset) -> bool {
        self.recent.contains(&asset.id) && project.assets.contains(asset)
    }

    fn poll(&mut self, session: u64, project: &Arc<Project>) -> bool {
        let mut changed = false;
        if let Some(Ok(t)) = Task::take(&mut self.thumbnail)
            && session == t.session
            && self.accepts(project, &t.original)
        {
            ffi::publish(t.id.0, 320, 180, &t.pixels);
            self.serial += 1;
            self.thumbs.insert(t.id.0, self.serial);
            changed = true;
        }
        if let Some(Ok(wave)) = Task::take(&mut self.waveform)
            && session == wave.session
            && self.accepts(project, &wave.asset)
        {
            self.wave_update = Some(json!({"id":wave.asset.id,"peaks":wave.peaks}));
            changed = true;
        }
        if self.waveform.is_none()
            && let Some(asset) = self.audio.pop_front()
        {
            let p = project.clone();
            self.analysing = Some(asset.id);
            self.waveform = Some(Task::spawn(move |cancel, _| {
                let peaks = gm_media::waveform::prepare(&p, &asset, cancel)?.overview(COLUMNS)?;
                if cancel.load(std::sync::atomic::Ordering::Acquire) {
                    return Err("Analyse interrompue".into());
                }
                Ok(AudioPreview {
                    session,
                    asset,
                    peaks,
                })
            }));
        }
        if self.thumbnail.is_none()
            && let Some(asset) = self.pictures.pop_front()
        {
            let p = project.clone();
            self.decoding = Some(asset.id);
            self.thumbnail = Some(Task::spawn(move |cancel, _| {
                crate::work::thumbnail(asset, session, p, cancel)
            }));
        }
        changed
    }
}

impl Session {
    pub(super) fn visible_assets(&mut self, v: &Value) -> Result<(), String> {
        if v["session"] != self.controller.session() || self.opening() {
            return Ok(());
        }
        let ids = v["ids"]
            .as_array()
            .filter(|ids| ids.len() <= MAX_VISIBLE)
            .ok_or("Sélection du chutier invalide")?;
        for id in ids.iter().rev().filter_map(Value::as_u64) {
            if let Some(a) = self.snapshot.assets.iter().find(|a| a.id.0 == id)
                && self.missing.get(&a.id) != Some(a)
            {
                self.auxiliary_update |= self.bin.request(a);
            }
        }
        Ok(())
    }

    pub(super) fn poll_bin(&mut self) -> bool {
        let changed = self.bin.poll(self.controller.session(), &self.snapshot);
        self.auxiliary_update |= changed;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_visible_source_preempts_first_page_without_growing_or_waiting_for_video() {
        let mut p = Project::demo();
        let mut cache = Cache::default();
        let mut asset = p.assets[0].clone();
        asset.has_audio = true;
        for i in 1..=513 {
            asset.id = AssetId(i);
            assert!(cache.request(&asset));
        }
        assert_eq!(cache.recent.len(), CAPACITY);
        assert!(cache.recent.len() * PER_SOURCE <= PREVIEW_BUDGET);
        assert!(!cache.recent.contains(&AssetId(1)));
        assert_eq!(cache.pictures.pop_front().unwrap(), asset);
        // Une vignette en erreur ne remet pas l'audio en attente.
        assert!(!cache.request(&asset));
        assert_eq!(cache.audio.pop_front().unwrap(), asset);
        assert_eq!(cache.pictures.len(), CAPACITY - 1);
        p.assets.push(asset.clone());
        assert!(cache.accepts(&p, &asset));
        cache.retain(|id| id != asset.id);
        assert!(!cache.accepts(&p, &asset));
        assert!(cache.request(&p.assets[0]));
        cache.reset();
        assert!(cache.audio.is_empty() && cache.pictures.is_empty());
    }
}

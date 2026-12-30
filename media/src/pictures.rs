//! Les tubes de décodage sont séquentiels. En navigation sur une seule
//! source, une seconde tête peut attendre sur son tube plein, sans tâche de
//! prélecture Rust. Les deux têtes partagent le plafond d'images du lecteur.
use super::{PictureReader, Renderer, Seek, Source, by_id, check};
use gm_core::{Format, FramePlan, Look, Project};
use std::sync::atomic::AtomicBool;

impl PictureReader {
    pub(super) fn trim(&mut self, capacity: usize) {
        while self.window.len() > capacity {
            self.window.pop_front();
        }
    }

    // Marquer à part les images réutilisables, les petits sauts en avant
    // et les recherches arrière pour lesquelles il faut rouvrir un GOP.
    fn distance(&self, source: &Source, format: Format, frame: u64, seek: Seek) -> Option<u64> {
        let stream = self.stream.as_ref()?;
        if !stream.matches(source, format) || stream.seek != Some(seek) {
            return None;
        }
        if self.window.iter().any(|(at, _)| *at == frame) {
            return Some(0);
        }
        if let Some(forward) = frame.checked_sub(stream.next) {
            return (forward <= 8).then_some(1 + forward);
        }
        let back = stream.next - frame;
        (back <= 32).then_some(10 + back)
    }

    /// Conserver l'autre tête si elle peut encore servir. La reprise ne
    /// vaut que pour la même identité de fichier, la même grille et le
    /// même type de source. Un proxy ne remplace jamais un original.
    pub(super) fn select(
        &mut self,
        spare: &mut Option<Self>,
        source: &Source,
        format: Format,
        frame: u64,
        seek: Seek,
        capacity: usize,
    ) -> usize {
        let active = self.distance(source, format, frame, seek);
        let parked = spare
            .as_ref()
            .and_then(|r| r.distance(source, format, frame, seek));
        if let Some(other) = spare.as_mut()
            && parked.is_some_and(|cost| active.is_none_or(|current| cost < current))
        {
            std::mem::swap(self, other);
        } else if active.is_none() && self.stream.is_some() {
            *spare = Some(std::mem::take(self));
        }
        // Au relâchement, libérer le décodeur du proxy avant d'ouvrir
        // l'original haute définition, et réciproquement à la pression.
        // Les deux têtes restent réutilisables dans la même qualité.
        if spare
            .as_ref()
            .is_some_and(|reader| reader.stream.as_ref().is_none_or(|s| s.seek != Some(seek)))
        {
            *spare = None;
        }
        let reserved = if let Some(other) = spare {
            other.trim(capacity / 2);
            other.window.len()
        } else {
            0
        };
        let available = capacity - reserved;
        self.trim(available);
        available
    }
}

impl Renderer {
    /// Deux surfaces BGRA8 opaques, ordonnées du fond vers l'avant, avant
    /// fusion et titrage. L'appelant applique l'opacité de la seconde couche.
    /// Un plan incompatible laisse la composition entière au chemin CPU.
    pub fn decode_pair(
        &mut self,
        project: &Project,
        plan: &FramePlan,
        cancel: &AtomicBool,
    ) -> Result<Option<[Vec<u8>; 2]>, String> {
        check(cancel)?;
        let [bottom, top] = plan.video.as_slice() else {
            return Ok(None);
        };
        if plan.output.is_some()
            || u64::from(plan.format.width) * u64::from(plan.format.height) > 3840 * 2160
            || bottom.track == top.track
            || bottom.opacity != 1.
            || !(0. < top.opacity && top.opacity <= 1.)
        {
            return Ok(None);
        }
        for layer in [bottom, top] {
            let look = layer.look;
            // Les bornes et fondus audio ne modifient pas les pixels.
            if layer.synthetic
                || look.effects.is_active()
                || look
                    != (Look {
                        effects: look.effects,
                        start: look.start,
                        end: look.end,
                        audio_in: look.audio_in,
                        audio_out: look.audio_out,
                        ..Look::default()
                    })
            {
                return Ok(None);
            }
        }
        let assets = [by_id(project, bottom.asset)?, by_id(project, top.asset)?];
        for asset in assets {
            let Some(path) = asset.path.as_deref() else {
                return Ok(None);
            };
            if asset.hdr || self.source(path, asset, &plan.format, cancel)?.has_alpha {
                return Ok(None);
            }
        }
        self.begin_pictures(plan, true)?;
        // Transférer les deux tampons au graphe sans dupliquer les images.
        // La lecture séquentielle conserve le processus de chaque piste.
        self.capacity = 0;
        for reader in self.pictures.values_mut() {
            reader.trim(0);
        }
        let mut pair = [Vec::new(), Vec::new()];
        for ((target, layer), asset) in pair.iter_mut().zip([bottom, top]).zip(assets) {
            check(cancel)?;
            *target = self
                .decode_picture(
                    asset,
                    layer.clip,
                    layer.source_frame,
                    plan.format,
                    cancel,
                    Seek::Original,
                )?
                .into_owned();
        }
        check(cancel)?;
        Ok(Some(pair))
    }

    pub(super) fn video_processes(&self) -> impl Iterator<Item = &super::Process> {
        self.pictures
            .values()
            .chain(self.spare.iter())
            .filter_map(|r| r.stream.as_ref().map(|s| &s.process))
    }
}

//! Lecture d'une plage PCM contiguë par segment de vitesse. La sélection des
//! trames reste entière, avec division euclidienne également en marche arrière.
use super::{Renderer, Stop, Stream};
use gm_core::{Asset, AssetId, AudioSpan, Format};

/// Impulsion de contrôle de 1 ms, polarités distinctes au départ de A et
/// à l'entrée de B (image 10). Même source pour le mixeur et la forme d'onde.
pub(super) fn demo_sample(id: AssetId, position: u64) -> [i16; 2] {
    let (origin, polarity) = if id.0 == 1 { (0, 1) } else { (19200, -1) };
    let t = (position % 48000 + 48000 - origin) % 48000;
    let level = if t < 48 {
        polarity * (48 - t as i16) * 20
    } else {
        0
    };
    [level; 2]
}

pub(super) struct AudioReader {
    pub(super) stream: Stream,
    pub(super) bytes: Vec<u8>,
}

impl AudioReader {
    fn first(&self) -> u64 {
        self.stream.next - (self.bytes.len() / 4) as u64
    }

    fn covers(&self, window: Window) -> bool {
        self.first() <= window.start && window.end <= self.stream.next
    }

    fn fill(&mut self, first: u64, end: u64, cancel: &dyn Stop) -> Result<(), String> {
        if first > self.stream.next {
            // De 101 à 400 %, il peut rester jusqu'à trois trames à sauter
            // entre la dernière trame du bloc et la première du suivant.
            let mut gap = [0; 12];
            let skip = (first - self.stream.next) as usize * 4;
            self.stream.process.exact(&mut gap[..skip], cancel)?;
            self.bytes.clear();
        } else {
            // Au ralenti la fin du bloc précédent peut être relue. Conserver
            // exactement les échantillons communs sans redémarrer FFmpeg.
            let offset = (first - self.first()) as usize * 4;
            self.bytes.copy_within(offset.., 0);
            self.bytes.truncate(self.bytes.len() - offset);
        }
        let kept = self.bytes.len();
        let size = (end - first) as usize * 4;
        self.bytes
            .try_reserve_exact(size - kept)
            .map_err(|_| "Mémoire PCM insuffisante.")?;
        self.bytes.resize(size, 0);
        self.stream.process.exact(&mut self.bytes[kept..], cancel)?;
        self.stream.next = end;
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Window {
    start: u64,
    end: u64,
    capacity: u64,
}

impl Window {
    /// Le contrôleur découpe le temps de sortie en blocs de 48 000 trames
    /// au plus. Une progression monotone est bornée par ses deux extrémités.
    pub(super) fn for_span(span: &AudioSpan, block: u64) -> Result<Self, String> {
        if !(-400..=400).contains(&span.rate) || span.phase >= 100 || !(1..=48_000).contains(&block)
        {
            return Err("Vitesse ou phase sonore hors limites.".into());
        }
        let n = span
            .end
            .checked_sub(span.start)
            .filter(|&n| n > 0 && n <= block)
            .ok_or("Taille de segment PCM invalide.")?;
        let delta = (i64::from(span.phase) + (n as i64 - 1) * i64::from(span.rate)).div_euclid(100);
        let last = span
            .source_sample
            .checked_add_signed(delta)
            .ok_or("Prélèvement audio hors de la source.")?;
        let start = span.source_sample.min(last);
        let end = span
            .source_sample
            .max(last)
            .checked_add(1)
            .ok_or("Fin sonore hors limites.")?;
        let capacity = 4 * (block - 1) + 1;
        if end - start > capacity {
            return Err("Fenêtre PCM hors limites.".into());
        }
        Ok(Self {
            start,
            end,
            capacity,
        })
    }

    /// for_span a vérifié la totalité de la plage et les deux vitesses
    /// extrêmes. L'index de sortie est inférieur à 48 000.
    pub(super) fn position(self, span: &AudioSpan, index: usize) -> (u64, usize) {
        if span.rate == 100 {
            return (self.start + index as u64, index);
        }
        let shift = (i32::from(span.phase) + index as i32 * span.rate).div_euclid(100);
        let offset = ((span.source_sample - self.start) as i32 + shift) as usize;
        (self.start + offset as u64, offset)
    }
}

impl Renderer {
    pub(super) fn read_pcm(
        &mut self,
        asset: &Asset,
        span: &AudioSpan,
        format: Format,
        window: Window,
        cancel: &dyn Stop,
    ) -> Result<&[[u8; 4]], String> {
        let path = asset.path.as_deref().ok_or("Fichier audio manquant.")?;
        let source = self.source(path, asset, &format, cancel)?;
        let first = if span.rate < 0 {
            // Une seule fenêtre de relecture par piste. La remplir en ordre
            // croissant, puis la parcourir à rebours, sans fichier intermédiaire.
            window.end.saturating_sub(window.capacity)
        } else {
            window.start
        };
        let previous = self
            .sounds
            .remove(&span.track)
            // Après un changement de taille de bloc, ne pas maintenir une
            // ancienne réserve supérieure à 4 × trames de sortie + 1.
            .filter(|r| {
                r.stream.matches(&source, format)
                    && r.bytes.capacity() <= (window.capacity as usize + 4) * 4
            });
        let mut reader = match previous {
            Some(r)
                if r.covers(window)
                    || (r.first() <= first
                        && r.stream.next <= window.end
                        && first.saturating_sub(r.stream.next) <= 3) =>
            {
                r
            }
            _ => AudioReader {
                stream: Stream::audio(path, &source, format, first)?,
                bytes: Vec::new(),
            },
        };
        if !reader.covers(window) {
            reader.fill(first, window.end, cancel)?;
        }
        let cached = self.sounds.entry(span.track).or_insert(reader);
        let start = (window.start - cached.first()) as usize;
        let len = (window.end - window.start) as usize;
        cached
            .bytes
            .as_chunks::<4>()
            .0
            .get(start..start + len)
            .ok_or_else(|| "Bloc PCM incomplet.".into())
    }
}

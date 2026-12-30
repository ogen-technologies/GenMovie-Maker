//! Enveloppe du média source avant gain et montage. La lecture audio commune
//! fournit des paires PCM à 48 kHz, y compris pour un mono, avec les mêmes
//! silences et la même origine vidéo que le mixeur. Aucune cadence moyenne.
use crate::process::{Stop, check};
use crate::{Renderer, Stream, cache, pcm, stamp};
use gm_core::{Asset, AssetId, Format, Project};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub const QUOTA: u64 = 64 * 1024 * 1024;
const MAX_LEAVES: u64 = 1 << 18;
const BLOCK: usize = 1 << 14;
const MAX_COLUMNS: usize = 16_384;
const ROW: usize = 8;
const PREFIX: &str = "gm-wave-v1-";

// [minimum gauche, maximum gauche, minimum droit, maximum droit]. Ne pas
// initialiser avec zéro, au risque de fausser un signal continu positif.
type Peak = [i16; 4];
const EMPTY: Peak = [i16::MAX, i16::MIN, i16::MAX, i16::MIN];

fn merge(a: Peak, b: Peak) -> Peak {
    [
        a[0].min(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].max(b[3]),
    ]
}

pub struct Waveform {
    /// Durée en trames stéréo à 48 kHz, nulle en l'absence de piste.
    pub samples: u64,
    /// Nombre de trames couvertes par une feuille, sauf la dernière.
    pub bucket_samples: u64,
    /// Vrai uniquement si les données proviennent du cache vérifié.
    pub reused: bool,
    // Première ligne de chaque niveau. L'agencement est déduit de la
    // durée vérifiée, jamais d'un nombre ou d'un décalage lus sur disque.
    offsets: Vec<usize>,
    rows: Vec<u8>,
}

impl Waveform {
    fn layout(samples: u64) -> Result<Self, String> {
        // Le contrat d'import est de 24 h, avec au plus une image d'arrondi.
        if samples > (24 * 3600 + 1) * 48_000 {
            return Err("Durée hors limites pour une forme d’onde.".into());
        }
        let bucket_samples = samples.div_ceil(MAX_LEAVES).max(64).next_power_of_two();
        let mut count = samples.div_ceil(bucket_samples) as usize;
        let mut offsets = Vec::new();
        let mut offset = 0;
        while count > 0 {
            offsets.push(offset);
            if count == 1 {
                break;
            }
            offset += count;
            count = count.div_ceil(2);
        }
        Ok(Self {
            samples,
            bucket_samples,
            reused: false,
            offsets,
            rows: Vec::new(),
        })
    }

    fn bytes(&self) -> usize {
        self.offsets.last().map_or(0, |last| (last + 1) * ROW)
    }

    fn push(&mut self, peak: Peak) {
        for value in peak {
            self.rows.extend(value.to_le_bytes());
        }
    }

    fn read(&self, index: usize) -> Peak {
        let start = index * ROW;
        std::array::from_fn(|i| {
            let at = start + i * 2;
            i16::from_le_bytes([self.rows[at], self.rows[at + 1]])
        })
    }

    fn build(
        &mut self,
        id: AssetId,
        mut stream: Option<Stream>,
        cancel: &dyn Stop,
    ) -> Result<(), String> {
        // Au plus 4 Mio de lignes et un bloc de 64 Kio. Les tailles des
        // feuilles sont des puissances de deux divisant exactement BLOCK.
        self.rows
            .try_reserve_exact(self.bytes() + cache::DIGEST)
            .map_err(|_| "Mémoire insuffisante pour la forme d’onde.")?;
        let mut block = vec![[0u8; 4]; BLOCK];
        let mut start = 0;
        while start < self.samples {
            check(cancel)?;
            let n = (self.samples - start).min(BLOCK as u64) as usize;
            let block = &mut block[..n];
            if let Some(reader) = &mut stream {
                reader.process.exact(block.as_flattened_mut(), cancel)?;
            } else {
                for (i, pair) in block.iter_mut().enumerate() {
                    let [l, r] = pcm::demo_sample(id, start + i as u64);
                    let [a, b] = l.to_le_bytes();
                    let [c, d] = r.to_le_bytes();
                    *pair = [a, b, c, d];
                }
            }
            for leaf in block.chunks(self.bucket_samples as usize) {
                let peak = leaf.iter().fold(EMPTY, |peak, &[a, b, c, d]| {
                    let l = i16::from_le_bytes([a, b]);
                    let r = i16::from_le_bytes([c, d]);
                    merge(peak, [l, l, r, r])
                });
                self.push(peak);
            }
            start += n as u64;
        }
        drop(stream);
        for level in 1..self.offsets.len() {
            let end = self.offsets[level];
            for i in (self.offsets[level - 1]..end).step_by(2) {
                if (i - self.offsets[level - 1]).is_multiple_of(8192) {
                    check(cancel)?;
                }
                // Une feuille orpheline est conservée, sans ajout de silence.
                self.push(merge(self.read(i), self.read((i + 1).min(end - 1))));
            }
        }
        check(cancel)
    }

    /// Une colonne par intervalle, dans l'ordre minG, maxG, minD, maxD.
    /// Les valeurs sont normalisées par 32768, sans gain ni saturation.
    pub fn overview(&self, columns: usize) -> Result<Vec<[f32; 4]>, String> {
        self.peaks(0, self.samples, columns)
    }

    /// Intervalle [first, end[ en trames stéréo, de 1 à 16 384 colonnes.
    /// Les deux bords sont étendus aux feuilles qui les recouvrent. Un pic
    /// de moins d'une feuille reste donc visible, même à faible résolution.
    pub fn peaks(&self, first: u64, end: u64, columns: usize) -> Result<Vec<[f32; 4]>, String> {
        if first > end || end > self.samples || !(1..=MAX_COLUMNS).contains(&columns) {
            return Err("Plage ou résolution de forme d’onde invalide.".into());
        }
        if first == end {
            return Ok(Vec::new());
        }
        let leaves = self.offsets.get(1).copied().unwrap_or(self.offsets.len());
        if self.bucket_samples == 0 || end.div_ceil(self.bucket_samples) > leaves as u64 {
            return Err("Durée de forme d’onde incohérente.".into());
        }
        let boundary =
            |n: usize| first + (u128::from(end - first) * n as u128 / columns as u128) as u64;
        Ok((0..columns)
            .map(|i| {
                let a = boundary(i);
                let b = boundary(i + 1).max(a + 1);
                let mut lo = (a / self.bucket_samples) as usize;
                let mut hi = b.div_ceil(self.bucket_samples) as usize;
                let mut peak = EMPTY;
                // Décomposer la plage en nœuds entiers. Au plus deux lectures
                // par niveau, sans approximation supplémentaire aux bords.
                for &offset in &self.offsets {
                    if lo == hi {
                        break;
                    }
                    if lo & 1 == 1 {
                        peak = merge(peak, self.read(offset + lo));
                        lo += 1;
                    }
                    if hi & 1 == 1 {
                        hi -= 1;
                        peak = merge(peak, self.read(offset + hi));
                    }
                    lo /= 2;
                    hi /= 2;
                }
                peak.map(|x| f32::from(x) / 32768.)
            })
            .collect())
    }
}

/// À appeler sur un travailleur annulable. L'indisponibilité, la saturation
/// ou l'occupation du cache ne privent jamais la session de la forme d'onde.
pub fn prepare(project: &Project, asset: &Asset, cancel: &AtomicBool) -> Result<Waveform, String> {
    let dir = cache::directory("waveforms").ok();
    with_cache(project.format, asset, dir.as_deref(), QUOTA, cancel)
}

fn with_cache(
    format: Format,
    asset: &Asset,
    directory: Option<&Path>,
    quota: u64,
    cancel: &dyn Stop,
) -> Result<Waveform, String> {
    check(cancel)?;
    format.validate()?;
    if !asset.has_audio {
        return Waveform::layout(0);
    }
    let mut wave = Waveform::layout(format.sample_at(asset.frames)?)?;
    let Some(path) = asset.path.as_deref() else {
        wave.build(asset.id, None, cancel)?;
        return Ok(wave);
    };
    let source = Renderer::new().source(path, asset, &format, cancel)?;
    let recipe = serde_json::to_vec(&(
        source.stamp,
        &source.fingerprint,
        source.video,
        source.audio,
        source.audio_origin,
        format.fps,
        format.audio_hz,
        wave.samples,
        wave.bucket_samples,
    ))
    .map_err(|e| e.to_string())?;
    let key = format!("{PREFIX}{:x}", Sha256::digest(recipe));
    let len = wave.bytes() + cache::DIGEST;
    let mut vacant = None;
    if let Some(dir) = directory
        && dir.symlink_metadata().is_ok_and(|m| m.is_dir())
    {
        for variant in 0..4 {
            check(cancel)?;
            let file = dir.join(format!("{key}-{variant}.gmw"));
            match file.symlink_metadata() {
                Ok(m) if m.is_file() && m.len() == len as u64 => {
                    if let Ok(rows) = cache::read(&file, &key, len..=len, cancel) {
                        wave.rows = rows;
                        wave.reused = true;
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    vacant.get_or_insert(file);
                }
                _ => {}
            }
        }
    } else if let Some(dir) = directory {
        vacant = Some(dir.join(format!("{key}-0.gmw")));
    }
    check(cancel)?;
    if !wave.reused {
        let stream = Stream::audio(path, &source, format, 0)?;
        wave.build(asset.id, Some(stream), cancel)?;
    }
    if stamp(path)? != source.stamp {
        return Err("L’original a changé pendant le calcul de la forme d’onde.".into());
    }
    if !wave.reused
        && let Some(file) = vacant
    {
        // Les erreurs de cache sont récupérables. Ne jamais écraser de
        // dérivé corrompu ni un autre fichier placé dans le même dossier.
        let _ = persist(&file, &key, &mut wave.rows, quota, cancel);
    }
    check(cancel)?;
    Ok(wave)
}

fn persist(
    file: &Path,
    key: &str,
    rows: &mut Vec<u8>,
    quota: u64,
    cancel: &dyn Stop,
) -> Result<(), String> {
    let dir = file.parent().ok_or("Emplacement du cache absent.")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let _guard = cache::lock(dir, "Cache des formes d’onde occupé.")?;
    let mut available = quota;
    // Les versions antérieures pouvaient consacrer 64 Mio de plus aux
    // proxies. Ne pas dépasser le budget total après une mise à niveau.
    let proxies = dir.with_file_name("proxies");
    if proxies.try_exists().map_err(|e| e.to_string())? {
        available = available.min(cache::remaining(
            &proxies,
            crate::proxy::QUOTA_BYTES + QUOTA,
            cancel,
        )?);
    }
    if cache::remaining(dir, available, cancel)? < (rows.len() + cache::DIGEST) as u64 {
        return Err("Quota des formes d’onde atteint.".into());
    }
    let sum = cache::checksum(key, rows, cancel)?;
    let len = rows.len();
    rows.extend(sum);
    let result = check(cancel).and_then(|_| crate::delivery::publish_record(file, rows));
    rows.truncate(len);
    result
}

#[cfg(test)]
mod tests;

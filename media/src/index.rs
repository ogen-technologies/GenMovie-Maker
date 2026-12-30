//! Index des images décodées par ffprobe en ordre de présentation.
//! Le temps de recherche est relatif au début du flux vidéo. Les PTS et les
//! ancres restent dans la base de temps d'origine, y compris avant zéro.
use crate::cache;
use crate::probe::{Source, Stamp, stamp};
use crate::process::{Process, Stop, check, local_input};
use gm_core::Format;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

pub const QUOTA: u64 = 128 * 1024 * 1024;
const MAX_FILE: usize = 64 * 1024 * 1024;
const FOOTER: usize = 1024;
const PREFIX: &str = "gm-pts-v1-";
const MAX_LINE: usize = 2048;

// Une seule représentation en mémoire et sur disque. Chiffres little endian,
// sans structure native ni alignement imposé au lecteur.
const ROW: usize = 20;
type Row = [u8; ROW];

#[derive(Serialize)]
pub struct Index {
    pub frames: u64,
    pub duration_ts: u64,
    pub time_base: [u32; 2],
    pub origin_pts: i64,
    /// Origine de la vidéo sur l'horloge audio à 48 kHz.
    pub audio_origin: i64,
    /// Rotation déclarée par ffprobe en degrés, sans changer le sens du signe.
    pub rotation: i32,
    pub width: u32,
    pub height: u32,
    pub stream: u64,
    pub reused: bool,
    #[serde(skip)]
    rows: Vec<u8>,
    #[serde(skip)]
    path: PathBuf,
    #[serde(skip)]
    original: Stamp,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct Hit {
    pub pts: i64,
    /// Indice à partir de zéro, après remise en ordre par le décodeur.
    pub index: u64,
    /// Nombre d'autres images présentant le même PTS. La dernière l'emporte.
    pub duplicates: u64,
    /// Maintien de l'image après sa durée déclarée et avant le PTS suivant.
    pub gap: bool,
    pub anchor_index: u64,
    pub anchor_pts: i64,
    pub time_base: [u32; 2],
    pub origin_pts: i64,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Stream {
    stream: u64,
    width: u32,
    height: u32,
    time_base: [u32; 2],
    rotation: i32,
    origin: i64,
    duration: Option<u64>,
}

#[derive(Clone, Copy)]
struct Entry {
    pts: i64,
    duration: u64,
    anchor: u32,
}

impl Entry {
    fn decode(row: &Row) -> Self {
        Self {
            pts: i64::from_le_bytes(std::array::from_fn(|i| row[i])),
            duration: u64::from_le_bytes(std::array::from_fn(|i| row[8 + i])),
            anchor: u32::from_le_bytes(std::array::from_fn(|i| row[16 + i])),
        }
    }

    fn append(self, bytes: &mut Vec<u8>) {
        bytes.extend(self.pts.to_le_bytes());
        bytes.extend(self.duration.to_le_bytes());
        bytes.extend(self.anchor.to_le_bytes());
    }
}

impl Index {
    /// Dernière image présentée à l'instant demandé, sans arrondi intermédiaire.
    /// La fin du flux est exclue. Les PTS dupliqués restent en ordre stable.
    pub fn at(&self, frame: u64, fps: [u32; 2]) -> Result<Hit, String> {
        if stamp(&self.path)? != self.original {
            return Err("Média modifié, reconstruire son index de présentation.".into());
        }
        let [n, d] = fps;
        let [a, b] = self.time_base;
        if fps.contains(&0) || self.time_base.contains(&0) {
            return Err("Cadence ou base de temps nulle.".into());
        }
        // Le numérateur tient sur 64 + 32 + 32 bits. Le plancher en ticks
        // donne exactement le même ordre qu'une comparaison rationnelle.
        let ticks =
            u128::from(frame) * u128::from(d) * u128::from(b) / (u128::from(n) * u128::from(a));
        if ticks >= u128::from(self.duration_ts) {
            return Err("Instant hors de la durée vidéo.".into());
        }
        let at = i128::from(self.origin_pts) + ticks as i128;
        let rows = self.rows.as_chunks::<ROW>().0;
        let upper = rows.partition_point(|r| i128::from(Entry::decode(r).pts) <= at);
        let index = upper
            .checked_sub(1)
            .ok_or("Lacune avant le premier PTS vidéo.")?;
        let e = Entry::decode(&rows[index]);
        let first = rows[..index].partition_point(|r| Entry::decode(r).pts < e.pts);
        let anchor = rows.get(e.anchor as usize).ok_or("Ancre vidéo absente.")?;
        Ok(Hit {
            pts: e.pts,
            index: index as u64,
            duplicates: (index - first) as u64,
            gap: e.duration != 0 && at >= i128::from(e.pts) + i128::from(e.duration),
            anchor_index: e.anchor.into(),
            anchor_pts: Entry::decode(anchor).pts,
            time_base: self.time_base,
            origin_pts: self.origin_pts,
        })
    }

    fn checked(
        path: &Path,
        source: &Source,
        stream: Stream,
        bytes: Vec<u8>,
        reused: bool,
        cancel: &dyn Stop,
    ) -> Result<Self, String> {
        let [a, b] = stream.time_base;
        if a == 0
            || b == 0
            || stream.origin != source.video_pts
            || stream.stream != source.video
            || !(1..=8192).contains(&stream.width)
            || !(1..=8192).contains(&stream.height)
            || stream.width * stream.height > 35_389_440
            || !(-360..=360).contains(&stream.rotation)
            || (i128::from(stream.origin) * i128::from(a) * 48_000).div_euclid(i128::from(b))
                != i128::from(source.audio_origin)
        {
            return Err("Caractéristiques du flux vidéo incohérentes.".into());
        }
        let (rows, extra) = bytes.as_chunks::<ROW>();
        if rows.is_empty() || !extra.is_empty() {
            return Err("Aucune image complète dans l’index vidéo.".into());
        }
        let mut last = Entry::decode(&rows[0]);
        for (i, row) in rows.iter().enumerate() {
            if i.is_multiple_of(4096) {
                check(cancel)?;
            }
            let e = Entry::decode(row);
            if e.pts == i64::MIN
                || e.pts < last.pts
                || e.anchor as usize > i
                || (e.anchor as usize != i && e.anchor != last.anchor)
            {
                return Err("PTS désordonné ou ancre de décodage invalide.".into());
            }
            last = e;
        }
        let tail = i128::from(last.pts) - i128::from(stream.origin);
        // Certains conteneurs, dont Matroska, omettent duration_ts. La durée
        // du dernier échantillon vidéo évite de reprendre celle d'un son plus long.
        let duration_ts = match stream.duration.filter(|&d| d > 0) {
            Some(d) => d,
            None if last.duration > 0 => u64::try_from(tail + i128::from(last.duration))
                .map_err(|_| "Durée finale vidéo invalide.")?,
            _ => return Err("Durée de la dernière image vidéo inconnue.".into()),
        };
        if duration_ts == 0
            || tail < 0
            || tail >= i128::from(duration_ts)
            || u128::from(duration_ts) * u128::from(a) > 86_400 * u128::from(b)
        {
            return Err("Durée vidéo hors limites ou dernier PTS incohérent.".into());
        }
        if stamp(path)? != source.stamp {
            return Err("Le média a changé pendant l’indexation.".into());
        }
        Ok(Self {
            frames: rows.len() as u64,
            duration_ts,
            time_base: stream.time_base,
            origin_pts: stream.origin,
            audio_origin: source.audio_origin,
            rotation: stream.rotation,
            width: stream.width,
            height: stream.height,
            stream: stream.stream,
            reused,
            rows: bytes,
            path: path.to_owned(),
            original: source.stamp,
        })
    }
}

/// Prépare un index sous un dossier de cache dédié. Le projet et l'original
/// restent inchangés. Un candidat corrompu ne remplace jamais une sortie.
pub fn prepare(path: &Path, directory: &Path, cancel: &AtomicBool) -> Result<Index, String> {
    with_quota(path, directory, cancel, QUOTA).map_err(|e| {
        if cancel.load(Ordering::Acquire) {
            "Indexation annulée.".into()
        } else {
            e
        }
    })
}

pub fn directory() -> Result<PathBuf, String> {
    cache::directory("index")
}

// Une recherche ne lance jamais une indexation. Si le cache est absent,
// trop volumineux, incomplet ou modifié, le lecteur garde sa recherche usuelle.
// Au plus 16 Mio par lecteur, partagés entre toutes les pistes.
#[derive(Default)]
pub(super) struct Anchors {
    pub(super) root: Option<PathBuf>,
    entries: std::collections::VecDeque<Index>,
}
impl Anchors {
    const LIMIT: usize = 16 * 1024 * 1024;
    fn find(&mut self, path: &Path, source: &Source, cancel: &dyn Stop) -> Option<&Index> {
        let digest = source.fingerprint.as_ref()?;
        if let Some(i) = self.entries.iter().position(|ix| {
            ix.original == source.stamp && ix.path == path && ix.stream == source.video
        }) {
            let found = self.entries.remove(i)?;
            self.entries.push_front(found);
            return self.entries.front();
        }
        let root = self
            .root
            .as_deref()
            .map(Path::to_owned)
            .or_else(|| directory().ok())?;
        if !root.is_dir() {
            return None;
        }
        let key = format!("{PREFIX}{digest}-{}", source.video);
        for suffix in 0..=8 {
            check(cancel).ok()?;
            let file = root.join(format!("{key}-{suffix}.gmi"));
            let Ok(meta) = file.symlink_metadata() else {
                continue;
            };
            if !meta.is_file() || meta.len() > Self::LIMIT as u64 {
                continue;
            }
            // Libérer les plus anciens avant de lire l’index suivant.
            while self.entries.len() >= 16
                || self
                    .entries
                    .iter()
                    .map(|ix| ix.rows.capacity())
                    .sum::<usize>()
                    + meta.len() as usize
                    > Self::LIMIT
            {
                self.entries.pop_back()?;
            }
            if let Ok((info, rows)) = read_cache(&file, &key, cancel, meta.len() as usize)
                && let Ok(ix) = Index::checked(path, source, info, rows, true, cancel)
            {
                self.entries.push_front(ix);
                return self.entries.front();
            }
        }
        None
    }
    pub(super) fn seek_us(
        &mut self,
        path: &Path,
        source: &Source,
        frame: u64,
        fps: [u32; 2],
        cancel: &dyn Stop,
    ) -> Option<u64> {
        if source.coarse_cfr || u128::from(frame) * u128::from(fps[1]) < 4 * u128::from(fps[0]) {
            return None;
        }
        let ix = self.find(path, source, cancel)?;
        let hit = ix.at(frame, fps).ok()?;
        let [a, b] = hit.time_base;
        let delta = i128::from(hit.anchor_pts) - i128::from(hit.origin_pts);
        // Une milliseconde de garde pour les arrondis du démultiplexeur.
        let us = delta * i128::from(a) * 1_000_000 / i128::from(b);
        u64::try_from(us).ok().map(|n| n.saturating_sub(1000))
    }
}

fn with_quota(
    path: &Path,
    directory: &Path,
    cancel: &AtomicBool,
    quota: u64,
) -> Result<Index, String> {
    check(cancel)?;
    // Inspecter et hacher le fichier local, sans conversion de couleur.
    let source = Source::read(path, &Format::default(), true, true, cancel)?;
    let digest = source
        .fingerprint
        .as_deref()
        .ok_or("Empreinte de l’original absente.")?;
    let key = format!("{PREFIX}{digest}-{}", source.video);
    fs::create_dir_all(directory).map_err(io_error)?;
    let _guard = cache::lock(directory, "Une indexation est déjà en cours dans ce cache.")?;
    let budget = cache::remaining(directory, quota, cancel)?;

    let mut vacant = None;
    for suffix in 0..=8 {
        check(cancel)?;
        let dest = directory.join(format!("{key}-{suffix}.gmi"));
        match dest.symlink_metadata() {
            Ok(m) if m.is_file() && m.len() <= MAX_FILE as u64 => {
                if let Ok((info, rows)) = read_cache(&dest, &key, cancel, MAX_FILE)
                    && let Ok(index) = Index::checked(path, &source, info, rows, true, cancel)
                {
                    return Ok(index);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                vacant.get_or_insert(dest);
            }
            _ => {}
        }
    }
    let dest = vacant.ok_or("Trop d’index illisibles pour cette source.")?;
    let limit = budget.min(MAX_FILE as u64) as usize;
    if limit < FOOTER + ROW {
        return Err("Quota du cache d’index atteint.".into());
    }
    let (info, rows) = scan(path, &source, limit - FOOTER, cancel)?;
    let mut index = Index::checked(path, &source, info, rows, false, cancel)?;
    let len = index.rows.len();
    let trailer = serde_json::to_vec(&info).map_err(|e| e.to_string())?;
    if trailer.len() + 34 > FOOTER {
        return Err("En-tête d’index trop volumineux.".into());
    }
    index.rows.extend_from_slice(&trailer);
    index.rows.extend((trailer.len() as u16).to_le_bytes());
    let sum = cache::checksum(&key, &index.rows, cancel)?;
    index.rows.extend(sum);
    check(cancel)?;
    if stamp(path)? != source.stamp {
        return Err("L’original a changé avant publication de l’index.".into());
    }
    crate::delivery::publish_record(&dest, &index.rows)?;
    index.rows.truncate(len);
    Ok(index)
}

fn io_error(e: io::Error) -> String {
    format!("Accès au cache d’index · {e}")
}

fn read_cache(
    file: &Path,
    key: &str,
    cancel: &dyn Stop,
    limit: usize,
) -> Result<(Stream, Vec<u8>), String> {
    let mut bytes = cache::read(file, key, ROW + 34..=limit.min(MAX_FILE), cancel)?;
    let (payload, size) = bytes.split_last_chunk::<2>().ok_or("Index tronqué.")?;
    let size = usize::from(u16::from_le_bytes(*size));
    if size + 34 > FOOTER || size > payload.len() {
        return Err("En-tête d’index invalide.".into());
    }
    let len = payload.len() - size;
    let info = serde_json::from_slice(&payload[len..]).map_err(|e| e.to_string())?;
    bytes.truncate(len);
    Ok((info, bytes))
}

fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    line.split('|').find_map(|s| {
        let (key, value) = s.split_once('=')?;
        (key.rsplit(':').next() == Some(name) && value != "N/A").then_some(value)
    })
}

fn number<T: std::str::FromStr>(line: &str, name: &str) -> Result<T, String> {
    field(line, name)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("Champ {name} absent ou illisible dans l’index vidéo."))
}

fn stream_info(line: &str) -> Result<Stream, String> {
    let (a, b) = field(line, "time_base")
        .and_then(|s| s.split_once('/'))
        .ok_or("Base de temps absente.")?;
    let time_base = [
        a.parse().map_err(|_| "Base temporelle invalide.")?,
        b.parse().map_err(|_| "Base temporelle invalide.")?,
    ];
    Ok(Stream {
        stream: number(line, "index")?,
        width: number(line, "width")?,
        height: number(line, "height")?,
        origin: field(line, "start_pts")
            .unwrap_or("0")
            .parse()
            .map_err(|_| "Origine vidéo invalide.")?,
        duration: field(line, "duration_ts")
            .map(str::parse)
            .transpose()
            .map_err(|_| "Durée vidéo invalide.")?,
        time_base,
        rotation: field(line, "rotation")
            .or_else(|| field(line, "rotate"))
            .unwrap_or("0")
            .parse()
            .map_err(|_| "Rotation vidéo illisible.")?,
    })
}

#[derive(Default)]
struct Scanner {
    data: Vec<u8>,
    last: Option<Entry>,
    info: Option<Stream>,
}

impl Scanner {
    fn push(&mut self, line: &[u8], limit: usize) -> Result<(), String> {
        let line = std::str::from_utf8(line)
            .map_err(|_| "Réponse ffprobe illisible.")?
            .trim();
        // MPEG-TS répète le descriptif du flux dans chaque programme.
        // Lire uniquement l'unique flux de premier niveau choisi par la sonde.
        if line.is_empty() || line.starts_with("program|") || line.starts_with("stream_group|") {
            return Ok(());
        }
        if line.starts_with("stream|") && self.info.is_none() {
            self.info = Some(stream_info(line)?);
            return Ok(());
        }
        if !line.starts_with("frame|") || self.info.is_some() {
            return Err("Ordre des données ffprobe inattendu.".into());
        }
        if self.data.len() + ROW > limit {
            return Err("Trop d’images pour le quota d’index disponible.".into());
        }
        let pts = number(line, "pts")?;
        let key = match field(line, "key_frame") {
            Some("0") => false,
            Some("1") => true,
            _ => return Err("Indicateur d’image clé absent ou invalide.".into()),
        };
        let duration = field(line, "duration")
            .or_else(|| field(line, "pkt_duration"))
            .unwrap_or("0")
            .parse()
            .map_err(|_| "Durée d’image vidéo invalide.")?;
        let index = (self.data.len() / ROW) as u32;
        // Ne pas substituer de best_effort_timestamp à un PTS perdu. Pour
        // plusieurs images de même date, décoder depuis le début de la série.
        let anchor = match self.last {
            Some(prev) if prev.pts > pts => return Err("PTS vidéo décroissants.".into()),
            Some(prev) if !key || prev.pts == pts => prev.anchor,
            None if !key => return Err("Début de vidéo sans image clé décodable.".into()),
            _ => index,
        };
        if self.data.len() + ROW + FOOTER > self.data.capacity() {
            let more = (limit - self.data.len()).min(self.data.len().max(64 * 1024));
            self.data
                .try_reserve_exact(more + FOOTER)
                .map_err(|_| "Mémoire insuffisante pour l’index.")?;
        }
        let entry = Entry {
            pts,
            duration,
            anchor,
        };
        entry.append(&mut self.data);
        self.last = Some(entry);
        Ok(())
    }
}

fn scan(
    path: &Path,
    source: &Source,
    limit: usize,
    cancel: &AtomicBool,
) -> Result<(Stream, Vec<u8>), String> {
    check(cancel)?;
    let mut cmd = Command::new("ffprobe");
    cmd.args([
        "-v", "error", "-max_alloc", "268435456", "-threads", "2",
        "-select_streams", &source.video.to_string(), "-show_frames", "-show_streams",
        "-show_entries",
        "frame=key_frame,pts,duration,pkt_duration:frame_side_data=:stream=index,width,height,time_base,start_pts,duration_ts:stream_disposition=:stream_side_data=rotation:stream_tags=rotate",
        "-of", "compact=p=1:nk=0",
    ]);
    local_input(&mut cmd, source.reopen(path)?);
    let mut process = Process::reader(&mut cmd, "Indexation vidéo")?;
    let mut scanner = Scanner::default();
    let mut chunk = [0; 16 * 1024];
    let mut line = Vec::with_capacity(MAX_LINE);
    let mut remaining = (limit / ROW) * 128 + 4096;
    loop {
        let n = process.read(&mut chunk, cancel)?;
        if n == 0 {
            break;
        }
        remaining = remaining
            .checked_sub(n)
            .ok_or("Réponse ffprobe trop volumineuse.")?;
        for part in chunk[..n].split_inclusive(|&b| b == b'\n') {
            if line.len() + part.len() > MAX_LINE {
                return Err("Ligne d’index vidéo trop longue.".into());
            }
            line.extend_from_slice(part);
            if line.last() == Some(&b'\n') {
                scanner.push(&line, limit)?;
                line.clear();
            }
        }
    }
    process.finish(cancel)?;
    if !line.is_empty() {
        scanner.push(&line, limit)?;
    }
    Ok((
        scanner.info.ok_or("Flux vidéo non décrit par ffprobe.")?,
        scanner.data,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{process::RUNNING, tests::Temp};

    type Test = Result<(), String>;

    fn fixture(directory: &Temp) -> PathBuf {
        let path = directory.0.join("-- mire VFR 'é ;.mkv");
        let status = crate::process::ffmpeg()
            .args([
                "-n",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=128x72:rate=25:d=0.36",
                "-vf",
                "select='not(eq(mod(n,3),1))',setpts=PTS+50",
                "-fps_mode",
                "passthrough",
                "-c:v",
                "ffv1",
                "-g",
                "3",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        path
    }

    #[test]
    fn vfr_uses_absolute_pts_distinct_anchors_and_verified_cache() -> Test {
        let (source, cache) = (Temp::new(), Temp::new());
        let path = fixture(&source);
        let index = prepare(&path, &cache.0, &RUNNING)?;
        assert!(!index.reused);
        assert_eq!((index.frames, index.width, index.height), (6, 128, 72));
        assert_eq!((index.time_base, index.duration_ts), ([1, 1000], 360));
        assert_eq!((index.origin_pts, index.audio_origin), (2000, 96000));
        let json = serde_json::to_value(&index).unwrap();
        assert!(json.get("rows").is_none() && json.get("path").is_none());
        let again = prepare(&path, &cache.0, &RUNNING)?;
        assert!(again.reused);
        for (frame, i) in [0, 0, 1, 2, 2, 3, 4, 4, 5].into_iter().enumerate().rev() {
            let item = index.at(frame as u64, [25, 1])?;
            assert_eq!(item, again.at(frame as u64, [25, 1])?);
            assert_eq!(item.index, i);
            assert_eq!(item.pts, [2000, 2080, 2120, 2200, 2240, 2320][i as usize]);
            assert_eq!(item.gap, frame % 3 == 1);
            assert_eq!(
                (item.anchor_index, item.anchor_pts),
                if i < 3 { (0, 2000) } else { (3, 2200) }
            );
        }
        assert_eq!(index.at(2, [30000, 1001])?.index, 0);
        assert_eq!(index.at(3, [30000, 1001])?.index, 1);
        assert!(index.at(9, [25, 1]).is_err());
        assert!(index.at(0, [25, 0]).is_err());
        assert!(index.at(u64::MAX, [1, u32::MAX]).is_err());
        assert_eq!(fs::read_dir(&cache.0).unwrap().count(), 1);
        Ok(())
    }

    #[test]
    fn replacing_the_file_changes_the_cache_key_and_preserves_rotation_and_b_frame_dates() -> Test {
        let (source, cache) = (Temp::new(), Temp::new());
        let path = fixture(&source);
        let first = prepare(&path, &cache.0, &RUNNING)?;
        let raw = source.0.join("source.mp4");
        let rotated = source.0.join("rotation.mp4");
        assert!(
            crate::process::ffmpeg()
                .args([
                    "-n",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=128x72:rate=30000/1001",
                    "-frames:v",
                    "12",
                    "-c:v",
                    "libx264",
                    "-bf",
                    "2",
                    "-g",
                    "6",
                    "-video_track_timescale",
                    "30000",
                ])
                .arg(&raw)
                .status()
                .unwrap()
                .success()
        );
        assert!(
            crate::process::ffmpeg()
                .args(["-n", "-display_rotation", "90", "-i"])
                .arg(&raw)
                .args(["-c", "copy"])
                .arg(&rotated)
                .status()
                .unwrap()
                .success()
        );
        fs::rename(rotated, &path).unwrap();
        assert!(first.at(2, [25, 1]).is_err());
        let next = prepare(&path, &cache.0, &RUNNING)?;
        assert!(!next.reused);
        let (_, size) = crate::probe_with_size(&path, &Format::default(), false, &RUNNING)
            .map_err(String::from)?;
        assert_eq!(size, Some([72, 128]));
        assert_eq!(
            (next.frames, next.rotation, next.time_base),
            (12, 90, [1, 30000])
        );
        for i in 0..12 {
            let hit = next.at(i, [30000, 1001])?;
            assert_eq!(hit.index, i);
            assert_eq!(hit.pts, i as i64 * 1001);
            assert_eq!(hit.anchor_index, if i < 6 { 0 } else { 6 });
        }
        assert!(next.at(12, [30000, 1001]).is_err());
        Ok(())
    }

    #[test]
    fn corrupt_cache_is_bypassed_without_overwrite_and_offline_source_is_refused() -> Test {
        let (source, cache) = (Temp::new(), Temp::new());
        let path = fixture(&source);
        let first = prepare(&path, &cache.0, &RUNNING)?;
        let file = fs::read_dir(&cache.0)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let mut bytes = fs::read(&file).unwrap();
        bytes[ROW] ^= 0x20;
        fs::write(&file, &bytes).unwrap();
        let repair = prepare(&path, &cache.0, &RUNNING)?;
        assert!(!repair.reused);
        assert_eq!(first.at(2, [25, 1])?, repair.at(2, [25, 1])?);
        assert_eq!(fs::read(&file).unwrap(), bytes);
        assert!(prepare(&path, &cache.0, &RUNNING)?.reused);
        assert_eq!(fs::read_dir(&cache.0).unwrap().count(), 2);
        fs::write(&path, b"modifie").unwrap();
        assert!(first.at(0, [25, 1]).is_err());
        assert!(prepare(&path, &cache.0, &RUNNING).is_err());
        fs::remove_file(&path).unwrap();
        assert!(repair.at(0, [25, 1]).is_err());
        assert!(prepare(&path, &cache.0, &RUNNING).is_err());
        Ok(())
    }

    #[test]
    fn budget_includes_other_records_and_does_not_leave_partial_files() -> Test {
        let (source, cache) = (Temp::new(), Temp::new());
        let path = fixture(&source);
        let cancelled = AtomicBool::new(true);
        assert!(
            prepare(&path, &cache.0, &cancelled)
                .err()
                .unwrap()
                .contains("annulée")
        );
        assert!(with_quota(&path, &cache.0, &RUNNING, (FOOTER + 5 * ROW) as u64).is_err());
        assert_eq!(fs::read_dir(&cache.0).unwrap().count(), 0);
        let other = cache.0.join("autre.gmi");
        fs::write(&other, [0; 128]).unwrap();
        let needed = (FOOTER + 6 * ROW) as u64;
        assert!(with_quota(&path, &cache.0, &RUNNING, needed).is_err());
        let lock = fs::File::open(&cache.0).unwrap();
        lock.try_lock().unwrap();
        assert!(prepare(&path, &cache.0, &RUNNING).is_err());
        lock.unlock().unwrap();
        assert_eq!(fs::read_dir(&cache.0).unwrap().count(), 1);
        assert_eq!(
            with_quota(&path, &cache.0, &RUNNING, needed + 128)?.frames,
            6
        );
        assert_eq!(fs::read(&other).unwrap(), [0; 128]);
        Ok(())
    }

    #[test]
    fn duplicates_negative_origin_and_ambiguous_timestamps() -> Test {
        let mut scanner = Scanner::default();
        for bad in [
            "frame|key_frame=0|pts=-7",
            "frame|key_frame=1|pts=N/A",
            "frame|key_frame=1|best_effort_timestamp=0",
            "frame|key_frame=1|pts=0|duration=-1",
            "frame|key_frame=5|pts=0",
        ] {
            assert!(scanner.push(bad.as_bytes(), MAX_FILE).is_err());
        }
        scanner.push(b"frame|key_frame=1|pts=-7|duration=3", MAX_FILE)?;
        scanner.push(b"frame|key_frame=0|pts=-4|duration=2", MAX_FILE)?;
        scanner.push(b"frame|key_frame=1|pts=-4|duration=2", MAX_FILE)?;
        scanner.push(b"program|stream|index=2|width=400|height=100", MAX_FILE)?;
        assert!(scanner.info.is_none());
        assert!(
            scanner
                .push(b"frame|key_frame=0|pts=-6|duration=2", MAX_FILE)
                .is_err()
        );
        let dir = Temp::new();
        let path = dir.0.join("original");
        fs::write(&path, b"stub").unwrap();
        let meta = stream_info(
            "stream|index=2|width=400|height=100|time_base=1/25|start_pts=-7|duration_ts=5|side_datum/display_matrix:rotation=-90",
        )?;
        let source = Source {
            display_size: None,
            anamorphic: false,
            stamp: stamp(&path)?,
            fingerprint: None,
            video: 2,
            audio: None,
            frames: 5,
            video_pts: -7,
            audio_origin: -13440,
            hdr: false,
            has_alpha: false,
            coarse_cfr: false,
            short_preroll: false,
            color: crate::probe::Color::read(
                &serde_json::json!({"pix_fmt":"rgb24"}),
                400,
                100,
                -90,
            )?,
        };
        let idx = Index::checked(&path, &source, meta, scanner.data.clone(), false, &RUNNING)?;
        assert_eq!(idx.rotation, -90);
        let hit = idx.at(3, [25, 1])?;
        assert_eq!(
            (hit.index, hit.pts, hit.duplicates, hit.anchor_pts),
            (2, -4, 1, -7)
        );
        assert!(idx.at(5, [25, 1]).is_err());
        scanner.data[16] = 4;
        assert!(Index::checked(&path, &source, meta, scanner.data, true, &RUNNING).is_err());
        Ok(())
    }
}

//! Le poids des images en débit variable dépend de leur contenu. Seule
//! une borne basse indépendante du taux de compression bloque un travail.
use super::{File, Format, OpenOptions, OpenOptionsExt, Path, Profile, Project, Range};
use std::mem::MaybeUninit;
use std::os::fd::AsRawFd;

/// Mesure ponctuelle, sans réservation. Toutes les valeurs sont en octets.
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceReport {
    pub available_bytes: u64,
    pub minimum_bytes: u64,
    pub estimated_bytes: u64,
    pub warning: bool,
}

fn available(file: &File) -> Result<u64, String> {
    let mut buffer = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: ce fil garde le fichier emprunté et la zone de sortie vivants
    // pendant l'appel synchrone. La libc ne conserve ni pointeur ni fd et
    // initialise la structure en cas de succès seulement.
    let volume = unsafe {
        if libc::fstatvfs(file.as_raw_fd(), buffer.as_mut_ptr()) != 0 {
            return Err(format!(
                "Espace libre du volume de sortie inaccessible · {}",
                std::io::Error::last_os_error()
            ));
        }
        buffer.assume_init()
    };
    if volume.f_flag & libc::ST_RDONLY != 0 {
        return Err("Le volume de sortie est en lecture seule.".into());
    }
    // Les blocs réservés à l'administrateur ne sont pas utilisables ici.
    let block = match volume.f_frsize {
        0 => volume.f_bsize,
        size => size,
    };
    if block == 0 {
        return Err("Taille de bloc du volume de sortie inconnue.".into());
    }
    u64::try_from(u128::from(volume.f_bavail) * u128::from(block))
        .map_err(|_| "Capacité du volume de sortie hors limites.".into())
}

impl SpaceReport {
    fn measure(
        target: Format,
        range: Range<u64>,
        profile: Profile,
        available_bytes: u64,
    ) -> Result<Self, String> {
        target.validate()?;
        if range.is_empty() || range.end > target.frames {
            return Err("Plage d’export invalide.".into());
        }
        let count = u128::from(range.end - range.start);
        let pcm = u128::from(target.sample_at(range.end)? - target.sample_at(range.start)?);
        let pixels = count * u128::from(target.width) * u128::from(target.height);
        // Chaque image doit donner un paquet non vide. Le PCM stéréo 16 bits
        // ajoute exactement quatre octets par trame, même dans le silence.
        let floor = count
            + if profile == Profile::Reference {
                pcm * 4
            } else {
                0
            };

        // Hypothèses de dimensionnement, sans promesse de débit. FFV1 à
        // 8 bits/pixel, AVC à 0,20 et VP9 à 0,12. Reprendre les débits audio
        // de Profile::options et compter 2 % + 4 Kio pour le conteneur.
        let compressed = |bps: u128| (pcm * bps).div_ceil(8 * u128::from(target.audio_hz));
        let payload = match profile {
            Profile::Reference => pixels + pcm * 4,
            Profile::Mp4 => pixels.div_ceil(40) + compressed(192_000),
            Profile::WebM => (pixels * 3).div_ceil(200) + compressed(160_000),
            Profile::Proxy(_) => pixels.div_ceil(40),
        };
        let estimate = (payload.max(floor) * 102).div_ceil(100) + 4096;
        let report = Self {
            available_bytes,
            minimum_bytes: u64::try_from(floor).map_err(|_| "Sortie trop volumineuse.")?,
            // Une estimation extrême ne doit pas introduire un refus si le
            // minimum reste représentable et tient sur le volume.
            estimated_bytes: u64::try_from(estimate).unwrap_or(u64::MAX),
            warning: estimate > u128::from(available_bytes),
        };
        report.require(available_bytes)?;
        Ok(report)
    }

    fn require(self, bytes: u64) -> Result<(), String> {
        if bytes < self.minimum_bytes {
            return Err(format!(
                "Espace insuffisant · {bytes} octets libres, au moins {} requis. Libérez de l’espace ou changez de volume.",
                self.minimum_bytes
            ));
        }
        Ok(())
    }

    /// La destination peut avoir changé de volume pendant la sonde. Lire
    /// cette fois le descripteur réservé qui sera transmis à FFmpeg.
    pub(super) fn check_file(self, file: &File) -> Result<(), String> {
        self.require(available(file)?)
    }
}

pub(super) fn inspect(
    project: &Project,
    path: &Path,
    range: Range<u64>,
    profile: Profile,
) -> Result<SpaceReport, String> {
    super::ensure_new(path)?;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Un dossier de dépôt peut autoriser l'écriture sans autoriser la liste.
    let folder = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
        .open(dir)
        .map_err(|e| format!("Dossier de sortie inaccessible · {e}"))?;
    // SAFETY: nom constant NUL-terminé, descripteur du dossier tenu par
    // ce fil jusqu'au retour. Aucun emprunt ne survit à la vérification.
    let access = unsafe {
        libc::faccessat(
            folder.as_raw_fd(),
            c".".as_ptr(),
            libc::W_OK | libc::X_OK,
            libc::AT_EACCESS,
        )
    };
    if access != 0 {
        return Err(format!(
            "Choisir un dossier de sortie accessible en écriture · {}",
            std::io::Error::last_os_error()
        ));
    }
    SpaceReport::measure(project.output_format(), range, profile, available(&folder)?)
}

/// Contrôle rapide à refaire sur le travailleur qui enregistre la file.
/// Ne lit aucun média et ne crée aucun fichier.
pub fn check_output_space(
    project: &Project,
    path: &Path,
    range: Range<u64>,
) -> Result<SpaceReport, String> {
    inspect(project, path, range, Profile::for_path(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Temp;
    use std::ffi::OsStr;
    use std::fs;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::symlink;

    #[test]
    fn shortage_blocks_only_below_the_floor_and_uses_absolute_pcm_bounds() {
        let target = Format {
            fps: [30_000, 1_001],
            ..Format::default()
        };
        // La deuxième image couvre [1601, 3203[, soit une trame de plus
        // que la première. Ni la moyenne ni un arrondi par image ne suffisent.
        let floor = 1 + 1602 * 4;
        let measure = |free| SpaceReport::measure(target, 1..2, Profile::Reference, free);
        assert!(measure(floor - 1).unwrap_err().contains("insuffisant"));
        let low = measure(floor).unwrap();
        assert_eq!(low.minimum_bytes, floor);
        assert!(low.warning);
        let enough = measure(low.estimated_bytes).unwrap();
        assert!(!enough.warning);
        assert!(enough.require(0).is_err());
        assert!(enough.require(floor).is_ok());
    }

    #[test]
    fn estimates_use_output_pixels_and_codec_without_reserving_variable_rate() {
        let target = Format::default();
        let estimate =
            |format, profile| SpaceReport::measure(format, 0..25, profile, u64::MAX).unwrap();
        let mp4 = estimate(target, Profile::Mp4);
        let webm = estimate(target, Profile::WebM);
        assert_eq!((mp4.minimum_bytes, webm.minimum_bytes), (25, 25));
        assert!(mp4.estimated_bytes > webm.estimated_bytes);
        let square = Format {
            width: 1080,
            ..target
        };
        assert!(estimate(square, Profile::Mp4).estimated_bytes < mp4.estimated_bytes);
        let oversized = Format {
            frames: (1 << 53) - 1,
            fps: [240, 1],
            ..target
        };
        let huge =
            SpaceReport::measure(oversized, 0..oversized.frames, Profile::Reference, u64::MAX)
                .unwrap();
        assert_eq!(huge.estimated_bytes, u64::MAX);
        assert!(huge.warning);
    }

    #[test]
    fn native_destination_is_read_only_during_check_and_rechecked_after_move() {
        let temp = Temp::new();
        let folder = temp.0.join(OsStr::from_bytes(b"volume-\xff"));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("montage.mkv");
        let project = Project::demo();
        let check = || check_output_space(&project, &path, 0..1);
        let report = check().unwrap();
        assert!(report.available_bytes >= report.minimum_bytes);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        let moved = temp.0.join("déplacé");
        fs::rename(&folder, &moved).unwrap();
        assert!(check().is_err());
        fs::rename(moved, &folder).unwrap();
        assert!(check().is_ok());
        symlink("cible absente", &path).unwrap();
        assert!(check().is_err());
        assert!(path.is_symlink());
    }
}

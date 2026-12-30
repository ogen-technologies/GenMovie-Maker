//! Interprétation unique des caractéristiques du flux. Les filtres ne
//! reçoivent que des valeurs de la liste de profils acceptés ci-dessous.
use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Color {
    matrix: &'static str,
    range: &'static str,
    primaries: &'static str,
    transfer: &'static str,
    odd_size: Option<[u64; 2]>,
}

fn tag<'a>(video: &'a Value, name: &str) -> Option<&'a str> {
    video[name]
        .as_str()
        .filter(|text| !matches!(*text, "" | "unknown" | "unspecified" | "N/A"))
}

impl Color {
    pub(crate) fn read(
        video: &Value,
        width: u64,
        height: u64,
        rotation: i64,
    ) -> Result<Self, String> {
        let pixel = video["pix_fmt"].as_str().unwrap_or_default();
        let rgb = ["rgb", "bgr", "gbr", "argb", "abgr", "0rgb", "0bgr", "pal8"]
            .iter()
            .any(|prefix| pixel.starts_with(prefix))
            || matches!(tag(video, "color_space"), Some("gbr" | "rgb"));
        let transfer = match tag(video, "color_transfer") {
            None | Some("bt709") => "bt709",
            Some("smpte170m") => "smpte170m",
            Some("bt470bg" | "gamma28") => "gamma28",
            Some("bt470m" | "gamma22") => "gamma22",
            Some("iec61966-2-1" | "srgb") => "iec61966-2-1",
            Some("linear") => "linear",
            Some("bt2020-10") => "bt2020-10",
            Some("bt2020-12") => "bt2020-12",
            Some("smpte2084") => "smpte2084",
            Some("arib-std-b67") => "arib-std-b67",
            Some(name) => {
                return Err(format!(
                    "Transfert « {name} » non pris en charge. Convertir en SDR Rec.709."
                ));
            }
        };
        let wide = matches!(
            transfer,
            "bt2020-10" | "bt2020-12" | "smpte2084" | "arib-std-b67"
        ) || tag(video, "color_primaries") == Some("bt2020");
        let matrix = match tag(video, "color_space") {
            _ if rgb => "auto",
            Some("bt470bg" | "smpte170m") => "bt601",
            Some("bt709") => "bt709",
            Some("bt2020nc") => "bt2020",
            None if wide => "bt2020",
            None if height <= 576 => "bt601",
            None => "bt709",
            Some(name) => {
                return Err(format!(
                    "Matrice « {name} » non prise en charge. Convertir en SDR Rec.709."
                ));
            }
        };
        let primaries = match tag(video, "color_primaries") {
            None if wide || matrix == "bt2020" => "bt2020",
            None | Some("bt709") => "bt709",
            Some("bt470bg") => "bt470bg",
            Some("smpte170m") => "smpte170m",
            Some("bt2020") => "bt2020",
            Some("smpte432") => "smpte432",
            Some(name) => {
                return Err(format!(
                    "Primaires « {name} » non prises en charge. Convertir en SDR Rec.709."
                ));
            }
        };
        let range = match tag(video, "color_range") {
            Some("pc") => "pc",
            Some("tv") if rgb => {
                return Err(
                    "RVB en plage limitée non pris en charge. Convertir en RVB pleine plage."
                        .into(),
                );
            }
            Some("tv") => "tv",
            None if rgb || pixel.starts_with("yuvj") || pixel.starts_with("gray") => "pc",
            None => "tv",
            Some(name) => {
                return Err(format!(
                    "Plage « {name} » non prise en charge. Convertir en SDR Rec.709."
                ));
            }
        };
        let odd_size = (width % 2 + height % 2 != 0).then_some(if rotation.rem_euclid(180) == 90 {
            [height, width]
        } else {
            [width, height]
        });
        Ok(Self {
            matrix,
            range,
            primaries,
            transfer,
            odd_size,
        })
    }

    pub(crate) fn normalize(self) -> bool {
        self.primaries != "bt709" || self.transfer != "bt709"
    }

    /// La sortie commune est le triplet Rec.709 non linéaire attendu par
    /// le compositeur. Les originaux déjà compatibles évitent le détour 4:4:4.
    pub(crate) fn filter(
        self,
        chain: &mut String,
        alpha: bool,
        hdr: bool,
    ) -> (&'static str, &'static str) {
        if !self.normalize() {
            return (self.matrix, self.range);
        }
        if alpha {
            // Ni colorspace ni tonemap ne doivent transformer la couverture.
            chain.push_str("split=2[col][cov];[cov]alphaextract[alpha];[col]");
        }
        let matrix = match self.matrix {
            "bt601" => "smpte170m",
            "bt2020" => "bt2020nc",
            "auto" => "gbr",
            _ => "bt709",
        };
        if hdr {
            // HDR accepté explicitement à l'import. Un seul tone mapping,
            // avant la composition et également lors de la création du proxy.
            chain.push_str(&format!(
                "zscale=matrixin={matrix}:primariesin={}:transferin={}:rangein={}:transfer=linear:npl=100,format=gbrpf32le,zscale=primaries=bt709,tonemap=tonemap=mobius:desat=2,zscale=transfer=bt709:matrix=bt709:range=limited,format=yuv444p16le,",
                self.primaries, self.transfer, self.range
            ));
        } else {
            // colorspace travaille avec la fonction de transfert Rec.709
            // du compositeur. Le gris sRGB 128 devient le code 115.
            let (out, space) = if self.matrix == "auto" {
                ("bt709", "bt709")
            } else {
                (self.matrix, matrix)
            };
            chain.push_str(&format!(
                "scale=in_color_matrix={}:in_range={}:out_color_matrix={out}:out_range=tv,format=yuv444p12le,",
                self.matrix, self.range
            ));
            // colorspace demande deux dimensions paires. Retirer le bord
            // ajouté avant la mise à l'échelle et le calcul du rapport d'aspect.
            if self.odd_size.is_some() {
                chain.push_str("pad=ceil(iw/2)*2:ceil(ih/2)*2:0:0,");
            }
            chain.push_str(&format!(
                "colorspace=ispace={space}:itrc={}:iprimaries={}:irange=tv:all=bt709:range=tv:format=yuv444p12,",
                self.transfer, self.primaries
            ));
            if let Some([w, h]) = self.odd_size {
                chain.push_str(&format!("crop={w}:{h}:0:0,"));
            }
        }
        if alpha {
            chain.push_str("scale=in_color_matrix=bt709:in_range=tv:out_range=pc,format=bgra[rgb];[rgb][alpha]alphamerge,");
            ("auto", "pc")
        } else {
            ("bt709", "tv")
        }
    }
}

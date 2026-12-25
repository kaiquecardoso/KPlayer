//! Preferências e histórico, gravados em JSON de forma atômica.
use crate::playlist::Repeat;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SubStyle {
    pub font: String,
    pub size: i32,
    pub color: usize,
    pub opacity: i32,
    pub bold: bool,
    pub outline: f64,
    pub shadow: f64,
    pub back_color: usize,
    pub back_opacity: i32,
    pub position: i32,
    pub spacing: f64,
    pub align: usize,
    pub brightness: i32,
    pub encoding: usize,
    pub override_ass: bool,
}
impl Default for SubStyle {
    fn default() -> Self {
        Self { font: "Segoe UI".into(), size: 38, color: 0, opacity: 100, bold: false, outline: 1.5, shadow: 0.0, back_color: 0,
            back_opacity: 0, position: 100, spacing: 0.0, align: 1, brightness: 100, encoding: 0, override_ass: false }
    }
}
pub const SUB_COLORS: &[(&str, [u8; 3])] = &[("Branco", [255, 255, 255]), ("Amarelo", [255, 224, 82]), ("Ciano", [120, 220, 232]), ("Verde", [140, 220, 140]), ("Cinza", [190, 190, 190])];
pub const BACK_COLORS: &[(&str, [u8; 3])] = &[("Preto", [0, 0, 0]), ("Cinza", [40, 40, 40]), ("Azul", [10, 20, 50])];
pub const ENCODINGS: &[(&str, &str)] = &[("Automática", "auto"), ("UTF-8", "utf-8"), ("Ocidental (1252)", "cp1252"), ("Europa Central (1250)", "cp1250"), ("Cirílico (1251)", "cp1251"), ("Japonês (Shift-JIS)", "shift_jis"), ("Chinês (GB18030)", "gb18030"), ("Coreano (949)", "cp949")];
pub const ALIGNS: &[(&str, &str)] = &[("Esquerda", "left"), ("Centro", "center"), ("Direita", "right")];
pub const HWDEC: &[(&str, &str)] = &[("Automática", "auto-safe"), ("D3D11VA", "d3d11va"), ("NVDEC (cópia)", "nvdec-copy"), ("D3D11VA (cópia)", "d3d11va-copy"), ("Software", "no")];

impl SubStyle {
    /// Propriedades do mpv equivalentes ao estilo.
    pub fn properties(&self) -> Vec<(&'static str, String)> {
        let rgb = |t: &[(&str, [u8; 3])], i: usize| t.get(i).unwrap_or(&t[0]).1;
        let argb = |c: [u8; 3], opacity: i32| format!("#{:02X}{:02X}{:02X}{:02X}", opacity.clamp(0, 100) * 255 / 100, c[0], c[1], c[2]);
        let bright = rgb(SUB_COLORS, self.color).map(|c| (c as i32 * self.brightness.clamp(10, 100) / 100) as u8);
        vec![
            ("sub-font", self.font.clone()),
            ("sub-font-size", self.size.to_string()),
            ("sub-color", argb(bright, self.opacity)),
            ("sub-bold", if self.bold { "yes" } else { "no" }.into()),
            ("sub-outline-size", self.outline.to_string()),
            ("sub-shadow-offset", self.shadow.to_string()),
            ("sub-back-color", argb(rgb(BACK_COLORS, self.back_color), if self.back_opacity > 0 { self.back_opacity } else { 60 })),
            ("sub-border-style", if self.back_opacity > 0 { "background-box" } else { "outline-and-shadow" }.into()),
            ("sub-pos", self.position.to_string()),
            ("sub-spacing", self.spacing.to_string()),
            ("sub-align-x", ALIGNS.get(self.align).unwrap_or(&ALIGNS[1]).1.into()),
            ("sub-codepage", ENCODINGS.get(self.encoding).unwrap_or(&ENCODINGS[0]).1.into()),
            ("sub-ass-override", if self.override_ass { "force" } else { "no" }.into()),
        ]
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub volume: f64,
    pub muted: bool,
    pub amplify: bool,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub resume: bool,
    pub thumbnails: bool,
    pub hide_when_paused: bool,
    pub show_remaining: bool,
    pub high_quality: bool,
    /// Ampliação por IA das placas RTX.
    pub rtx_upscale: bool,
    pub hwdec: usize,
    pub passthrough: bool,
    pub audio_device: String,
    pub sub_langs: Vec<String>,
    pub audio_langs: Vec<String>,
    pub sub_style: SubStyle,
}
impl Default for Settings {
    fn default() -> Self {
        Self { volume: 100.0, muted: false, amplify: false, repeat: Repeat::Off, shuffle: false, resume: true, thumbnails: false,
            hide_when_paused: false, show_remaining: false, high_quality: false, rtx_upscale: false, hwdec: 0, passthrough: false, audio_device: "auto".into(),
            sub_langs: ["pt-br", "pt", "en"].map(Into::into).into(), audio_langs: vec![], sub_style: SubStyle::default() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FileState {
    pub position: f64,
    pub duration: f64,
    pub opened: u64,
    /// Atraso por faixa de legenda, em segundos.
    pub sub_delays: BTreeMap<String, f64>,
    pub audio_delay: f64,
    /// Faixa escolhida explicitamente; vazio = desativada.
    pub sub_track: Option<String>,
}
impl FileState {
    pub fn resume_at(&self) -> Option<f64> {
        (self.position > 15.0 && self.duration > 60.0 && self.position < self.duration * 0.95).then_some(self.position)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct History { pub files: BTreeMap<String, FileState> }
impl History {
    const LIMIT: usize = 300;
    /// Mais recentes primeiro.
    pub fn recent(&self, n: usize) -> Vec<String> {
        let mut v: Vec<_> = self.files.iter().filter(|f| f.1.opened > 0).collect();
        v.sort_by_key(|f| std::cmp::Reverse(f.1.opened));
        v.into_iter().take(n).map(|f| f.0.clone()).collect()
    }
    pub fn trim(&mut self) {
        while self.files.len() > Self::LIMIT {
            let Some(k) = self.files.iter().min_by_key(|f| f.1.opened).map(|f| f.0.clone()) else { return };
            self.files.remove(&k);
        }
    }
}

/// Um arquivo ilegível é preservado como `.bak` e substituído pelos padrões.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(s) = std::fs::read_to_string(path) else { return T::default() };
    serde_json::from_str(&s).unwrap_or_else(|_| {
        let _ = std::fs::rename(path, path.with_extension("json.bak"));
        T::default()
    })
}
pub fn save<T: Serialize>(path: &Path, v: &T) -> std::io::Result<()> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d)?; }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_and_corruption() {
        let p = std::env::temp_dir().join(format!("kplayer-set-{}.json", std::process::id()));
        save(&p, &Settings { volume: 35.0, ..Default::default() }).unwrap();
        assert_eq!(load::<Settings>(&p).volume, 35.0);
        std::fs::write(&p, "{ruim").unwrap();
        assert_eq!(load::<Settings>(&p).volume, 100.0);
        assert!(p.with_extension("json.bak").exists());
        std::fs::remove_file(p.with_extension("json.bak")).unwrap();
    }
    #[test]
    fn brightness_scales_color() {
        let s = SubStyle { brightness: 50, opacity: 50, ..Default::default() };
        assert!(s.properties().contains(&("sub-color", "#7F7F7F7F".into())));
    }
    #[test]
    fn history_is_bounded() {
        let mut h = History::default();
        for i in 0..400u64 { h.files.insert(i.to_string(), FileState { opened: i + 1, ..Default::default() }); }
        h.trim();
        assert_eq!((h.files.len(), h.recent(1)), (300, vec!["399".to_string()]));
    }
    #[test]
    fn resume_window() {
        let f = |position| FileState { position, duration: 1000.0, ..Default::default() }.resume_at();
        assert_eq!((f(5.0), f(500.0), f(990.0)), (None, Some(500.0), None));
    }
}

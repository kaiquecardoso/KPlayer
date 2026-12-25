//! Páginas do popover único de menus.
use crate::app::{App, Cmd};
use kplayer_core::format;
use kplayer_core::playlist::Repeat;
use kplayer_core::settings::*;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page { Root, Subs, SubStyle, Audio, Devices, Settings, Speed, Picture, Playback, Chapters, Advanced, Recent, More }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Param {
    SubDelay, AudioDelay, Speed, SubFont, SubSize, SubColor, SubOpacity, SubOutline, SubShadow, SubBack, SubBackOpacity, SubPos,
    SubSpacing, SubAlign, SubBright, SubEncoding, SubLang, AudioLang, Zoom, Aspect, Rotation, Hwdec, Repeat,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toggle { Bold, OverrideAss, Amplify, Passthrough, Shuffle, Resume, Thumbnails, HidePaused, Quality, Upscale, Mirror }
#[derive(Clone, PartialEq, Debug)]
pub enum Act { Page(Page), Cmd(Cmd), Sub(Option<i64>), Audio(i64), Device(String), Chapter(f64), Recent(PathBuf), Speed(f64), Toggle(Toggle), ClearRecent, ResetStyle }
#[derive(Clone, Debug)]
pub enum Row { Header(String), Back(String), Note(String), Sep, Item { label: String, act: Act, checked: Option<bool>, detail: String }, Step { label: String, param: Param } }
impl Row {
    pub fn height(&self) -> f32 { match self { Row::Sep => 9.0, Row::Header(_) => 28.0, Row::Note(_) => 26.0, _ => 32.0 } }
}

pub const SPEEDS: &[f64] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 3.0, 4.0];
pub const ASPECTS: &[(&str, &str)] = &[("Original", "no"), ("16:9", "16:9"), ("4:3", "4:3"), ("21:9", "21:9"), ("32:9", "32:9"), ("1:1", "1:1"), ("9:16", "9:16")];
const FONTS: &[&str] = &["Segoe UI", "Arial", "Verdana", "Tahoma", "Trebuchet MS", "Georgia", "Calibri", "Consolas"];
const LANGS: &[&str] = &["pt-br", "pt", "en", "es", "fr", "de", "it", "ja"];

fn item(label: impl Into<String>, act: Act, detail: &str) -> Row { Row::Item { label: label.into(), act, checked: None, detail: detail.into() } }
fn check(label: impl Into<String>, act: Act, on: bool) -> Row { Row::Item { label: label.into(), act, checked: Some(on), detail: String::new() } }
fn step(label: &str, param: Param) -> Row { Row::Step { label: label.into(), param } }
fn cycle(i: usize, n: usize, dir: i32) -> usize { (i as i32 + dir).rem_euclid(n as i32) as usize }

impl App {
    pub fn menu_rows(&self, page: Page) -> Vec<Row> {
        use Page::*;
        let s = &self.settings;
        let media = self.media.as_ref();
        let mut r = vec![];
        match page {
            Root => {
                r.push(item("Abrir vídeo…", Act::Cmd(Cmd::Open), "Ctrl+O"));
                r.push(item("Abrir pasta…", Act::Cmd(Cmd::OpenFolder), "Ctrl+Shift+O"));
                r.push(item("Recentes", Act::Page(Recent), ""));
                r.push(Row::Sep);
                if media.is_some() {
                    r.push(item("Legendas", Act::Page(Subs), ""));
                    r.push(item("Áudio", Act::Page(Audio), ""));
                    r.push(item("Imagem", Act::Page(Picture), ""));
                }
                r.push(item("Reprodução", Act::Page(Playback), ""));
                r.push(item("Playlist", Act::Cmd(Cmd::Playlist), "P"));
                if media.is_some() {
                    r.push(Row::Sep);
                    r.push(item("Picture-in-Picture", Act::Cmd(Cmd::Pip), "I"));
                    r.push(item("Tela cheia", Act::Cmd(Cmd::Fullscreen), "F"));
                    r.push(item("Capturar imagem", Act::Cmd(Cmd::Screenshot), "S"));
                    r.push(item("Cortar vídeo…", Act::Cmd(Cmd::Trim), "T"));
                    r.push(item("Parar", Act::Cmd(Cmd::Stop), "Ctrl+S"));
                }
                r.push(item("Avançado", Act::Page(Advanced), ""));
            }
            Subs => {
                r.push(Row::Header("LEGENDAS".into()));
                if let Some(m) = media {
                    r.push(check("Desativadas", Act::Sub(None), m.sub().is_none()));
                    for t in m.of(false) { r.push(check(&t.label, Act::Sub(Some(t.id)), t.selected)); }
                }
                r.push(Row::Sep);
                r.push(item("Adicionar legenda…", Act::Cmd(Cmd::AddSub), ""));
                if media.is_some_and(|m| m.sub().is_some()) {
                    r.push(step("Sincronização", Param::SubDelay));
                    if media.is_some_and(|m| m.sub_delay != 0.0) { r.push(item("Restaurar sincronização", Act::Cmd(Cmd::SubDelayReset), "Ctrl+Alt+R")); }
                }
                r.push(Row::Sep);
                r.push(item("Personalizar aparência…", Act::Page(SubStyle), ""));
            }
            SubStyle => {
                r.push(Row::Back("Aparência das legendas".into()));
                if media.and_then(|m| m.sub()).is_some_and(|t| t.bitmap) { r.push(Row::Note("Legenda em imagem: só a posição se aplica".into())); }
                for (l, p) in [("Fonte", Param::SubFont), ("Tamanho", Param::SubSize), ("Cor", Param::SubColor), ("Opacidade", Param::SubOpacity), ("Brilho", Param::SubBright)] { r.push(step(l, p)); }
                r.push(check("Negrito", Act::Toggle(Toggle::Bold), s.sub_style.bold));
                for (l, p) in [("Contorno", Param::SubOutline), ("Sombra", Param::SubShadow), ("Fundo", Param::SubBack), ("Opacidade do fundo", Param::SubBackOpacity), ("Posição vertical", Param::SubPos),
                    ("Espaçamento", Param::SubSpacing), ("Alinhamento", Param::SubAlign), ("Codificação", Param::SubEncoding), ("Idioma preferido", Param::SubLang)] { r.push(step(l, p)); }
                r.push(check("Substituir estilos ASS", Act::Toggle(Toggle::OverrideAss), s.sub_style.override_ass));
                r.push(item("Restaurar padrão", Act::ResetStyle, ""));
            }
            Audio => {
                r.push(Row::Header("ÁUDIO".into()));
                if let Some(m) = media { for t in m.of(true) { r.push(check(&t.label, Act::Audio(t.id), t.selected)); } }
                r.push(Row::Sep);
                if media.is_some() { r.push(step("Sincronização", Param::AudioDelay)); }
                r.push(step("Idioma preferido", Param::AudioLang));
                r.push(item("Dispositivo de saída", Act::Page(Devices), ""));
                r.push(check("Amplificar acima de 100%", Act::Toggle(Toggle::Amplify), s.amplify));
                r.push(check("Passthrough digital", Act::Toggle(Toggle::Passthrough), s.passthrough));
            }
            Devices => {
                r.push(Row::Back("Dispositivo de saída".into()));
                for (id, name) in &self.devices { r.push(check(name, Act::Device(id.clone()), *id == s.audio_device)); }
            }
            Settings => {
                r.push(item("Velocidade", Act::Page(Speed), &format::speed(media.map_or(1.0, |m| m.speed))));
                r.push(item("Reprodução", Act::Page(Playback), ""));
                r.push(item("Imagem", Act::Page(Picture), ""));
                if media.is_some_and(|m| !m.chapters.is_empty()) { r.push(item("Capítulos", Act::Page(Chapters), "")); }
                r.push(item("Playlist", Act::Cmd(Cmd::Playlist), "P"));
                r.push(Row::Sep);
                r.push(item("Abrir vídeo…", Act::Cmd(Cmd::Open), "Ctrl+O"));
                r.push(item("Capturar imagem", Act::Cmd(Cmd::Screenshot), "S"));
                if media.is_some() { r.push(item("Cortar vídeo…", Act::Cmd(Cmd::Trim), "T")); }
                r.push(Row::Sep);
                r.push(item("Avançado", Act::Page(Advanced), ""));
            }
            Speed => {
                r.push(Row::Back("Velocidade".into()));
                let v = media.map_or(1.0, |m| m.speed);
                for x in SPEEDS { r.push(check(if *x == 1.0 { "Normal".into() } else { format::speed(*x) }, Act::Speed(*x), (v - x).abs() < 0.001)); }
                r.push(Row::Sep);
                r.push(step("Personalizada", Param::Speed));
            }
            Picture => {
                r.push(Row::Back("Imagem".into()));
                for (l, p) in [("Proporção", Param::Aspect), ("Zoom", Param::Zoom), ("Rotação", Param::Rotation)] { r.push(step(l, p)); }
                r.push(check("Espelhar", Act::Toggle(Toggle::Mirror), self.view.mirror));
                r.push(check("Alta qualidade de escala", Act::Toggle(Toggle::Quality), s.high_quality));
                if self.gpu.rtx { r.push(check("Ampliar com IA (RTX)", Act::Toggle(Toggle::Upscale), s.rtx_upscale)); }
            }
            Playback => {
                r.push(Row::Back("Reprodução".into()));
                r.push(step("Repetir", Param::Repeat));
                r.push(check("Ordem aleatória", Act::Toggle(Toggle::Shuffle), s.shuffle));
                r.push(check("Continuar de onde parou", Act::Toggle(Toggle::Resume), s.resume));
                if media.is_some() {
                    r.push(Row::Sep);
                    r.push(item(match self.ab { (None, _) => "Repetir trecho: marcar início", (_, None) => "Repetir trecho: marcar fim", _ => "Repetir trecho: limpar" }, Act::Cmd(Cmd::AbLoop), "R"));
                    r.push(item("Quadro anterior", Act::Cmd(Cmd::Frame(false)), ","));
                    r.push(item("Próximo quadro", Act::Cmd(Cmd::Frame(true)), "."));
                    r.push(item("Reiniciar vídeo", Act::Cmd(Cmd::Restart), "Home"));
                }
            }
            Chapters => {
                r.push(Row::Back("Capítulos".into()));
                if let Some(m) = media {
                    let cur = m.chapters.iter().rposition(|c| c.0 <= m.pos + 0.05);
                    for (i, (t, name)) in m.chapters.iter().enumerate() {
                        r.push(Row::Item { label: name.clone(), act: Act::Chapter(*t), checked: Some(cur == Some(i)), detail: format::time(*t) });
                    }
                }
            }
            Advanced => {
                r.push(Row::Back("Avançado".into()));
                r.push(step("Decodificação", Param::Hwdec));
                r.push(check("Miniaturas na timeline", Act::Toggle(Toggle::Thumbnails), s.thumbnails));
                r.push(check("Ocultar interface na pausa", Act::Toggle(Toggle::HidePaused), s.hide_when_paused));
                r.push(item("Estatísticas", Act::Cmd(Cmd::Stats), "Ctrl+I"));
            }
            Recent => {
                r.push(Row::Back("Recentes".into()));
                let v = self.recent_files();
                if v.is_empty() { r.push(Row::Note("Nenhum arquivo recente".into())); } else {
                    for p in v { r.push(item(kplayer_core::files::name(&p), Act::Recent(p), "")); }
                    r.push(Row::Sep);
                    r.push(item("Limpar recentes", Act::ClearRecent, ""));
                }
            }
            More => {
                r.push(item("Áudio", Act::Page(Audio), ""));
                r.push(item("Velocidade", Act::Page(Speed), &format::speed(media.map_or(1.0, |m| m.speed))));
                r.push(item("Picture-in-Picture", Act::Cmd(Cmd::Pip), "I"));
                r.push(item("Playlist", Act::Cmd(Cmd::Playlist), "P"));
                r.push(item("Configurações", Act::Page(Settings), ""));
            }
        }
        r
    }
    pub fn param_value(&self, p: Param) -> String {
        let s = &self.settings;
        let y = &s.sub_style;
        let m = self.media.as_ref();
        let pct = |v: i32| format!("{v}%");
        let dec = |v: f64| format!("{v:.1}").replace('.', ",");
        let lang = |v: &[String]| v.first().map_or("Do arquivo".into(), |l| kplayer_core::subtitles::language_name(l));
        match p {
            Param::SubDelay => format::delay(m.map_or(0.0, |m| m.sub_delay)),
            Param::AudioDelay => format::delay(m.map_or(0.0, |m| m.audio_delay)),
            Param::Speed => format::speed(m.map_or(1.0, |m| m.speed)),
            Param::SubFont => y.font.clone(),
            Param::SubSize => y.size.to_string(),
            Param::SubColor => SUB_COLORS[y.color.min(SUB_COLORS.len() - 1)].0.into(),
            Param::SubOpacity => pct(y.opacity),
            Param::SubOutline => dec(y.outline),
            Param::SubShadow => dec(y.shadow),
            Param::SubBack => BACK_COLORS[y.back_color.min(BACK_COLORS.len() - 1)].0.into(),
            Param::SubBackOpacity => pct(y.back_opacity),
            Param::SubPos => pct(y.position),
            Param::SubSpacing => dec(y.spacing),
            Param::SubAlign => ALIGNS[y.align.min(2)].0.into(),
            Param::SubBright => pct(y.brightness),
            Param::SubEncoding => ENCODINGS[y.encoding.min(ENCODINGS.len() - 1)].0.into(),
            Param::SubLang => lang(&s.sub_langs),
            Param::AudioLang => lang(&s.audio_langs),
            Param::Zoom => pct(self.view.zoom),
            Param::Aspect => ASPECTS[self.view.aspect].0.into(),
            Param::Rotation => format!("{}°", self.view.rotation),
            Param::Hwdec => HWDEC[s.hwdec.min(HWDEC.len() - 1)].0.into(),
            Param::Repeat => match self.list.repeat { Repeat::Off => "Não", Repeat::One => "Vídeo", Repeat::All => "Playlist" }.into(),
        }
    }
    pub fn param_step(&mut self, p: Param, dir: i32) {
        let d = dir as f64;
        let m = self.media.as_ref();
        let (sub, audio, speed) = (m.map_or(0.0, |m| m.sub_delay), m.map_or(0.0, |m| m.audio_delay), m.map_or(1.0, |m| m.speed));
        let y = &mut self.settings.sub_style;
        let pct = |v: &mut i32, step: i32, lo: i32, hi: i32| *v = (*v + dir * step).clamp(lo, hi);
        match p {
            Param::SubDelay => return self.set_sub_delay(sub + d * 0.1),
            Param::AudioDelay => return self.set_audio_delay(audio + d * 0.05),
            Param::Speed => return self.set_speed(speed + d * 0.05),
            Param::SubFont => y.font = FONTS[cycle(FONTS.iter().position(|f| *f == y.font).unwrap_or(0), FONTS.len(), dir)].into(),
            Param::SubSize => pct(&mut y.size, 2, 12, 120),
            Param::SubColor => y.color = cycle(y.color, SUB_COLORS.len(), dir),
            Param::SubOpacity => pct(&mut y.opacity, 10, 10, 100),
            Param::SubOutline => y.outline = (y.outline + d * 0.5).clamp(0.0, 8.0),
            Param::SubShadow => y.shadow = (y.shadow + d * 0.5).clamp(0.0, 8.0),
            Param::SubBack => y.back_color = cycle(y.back_color, BACK_COLORS.len(), dir),
            Param::SubBackOpacity => pct(&mut y.back_opacity, 10, 0, 100),
            Param::SubPos => pct(&mut y.position, 2, 0, 100),
            Param::SubSpacing => y.spacing = (y.spacing + d * 0.5).clamp(-2.0, 10.0),
            Param::SubAlign => y.align = cycle(y.align, 3, dir),
            Param::SubBright => pct(&mut y.brightness, 10, 10, 100),
            Param::SubEncoding => {
                y.encoding = cycle(y.encoding, ENCODINGS.len(), dir);
                self.apply_sub_style();
                self.command(0, &["sub-reload"]);
            }
            Param::SubLang => {
                let i = LANGS.iter().position(|l| Some(*l) == self.settings.sub_langs.first().map(String::as_str)).unwrap_or(0);
                let first = LANGS[cycle(i, LANGS.len(), dir)];
                self.settings.sub_langs = std::iter::once(first).chain(["pt-br", "pt", "en"].into_iter().filter(|l| *l != first)).map(Into::into).collect();
            }
            Param::AudioLang => {
                let i = self.settings.audio_langs.first().and_then(|a| LANGS.iter().position(|l| l == a)).map_or(0, |i| i + 1);
                let n = cycle(i, LANGS.len() + 1, dir);
                self.settings.audio_langs = if n == 0 { vec![] } else { vec![LANGS[n - 1].into()] };
                let v = self.settings.audio_langs.first().cloned().unwrap_or_default();
                self.set("alang", &v);
            }
            Param::Zoom => { self.view.zoom = (self.view.zoom + dir * 10).clamp(50, 400); self.apply_picture(); self.apply_upscale() }
            Param::Aspect => { self.view.aspect = cycle(self.view.aspect, ASPECTS.len(), dir); self.apply_picture() }
            Param::Rotation => { self.view.rotation = (self.view.rotation + dir * 90).rem_euclid(360); self.apply_picture() }
            Param::Hwdec => {
                self.settings.hwdec = cycle(self.settings.hwdec, HWDEC.len(), dir);
                self.set("hwdec", HWDEC[self.settings.hwdec].1);
            }
            Param::Repeat => {
                let all = [Repeat::Off, Repeat::One, Repeat::All];
                self.list.repeat = all[cycle(all.iter().position(|r| *r == self.list.repeat).unwrap(), 3, dir)];
                self.settings.repeat = self.list.repeat;
            }
        }
        self.apply_sub_style();
        self.save_settings();
        self.dirty = true;
    }
    /// Valores que aceitam digitação direta.
    pub fn param_editable(p: Param) -> bool { matches!(p, Param::SubDelay | Param::AudioDelay | Param::Speed) }
    pub fn param_enter(&mut self, p: Param, text: &str) {
        let v = if p == Param::Speed { text.trim().trim_end_matches('x').replace(',', ".").parse::<f64>().ok() } else { format::parse_delay(text) };
        match (p, v) {
            (_, None) => self.toast("Valor inválido"),
            (Param::SubDelay, Some(v)) => self.set_sub_delay(v),
            (Param::AudioDelay, Some(v)) => self.set_audio_delay(v),
            (_, Some(v)) => self.set_speed(v),
        }
    }
    pub fn toggle(&mut self, t: Toggle) {
        let s = &mut self.settings;
        let flag = match t {
            Toggle::Bold => &mut s.sub_style.bold,
            Toggle::OverrideAss => &mut s.sub_style.override_ass,
            Toggle::Amplify => &mut s.amplify,
            Toggle::Passthrough => &mut s.passthrough,
            Toggle::Shuffle => &mut s.shuffle,
            Toggle::Resume => &mut s.resume,
            Toggle::Thumbnails => &mut s.thumbnails,
            Toggle::HidePaused => &mut s.hide_when_paused,
            Toggle::Quality => &mut s.high_quality,
            Toggle::Upscale => &mut s.rtx_upscale,
            Toggle::Mirror => &mut self.view.mirror,
        };
        *flag = !*flag;
        let on = *flag;
        match t {
            Toggle::Bold | Toggle::OverrideAss => self.apply_sub_style(),
            Toggle::Amplify => if !on && self.settings.volume > 100.0 { self.set_volume(100.0) },
            Toggle::Passthrough => self.apply_passthrough(),
            Toggle::Shuffle => self.list.set_shuffle(on),
            Toggle::Thumbnails => if !on { self.thumbs = None; self.painter.as_mut().unwrap().drop_images() },
            Toggle::Quality => self.apply_quality(),
            Toggle::Upscale => {
                self.apply_upscale();
                if on && self.media.is_some() && self.upscale.get() == 0.0 { self.toast(if self.media.as_ref().is_some_and(|m| m.hdr) { "Não se aplica a vídeo HDR" } else { "Entra em ação quando o vídeo for ampliado" }) }
            }
            Toggle::Mirror => self.apply_picture(),
            Toggle::Resume | Toggle::HidePaused => {}
        }
        self.save_settings();
        self.dirty = true;
    }
}

//! Sessão de reprodução: traduz comandos do app para o mpv e eventos do mpv para estado.
use crate::app::{App, Effect};
use crate::gfx;
use crate::video::VideoThread;
use kplayer_core::settings::*;
use kplayer_core::{files, format, subtitles};
use kplayer_mpv::{EndReason, Event, Mpv, Node};
use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::core::Interface;

pub const SEEK: u64 = 100;
const SUB_AUTO: u64 = 101;
const SUB_USER: u64 = 102;
const SHOT: u64 = 103;
const PROPS: &[&str] = &["pause", "time-pos", "duration", "track-list", "chapter-list", "eof-reached", "video-params", "hwdec-current", "speed"];

/// Fator de ampliação, em degraus para não refazer o filtro a cada pixel de redimensionamento. Zero: sem ampliação.
fn upscale_factor(video: (f64, f64), area: (f64, f64), zoom: f64) -> f64 {
    if video.0 <= 0.0 || video.1 <= 0.0 { return 0.0; }
    let need = (area.0 / video.0).min(area.1 / video.1) * zoom;
    // A saída fica em até 4K: acima disso o custo cresce sem ganho visível.
    let limit = 3840.0 / video.0.max(video.1);
    if need < 1.1 { return 0.0; }
    [1.5, 2.0, 3.0, 4.0].into_iter().filter(|k| *k <= limit + 0.01).find(|k| *k >= need - 0.05).or([4.0, 3.0, 2.0, 1.5].into_iter().find(|k| *k <= limit + 0.01)).unwrap_or(0.0)
}

pub struct Engine { pub video: VideoThread, pub mpv: Mpv }

#[derive(Clone, Default)]
pub struct Track { pub id: i64, pub audio: bool, pub label: String, pub lang: Option<String>, pub key: String, pub external: bool, pub forced: bool, pub default: bool, pub bitmap: bool, pub selected: bool }

#[derive(Default)]
pub struct Media {
    pub path: PathBuf,
    pub pos: f64,
    pub duration: f64,
    pub paused: bool,
    pub eof: bool,
    pub loaded: bool,
    pub tracks: Vec<Track>,
    pub chapters: Vec<(f64, String)>,
    pub size: (f64, f64),
    /// Sem imagem para mostrar: arquivo só de áudio e sem capa.
    pub sound_only: bool,
    pub hdr: bool,
    pub deep: bool,
    pub hwdec: String,
    pub speed: f64,
    pub sub_delay: f64,
    pub audio_delay: f64,
    pending_subs: usize,
    picked: bool,
    last_sub: Option<i64>,
    saved_at: f64,
}
impl Media {
    pub fn has_image(&self) -> bool { self.size.0 > 0.0 && !self.sound_only }
    pub fn playing(&self) -> bool { self.loaded && !self.paused && !self.eof }
    pub fn sub(&self) -> Option<&Track> { self.tracks.iter().find(|t| !t.audio && t.selected) }
    pub fn of(&self, audio: bool) -> impl Iterator<Item = &Track> { self.tracks.iter().filter(move |t| t.audio == audio) }
}

#[derive(Default)]
pub struct Seeker { inflight: Option<Instant>, next: Option<(f64, bool)>, last: Option<(f64, bool)>, scrub: Option<Scrub> }
/// Arraste na barra de progresso: o motor fica pausado, sem mudar o estado mostrado.
#[derive(Default)]
struct Scrub { done: u32, total_ms: u128, worst_ms: u128, coarse: bool }
/// Uma busca exata acima disto deixa a imagem atrás do mouse.
const LATE_MS: u128 = 150;

unsafe extern "C" fn wake(ctx: *mut std::ffi::c_void) { crate::window::post_wake(ctx) }

fn parse_tracks(n: &Node) -> Vec<Track> {
    n.array().iter().filter_map(|t| {
        let audio = match t.get("type").str()? { "audio" => true, "sub" => false, _ => return None };
        let id = t.get("id").i64()?;
        let s = |k| t.get(k).str().map(str::to_string);
        let (lang, title, codec) = (s("lang"), s("title"), s("codec").unwrap_or_default());
        let external = t.get("external").flag();
        let forced = t.get("forced").flag();
        let mut label = match (&lang, &title) {
            (Some(l), Some(t)) if !t.eq_ignore_ascii_case(l) && *t != subtitles::language_name(l) => format!("{} — {t}", subtitles::language_name(l)),
            (Some(l), _) => subtitles::language_name(l),
            (None, Some(t)) => t.clone(),
            _ => format!("Faixa {id}"),
        };
        if forced && !label.contains("forçada") { label += " (forçada)"; }
        if audio {
            if let Some(c) = t.get("demux-channel-count").i64() {
                label += &match c { 1 => " · Mono".into(), 2 => " · Estéreo".into(), 6 => " · 5.1".into(), 8 => " · 7.1".into(), n => format!(" · {n} canais") };
            }
        }
        let key = match s("external-filename") {
            Some(f) if external => files::name(Path::new(&f)),
            _ => format!("#{id}:{}", lang.as_deref().unwrap_or("")),
        };
        Some(Track { id, audio, label, lang, key, external, forced, default: t.get("default").flag(), selected: t.get("selected").flag(),
            bitmap: codec.contains("pgs") || codec.contains("dvd_sub") || codec.contains("dvb") })
    }).collect()
}

impl App {
    fn start_engine(&mut self) -> Result<(), String> {
        if self.engine.is_some() { return Ok(()); }
        self.log_memory("antes do motor");
        let mpv = Mpv::load(&self.dll).map_err(|e| e.0)?;
        self.log_memory("DLL carregada");
        let s = &self.settings;
        let pictures = self.dirs.pictures.to_string_lossy().into_owned();
        let langs = |v: &[String]| v.iter().flat_map(|l| match l.as_str() { "pt-br" => vec!["pt-BR", "pob", "pb"], "pt" => vec!["pt", "por"], "en" => vec!["en", "eng"], "es" => vec!["es", "spa"], "ja" => vec!["ja", "jpn"], o => vec![o] }.into_iter().map(String::from).collect::<Vec<_>>()).collect::<Vec<_>>().join(",");
        let alang = langs(&s.audio_langs);
        let volume = s.volume.to_string();
        let shaders = self.dirs.data.join("shaders");
        let _ = std::fs::create_dir_all(&shaders);
        let shaders = shaders.to_string_lossy().into_owned();
        let options: &[(&str, &str)] = &[
            ("config", "no"), ("terminal", "no"), ("vo", "libmpv"), ("ao", "wasapi"), ("osc", "no"), ("osd-level", "0"), ("osd-bar", "no"),
            ("load-scripts", "no"), ("ytdl", "no"), ("load-stats-overlay", "no"), ("load-console", "no"), ("load-auto-profiles", "no"),
            ("load-select", "no"), ("load-positioning", "no"), ("load-commands", "no"), ("load-context-menu", "no"),
            ("input-default-bindings", "no"), ("input-builtin-bindings", "no"), ("media-controls", "no"), ("idle", "yes"), ("keep-open", "yes"), ("keep-open-pause", "no"),
            ("background", "color"), ("background-color", "#000000"), ("target-prim", "bt.709"), ("video-sync", "audio"), ("interpolation", "no"),
            ("hwdec", HWDEC.get(s.hwdec).unwrap_or(&HWDEC[0]).1), ("vd-lavc-dr", "yes"),
            // Só a ponte D3D11: "auto" também inicializa Direct3D 9 (+25 MB); "no" perde o caminho sem cópia.
            ("gpu-hwdec-interop", "d3d11va"),
            // Reaproveitar shaders compilados evita a memória residual do compilador.
            ("gpu-shader-cache", "yes"), ("gpu-shader-cache-dir", &shaders),
            // Arquivos locais: poucos segundos de leitura antecipada bastam.
            ("demuxer-max-bytes", "48MiB"), ("demuxer-max-back-bytes", "8MiB"), ("demuxer-readahead-secs", "3"), ("cache", "no"),
            ("audio-channels", "auto-safe"), ("audio-pitch-correction", "yes"), ("audio-device", &s.audio_device), ("audio-client-name", "KPlayer"),
            ("volume", &volume), ("volume-max", "200"), ("mute", if s.muted { "yes" } else { "no" }), ("alang", &alang),
            ("sub-auto", "no"), ("audio-file-auto", "no"), ("cover-art-auto", "no"), ("sid", "no"), ("sub-ass-override", "no"), ("sub-fix-timing", "no"),
            ("screenshot-directory", &pictures), ("screenshot-template", "%F %wH.%wM.%wS.%wT"), ("screenshot-format", "png"), ("autocreate-playlist", "no"),
        ];
        for (k, v) in options {
            if let Err(e) = mpv.set_option(k, v) { self.log(&format!("opção recusada: {e}")); }
        }
        // Diagnóstico: KPLAYER_MPV="opção=valor;opção=valor" sobrepõe a configuração.
        for (k, v) in std::env::var("KPLAYER_MPV").unwrap_or_default().split(';').filter_map(|o| o.split_once('=')) {
            if let Err(e) = mpv.set_option(k, v) { self.log(&format!("opção recusada: {e}")); }
        }
        mpv.initialize().map_err(|e| e.0)?;
        self.log_memory("motor inicializado");
        let _ = mpv.request_log("error");
        let render = unsafe { mpv.render_d3d11(self.gpu.device.as_raw()) }.map_err(|e| format!("renderizador: {e}"))?;
        self.log_memory("renderizador criado");
        let size = self.size_px;
        let swap = self.gpu.swapchain(size.0, size.1, false).map_err(|e| e.message())?;
        if let Some(p) = &mut self.painter { p.set_video(Some(&swap)); }
        let hwnd = self.hwnd.0 as usize;
        let video = VideoThread::start(self.gpu.clone(), mpv.clone(), render, swap, size, move || crate::window::post(hwnd, crate::window::WM_APP_LOST, 0)).map_err(|e| e.message())?;
        for (i, p) in PROPS.iter().enumerate() { let _ = mpv.observe(i as u64 + 1, p); }
        unsafe { mpv.set_wakeup(Some(wake), self.hwnd.0) };
        self.engine = Some(Engine { video, mpv });
        self.upscale.set(0.0);
        self.apply_sub_style();
        self.apply_quality();
        self.apply_passthrough();
        self.apply_picture();
        self.log_memory("motor pronto");
        Ok(())
    }
    pub fn set(&self, name: &str, value: &str) {
        if let Some(e) = &self.engine {
            if let Err(e) = e.mpv.set_async(0, name, value) { self.log(&format!("{name}={value}: {e}")); }
        }
    }
    pub fn command(&self, id: u64, args: &[&str]) {
        if let Some(e) = &self.engine {
            if let Err(e) = e.mpv.command_async(id, args) { self.log(&format!("{args:?}: {e}")); }
        }
    }
    pub fn apply_sub_style(&self) {
        for (k, v) in self.settings.sub_style.properties() { if k != "sub-pos" { self.set(k, &v); } }
    }
    pub fn apply_quality(&self) {
        let hq = self.settings.high_quality;
        for (k, econ, high) in [("scale", "bilinear", "ewa_lanczossharp"), ("cscale", "bilinear", "ewa_lanczossharp"), ("dscale", "bilinear", "mitchell"),
            ("deband", "no", "yes"), ("dither-depth", "auto", "auto"), ("correct-downscaling", "no", "yes")] {
            self.set(k, if hq { high } else { econ });
        }
    }
    /// Amplia com a IA da placa só quando o vídeo é menor que a área em que aparece.
    pub fn apply_upscale(&self) {
        let area = (self.size_px.0 as f64, self.size_px.1 as f64);
        let k = self.media.as_ref().filter(|m| self.settings.rtx_upscale && self.gpu.rtx && !m.hdr)
            .map_or(0.0, |m| upscale_factor(m.size, area, self.view.zoom as f64 / 100.0));
        if self.engine.is_none() || self.upscale.replace(k) == k { return; }
        self.log(&format!("ampliação por IA: {k}"));
        self.set("vf", &if k > 0.0 { format!("d3d11vpp=scale={k}:scaling-mode=nvidia") } else { String::new() });
    }
    pub fn apply_passthrough(&self) { self.set("audio-spdif", if self.settings.passthrough { "ac3,eac3,dts,dts-hd,truehd" } else { "" }); }
    pub fn apply_picture(&self) {
        self.set("video-zoom", &format!("{:.4}", (self.view.zoom as f64 / 100.0).log2()));
        self.set("video-rotate", &self.view.rotation.to_string());
        self.set("video-aspect-override", crate::menu::ASPECTS[self.view.aspect].1);
        // Um shader espelha na GPU; o filtro `hflip` obrigaria a copiar os quadros para a RAM.
        let file = self.dirs.data.join("mirror.glsl");
        if self.view.mirror {
            let code = "//!HOOK MAIN\n//!BIND HOOKED\n//!DESC espelhar\nvec4 hook() { return HOOKED_tex(vec2(1.0 - HOOKED_pos.x, HOOKED_pos.y)); }\n";
            let _ = std::fs::create_dir_all(&self.dirs.data).and_then(|_| std::fs::write(&file, code));
            self.command(0, &["change-list", "glsl-shaders", "set", &file.to_string_lossy()]);
        } else {
            self.command(0, &["change-list", "glsl-shaders", "clr", ""]);
        }
    }
    /// Escolhe entre saída HDR10 e mapeamento para SDR conforme o vídeo e o monitor.
    pub fn apply_output(&mut self) {
        self.display = gfx::display(self.monitor);
        let (Some(m), Some(e)) = (&self.media, &self.engine) else { return };
        let pq = m.hdr && self.display.hdr;
        e.video.set_output(pq, m.deep && self.display.bits >= 10);
        let peak = if self.display.max_nits >= 100.0 { (self.display.max_nits as i32).to_string() } else { "auto".into() };
        self.set("target-trc", if pq { "pq" } else { "auto" });
        self.set("target-prim", if pq { "bt.2020" } else { "bt.709" });
        self.set("target-peak", if pq { &peak } else { "auto" });
    }

    /// Abre arquivos, pastas, playlists ou legendas vindos do diálogo, da linha de comando ou de um arraste.
    pub fn open_paths(&mut self, paths: Vec<PathBuf>, append: bool) {
        if self.media.is_some() && !paths.is_empty() && paths.iter().all(|p| files::is_subtitle(p)) {
            for p in &paths { self.command(SUB_USER, &["sub-add", &p.to_string_lossy(), "select"]); }
            return;
        }
        let single = paths.len() == 1 && paths[0].is_file() && files::is_media(&paths[0]);
        let mut items = files::expand(&paths);
        if items.is_empty() {
            self.toast("Nenhum vídeo encontrado");
            return;
        }
        if append {
            self.list.add(items);
            if self.media.is_none() { self.list.current = Some(0); self.load_current(None); }
            return;
        }
        let mut start = 0;
        if single {
            // Os vizinhos da pasta alimentam "próximo" e "anterior".
            let around = files::media_in(paths[0].parent().unwrap_or(Path::new(".")));
            if let Some(i) = around.iter().position(|p| *p == paths[0]) { (items, start) = (around, i); }
        }
        self.list.set(items, start);
        self.load_current(None);
    }
    pub fn load_current(&mut self, at: Option<f64>) {
        let Some(path) = self.list.current.and_then(|i| self.list.items.get(i)).map(|i| i.path.clone()) else { return self.stop() };
        self.save_position();
        if let Err(e) = self.start_engine() {
            self.log(&e);
            self.toast(&format!("Motor indisponível: {e}"));
            return;
        }
        let key = path.to_string_lossy().into_owned();
        let state = self.history.files.get(&key).cloned().unwrap_or_default();
        let resume = at.or(if self.settings.resume { state.resume_at() } else { None });
        let mut options = vec!["pause=no".to_string(), "sid=no".into(), "aid=auto".into(), "ab-loop-a=no".into(), "ab-loop-b=no".into(), format!("audio-delay={}", state.audio_delay)];
        if let Some(t) = resume { options.push(format!("start={t:.3}")); }
        self.command(0, &["loadfile", &key, "replace", "-1", &options.join(",")]);
        self.set("pause", "no");
        if let (Some(t), None) = (resume, at) { self.toast(&format!("Continuando de {}", format::time(t))); }
        self.seeker = Seeker::default();
        self.ab = (None, None);
        self.trim = None;
        self.effects.push(Effect::Title(files::name(&path)));
        let previous = self.media.take();
        self.media = Some(Media { path, pos: resume.unwrap_or(0.0), saved_at: resume.unwrap_or(0.0), speed: previous.as_ref().map_or(1.0, |m| m.speed), audio_delay: state.audio_delay, sound_only: previous.as_ref().is_some_and(|m| m.sound_only), size: previous.map_or((0.0, 0.0), |m| m.size), ..Default::default() });
        self.show_controls();
    }
    /// Apaga o último quadro da tela, para ele não reaparecer na próxima mídia.
    fn blank_video(&self, on: bool) { if let Some(e) = &self.engine { e.video.set_blank(on) } }
    pub fn stop(&mut self) {
        self.save_position();
        self.command(0, &["stop"]);
        self.blank_video(true);
        self.trim = None;
        self.media = None;
        self.keep_awake();
        self.effects.push(Effect::Title("KPlayer".into()));
        if self.pip { self.effects.push(Effect::Pip(false)); }
        self.close_menu();
        self.show_controls();
    }
    pub fn advance(&mut self, forward: bool, auto: bool) {
        let moved = if forward { self.list.next(auto) } else { self.list.previous() };
        if moved.is_some() { self.load_current(None) } else if !auto { self.toast(if forward { "Fim da playlist" } else { "Início da playlist" }) }
    }

    pub fn save_position(&mut self) {
        let Some(m) = self.media.as_mut().filter(|m| m.loaded) else { return };
        m.saved_at = m.pos;
        let f = self.history.files.entry(m.path.to_string_lossy().into_owned()).or_default();
        f.position = if m.eof { 0.0 } else { m.pos };
        f.duration = m.duration;
        f.opened = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.history.trim();
        self.save_history();
    }
    pub fn save_history(&self) {
        if let Err(e) = save(&self.dirs.data.join("history.json"), &self.history) { self.log(&format!("histórico: {e}")); }
    }
    pub fn save_settings(&self) {
        if let Err(e) = save(&self.dirs.data.join("settings.json"), &self.settings) { self.log(&format!("preferências: {e}")); }
    }
    fn file_state(&mut self) -> Option<&mut FileState> {
        let key = self.media.as_ref()?.path.to_string_lossy().into_owned();
        Some(self.history.files.entry(key).or_default())
    }

    // ---- posição -------------------------------------------------------------------------
    /// No máximo uma busca em andamento; durante ela só a posição mais recente é guardada.
    pub fn seek_to(&mut self, t: f64, exact: bool) {
        let Some(m) = &mut self.media else { return };
        let t = t.clamp(0.0, (m.duration - 0.05).max(0.0));
        m.pos = t;
        m.eof = false;
        self.dirty = true;
        if self.seeker.inflight.is_some_and(|i| i.elapsed().as_millis() < 700) {
            self.seeker.next = Some((t, exact));
            return;
        }
        self.seeker.inflight = Some(Instant::now());
        self.seeker.last = Some((t, exact));
        self.command(SEEK, &["seek", &format!("{t:.4}"), if exact { "absolute+exact" } else { "absolute+keyframes" }]);
    }
    fn seek_done(&mut self) {
        let took = self.seeker.inflight.take().map(|i| i.elapsed().as_millis());
        if let (Some(s), Some(ms)) = (&mut self.seeker.scrub, took) {
            s.done += 1;
            s.total_ms += ms;
            s.worst_ms = s.worst_ms.max(ms);
            s.coarse |= ms > LATE_MS;
        }
        if let Some((t, exact)) = self.seeker.next.take() { self.seek_to(t, exact); }
    }
    pub fn scrub_start(&mut self) {
        if self.media.is_none() { return; }
        self.seeker.scrub = Some(Scrub::default());
        self.set("pause", "yes");
    }
    pub fn scrub_to(&mut self, t: f64) {
        let Some(s) = &mut self.seeker.scrub else { return };
        // Vídeo pesado demais para quadros exatos: abandona a busca atrasada e segue pelos quadros-chave.
        if !s.coarse && self.seeker.inflight.is_some_and(|i| i.elapsed().as_millis() > LATE_MS) {
            s.coarse = true;
            self.seeker.inflight = None;
            self.seeker.next = None;
        }
        let coarse = s.coarse;
        self.seek_to(t, !coarse);
    }
    /// Termina o arraste no quadro exato e retoma a reprodução, se era o caso.
    pub fn scrub_end(&mut self, t: Option<f64>) {
        let Some(s) = self.seeker.scrub.take() else { return };
        self.log(&format!("arraste: {} buscas, {} ms em média, {} no pior caso{}", s.done, s.total_ms / s.done.max(1) as u128, s.worst_ms, if s.coarse { ", quadros-chave" } else { "" }));
        if let Some(t) = t {
            let at = self.seeker.next.or(self.seeker.last);
            let same = at.zip(self.media.as_ref()).is_some_and(|((p, exact), m)| exact && (p - t.clamp(0.0, (m.duration - 0.05).max(0.0))).abs() < 0.001);
            if !same { self.seek_to(t, true); }
        }
        let Some(m) = &self.media else { return };
        let (paused, eof) = (m.paused, m.eof);
        self.set("pause", if paused { "yes" } else { "no" });
        if eof { self.ended(); }
    }
    pub fn seek_by(&mut self, d: f64) {
        let Some(t) = self.media.as_ref().map(|m| m.pos + d) else { return };
        self.seek_to(t, true);
        if let Some(m) = &self.media {
            let s = format!("{} / {}", format::time(m.pos), format::time(m.duration));
            self.toast(&s);
        }
    }
    pub fn play_pause(&mut self) {
        let Some(m) = &mut self.media else { return };
        // Durante um corte, reproduzir recomeça do início do trecho.
        let restart = self.trim.filter(|t| m.paused && !(t.a - 0.05..t.b - 0.1).contains(&m.pos)).map(|t| t.a);
        let start = m.paused && self.trim.is_some();
        if m.eof || restart.is_some() {
            m.paused = false;
            if start { self.trim_loop(true); }
            self.seek_to(restart.unwrap_or(0.0), true);
            self.set("pause", "no");
            self.dirty = true;
            return;
        }
        m.paused = !m.paused;
        let p = m.paused;
        if start { self.trim_loop(true); }
        self.set("pause", if p { "yes" } else { "no" });
        self.keep_awake();
        if p { self.save_position(); }
        self.show_controls();
    }

    // ---- faixas --------------------------------------------------------------------------
    pub fn select_sub(&mut self, id: Option<i64>, by_user: bool) {
        let Some(m) = &mut self.media else { return };
        if id.is_none() { m.last_sub = m.sub().map(|t| t.id).or(m.last_sub); }
        for t in m.tracks.iter_mut().filter(|t| !t.audio) { t.selected = Some(t.id) == id; }
        let track = m.sub().cloned();
        self.set("sid", &id.map_or("no".into(), |i| i.to_string()));
        let key = track.as_ref().map(|t| t.key.clone());
        if by_user {
            if let Some(f) = self.file_state() { f.sub_track = Some(key.clone().unwrap_or_default()); }
            self.save_history();
            self.toast(&track.map_or("Legendas desativadas".into(), |t| format!("Legenda: {}", t.label)));
        }
        let delay = key.and_then(|k| self.file_state().and_then(|f| f.sub_delays.get(&k).copied())).unwrap_or(0.0);
        if let Some(m) = &mut self.media { m.sub_delay = delay; }
        self.set("sub-delay", &delay.to_string());
        self.dirty = true;
    }
    pub fn toggle_sub(&mut self) {
        let Some(m) = &self.media else { return };
        if m.sub().is_some() { return self.select_sub(None, true); }
        match m.last_sub.or_else(|| m.of(false).next().map(|t| t.id)) {
            Some(id) => self.select_sub(Some(id), true),
            None => self.toast("Nenhuma legenda disponível"),
        }
    }
    pub fn cycle_sub(&mut self) {
        let Some(m) = &self.media else { return };
        let ids: Vec<i64> = m.of(false).map(|t| t.id).collect();
        if ids.is_empty() { return self.toast("Nenhuma legenda disponível"); }
        let next = match m.sub() { None => Some(ids[0]), Some(t) => ids.iter().position(|i| *i == t.id).and_then(|p| ids.get(p + 1)).copied() };
        self.select_sub(next, true);
    }
    pub fn select_audio(&mut self, id: i64) {
        let Some(m) = &mut self.media else { return };
        for t in m.tracks.iter_mut().filter(|t| t.audio) { t.selected = t.id == id; }
        let label = m.of(true).find(|t| t.id == id).map(|t| t.label.clone()).unwrap_or_default();
        self.set("aid", &id.to_string());
        self.toast(&format!("Áudio: {label}"));
    }
    pub fn cycle_audio(&mut self) {
        let Some(m) = &self.media else { return };
        let v: Vec<(i64, bool)> = m.of(true).map(|t| (t.id, t.selected)).collect();
        if v.is_empty() { return self.toast("Nenhuma faixa de áudio"); }
        let i = v.iter().position(|t| t.1).map_or(0, |i| (i + 1) % v.len());
        self.select_audio(v[i].0);
    }
    pub fn set_sub_delay(&mut self, v: f64) {
        let v = (v * 1000.0).round() / 1000.0;
        let Some(key) = self.media.as_ref().and_then(|m| m.sub()).map(|t| t.key.clone()) else { return self.toast("Nenhuma legenda ativa") };
        if let Some(m) = &mut self.media { m.sub_delay = v; }
        self.set("sub-delay", &v.to_string());
        if let Some(f) = self.file_state() {
            if v == 0.0 { f.sub_delays.remove(&key); } else { f.sub_delays.insert(key, v); }
        }
        self.save_history();
        self.toast(&format::subtitle_feedback(v));
    }
    pub fn set_audio_delay(&mut self, v: f64) {
        let v = (v * 1000.0).round() / 1000.0;
        let Some(m) = &mut self.media else { return };
        m.audio_delay = v;
        self.set("audio-delay", &v.to_string());
        if let Some(f) = self.file_state() { f.audio_delay = v; }
        self.save_history();
        self.toast(&format::audio_feedback(v));
    }
    fn pick_sub(&mut self) {
        self.refresh_tracks();
        let Some(m) = &mut self.media else { return };
        if m.picked { return; }
        m.picked = true;
        let wanted = self.file_state().and_then(|f| f.sub_track.clone());
        let Some(m) = &self.media else { return };
        let id = match wanted {
            Some(k) if k.is_empty() => None,
            Some(k) if m.of(false).any(|t| t.key == k) => m.of(false).find(|t| t.key == k).map(|t| t.id),
            _ => {
                let c: Vec<_> = m.of(false).map(|t| subtitles::Candidate { id: t.id, lang: t.lang.clone(), forced: t.forced, external: t.external, default: t.default }).collect();
                subtitles::pick(&c, &self.settings.sub_langs)
            }
        };
        self.select_sub(id, false);
    }
    fn refresh_tracks(&mut self) {
        if let Some(n) = self.engine.as_ref().and_then(|e| e.mpv.get("track-list").ok()) {
            if let Some(m) = &mut self.media { m.tracks = parse_tracks(&n); }
        }
    }

    // ---- eventos -------------------------------------------------------------------------
    pub fn drain_events(&mut self) {
        while let Some(e) = self.engine.as_ref().and_then(|e| e.mpv.poll(0.0)) { self.on_event(e); }
    }
    fn on_event(&mut self, e: Event) {
        match e {
            Event::Property { id, value } => self.on_property(PROPS[(id - 1) as usize], value),
            Event::PlaybackRestart => self.seek_done(),
            Event::Reply { id: SEEK, error: Some(_) } => self.seek_done(),
            Event::Reply { id: SUB_AUTO, .. } => {
                if let Some(m) = &mut self.media { m.pending_subs = m.pending_subs.saturating_sub(1); if m.pending_subs == 0 { self.pick_sub(); } }
            }
            Event::Reply { id: SUB_USER, error } => {
                if error.is_some() { return self.toast("Não foi possível ler a legenda"); }
                self.refresh_tracks();
                let id = self.media.as_ref().and_then(|m| m.sub()).map(|t| t.id);
                if id.is_some() { self.select_sub(id, true); }
            }
            Event::Reply { id: SHOT, error } => self.toast(if error.is_none() { "Captura salva em Imagens\\KPlayer" } else { "Não foi possível salvar a captura" }),
            Event::Reply { error: Some(e), .. } => self.log(&e),
            Event::FileLoaded => {
                self.log_memory("arquivo carregado");
                self.errors = 0;
                let Some(m) = &mut self.media else { return };
                m.loaded = true;
                let subs = subtitles::find_external(&m.path);
                m.pending_subs = subs.len();
                for s in &subs {
                    let title = match (s.lang, s.forced) {
                        (Some(l), _) => subtitles::language_name(l),
                        (None, true) => "Legenda forçada".into(),
                        (None, false) => files::name(&s.path),
                    };
                    self.command(SUB_AUTO, &["sub-add", &s.path.to_string_lossy(), "auto", &title, s.lang.unwrap_or("")]);
                }
                if subs.is_empty() { self.pick_sub(); }
                self.save_position();
                self.keep_awake();
                self.show_controls();
            }
            Event::EndFile { reason: EndReason::Error, error } => {
                let name = self.media.as_ref().map(|m| files::name(&m.path)).unwrap_or_default();
                self.log(&format!("{name}: {}", error.unwrap_or_default()));
                self.media = None;
                self.errors += 1;
                if self.errors < self.list.items.len() && self.list.next(false).is_some() { self.load_current(None); } else { self.stop(); }
                self.toast(&format!("Não foi possível abrir {name}"));
            }
            Event::Log { text, .. } => {
                // Alguns formatos (como 4:2:2) não são aceitos: o motor segue sem o filtro.
                if text.contains("Disabling filter d3d11vpp") { self.upscale.set(0.0); }
                self.log(&text);
            }
            _ => {}
        }
    }
    fn ended(&mut self) {
        if let Some(t) = self.trim { return self.seek_to(t.a, true); }
        if self.list.repeat == kplayer_core::playlist::Repeat::One { return self.seek_to(0.0, true); }
        self.save_position();
        self.advance(true, true);
        self.keep_awake();
        self.show_controls_if_paused();
    }
    fn on_property(&mut self, name: &str, v: Node) {
        let dragging = self.drag_timeline() || matches!(self.drag, crate::app::Drag::Trim(_));
        let Some(m) = &mut self.media else { return };
        self.dirty |= name != "time-pos";
        match name {
            "pause" if self.seeker.scrub.is_some() => {}
            "pause" => { m.paused = v.flag(); self.keep_awake(); self.show_controls_if_paused(); }
            "time-pos" => {
                let (Some(t), None) = (v.f64(), self.seeker.inflight) else { return };
                if dragging { return; }
                let before = m.pos;
                m.pos = t;
                let px = |t: f64| (t / m.duration.max(1.0) * 700.0) as i64;
                self.dirty |= t as i64 != before as i64 || px(t) != px(before);
                if (t - m.saved_at).abs() > 60.0 && m.loaded { self.save_position(); }
            }
            "duration" => {
                m.duration = v.f64().unwrap_or(0.0);
                let d = m.duration;
                if let Some(i) = self.list.current.and_then(|i| self.list.items.get_mut(i)) { i.duration = (d > 0.0).then_some(d); }
            }
            "track-list" => {
                m.tracks = parse_tracks(&v);
                // O tamanho vem da mídia anterior; quem diz se há imagem é a lista de faixas. A volta ao vídeo
                // acontece em "video-params", já com o primeiro quadro pronto.
                let kinds: Vec<_> = v.array().iter().filter_map(|t| t.get("type").str()).collect();
                if !m.sound_only && kinds.contains(&"audio") && !kinds.contains(&"video") {
                    m.sound_only = true;
                    self.blank_video(true);
                    self.show_controls();
                }
            }
            "chapter-list" => m.chapters = v.array().iter().enumerate().map(|(i, c)| {
                (c.get("time").f64().unwrap_or(0.0), c.get("title").str().filter(|t| !t.is_empty()).map_or_else(|| format!("Capítulo {}", i + 1), Into::into))
            }).collect(),
            "eof-reached" => {
                m.eof = v.flag() && m.loaded;
                // Chegar ao fim arrastando só conta ao soltar.
                if m.eof && self.seeker.scrub.is_none() { self.ended(); }
            }
            "video-params" => {
                let (Some(w), Some(h)) = (v.get("dw").f64(), v.get("dh").f64()) else { return };
                let turned = v.get("rotate").i64().unwrap_or(0) % 180 != 0;
                let first = m.size == (0.0, 0.0);
                m.size = if turned { (h, w) } else { (w, h) };
                m.sound_only = false;
                m.hdr = matches!(v.get("gamma").str(), Some("pq" | "hlg"));
                let f = v.get("hw-pixelformat").str().or(v.get("pixelformat").str()).unwrap_or("");
                m.deep = ["p010", "p012", "p016", "10", "12"].iter().any(|d| f.contains(d)) && f != "nv12";
                let size = m.size;
                self.blank_video(false);
                self.apply_output();
                if first { self.effects.push(Effect::Fit(size.0, size.1)); }
                self.schedule_upscale();
            }
            "hwdec-current" => m.hwdec = v.str().unwrap_or("no").to_string(),
            "speed" => m.speed = v.f64().unwrap_or(1.0),
            _ => {}
        }
    }
    pub fn screenshot(&mut self) {
        if self.media.is_none() { return; }
        let _ = std::fs::create_dir_all(&self.dirs.pictures);
        self.command(SHOT, &["screenshot", "subtitles"]);
    }
    /// Leituras síncronas: só com o painel de estatísticas aberto.
    pub fn stats_lines(&self) -> Vec<(&'static str, String)> {
        let (Some(e), Some(m)) = (&self.engine, &self.media) else { return vec![] };
        let g = |k: &str| e.mpv.get(k).ok();
        let s = |k: &str| g(k).and_then(|n| n.str().map(str::to_string)).unwrap_or("—".into());
        let f = |k: &str| g(k).and_then(|n| n.f64()).unwrap_or(0.0);
        let p = g("video-params").unwrap_or_default();
        let ps = |k: &str| p.get(k).str().unwrap_or("—").to_string();
        let out = if m.hdr && self.display.hdr { format!("HDR10 · {:.0} nits", self.display.max_nits) } else if m.hdr { "SDR (tone mapping)".into() } else { "SDR".into() };
        vec![
            ("Vídeo", format!("{} · {}×{}", s("video-codec"), f("width"), f("height"))),
            ("Decodificação", if m.hwdec == "no" || m.hwdec.is_empty() { "software".into() } else { m.hwdec.clone() }),
            ("Formato", p.get("hw-pixelformat").str().map_or_else(|| ps("pixelformat"), Into::into)),
            ("Cor", format!("{} · {} · {}", ps("primaries"), ps("gamma"), ps("colorlevels"))),
            ("Saída", format!("{out} · {} bits", self.display.bits)),
            ("Ampliação", match self.upscale.get() { k if k > 0.0 => format!("IA da RTX, {k}×"), _ => "comum".into() }),
            ("Quadros/s", format!("{:.3} (medido {:.2})", f("container-fps"), f("estimated-vf-fps"))),
            ("Descartados", format!("{} decodificação · {} saída", f("decoder-frame-drop-count"), f("frame-drop-count"))),
            ("Bitrate", format!("{:.1} Mb/s", f("video-bitrate") / 1e6)),
            ("Áudio", format!("{} · {} Hz · {} canais", s("audio-codec-name"), g("audio-params").map_or(0, |a| a.get("samplerate").i64().unwrap_or(0)), g("audio-params").map_or(0, |a| a.get("channel-count").i64().unwrap_or(0)))),
            ("A/V", format!("{:+.3} s", f("avsync"))),
            ("Memória", format!("{:.0} MB", crate::window::private_memory() as f64 / 1048576.0)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::upscale_factor;
    #[test]
    fn upscales_only_when_enlarging() {
        let (hd, uhd) = ((1920.0, 1080.0), (3840.0, 2160.0));
        assert_eq!(upscale_factor(hd, hd, 1.0), 0.0);
        assert_eq!(upscale_factor(hd, uhd, 1.0), 2.0);
        assert_eq!(upscale_factor(uhd, uhd, 2.0), 0.0);
        assert_eq!(upscale_factor((1280.0, 720.0), uhd, 1.0), 3.0);
        assert_eq!(upscale_factor((640.0, 360.0), uhd, 1.0), 4.0);
        assert_eq!(upscale_factor((2560.0, 1440.0), uhd, 1.0), 1.5);
        assert_eq!(upscale_factor((0.0, 0.0), uhd, 1.0), 0.0);
    }
}

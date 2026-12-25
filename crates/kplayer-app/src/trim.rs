//! Corte de um trecho para um arquivo novo. O original só é lido.
//!
//! O trecho é recodificado: copiar os dados sem recodificar só permite começar em um
//! quadro-chave, segundos antes do ponto escolhido.
use crate::app::{App, Effect};
use kplayer_core::{files, format};
use kplayer_mpv::{EndReason, Event, Mpv, Node};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::Power::*;

/// Menor trecho permitido, em segundos.
const MIN: f64 = 0.3;

/// Seleção em andamento. `end` indica a última alça usada, que as setas ajustam.
#[derive(Clone, Copy)]
pub struct Trim { pub a: f64, pub b: f64, pub end: bool }

#[derive(Default)]
struct Shared { cancel: AtomicBool, percent: AtomicU32, result: Mutex<Option<Result<PathBuf, String>>> }
pub struct Export { shared: Arc<Shared>, worker: Option<std::thread::JoinHandle<()>>, pub closing: bool }
impl Export {
    pub fn percent(&self) -> u32 { self.shared.percent.load(Relaxed) }
}
impl Drop for Export {
    /// Cancela e espera: o arquivo temporário é sempre apagado.
    fn drop(&mut self) {
        self.shared.cancel.store(true, Relaxed);
        if let Some(w) = self.worker.take() { let _ = w.join(); }
    }
}

struct Job { dll: PathBuf, src: PathBuf, out: PathBuf, a: f64, b: f64, aid: String, deep: bool, hdr: bool, wide: bool, color: String }
struct Codec { name: &'static str, options: &'static str, pixels: &'static str }

// NV12 e P010 são os formatos nativos das placas: outros custariam uma conversão que dobra o tempo em 4K.
const NVENC: &str = "rc=vbr,cq=19,b=0,preset=p5";
const MF_HW: &str = "rate_control=quality,quality=85,hw_encoding=1";
/// Codificadores em ordem de preferência. O primeiro cujo resultado passa na conferência vence.
fn codecs(deep: bool, hdr: bool, wide: bool) -> Vec<Codec> {
    let c = |name, options, pixels| Codec { name, options, pixels };
    let mut v = vec![];
    if deep || hdr {
        v.extend([c("hevc_nvenc", NVENC, "p010"), c("hevc_amf", "rc=cqp,qp_i=19,qp_p=21", "p010"), c("hevc_qsv", "global_quality=19", "p010")]);
        // HDR em 8 bits sairia com cores erradas: melhor avisar que falhou.
        if hdr { return v; }
    }
    if wide {
        v.extend([c("hevc_nvenc", NVENC, "nv12"), c("hevc_mf", MF_HW, "nv12")]);
    } else {
        v.extend([c("h264_nvenc", NVENC, "nv12"), c("h264_mf", MF_HW, "nv12"), c("h264_mf", "rate_control=quality,quality=85", "nv12")]);
    }
    v
}
/// Traduz as cores do mpv para as opções do codificador, que sozinho não as registra.
fn color_options(p: &Node) -> String {
    let find = |key: &str, table: &[(&str, &'static str)]| p.get(key).str().and_then(|v| table.iter().find(|t| t.0 == v)).map(|t| t.1);
    let trc = find("gamma", &[("pq", "smpte2084"), ("hlg", "arib-std-b67"), ("bt.1886", "bt709"), ("srgb", "iec61966-2-1")]);
    let prim = find("primaries", &[("bt.709", "bt709"), ("bt.2020", "bt2020"), ("bt.601-525", "smpte170m"), ("bt.601-625", "bt470bg"), ("display-p3", "smpte432")]);
    let matrix = find("colormatrix", &[("bt.709", "bt709"), ("bt.2020-ncl", "bt2020nc"), ("bt.601", "smpte170m")]);
    [("color_trc", trc), ("color_primaries", prim), ("colorspace", matrix)].iter().filter_map(|(k, v)| v.map(|v| format!(",{k}={v}"))).collect()
}
/// Primeiro nome livre: `nome (corte).mp4`, `nome (corte 2).mp4`…
fn free_name(dir: &Path, stem: &str) -> PathBuf {
    (1..).map(|i| dir.join(if i == 1 { format!("{stem} (corte).mp4") } else { format!("{stem} (corte {i}).mp4") })).find(|p| !p.exists()).unwrap()
}

/// Um corte nunca pode ser gravado sobre o original, mesmo escrito de outra forma.
fn same_file(a: &Path, b: &Path) -> bool {
    a == b || std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b)
}

impl Job {
    fn run(&self, shared: &Shared, notify: &dyn Fn()) -> Result<PathBuf, String> {
        // Na pasta de destino, para o nome final ser dado sem copiar os dados.
        let tmp = self.out.with_file_name(format!("~kplayer-{}.tmp", std::process::id()));
        std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut why = String::new();
        for c in codecs(self.deep, self.hdr, self.wide) {
            shared.percent.store(0, Relaxed);
            let r = self.encode(&c, &tmp, shared, notify).and_then(|_| self.verify(&tmp));
            if shared.cancel.load(Relaxed) { break; }
            match r {
                Ok(()) => {
                    return std::fs::rename(&tmp, &self.out).map(|_| self.out.clone()).map_err(|e| { let _ = std::fs::remove_file(&tmp); e.to_string() });
                }
                Err(e) => why += &format!("[{}: {e}] ", c.name),
            }
        }
        let _ = std::fs::remove_file(&tmp);
        Err(why)
    }
    fn encode(&self, c: &Codec, out: &Path, shared: &Shared, notify: &dyn Fn()) -> Result<(), String> {
        let mpv = Mpv::load(&self.dll).map_err(|e| e.0)?;
        let options = [
            ("config", "no"), ("terminal", "no"), ("load-scripts", "no"), ("ytdl", "no"), ("sub-auto", "no"), ("audio-file-auto", "no"), ("cover-art-auto", "no"),
            ("autocreate-playlist", "no"), ("sid", "no"), ("aid", &self.aid), ("audio-channels", "auto"), ("hwdec", "auto-copy"), ("cache", "no"),
            ("demuxer-max-bytes", "48MiB"), ("demuxer-max-back-bytes", "1MiB"),
            ("start", &format!("{:.4}", self.a)), ("end", &format!("{:.4}", self.b)),
            ("o", &out.to_string_lossy()), ("of", "mp4"), ("ofopts", "movflags=+faststart"),
            ("ovc", c.name), ("ovcopts", &format!("{}{}", c.options, self.color)), ("vf", &format!("format=fmt={}", c.pixels)), ("oac", "aac"), ("oacopts", "b=256k"),
        ];
        for (k, v) in options { mpv.set_option(k, v).map_err(|e| e.0)?; }
        mpv.initialize().map_err(|e| e.0)?;
        let _ = mpv.request_log("error");
        mpv.observe(1, "time-pos").map_err(|e| e.0)?;
        mpv.command_async(0, &["loadfile", &self.src.to_string_lossy()]).map_err(|e| e.0)?;
        let mut fault = None;
        loop {
            if shared.cancel.load(Relaxed) { return Err("cancelado".into()); }
            match mpv.poll(0.1) {
                Some(Event::Property { value, .. }) => if let Some(t) = value.f64() {
                    let p = ((t - self.a) / (self.b - self.a) * 100.0).clamp(0.0, 99.0) as u32;
                    if p > shared.percent.fetch_max(p, Relaxed) { notify(); }
                },
                Some(Event::Log { text, .. }) if text.starts_with("[vo/lavc]") || text.starts_with("[encode]") => { fault.get_or_insert(text); }
                Some(Event::EndFile { reason: EndReason::Error, error }) => return Err(fault.or(error).unwrap_or_default()),
                Some(Event::EndFile { .. } | Event::Shutdown) => break,
                _ => {}
            }
        }
        // O índice do MP4 só é gravado quando o motor termina.
        drop(mpv);
        fault.map_or(Ok(()), Err)
    }
    /// Reabre o resultado: um codificador pode falhar e ainda deixar um arquivo só com áudio.
    fn verify(&self, out: &Path) -> Result<(), String> {
        let mpv = Mpv::load(&self.dll).map_err(|e| e.0)?;
        for (k, v) in [("config", "no"), ("terminal", "no"), ("vo", "null"), ("ao", "null"), ("pause", "yes"), ("hwdec", "no"), ("load-scripts", "no"), ("ytdl", "no"), ("autocreate-playlist", "no")] {
            mpv.set_option(k, v).map_err(|e| e.0)?;
        }
        mpv.initialize().map_err(|e| e.0)?;
        mpv.command_async(0, &["loadfile", &out.to_string_lossy()]).map_err(|e| e.0)?;
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            match mpv.poll(0.1) {
                Some(Event::FileLoaded) => {
                    let got = mpv.get("duration").ok().and_then(|d| d.f64()).unwrap_or(0.0);
                    let tracks = mpv.get("track-list").unwrap_or_default();
                    let has = |kind| tracks.array().iter().any(|t| t.get("type").str() == Some(kind));
                    if !has("video") || (self.aid != "no" && !has("audio")) { return Err("faixa ausente".into()); }
                    let want = self.b - self.a;
                    // O fim do arquivo pode ter áudio e vídeo de tamanhos diferentes.
                    return if got < want * 0.95 - 0.5 || got > want + 0.5 { Err(format!("duração {got:.2} em vez de {want:.2}")) } else { Ok(()) };
                }
                Some(Event::EndFile { error, .. }) => return Err(error.unwrap_or("ilegível".into())),
                _ => {}
            }
        }
        Err("conferência não respondeu".into())
    }
}

impl App {
    pub fn trim_toggle(&mut self) {
        if self.trim.is_some() { return self.trim_cancel(); }
        let Some(m) = self.media.as_mut().filter(|m| m.loaded) else { return };
        if !m.has_image() || m.duration < 2.0 * MIN { return self.toast("Este arquivo não pode ser cortado"); }
        if self.export.is_some() { return self.toast("Aguarde a cópia atual terminar"); }
        let b = m.duration;
        m.paused = true;
        self.set("pause", "yes");
        self.close_menu();
        if self.list_open.target() > 0.0 { self.toggle_list(); }
        if self.pip { self.effects.push(Effect::Pip(false)); }
        self.ab = (None, None);
        self.trim = Some(Trim { a: 0.0, b, end: false });
        self.trim_loop(false);
        self.show_controls();
        self.dirty = true;
    }
    pub fn trim_cancel(&mut self) {
        self.trim = None;
        self.trim_loop(false);
        // Parado no fim do laço, o mpv se considera no fim do arquivo; a busca o tira desse estado.
        if let Some(p) = self.media.as_ref().map(|m| m.pos) { self.seek_to(p, true); }
        self.show_controls();
        self.dirty = true;
    }
    pub fn trim_changed(&self) -> bool {
        self.trim.zip(self.media.as_ref()).is_some_and(|(t, m)| t.a > 0.01 || t.b < m.duration - 0.01)
    }
    /// Durante a reprodução, repete só o trecho. Com as alças em movimento o laço fica desligado,
    /// porque ele também limita as buscas.
    pub fn trim_loop(&self, on: bool) {
        let v = |x: Option<f64>| x.map_or("no".to_string(), |x| format!("{x:.4}"));
        let t = self.trim.filter(|_| on);
        self.set("ab-loop-a", &v(t.map(|t| t.a)));
        self.set("ab-loop-b", &v(t.map(|t| t.b)));
    }
    /// Move uma alça e mostra o quadro correspondente.
    pub fn trim_set(&mut self, end: bool, v: f64) {
        let (Some(t), Some(m)) = (&mut self.trim, &mut self.media) else { return };
        t.end = end;
        if end { t.b = v.clamp(t.a + MIN, m.duration.max(t.a + MIN)) } else { t.a = v.clamp(0.0, (t.b - MIN).max(0.0)) }
        let show = if end { t.b - 0.05 } else { t.a };
        if !m.paused {
            m.paused = true;
            self.set("pause", "yes");
        }
        self.trim_loop(false);
        self.seek_to(show, true);
    }
    pub fn trim_nudge(&mut self, d: f64) {
        if let Some(t) = self.trim { self.trim_set(t.end, if t.end { t.b } else { t.a } + d) }
    }
    pub fn trim_mark(&mut self, end: bool) {
        if let Some(p) = self.media.as_ref().map(|m| m.pos) { self.trim_set(end, p) }
    }
    /// Pergunta onde salvar. A resposta chega em `trim_export`.
    pub fn trim_save(&mut self) {
        if !self.trim_changed() { return self.toast("Mova as alças para escolher o trecho"); }
        let Some(src) = self.media.as_ref().map(|m| m.path.clone()) else { return };
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        self.effects.push(Effect::SaveCopy(free_name(src.parent().unwrap_or(Path::new(".")), &stem)));
    }
    pub fn trim_export(&mut self, mut out: PathBuf) {
        if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) {
            // A janela só confirmou a substituição do nome sem a extensão.
            out.as_mut_os_string().push(".mp4");
            if out.exists() { return self.toast_for("Já existe um arquivo com esse nome", 4000); }
        }
        if self.media.as_ref().is_some_and(|m| same_file(&m.path, &out)) { return self.toast_for("Escolha outro nome: o vídeo original não é alterado", 4000); }
        let (Some(t), Some(m), Some(e)) = (self.trim, &self.media, &self.engine) else { return };
        let params = e.mpv.get("video-params").unwrap_or_default();
        let job = Job {
            dll: self.dll.clone(), src: m.path.clone(), out, a: t.a, b: t.b,
            aid: m.of(true).find(|t| t.selected).map_or("no".into(), |t| t.id.to_string()),
            deep: m.deep, hdr: m.hdr, wide: m.size.0.max(m.size.1) > 4096.0, color: color_options(&params),
        };
        self.log(&format!("corte de {:.3} a {:.3}", t.a, t.b));
        let shared = Arc::new(Shared::default());
        let (s, hwnd) = (shared.clone(), self.hwnd.0 as usize);
        let worker = std::thread::Builder::new().name("kplayer-trim".into()).spawn(move || {
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED); }
            let notify = || crate::window::post(hwnd, crate::window::WM_APP_REDRAW, 0);
            let r = job.run(&s, &notify);
            *s.result.lock().unwrap() = Some(r);
            notify();
        });
        match worker {
            Ok(w) => self.export = Some(Export { shared, worker: Some(w), closing: false }),
            Err(e) => { self.log(&format!("corte: {e}")); return self.toast("Não foi possível salvar a cópia"); }
        }
        self.trim_cancel();
    }
    /// Recebe o resultado, quando houver.
    pub fn export_poll(&mut self) {
        let Some(r) = self.export.as_ref().and_then(|e| e.shared.result.lock().unwrap().take()) else { return };
        self.export = None;
        match r {
            Ok(p) => { self.log(&format!("corte salvo: {}", p.display())); self.toast_for(&format!("Cópia salva: {}", files::name(&p)), 4000); }
            Err(e) => { self.log(&format!("corte: {e}")); self.toast_for("Não foi possível salvar a cópia", 4000); }
        }
    }
    pub fn export_cancel(&mut self) {
        if self.export.take().is_some() { self.toast("Cópia cancelada"); }
    }
    /// O primeiro pedido para fechar durante uma cópia só avisa; o segundo cancela e fecha.
    pub fn hold_close(&mut self) -> bool {
        let Some(e) = self.export.as_mut().filter(|e| !e.closing) else { return false };
        e.closing = true;
        self.show_controls();
        self.toast_for("Salvando a cópia. Feche de novo para cancelar.", 4000);
        true
    }
    pub fn trim_label(&self) -> String {
        self.trim.map_or(String::new(), |t| format!("{} – {}   ({})", format::precise(t.a), format::precise(t.b), format::precise(t.b - t.a)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hdr_never_falls_back_to_8_bits() {
        assert!(codecs(true, true, false).iter().all(|c| c.pixels.contains("10")));
        assert!(codecs(true, false, false).iter().any(|c| c.name == "h264_mf"));
    }
    #[test]
    fn original_is_recognized() {
        let f = std::env::temp_dir().join(format!("kp-orig-{}.mp4", std::process::id()));
        std::fs::write(&f, "").unwrap();
        assert!(same_file(&f, Path::new(&f.to_string_lossy().to_uppercase())));
        assert!(!same_file(&f, &f.with_extension("novo.mp4")));
        std::fs::remove_file(f).unwrap();
    }
    #[test]
    fn names_never_overwrite() {
        let d = std::env::temp_dir().join(format!("kp-trim-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for want in ["v (corte).mp4", "v (corte 2).mp4", "v (corte 3).mp4"] {
            let p = free_name(&d, "v");
            assert_eq!(p.file_name().unwrap(), want);
            std::fs::write(p, "").unwrap();
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}

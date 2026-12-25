//! Miniaturas sob demanda. Um segundo motor, mínimo e por software, existe só enquanto o
//! cursor está na timeline e é destruído após alguns segundos ocioso.
use crate::gfx::Pixels;
use kplayer_mpv::{Event, Mpv, RenderContext};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const WIDTH: usize = 192;
const CACHE: usize = 48;

#[derive(Clone, PartialEq)]
pub struct Key { pub path: PathBuf, pub second: i64 }
pub struct Thumbs { tx: Sender<(Key, f64)>, rx: Receiver<(Key, Arc<Pixels>)>, cache: Vec<(u64, Key, Arc<Pixels>)>, asked: Option<Key>, serial: u64 }

impl Thumbs {
    pub fn new(dll: PathBuf, notify: impl Fn() + Send + 'static) -> Self {
        let (tx, jobs) = channel();
        let (out, rx) = channel();
        std::thread::Builder::new().name("kplayer-thumbs".into()).spawn(move || worker(dll, jobs, out, notify)).expect("thread de miniaturas");
        Self { tx, rx, cache: vec![], asked: None, serial: 0 }
    }
    /// Devolve a miniatura do cache ou a solicita. O último pedido substitui os anteriores.
    pub fn get(&mut self, key: Key, aspect: f64) -> Option<(u64, Arc<Pixels>)> {
        while let Ok((k, p)) = self.rx.try_recv() {
            self.serial += 1;
            if self.cache.len() >= CACHE { self.cache.remove(0); }
            self.cache.push((self.serial, k, p));
        }
        if let Some(i) = self.cache.iter().position(|c| c.1 == key) {
            let e = self.cache.remove(i);
            let r = (e.0, e.2.clone());
            self.cache.push(e);
            return Some(r);
        }
        if self.asked.as_ref() != Some(&key) {
            self.asked = Some(key.clone());
            let _ = self.tx.send((key, aspect));
        }
        None
    }
    pub fn forget_request(&mut self) { self.asked = None; }
}

struct Engine { render: RenderContext, mpv: Mpv, path: PathBuf }
fn open(dll: &PathBuf, path: PathBuf) -> Option<Engine> {
    let mpv = Mpv::load(dll).ok()?;
    for (k, v) in [("config", "no"), ("vo", "libmpv"), ("aid", "no"), ("sid", "no"), ("sub-auto", "no"), ("hwdec", "no"), ("pause", "yes"), ("osd-level", "0"),
        ("load-scripts", "no"), ("ytdl", "no"), ("osc", "no"), ("vd-lavc-threads", "2"), ("vd-lavc-skiploopfilter", "all"), ("vd-lavc-fast", "yes"),
        ("demuxer-readahead-secs", "0"), ("demuxer-max-bytes", "8MiB"), ("demuxer-max-back-bytes", "0"), ("cache", "no"), ("sws-fast", "yes"), ("hr-seek", "no"), ("keep-open", "yes")] {
        let _ = mpv.set_option(k, v);
    }
    mpv.initialize().ok()?;
    let render = mpv.render_software().ok()?;
    mpv.command_async(0, &["loadfile", path.to_str()?]).ok()?;
    let e = Engine { render, mpv, path };
    e.wait(Duration::from_secs(4)).then_some(e)
}
impl Engine {
    fn wait(&self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            match self.mpv.poll(0.05) {
                Some(Event::PlaybackRestart) => return true,
                Some(Event::EndFile { .. }) | Some(Event::Shutdown) => return false,
                _ => {}
            }
        }
        false
    }
    fn grab(&mut self, second: i64, aspect: f64) -> Option<Pixels> {
        self.mpv.command_async(0, &["seek", &second.to_string(), "absolute+keyframes"]).ok()?;
        if !self.wait(Duration::from_secs(3)) { return None; }
        let end = Instant::now() + Duration::from_millis(200);
        while !self.render.update() && Instant::now() < end { std::thread::sleep(Duration::from_millis(2)); }
        let (w, h) = if aspect >= 1.0 { (WIDTH, (WIDTH as f64 / aspect) as usize) } else { ((WIDTH as f64 * aspect) as usize, WIDTH) };
        let (w, h) = (w.max(16) & !1, h.max(16) & !1);
        // Alinhamento de 64 bytes, exigido pelo caminho rápido do conversor.
        let stride_w = w.next_multiple_of(16);
        let mut data = vec![0u8; stride_w * h * 4];
        self.render.render_bgr0(stride_w, h, &mut data).ok()?;
        self.render.report_swap();
        Some(Pixels { w: stride_w as u32, h: h as u32, data })
    }
}
fn worker(dll: PathBuf, jobs: Receiver<(Key, f64)>, out: Sender<(Key, Arc<Pixels>)>, notify: impl Fn()) {
    let mut engine: Option<Engine> = None;
    loop {
        let mut job = match jobs.recv_timeout(if engine.is_some() { Duration::from_secs(4) } else { Duration::MAX }) {
            Ok(j) => j,
            Err(RecvTimeoutError::Timeout) => { engine = None; continue }
            Err(_) => return,
        };
        while let Ok(newer) = jobs.try_recv() { job = newer; }
        let (key, aspect) = job;
        if engine.as_ref().is_none_or(|e| e.path != key.path) {
            drop(engine.take()); // Nunca dois decodificadores ao mesmo tempo.
            engine = open(&dll, key.path.clone());
        }
        if let Some(p) = engine.as_mut().and_then(|e| e.grab(key.second, aspect)) {
            if out.send((key, Arc::new(p))).is_err() { return; }
            notify();
        }
    }
}

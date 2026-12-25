//! Uso: kplayer-compat [--sw] <libmpv-2.dll> <arquivo>...
//! Imprime uma linha de tabela Markdown por arquivo e sai com 1 se algum falhar.
use kplayer_mpv::{EndReason, Event, Mpv, RenderContext};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

const W: u32 = 1280;
const H: u32 = 800; // 16:10 força barras pretas em conteúdo 16:9

struct Gpu { device: ID3D11Device, ctx: ID3D11DeviceContext, target: ID3D11Texture2D, staging: ID3D11Texture2D }

fn gpu() -> windows::core::Result<Gpu> {
    unsafe {
        let (mut device, mut ctx) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx))?;
        let (device, ctx) = (device.unwrap(), ctx.unwrap());
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: W, Height: H, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, CPUAccessFlags: 0, MiscFlags: 0,
        };
        let (mut target, mut staging) = (None, None);
        device.CreateTexture2D(&desc, None, Some(&mut target))?;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        Ok(Gpu { device, ctx, target: target.unwrap(), staging: staging.unwrap() })
    }
}

/// (variação de luma na imagem, maior valor nas barras externas, hash)
fn inspect(g: &Gpu, rect: (u32, u32, u32, u32)) -> (u8, u8, u64) {
    unsafe {
        g.ctx.CopyResource(&g.staging, &g.target);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.ctx.Map(&g.staging, 0, D3D11_MAP_READ, 0, Some(&mut m)).unwrap();
        let px = |x: u32, y: u32| std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch + x * 4) as usize), 3);
        let (mut lo, mut hi, mut bar, mut hash) = (255u8, 0u8, 0u8, 0xcbf29ce484222325u64);
        for y in (0..H).step_by(5) {
            for x in (0..W).step_by(5) {
                let p = px(x, y);
                let inside = x > rect.0 + 2 && x + 2 < rect.2 && y > rect.1 + 2 && y + 2 < rect.3;
                let outside = x + 2 < rect.0 || x > rect.2 + 2 || y + 2 < rect.1 || y > rect.3 + 2;
                if inside {
                    lo = lo.min(p[1]);
                    hi = hi.max(p[1]);
                    for b in p { hash = (hash ^ *b as u64).wrapping_mul(0x100000001b3); }
                } else if outside {
                    bar = bar.max(p[0]).max(p[1]).max(p[2]);
                }
            }
        }
        g.ctx.Unmap(&g.staging, 0);
        (hi - lo, bar, hash)
    }
}

/// Compartilhado com a thread de renderização, que nunca consulta o núcleo do mpv.
#[derive(Default)]
struct Shared { rect: Mutex<Option<(u32, u32, u32, u32)>>, frames: AtomicU32, hashes: Mutex<Vec<(u8, u8, u64)>>, stop: AtomicBool }

fn render_loop(mut r: RenderContext, g: Gpu, s: Arc<Shared>) {
    while !s.stop.load(Relaxed) {
        if !r.update() {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        unsafe { r.render_d3d11(g.target.as_raw()).expect("render") };
        r.report_swap();
        if let Some(rect) = *s.rect.lock().unwrap() {
            if s.frames.fetch_add(1, Relaxed) % 6 == 3 {
                let h = inspect(&g, rect);
                s.hashes.lock().unwrap().push(h);
            }
        }
    }
}

fn run(m: &Mpv, s: &Shared, file: &str) -> Result<String, String> {
    *s.rect.lock().unwrap() = None;
    s.hashes.lock().unwrap().clear();
    s.frames.store(0, Relaxed);
    while m.poll(0.0).is_some() {}
    m.command_async(1, &["loadfile", file, "replace"]).map_err(|e| e.0)?;
    let limit = Instant::now() + Duration::from_secs(8);
    let mut log = String::new();
    loop {
        match m.poll(0.02) {
            Some(Event::PlaybackRestart) => {
                let d = m.get("osd-dimensions").unwrap_or_default();
                let v = |k| d.get(k).i64().unwrap_or(0).max(0) as u32;
                *s.rect.lock().unwrap() = Some((v("ml"), v("mt"), W - v("mr"), H - v("mb")));
            }
            Some(Event::EndFile { reason: EndReason::Error, error }) => return Err(format!("{} {log}", error.unwrap_or_default())),
            Some(Event::Log { text, .. }) => log = text,
            _ => {}
        }
        if s.hashes.lock().unwrap().len() >= 4 { break; }
        if Instant::now() > limit { return Err(format!("tempo esgotado com {} quadros {log}", s.frames.load(Relaxed))); }
    }
    let hashes = s.hashes.lock().unwrap().clone();
    let contrast = hashes.iter().map(|h| h.0).max().unwrap();
    let bar = hashes.iter().map(|h| h.1).max().unwrap();
    let moving = hashes.windows(2).any(|w| w[0].2 != w[1].2);
    if contrast < 40 { return Err(format!("imagem sem conteúdo (contraste {contrast})")); }
    if !moving { return Err("imagem congelada".into()); }
    if bar != 0 { return Err(format!("barras não são preto absoluto ({bar})")); }
    let g = |k: &str| match m.get(k) { Ok(kplayer_mpv::Node::Str(s)) => s, Ok(n) => n.i64().map(|i| i.to_string()).unwrap_or("-".into()), _ => "-".into() };
    let p = m.get("video-params").unwrap_or_default();
    Ok(format!("{} | {}x{} {} | {} | {} {}ch", g("video-format"), g("width"), g("height"),
        p.get("hw-pixelformat").str().or(p.get("pixelformat").str()).unwrap_or("?"),
        g("hwdec-current"), g("audio-codec-name"), g("audio-params/channel-count")))
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let sw = args.first().is_some_and(|a| a == "--sw");
    if sw { args.remove(0); }
    let g = gpu().expect("D3D11");
    let m = Mpv::load(std::path::Path::new(&args[0])).expect("libmpv");
    for (k, v) in [("config", "no"), ("vo", "libmpv"), ("ao", "null"), ("osd-level", "0"), ("gpu-hwdec-interop", "d3d11va"), ("hwdec", if sw { "no" } else { "auto-safe" }),
        ("background", "color"), ("background-color", "#000000"), ("load-scripts", "no"), ("keep-open", "yes")] {
        if let Err(e) = m.set_option(k, v) { eprintln!("{e}"); }
    }
    m.initialize().expect("init");
    let _ = m.request_log("error");
    let r = unsafe { m.render_d3d11(g.device.as_raw()) }.expect("backend d3d11");
    let shared = Arc::new(Shared::default());
    let thread = std::thread::spawn({ let s = shared.clone(); move || render_loop(r, g, s) });
    let mut failed = false;
    if args.get(1).is_some_and(|a| a == "--subs") {
        // args: --subs <vídeo> <legenda>...  Confere o texto realmente exibido aos 2 s.
        run(&m, &shared, &args[2]).expect("vídeo base");
        let _ = m.set_async(0, "pause", "yes");
        for f in &args[3..] {
            let _ = m.command(&["sub-add", f, "select"]);
            let _ = m.command(&["seek", "2", "absolute+exact"]);
            let end = Instant::now() + Duration::from_secs(3);
            let mut text = String::new();
            while text.is_empty() && Instant::now() < end {
                m.poll(0.05);
                text = m.get("sub-text").ok().and_then(|n| n.str().map(str::to_string)).unwrap_or_default();
            }
            failed |= text.is_empty();
            println!("| {} | {} | {text} |", std::path::Path::new(f).file_name().unwrap().to_string_lossy(), if text.is_empty() { "FALHA" } else { "OK" });
            let _ = m.command(&["sub-remove"]);
        }
        args.truncate(1);
    }
    for f in &args[1..] {
        let name = std::path::Path::new(f).file_name().unwrap().to_string_lossy().into_owned();
        match run(&m, &shared, f) {
            Ok(s) => println!("| {name} | OK | {s} |"),
            Err(e) => { failed = true; println!("| {name} | FALHA | {e} | | |") }
        }
    }
    shared.stop.store(true, Relaxed);
    let _ = thread.join();
    std::process::exit(failed as i32);
}

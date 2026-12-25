//! KPlayer — reprodutor de vídeo nativo para Windows.
#![windows_subsystem = "windows"]
mod app;
mod gfx;
mod icons;
mod menu;
mod player;
mod thumbs;
mod trim;
mod video;
mod view;
mod window;

use app::*;
use std::path::PathBuf;
use std::sync::Arc;
use windows::core::{w, Result, HSTRING};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn known(id: &windows::core::GUID) -> PathBuf {
    unsafe {
        SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok().and_then(|p| {
            let s = p.to_string().ok();
            windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
            s
        }).map(PathBuf::from).unwrap_or_default()
    }
}

fn start() -> Result<()> {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
    // Modo portátil: uma pasta `data` ao lado do executável guarda as preferências.
    let portable = exe.join("data");
    let data = std::env::var_os("KPLAYER_DATA").map(PathBuf::from)
        .unwrap_or_else(|| if portable.is_dir() { portable } else { known(&FOLDERID_RoamingAppData).join("KPlayer") });
    // `KPLAYER_DATA` isola os testes: nada é gravado nas pastas do usuário.
    let pictures = if std::env::var_os("KPLAYER_DATA").is_some() { data.join("capturas") } else { known(&FOLDERID_Pictures).join("KPlayer") };
    let dll = std::env::var_os("KPLAYER_LIBMPV").map(PathBuf::from).unwrap_or_else(|| exe.join("libmpv-2.dll"));
    let settings: kplayer_core::settings::Settings = kplayer_core::settings::load(&data.join("settings.json"));
    let history = kplayer_core::settings::load(&data.join("history.json"));

    let hwnd = window::create()?;
    let gpu = Arc::new(gfx::Gpu::new()?);
    let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
    let mut r = Default::default();
    unsafe { GetClientRect(hwnd, &mut r)? };
    let size = (r.right as u32, r.bottom as u32);
    let painter = gfx::Painter::new(gpu.clone(), hwnd, size, scale)?;
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut list = kplayer_core::playlist::Playlist::default();
    list.repeat = settings.repeat;
    list.set_shuffle(settings.shuffle);
    window::install(App {
        hwnd, monitor, display: Default::default(), gpu, painter: Some(painter), engine: None, media: None, seeker: Default::default(), list,
        settings, history, log_file: std::env::var_os("KPLAYER_LOG").map(PathBuf::from), dirs: Dirs { data, pictures }, dll,
        upscale: Default::default(), thumbs: None, trim: None, export: None, devices: vec![], errors: 0, ab: (None, None), view: ViewState { zoom: 100, rotation: 0, aspect: 0, mirror: false },
        size_px: size, scale, maximized: false, fullscreen: false, pip: false, pinned: false, drop_hover: Anim::at(0.0), hits: vec![], hot: None, pressed: None,
        glow: Default::default(), mouse: (-1.0, -1.0), drag: Drag::None, controls: Anim::at(1.0), cursor_hidden: false, tip: None, toast_text: String::new(),
        toast_anim: Anim::at(0.0), menu: vec![], menu_hover: 0, edit: None, list_open: Anim::at(0.0), list_scroll: 0.0, stats: None, sub_pos: std::cell::Cell::new(-1), dirty: true, motion: !window::reduced_motion(), effects: vec![],
    });
    window::redraw_if_needed();
    window::with(|a| a.log_memory("primeiro quadro da interface"));
    unsafe { let _ = ShowWindow(hwnd, SW_SHOWNORMAL); }

    let (mut at, mut files) = (None, vec![]);
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--at" { at = args.next().and_then(|v| v.to_str()?.parse().ok()) } else { files.push(std::path::absolute(&a).unwrap_or(a.into())) }
    }
    if !files.is_empty() {
        window::with(|a| { a.open_paths(files, false); if at.is_some() { a.load_current(at) } });
    }
    run_loop();
    Ok(())
}

/// Desenha só quando algo mudou; sem mudança, dorme até a próxima mensagem.
fn run_loop() {
    let mut m = MSG::default();
    loop {
        while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
            if m.message == WM_QUIT { return; }
            unsafe {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        // WM_QUIT pode se perder em um laço interno do Windows; a janela destruída já basta para sair.
        if window::ENDED.load(std::sync::atomic::Ordering::SeqCst) { return; }
        // INPUTAVAILABLE: acorda também com mensagens que alguém já espiou sem retirar, o que WaitMessage ignora.
        if !window::redraw_if_needed() && !window::ENDED.load(std::sync::atomic::Ordering::SeqCst) {
            unsafe { MsgWaitForMultipleObjectsEx(None, windows::Win32::System::Threading::INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE); }
        }
    }
}

fn main() {
    // O instalador procura este nome para pedir que o KPlayer seja fechado. O identificador vive até o fim do processo.
    let _running = unsafe { windows::Win32::System::Threading::CreateMutexW(None, false, w!("KPlayerRunning")) };
    unsafe { let _ = OleInitialize(None); }
    if let Err(e) = start() {
        let text = HSTRING::from(format!("O KPlayer não pôde iniciar.\n\n{}", e.message()));
        unsafe { MessageBoxW(None, &text, w!("KPlayer"), MB_ICONERROR | MB_OK); }
    }
    unsafe { OleUninitialize() };
}

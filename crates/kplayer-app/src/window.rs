//! Janela nativa sem moldura: mensagens do Windows, efeitos de janela, diálogos e arrastar-e-soltar.
use crate::app::*;
use kplayer_core::files;
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows::core::{implement, w, Ref, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_APP_MPV: u32 = WM_APP + 1;
pub const WM_APP_LOST: u32 = WM_APP + 2;
pub const WM_APP_REDRAW: u32 = WM_APP + 3;

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; static SAVED: RefCell<Saved> = const { RefCell::new(Saved { normal: None, before_pip: None, in_modal: false }) }; }
struct Saved { normal: Option<WINDOWPLACEMENT>, before_pip: Option<WINDOWPLACEMENT>, in_modal: bool }
static WAKE: AtomicBool = AtomicBool::new(false);

pub fn post(hwnd: usize, msg: u32, w: usize) { unsafe { let _ = PostMessageW(Some(HWND(hwnd as *mut c_void)), msg, WPARAM(w), LPARAM(0)); } }
/// Chamado por threads do mpv: agrupa vários avisos em uma única mensagem.
pub fn post_wake(hwnd: *mut c_void) { if !WAKE.swap(true, SeqCst) { post(hwnd as usize, WM_APP_MPV, 0) } }
pub fn install(app: App) { APP.with(|a| *a.borrow_mut() = Some(app)); }
/// Acessa o estado; devolve `None` em chamadas reentrantes.
/// A janela principal foi destruída e tudo já foi liberado.
pub static ENDED: AtomicBool = AtomicBool::new(false);
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f))) }

pub fn private_memory() -> usize {
    use windows::Win32::System::ProcessStatus::*;
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe { let _ = GetProcessMemoryInfo(windows::Win32::System::Threading::GetCurrentProcess(), (&raw mut c).cast(), n); }
    c.PrivateUsage
}
pub fn reduced_motion() -> bool {
    let mut on = windows::core::BOOL(1);
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)); }
    !on.as_bool()
}

pub fn create() -> Result<HWND> {
    unsafe {
        let inst = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(wndproc), hInstance: inst.into(),
            hIcon: LoadIconW(Some(inst.into()), PCWSTR(1 as _))?, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: w!("KPlayerWindow"), ..Default::default()
        };
        RegisterClassExW(&class);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let k = dx as f64 / 96.0;
        let (work, _) = monitor_rects(monitor);
        let r = centered(work, 960.0 * k, 540.0 * k, 0.9);
        let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("KPlayerWindow"), w!("KPlayer"), WS_OVERLAPPEDWINDOW, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(inst.into()), None)?;
        let set = |attr, v: u32| { let _ = DwmSetWindowAttribute(hwnd, attr, (&raw const v).cast(), 4); };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
        frame(hwnd, true);
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let target: IDropTarget = DropTarget.into();
        RegisterDragDrop(hwnd, &target)?;
        Ok(hwnd)
    }
}
/// Cantos e sombra nativos, sem a linha de borda do Windows. Em tela cheia, nem cantos nem sombra.
fn frame(hwnd: HWND, on: bool) {
    let set = |attr, v: u32| unsafe { let _ = DwmSetWindowAttribute(hwnd, attr, (&raw const v).cast(), 4); };
    set(DWMWA_WINDOW_CORNER_PREFERENCE, if on { DWMWCP_ROUND } else { DWMWCP_DONOTROUND }.0 as u32);
    set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
    // Uma linha de moldura mantém a sombra nativa mesmo sem área não-cliente.
    unsafe { let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyBottomHeight: on as i32, ..Default::default() }); }
}
fn monitor_rects(m: HMONITOR) -> (RECT, RECT) {
    let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { let _ = GetMonitorInfoW(m, &mut i); }
    (i.rcWork, i.rcMonitor)
}
/// Retângulo centralizado que preserva a proporção e cabe em `limit` da área.
fn centered(area: RECT, w: f64, h: f64, limit: f64) -> RECT {
    let (aw, ah) = ((area.right - area.left) as f64, (area.bottom - area.top) as f64);
    let k = (aw * limit / w).min(ah * limit / h).min(1.0);
    let (w, h) = ((w * k) as i32, (h * k) as i32);
    let (x, y) = (area.left + (aw as i32 - w) / 2, area.top + (ah as i32 - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}
fn place(hwnd: HWND, after: Option<HWND>, r: RECT, flags: SET_WINDOW_POS_FLAGS) {
    unsafe { let _ = SetWindowPos(hwnd, after, r.left, r.top, r.right - r.left, r.bottom - r.top, flags | if after.is_none() { SWP_NOZORDER } else { SWP_NOOWNERZORDER }); }
}
fn placement(hwnd: HWND) -> WINDOWPLACEMENT {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { let _ = GetWindowPlacement(hwnd, &mut p); }
    p
}
fn topmost(hwnd: HWND, on: bool) {
    unsafe { let _ = SetWindowPos(hwnd, Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
}

fn run_effects(hwnd: HWND) {
    while let Some(Some(e)) = with(|a| if a.effects.is_empty() { None } else { Some(a.effects.remove(0)) }) {
        unsafe {
            match e {
                Effect::Minimize => { let _ = ShowWindow(hwnd, SW_MINIMIZE); }
                Effect::Maximize => { let _ = ShowWindow(hwnd, if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }); }
                Effect::Close => { let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)); }
                Effect::Drag => { SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0))); }
                Effect::Capture(true) => { SetCapture(hwnd); }
                Effect::Capture(false) => { let _ = ReleaseCapture(); }
                Effect::Topmost(on) => topmost(hwnd, on),
                Effect::Title(t) => { let _ = SetWindowTextW(hwnd, &HSTRING::from(t)); }
                Effect::Fullscreen(on) => fullscreen(hwnd, on),
                Effect::Pip(on) => pip(hwnd, on),
                Effect::Fit(vw, vh) => fit(hwnd, vw, vh),
                Effect::Dialog(c) => dialog(hwnd, c),
                Effect::SaveCopy(p) => save_dialog(hwnd, &p),
                Effect::SystemMenu => system_menu(hwnd),
            }
        }
    }
}
fn fullscreen(hwnd: HWND, on: bool) {
    if with(|a| a.pip).unwrap_or(false) { pip(hwnd, false); }
    if with(|a| std::mem::replace(&mut a.fullscreen, on)) == Some(on) { return; }
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
        if on {
            SAVED.with(|s| s.borrow_mut().normal = Some(placement(hwnd)));
            SetWindowLongPtrW(hwnd, GWL_STYLE, ((style & !(WS_OVERLAPPEDWINDOW | WS_MAXIMIZE)) | WS_POPUP).0 as isize);
            frame(hwnd, false);
            let (_, full) = monitor_rects(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
            place(hwnd, None, full, SWP_FRAMECHANGED);
        } else {
            frame(hwnd, true);
            SetWindowLongPtrW(hwnd, GWL_STYLE, ((style & !WS_POPUP) | WS_OVERLAPPEDWINDOW).0 as isize);
            if let Some(p) = SAVED.with(|s| s.borrow_mut().normal.take()) { let _ = SetWindowPlacement(hwnd, &p); }
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        }
    }
    with(|a| { a.show_controls(); a.dirty = true });
}
fn pip(hwnd: HWND, on: bool) {
    if with(|a| a.fullscreen).unwrap_or(false) { fullscreen(hwnd, false); }
    if with(|a| { if a.list_open.target() > 0.0 { a.toggle_list() } std::mem::replace(&mut a.pip, on) }) == Some(on) { return; }
    unsafe {
        if on {
            SAVED.with(|s| s.borrow_mut().before_pip = Some(placement(hwnd)));
            if IsZoomed(hwnd).as_bool() { let _ = ShowWindow(hwnd, SW_RESTORE); }
            let (aspect, k) = with(|a| (a.media.as_ref().filter(|m| m.size.0 > 0.0).map_or(16.0 / 9.0, |m| m.size.0 / m.size.1), a.scale as f64)).unwrap();
            let (work, _) = monitor_rects(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST));
            let h = (400.0 * 9.0 / 16.0 * k).max(400.0 * k / aspect).min(320.0 * k);
            let (w, h, m) = ((h * aspect) as i32, h as i32, (24.0 * k) as i32);
            place(hwnd, Some(HWND_TOPMOST), RECT { left: work.right - w - m, top: work.bottom - h - m, right: work.right - m, bottom: work.bottom - m }, SWP_SHOWWINDOW);
        } else {
            if let Some(p) = SAVED.with(|s| s.borrow_mut().before_pip.take()) { let _ = SetWindowPlacement(hwnd, &p); }
            topmost(hwnd, with(|a| a.pinned).unwrap_or(false));
        }
    }
    with(|a| { a.hot = None; a.show_controls(); a.dirty = true });
}
/// Ajusta a janela ao primeiro vídeo, sem ultrapassar 80% da área útil.
fn fit(hwnd: HWND, vw: f64, vh: f64) {
    if unsafe { IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() } || with(|a| a.fullscreen || a.pip).unwrap_or(true) { return; }
    let k = with(|a| a.scale as f64).unwrap_or(1.0);
    let (work, _) = monitor_rects(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) });
    // Na escala do monitor: em um 4K a 200%, a janela ocupa a mesma fração da tela que em um 1080p a 100%.
    let grow = (640.0 / vw).max(1.0) * k;
    place(hwnd, None, centered(work, vw * grow, vh * grow, 0.8), SWP_NOACTIVATE);
}
fn system_menu(hwnd: HWND) {
    unsafe {
        let (menu, mut pt) = (GetSystemMenu(hwnd, false), POINT::default());
        let _ = GetCursorPos(&mut pt);
        let c = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None);
        if c.0 != 0 { let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(c.0 as usize), LPARAM(0)); }
    }
}
fn dialog(hwnd: HWND, c: Cmd) {
    let pattern = |e: &[&str]| HSTRING::from(e.iter().map(|x| format!("*.{x}")).collect::<Vec<_>>().join(";"));
    let media: Vec<&str> = [files::VIDEO, files::AUDIO, files::PLAYLIST].concat();
    let (video, subs) = (pattern(&media), pattern(files::SUBTITLE));
    let run = || -> Result<Vec<PathBuf>> {
        unsafe {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let base = d.GetOptions()? | FOS_FORCEFILESYSTEM;
            let filters = if c == Cmd::AddSub { [COMDLG_FILTERSPEC { pszName: w!("Legendas"), pszSpec: PCWSTR(subs.as_ptr()) }, COMDLG_FILTERSPEC { pszName: w!("Todos os arquivos"), pszSpec: w!("*.*") }] }
                else { [COMDLG_FILTERSPEC { pszName: w!("Vídeos, áudio e playlists"), pszSpec: PCWSTR(video.as_ptr()) }, COMDLG_FILTERSPEC { pszName: w!("Todos os arquivos"), pszSpec: w!("*.*") }] };
            if c == Cmd::OpenFolder { d.SetOptions(base | FOS_PICKFOLDERS)? } else { d.SetOptions(base | FOS_ALLOWMULTISELECT)?; d.SetFileTypes(&filters)? }
            d.Show(Some(hwnd))?;
            let r = d.GetResults()?;
            (0..r.GetCount()?).map(|i| {
                let s = r.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let p = PathBuf::from(s.to_string().unwrap_or_default());
                CoTaskMemFree(Some(s.0.cast()));
                Ok(p)
            }).collect()
        }
    };
    if let Ok(v) = run() { with(|a| a.open_paths(v, c == Cmd::AddFiles)); }
}

/// "Salvar como" do corte. Começa na pasta do vídeo e depois lembra a última escolhida.
fn save_dialog(hwnd: HWND, suggested: &std::path::Path) {
    let name = HSTRING::from(files::name(suggested));
    let dir = HSTRING::from(suggested.parent().unwrap_or(suggested).as_os_str());
    let run = || -> Result<PathBuf> {
        unsafe {
            let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            // Identidade própria: a pasta lembrada não se mistura com a de "Abrir vídeo".
            d.SetClientGuid(&windows::core::GUID::from_u128(0x5b0c0a53_7d0e_4c1b_9a35_2f6e1d8b7c40))?;
            d.SetOptions(d.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_STRICTFILETYPES)?;
            d.SetTitle(w!("Salvar cópia"))?;
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Vídeo MP4"), pszSpec: w!("*.mp4") }])?;
            d.SetDefaultExtension(w!("mp4"))?;
            d.SetFileName(&name)?;
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(&dir, None) { d.SetDefaultFolder(&i)?; }
            d.Show(Some(hwnd))?;
            let s = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let p = PathBuf::from(s.to_string().unwrap_or_default());
            CoTaskMemFree(Some(s.0.cast()));
            Ok(p)
        }
    };
    match run() {
        Ok(p) => { with(|a| a.trim_export(p)); }
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => {}
        Err(e) => { with(|a| { a.log(&format!("salvar como: {e}")); a.toast("Não foi possível abrir a janela de salvar") }); }
    }
}

/// Desenha se houver algo pendente. Usado pelo laço principal e pelos laços modais do Windows.
pub fn redraw_if_needed() -> bool {
    with(|a| {
        if unsafe { IsIconic(a.hwnd) }.as_bool() { return false; }
        if a.dirty || a.animating() { a.draw(); if a.animating() { a.dirty = true; } true } else { false }
    }).unwrap_or(false)
}

impl App {
    /// Mão no que é clicável, seta dupla nas alças de corte e seta no resto.
    pub fn cursor_at(&self, x: f32, y: f32) -> PCWSTR {
        match self.hit(x, y) {
            None | Some(Hit::Title | Hit::Bar | Hit::MenuPanel(_) | Hit::ListPanel) => IDC_ARROW,
            Some(Hit::TrimStart | Hit::TrimEnd) => IDC_SIZEWE,
            Some(Hit::TrimSave) if !self.trim_changed() => IDC_ARROW,
            Some(Hit::MenuValue(k)) if !self.menu.get(menu_slot(k).0).is_some_and(|m| matches!(m.rows.get(menu_slot(k).1), Some(crate::menu::Row::Step { param, .. }) if App::param_editable(*param))) => IDC_ARROW,
            Some(_) => IDC_HAND,
        }
    }
}

fn frame_thickness(hwnd: HWND) -> (i32, i32) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        (GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad, GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad)
    }
}
fn point(l: LPARAM) -> (i32, i32) { ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32) }

fn hit_test(hwnd: HWND, l: LPARAM) -> u32 {
    let (sx, sy) = point(l);
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(hwnd, &mut r); }
    let zoomed = unsafe { IsZoomed(hwnd) }.as_bool();
    with(|a| {
        let mut o = POINT { x: sx, y: sy };
        unsafe { let _ = ScreenToClient(hwnd, &mut o); }
        let (x, y) = (o.x as f32 / a.scale, o.y as f32 / a.scale);
        let hit = a.hit(x, y);
        if !zoomed && !a.fullscreen {
            // Sobre os botões do topo a borda fica mais fina, para não roubar cliques.
            let b = (if matches!(hit, Some(Hit::Close | Hit::Max | Hit::Min | Hit::Pin)) { 3.0 } else { 7.0 } * a.scale) as i32;
            let corner = b * 2;
            let near = |d: i32, k: i32| d < k;
            let (le, ri, to, bo) = (sx - r.left, r.right - 1 - sx, sy - r.top, r.bottom - 1 - sy);
            if near(le.min(ri).min(to).min(bo), b) {
                return match () {
                    _ if near(to, corner) && near(le, corner) => HTTOPLEFT,
                    _ if near(to, corner) && near(ri, corner) => HTTOPRIGHT,
                    _ if near(bo, corner) && near(le, corner) => HTBOTTOMLEFT,
                    _ if near(bo, corner) && near(ri, corner) => HTBOTTOMRIGHT,
                    _ if near(to, b) => HTTOP,
                    _ if near(bo, b) => HTBOTTOM,
                    _ if near(le, b) => HTLEFT,
                    _ => HTRIGHT,
                };
            }
        }
        match hit {
            Some(Hit::Max) if !a.fullscreen => HTMAXBUTTON,
            None | Some(Hit::Title) if y < 48.0 && !a.fullscreen && !a.pip && a.menu.is_empty() => HTCAPTION,
            _ => HTCLIENT,
        }
    }).unwrap_or(HTCLIENT)
}

/// Converte coordenadas de mensagens não-cliente (de tela) para DIPs da janela.
fn nc_point(hwnd: HWND, l: LPARAM, scale: f32) -> (f32, f32) {
    let (x, y) = point(l);
    let mut p = POINT { x, y };
    unsafe { let _ = ScreenToClient(hwnd, &mut p); }
    (p.x as f32 / scale, p.y as f32 / scale)
}
fn track_leave(hwnd: HWND, nc: bool) {
    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: if nc { TME_LEAVE | TME_NONCLIENT } else { TME_LEAVE }, hwndTrack: hwnd, dwHoverTime: 0 };
    unsafe { let _ = TrackMouseEvent(&mut t); }
}

/// Mantém a proporção do vídeo ao redimensionar o PiP.
fn keep_aspect(edge: u32, r: &mut RECT, aspect: f64) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    match edge {
        WMSZ_TOP | WMSZ_BOTTOM => r.right = r.left + (h as f64 * aspect) as i32,
        _ => {
            let h = (w as f64 / aspect) as i32;
            if matches!(edge, WMSZ_TOPLEFT | WMSZ_TOPRIGHT) { r.top = r.bottom - h } else { r.bottom = r.top + h }
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r = handle(hwnd, msg, wp, lp);
    run_effects(hwnd);
    if SAVED.with(|s| s.borrow().in_modal) && msg != WM_PAINT { redraw_if_needed(); }
    r.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}
fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    const DONE: Option<LRESULT> = Some(LRESULT(0));
    let client = |a: &App| { let (x, y) = point(lp); (x as f32 / a.scale, y as f32 / a.scale) };
    match msg {
        WM_NCCALCSIZE if wp.0 != 0 => {
            // Toda a janela é área cliente. Maximizada, o Windows a estende além do monitor.
            if unsafe { IsZoomed(hwnd) }.as_bool() {
                let r = unsafe { &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0] };
                let (x, y) = frame_thickness(hwnd);
                r.left += x;
                r.right -= x;
                r.top += y;
                r.bottom -= y;
                let mut bar = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
                // Um pixel livre permite revelar a barra de tarefas com ocultação automática.
                if unsafe { SHAppBarMessage(ABM_GETSTATE, &mut bar) } & ABS_AUTOHIDE as usize != 0 { r.bottom -= 1; }
            }
            DONE
        }
        // Impede o Windows de pintar a moldura clássica ao perder o foco.
        WM_NCACTIVATE => Some(unsafe { DefWindowProcW(hwnd, msg, wp, LPARAM(-1)) }),
        WM_NCHITTEST => Some(LRESULT(hit_test(hwnd, lp) as isize)),
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_PAINT => {
            unsafe { let _ = ValidateRect(Some(hwnd), None); }
            with(|a| a.dirty = true);
            DONE
        }
        WM_GETMINMAXINFO => {
            let (w, h) = with(|a| if a.pip { (200.0 * a.scale, 100.0 * a.scale) } else { (360.0 * a.scale, 220.0 * a.scale) }).unwrap_or((360.0, 220.0));
            unsafe { (*(lp.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: w as i32, y: h as i32 } };
            DONE
        }
        WM_SIZING => with(|a| {
            if !a.pip { return None; }
            let s = a.media.as_ref().map(|m| m.size).filter(|s| s.0 > 0.0)?;
            keep_aspect(wp.0 as u32, unsafe { &mut *(lp.0 as *mut RECT) }, s.0 / s.1);
            Some(LRESULT(1))
        }).flatten(),
        WM_SIZE => {
            if wp.0 as u32 == SIZE_MINIMIZED {
                with(|a| if let Some(e) = &a.engine { e.video.set_visible(false) });
                return DONE;
            }
            let size = ((lp.0 & 0xffff) as u32, (lp.0 >> 16 & 0xffff) as u32);
            with(|a| {
                a.maximized = wp.0 as u32 == SIZE_MAXIMIZED;
                a.size_px = size;
                if let Some(e) = &a.engine { e.video.set_visible(true); e.video.resize(size); }
                let scale = a.scale;
                if let Some(Err(e)) = a.painter.as_mut().map(|p| p.resize(size, scale)) { a.log(&format!("redimensionar: {e}")); }
                a.schedule_upscale();
                a.draw();
            });
            DONE
        }
        WM_DPICHANGED => {
            with(|a| a.scale = (wp.0 & 0xffff) as f32 / 96.0);
            place(hwnd, None, unsafe { *(lp.0 as *const RECT) }, SWP_NOACTIVATE);
            DONE
        }
        WM_WINDOWPOSCHANGED => {
            let m = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            with(|a| if a.monitor != m { a.monitor = m; a.apply_output(); });
            None
        }
        WM_DISPLAYCHANGE => { with(|a| a.apply_output()); None }
        WM_SETTINGCHANGE => { with(|a| a.motion = !reduced_motion()); None }
        WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => { SAVED.with(|s| s.borrow_mut().in_modal = true); None }
        WM_EXITSIZEMOVE | WM_EXITMENULOOP => { SAVED.with(|s| s.borrow_mut().in_modal = false); with(|a| a.drag = Drag::None); None }
        WM_SETCURSOR if matches!((lp.0 & 0xffff) as u32, HTCLIENT | HTCAPTION | HTMAXBUTTON) => {
            // Esta mensagem chega antes do movimento: o alvo é calculado agora, não lido de `hot`.
            let shape = with(|a| {
                let mut o = POINT::default();
                unsafe { let _ = GetCursorPos(&mut o); let _ = ScreenToClient(hwnd, &mut o); }
                (!a.cursor_hidden).then(|| a.cursor_at(o.x as f32 / a.scale, o.y as f32 / a.scale))
            }).unwrap_or(Some(IDC_ARROW));
            unsafe { SetCursor(shape.and_then(|c| LoadCursorW(None, c).ok())); }
            Some(LRESULT(1))
        }
        WM_MOUSEMOVE => { track_leave(hwnd, false); with(|a| { let (x, y) = client(a); a.mouse_move(x, y) }); DONE }
        WM_NCMOUSEMOVE => {
            track_leave(hwnd, true);
            with(|a| { let (x, y) = nc_point(hwnd, lp, a.scale); a.mouse_move(x, y) });
            (wp.0 as u32 == HTMAXBUTTON).then_some(LRESULT(0))
        }
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => { with(|a| if a.drag == Drag::None { a.mouse_leave() }); None }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wp.0 as u32 == HTMAXBUTTON => { with(|a| { a.pressed = Some(Hit::Max); a.dirty = true }); DONE }
        WM_NCLBUTTONUP if wp.0 as u32 == HTMAXBUTTON => { with(|a| if a.pressed.take() == Some(Hit::Max) { a.run(Cmd::Maximize) }); DONE }
        WM_NCLBUTTONDOWN => { with(|a| a.close_menu()); None }
        WM_NCRBUTTONUP if wp.0 as u32 == HTCAPTION => { with(|a| a.effects.push(Effect::SystemMenu)); DONE }
        WM_LBUTTONDOWN => { with(|a| { let (x, y) = client(a); a.mouse_down(x, y) }); DONE }
        WM_LBUTTONUP => { with(|a| { let (x, y) = client(a); a.mouse_up(x, y) }); DONE }
        WM_LBUTTONDBLCLK => { with(|a| { let (x, y) = client(a); a.double_click(x, y) }); DONE }
        WM_RBUTTONUP => { with(|a| { let (x, y) = client(a); a.right_click(x, y) }); DONE }
        WM_CAPTURECHANGED => { with(|a| if a.drag != Drag::None { a.drag = Drag::None; a.scrub_end(None); a.dirty = true }); DONE }
        WM_MOUSEWHEEL => {
            with(|a| { let (x, y) = nc_point(hwnd, lp, a.scale); a.wheel(x, y, (wp.0 >> 16) as u16 as i16 as f32 / 120.0) });
            DONE
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => with(|a| a.key(VIRTUAL_KEY(wp.0 as u16))).unwrap_or(false).then_some(LRESULT(0)),
        WM_CHAR => { if let Some(c) = char::from_u32(wp.0 as u32) { with(|a| a.char(c)); } DONE }
        WM_TIMER => { with(|a| a.on_timer(wp.0)); DONE }
        WM_APP_MPV => { WAKE.store(false, SeqCst); with(|a| a.drain_events()); DONE }
        WM_APP_REDRAW => { with(|a| { a.dirty = true; a.export_poll() }); DONE }
        WM_CLOSE if with(|a| a.hold_close()).unwrap_or(false) => DONE,
        WM_APP_LOST => { recover(hwnd); DONE }
        WM_QUERYENDSESSION => { with(|a| { a.save_position(); a.save_settings() }); Some(LRESULT(1)) }
        WM_DESTROY => {
            unsafe { let _ = RevokeDragDrop(hwnd); }
            let app = APP.with(|a| a.borrow_mut().take());
            if let Some(mut a) = app { a.shutdown(); }
            ENDED.store(true, SeqCst);
            unsafe { PostQuitMessage(0) };
            DONE
        }
        _ => None,
    }
}
/// O driver gráfico foi reiniciado: reabre o KPlayer no mesmo ponto.
fn recover(hwnd: HWND) {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, SeqCst) { return; }
    let state = with(|a| { a.log("dispositivo gráfico removido"); a.media.as_ref().map(|m| (m.path.clone(), m.pos)) }).flatten();
    if let (Ok(exe), Some((path, pos))) = (std::env::current_exe(), state) {
        let _ = std::process::Command::new(exe).arg("--at").arg(pos.to_string()).arg(path).spawn();
    }
    unsafe { let _ = DestroyWindow(hwnd); }
}

#[implement(IDropTarget)]
struct DropTarget;
impl DropTarget {
    fn paths(data: &IDataObject) -> Vec<PathBuf> {
        let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        unsafe {
            let Ok(mut m) = data.GetData(&f) else { return vec![] };
            let h = HDROP(m.u.hGlobal.0);
            let v = (0..DragQueryFileW(h, u32::MAX, None)).map(|i| {
                let mut buf = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
                let n = DragQueryFileW(h, i, Some(&mut buf)) as usize;
                PathBuf::from(String::from_utf16_lossy(&buf[..n]))
            }).collect();
            ReleaseStgMedium(&mut m);
            v
        }
    }
    fn hover(on: bool) {
        with(|a| { let ms = a.ms(140); a.drop_hover.go(on as i32 as f32, ms); a.dirty = true; });
        // O laço de arraste do OLE é modal na origem; aqui basta acordar o nosso.
        if let Some(h) = with(|a| a.hwnd) { post(h.0 as usize, WM_APP_REDRAW, 0) }
    }
}
#[allow(non_snake_case)]
impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let ok = data.as_ref().is_some_and(|d| DropTarget::paths(d).iter().any(|p| p.is_dir() || files::is_media(p) || files::is_playlist(p) || files::is_subtitle(p)));
        DropTarget::hover(ok);
        unsafe { *effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let ok = with(|a| a.drop_hover.target() > 0.0).unwrap_or(false);
        unsafe { *effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> { DropTarget::hover(false); Ok(()) }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        DropTarget::hover(false);
        unsafe { *effect = DROPEFFECT_COPY };
        if let Some(d) = data.as_ref() {
            let v = DropTarget::paths(d);
            // Soltar sobre a playlist aberta acrescenta; no vídeo, substitui.
            let hwnd = with(|a| { let add = a.list_open.target() > 0.0; a.open_paths(v, add); a.hwnd });
            if let Some(h) = hwnd { run_effects(h) }
        }
        Ok(())
    }
}

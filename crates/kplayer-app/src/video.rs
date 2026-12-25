//! Thread de vídeo: a única que toca o contexto de renderização do mpv.
//!
//! Regras que evitam travamentos: esta thread nunca chama funções do núcleo do mpv, e nunca
//! espera segurando o bloqueio da GPU.
use crate::gfx::{Gpu, SWAP_FLAGS};
use kplayer_mpv::{Mpv, RenderContext};
use std::ffi::c_void;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use windows::core::Interface;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::*;

#[derive(Clone, Copy, PartialEq)]
struct Want { size: (u32, u32), pq: bool, deep: bool, visible: bool, blank: bool, quit: bool, generation: u64 }

struct Shared { want: Mutex<Want>, done: Mutex<u64>, cv: Condvar, wake: HANDLE }
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

pub struct VideoThread { shared: Arc<Shared>, thread: Option<std::thread::JoinHandle<()>> }

struct Swap(IDXGISwapChain3);
unsafe impl Send for Swap {}

unsafe extern "C" fn on_update(ctx: *mut c_void) {
    let _ = SetEvent(HANDLE(ctx));
}

impl VideoThread {
    /// `lost` é chamado se o dispositivo gráfico for removido.
    pub fn start(gpu: Arc<Gpu>, mpv: Mpv, mut render: RenderContext, swap: IDXGISwapChain3, size: (u32, u32), lost: impl Fn() + Send + 'static) -> windows::core::Result<Self> {
        let wake = unsafe { CreateEventW(None, false, false, None)? };
        let want = Want { size, pq: false, deep: false, visible: true, blank: false, quit: false, generation: 0 };
        let shared = Arc::new(Shared { want: Mutex::new(want), done: Mutex::new(0), cv: Condvar::new(), wake });
        unsafe { render.set_update_callback(Some(on_update), wake.0) };
        let (s, swap) = (shared.clone(), Swap(swap));
        let thread = std::thread::Builder::new().name("kplayer-video".into()).spawn(move || {
            let swap = swap;
            if let Err(e) = run(&gpu, &mpv, render, &swap.0, &s, want) {
                if e.code() == DXGI_ERROR_DEVICE_REMOVED || e.code() == DXGI_ERROR_DEVICE_RESET { lost() }
            }
            // Libera quem estiver aguardando um redimensionamento.
            *s.done.lock().unwrap() = u64::MAX;
            s.cv.notify_all();
        }).expect("thread de vídeo");
        Ok(Self { shared, thread: Some(thread) })
    }
    fn change(&self, f: impl FnOnce(&mut Want)) -> u64 {
        let mut w = self.shared.want.lock().unwrap();
        let before = *w;
        f(&mut w);
        if *w != before { w.generation += 1; }
        let g = w.generation;
        drop(w);
        unsafe { let _ = SetEvent(self.shared.wake); }
        g
    }
    /// Redimensiona e espera o quadro no novo tamanho, para vídeo e janela mudarem juntos.
    pub fn resize(&self, size: (u32, u32)) {
        let g = self.change(|w| w.size = size);
        let done = self.shared.done.lock().unwrap();
        let _ = self.shared.cv.wait_timeout_while(done, Duration::from_millis(60), |d| *d < g);
    }
    pub fn set_visible(&self, v: bool) { self.change(|w| w.visible = v); }
    /// Tela preta no lugar do vídeo, sem o último quadro.
    pub fn set_blank(&self, on: bool) { self.change(|w| w.blank = on); }
    /// `pq`: saída HDR10. `deep`: 10 bits por canal.
    pub fn set_output(&self, pq: bool, deep: bool) { self.change(|w| (w.pq, w.deep) = (pq, deep)); }
}
impl Drop for VideoThread {
    fn drop(&mut self) {
        self.change(|w| w.quit = true);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
        unsafe { let _ = CloseHandle(self.shared.wake); }
    }
}

/// Apresenta um quadro preto. Exige o bloqueio da GPU.
unsafe fn clear(gpu: &Gpu, swap: &IDXGISwapChain3) -> windows::core::Result<()> {
    unsafe {
        let tex: ID3D11Texture2D = swap.GetBuffer(0)?;
        let mut view = None;
        gpu.device.CreateRenderTargetView(&tex, None, Some(&mut view))?;
        if let (Some(v), Ok(ctx)) = (view, gpu.device.GetImmediateContext()) { ctx.ClearRenderTargetView(&v, &[0.0, 0.0, 0.0, 1.0]); }
        swap.Present(0, DXGI_PRESENT(0)).ok()
    }
}
fn run(gpu: &Gpu, mpv: &Mpv, mut render: RenderContext, swap: &IDXGISwapChain3, s: &Shared, initial: Want) -> windows::core::Result<()> {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        let vsync = swap.GetFrameLatencyWaitableObject();
        let timer = CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)
            .or_else(|_| CreateWaitableTimerExW(None, None, 0, TIMER_ALL_ACCESS.0))?;
        let mut cur = initial;
        let mut pending = false;
        let result = loop {
            if !pending { WaitForSingleObject(s.wake, INFINITE); }
            pending = false;
            let want = *s.want.lock().unwrap();
            if want.quit { break Ok(()); }
            let changed = want != cur;
            if changed {
                let format = if want.deep || want.pq { DXGI_FORMAT_R10G10B10A2_UNORM } else { DXGI_FORMAT_B8G8R8A8_UNORM };
                let _g = gpu.lock();
                if let Err(e) = swap.ResizeBuffers(0, want.size.0.max(1), want.size.1.max(1), format, SWAP_FLAGS) { break Err(e); }
                let space = if want.pq { DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020 } else { DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709 };
                let _ = swap.SetColorSpace1(space);
                cur = want;
            }
            let fresh = render.update();
            if !fresh && !changed { continue; }
            if !cur.visible {
                if fresh { render.skip(); }
                *s.done.lock().unwrap() = cur.generation;
                s.cv.notify_all();
                continue;
            }
            if cur.blank {
                if fresh { render.skip(); }
                if changed {
                    let _g = gpu.lock();
                    if let Err(e) = clear(gpu, swap) { break Err(e); }
                }
                *s.done.lock().unwrap() = cur.generation;
                s.cv.notify_all();
                continue;
            }
            let info = render.next_frame();
            WaitForSingleObject(vsync, 100);
            {
                let _g = gpu.lock();
                let tex: ID3D11Texture2D = match swap.GetBuffer(0) { Ok(t) => t, Err(e) => break Err(e) };
                let _ = render.render_d3d11(tex.as_raw());
            }
            // Aguarda o instante do quadro; uma mudança de tamanho interrompe a espera.
            if info.present && !info.redraw && info.target_time > 0 && !changed {
                loop {
                    let left = info.target_time - mpv.time_us() - 500;
                    if left <= 0 { break; }
                    let due = -(left.min(100_000) * 10);
                    if SetWaitableTimerEx(timer, &due, 0, None, None, None, 0).is_err() { break; }
                    if WaitForMultipleObjects(&[s.wake, timer], false, 150) == WAIT_OBJECT_0 {
                        pending = true;
                        let w = *s.want.lock().unwrap();
                        if w != cur { break; }
                    } else { break; }
                }
            }
            let hr = {
                let _g = gpu.lock();
                swap.Present(if changed { 0 } else { 1 }, DXGI_PRESENT(0))
            };
            render.report_swap();
            if hr.is_err() { break hr.ok(); }
            *s.done.lock().unwrap() = cur.generation;
            s.cv.notify_all();
        };
        drop(render);
        let _ = CloseHandle(timer);
        let _ = CloseHandle(vsync);
        result
    }
}

//! Dispositivo gráfico, árvore do DirectComposition e pintor Direct2D da interface.
//!
//! O vídeo e a interface vivem em swapchains separadas: o DWM faz a composição, então
//! redesenhar um botão nunca redesenha o vídeo, e com a interface oculta só o vídeo existe.
//! O desfoque atrás dos painéis é uma segunda visão da mesma swapchain de vídeo, recortada e
//! desfocada pelo DWM: nenhum quadro é copiado e o efeito some junto com os painéis.
use crate::icons::Icon;
use kplayer_core::svgpath::{self, Seg};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows_numerics::{Matrix3x2, Vector2};

pub struct Gpu { pub device: ID3D11Device, pub factory: IDXGIFactory2, pub rtx: bool, lock: Mutex<()> }
// SAFETY: o dispositivo D3D11 é free-threaded; o contexto imediato só é usado sob `lock`.
unsafe impl Send for Gpu {}
unsafe impl Sync for Gpu {}
impl Gpu {
    pub fn new() -> Result<Self> {
        let create = |driver, flags| unsafe {
            let mut d = None;
            // Sem as threads auxiliares do driver: o trabalho por quadro é pequeno e elas custam memória.
            let flags = flags | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            D3D11CreateDevice(None, driver, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d), None, None).map(|_| d.unwrap())
        };
        let device: ID3D11Device = create(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
            .or_else(|_| create(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT))
            .or_else(|_| create(D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_BGRA_SUPPORT))?;
        unsafe {
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
            let factory = adapter.GetParent()?;
            let rtx = adapter.GetDesc().is_ok_and(|d| d.VendorId == 0x10DE && String::from_utf16_lossy(&d.Description).contains("RTX"));
            Ok(Self { device, factory, rtx, lock: Mutex::new(()) })
        }
    }
    pub fn lock(&self) -> MutexGuard<'_, ()> { self.lock.lock().unwrap_or_else(|e| e.into_inner()) }

    pub fn swapchain(&self, w: u32, h: u32, alpha: bool) -> Result<IDXGISwapChain3> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w.max(1), Height: h.max(1), Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: if alpha { DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL } else { DXGI_SWAP_EFFECT_FLIP_DISCARD },
            AlphaMode: if alpha { DXGI_ALPHA_MODE_PREMULTIPLIED } else { DXGI_ALPHA_MODE_IGNORE },
            Flags: SWAP_FLAGS.0 as u32, ..Default::default()
        };
        unsafe {
            let s: IDXGISwapChain3 = self.factory.CreateSwapChainForComposition(&self.device, &desc, None)?.cast()?;
            s.SetMaximumFrameLatency(1)?;
            Ok(s)
        }
    }
}
pub const SWAP_FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;

/// Capacidades do monitor em que a janela está.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Display { pub hdr: bool, pub max_nits: f32, pub bits: u32 }
pub fn display(monitor: HMONITOR) -> Display {
    unsafe {
        // Fábrica nova: a do dispositivo fica desatualizada quando o HDR é ligado ou desligado.
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return Display::default() };
        let mut a = 0;
        while let Ok(adapter) = f.EnumAdapters1(a) {
            a += 1;
            let mut o = 0;
            while let Ok(out) = adapter.EnumOutputs(o) {
                o += 1;
                if let Some(d) = out.cast::<IDXGIOutput6>().ok().and_then(|x| x.GetDesc1().ok()).filter(|d| d.Monitor == monitor) {
                    return Display { hdr: d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, max_nits: d.MaxLuminance, bits: d.BitsPerColor };
                }
            }
        }
    }
    Display::default()
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w, h } }
    pub fn contains(&self, x: f32, y: f32) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn cx(&self) -> f32 { self.x + self.w / 2.0 }
    pub fn cy(&self) -> f32 { self.y + self.h / 2.0 }
    pub fn inset(&self, d: f32) -> Self { Self::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d) }
    fn d2d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() } }
}

/// Cor sem pré-multiplicação.
#[derive(Clone, Copy)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);
impl Color {
    pub const fn hex(v: u32) -> Self { Self((v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0) }
    pub const fn white(a: f32) -> Self { Self(1.0, 1.0, 1.0, a) }
    pub const fn alpha(self, a: f32) -> Self { Self(self.0, self.1, self.2, self.3 * a) }
    fn d2d(self, a: f32) -> D2D1_COLOR_F { D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 * a } }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight { Regular = 400, Medium = 500, Semibold = 600 }
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align { Left, Center, Right }

/// Imagem BGRX vinda da CPU (miniaturas).
pub struct Pixels { pub w: u32, pub h: u32, pub data: Vec<u8> }

/// Região com o vídeo desfocado ao fundo.
#[derive(Clone, Copy, PartialEq)]
struct Glass { r: Rect, radius: f32, alpha: f32 }
/// Desvio-padrão do desfoque, em pontos.
const BLUR: f32 = 22.0;
/// `shape` arredonda e dá a opacidade, `blur` desfoca e `source` limita o vídeo à vizinhança do painel.
struct GlassVisual { shape: IDCompositionVisual3, rounded: IDCompositionRectangleClip, effect: IDCompositionGaussianBlurEffect, _blur: IDCompositionVisual2, source: IDCompositionVisual2 }
impl GlassVisual {
    fn new(dcomp: &IDCompositionDesktopDevice, parent: &IDCompositionVisual2) -> Result<Self> {
        unsafe {
            let shape: IDCompositionVisual3 = dcomp.CreateVisual()?.cast()?;
            let (blur, source) = (dcomp.CreateVisual()?, dcomp.CreateVisual()?);
            let effect = dcomp.cast::<IDCompositionDevice3>()?.CreateGaussianBlurEffect()?;
            // Repete a borda em vez de clarear os cantos da janela.
            effect.SetBorderMode(D2D1_BORDER_MODE_HARD)?;
            blur.SetEffect(&effect)?;
            blur.AddVisual(&source, false, None)?;
            let rounded = dcomp.CreateRectangleClip()?;
            shape.SetClip(&rounded)?;
            shape.AddVisual(&blur, false, None)?;
            parent.AddVisual(&shape, false, None)?;
            Ok(Self { shape, rounded, effect, _blur: blur, source })
        }
    }
    fn show(&self, video: &IDXGISwapChain3, g: Glass, scale: f32, size: (u32, u32)) -> Result<()> {
        let k = |r: Rect| D2D_RECT_F { left: r.x * scale, top: r.y * scale, right: r.right() * scale, bottom: r.bottom() * scale };
        let (q, near, radius) = (k(g.r), k(g.r.inset(-3.0 * BLUR)), g.radius * scale);
        let near = D2D_RECT_F { left: near.left.max(0.0), top: near.top.max(0.0), right: near.right.min(size.0 as f32), bottom: near.bottom.min(size.1 as f32) };
        let c = &self.rounded;
        unsafe {
            c.SetLeft2(q.left)?;
            c.SetTop2(q.top)?;
            c.SetRight2(q.right)?;
            c.SetBottom2(q.bottom)?;
            c.SetTopLeftRadiusX2(radius)?;
            c.SetTopLeftRadiusY2(radius)?;
            c.SetTopRightRadiusX2(radius)?;
            c.SetTopRightRadiusY2(radius)?;
            c.SetBottomLeftRadiusX2(radius)?;
            c.SetBottomLeftRadiusY2(radius)?;
            c.SetBottomRightRadiusX2(radius)?;
            c.SetBottomRightRadiusY2(radius)?;
            self.effect.SetStandardDeviation2(BLUR * scale)?;
            self.shape.SetOpacity2(g.alpha)?;
            self.source.SetClip2(&near)?;
            self.source.SetContent(video)
        }
    }
}

pub struct Painter {
    gpu: std::sync::Arc<Gpu>,
    dcomp: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    video_visual: IDCompositionVisual2,
    ui_visual: IDCompositionVisual2,
    video: Option<IDXGISwapChain3>,
    glass_layer: IDCompositionVisual2,
    glass_visuals: Vec<GlassVisual>,
    /// Regiões pedidas neste quadro e as que já estão na tela.
    glass: std::cell::RefCell<Vec<Glass>>,
    glass_shown: Vec<Glass>,
    /// Falso sem vídeo ou se o desfoque falhar: os painéis ficam quase opacos.
    pub blur: bool,
    blur_failed: bool,
    swap: IDXGISwapChain3,
    waitable: HANDLE,
    factory: ID2D1Factory1,
    dc: ID2D1DeviceContext,
    bound: bool,
    attached: bool,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    dwrite: IDWriteFactory,
    family: PCWSTR,
    formats: HashMap<(u32, Weight, Align), IDWriteTextFormat>,
    tabular: IDWriteTypography,
    icons: HashMap<Icon, ID2D1PathGeometry>,
    /// Texturas das miniaturas mais recentes.
    images: Vec<(u64, ID2D1Bitmap)>,
    pub alpha: f32,
    pub size: (u32, u32),
    pub scale: f32,
}

impl Painter {
    pub fn new(gpu: std::sync::Arc<Gpu>, hwnd: HWND, size: (u32, u32), scale: f32) -> Result<Self> {
        unsafe {
            let dxgi: IDXGIDevice = gpu.device.cast()?;
            let dcomp: IDCompositionDesktopDevice = DCompositionCreateDevice3(&dxgi)?;
            let target = dcomp.CreateTargetForHwnd(hwnd, true)?;
            let (root, video_visual, glass_layer, ui_visual) = (dcomp.CreateVisual()?, dcomp.CreateVisual()?, dcomp.CreateVisual()?, dcomp.CreateVisual()?);
            root.AddVisual(&video_visual, false, None)?;
            root.AddVisual(&glass_layer, true, &video_visual)?;
            root.AddVisual(&ui_visual, true, &glass_layer)?;
            target.SetRoot(&root)?;
            let swap = gpu.swapchain(size.0, size.1, true)?;
            let waitable = swap.GetFrameLatencyWaitableObject();
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc = factory.CreateDevice(&dxgi)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = dc.CreateSolidColorBrush(&Color::white(1.0).d2d(1.0), None)?;
            let round = factory.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default()
            }, None)?.cast()?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            dwrite.GetSystemFontCollection(&mut fonts, false)?;
            let (mut idx, mut found) = (0, windows::core::BOOL(0));
            let variable = w!("Segoe UI Variable Text");
            fonts.unwrap().FindFamilyName(variable, &mut idx, &mut found)?;
            let tabular = dwrite.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
            Ok(Self {
                gpu, dcomp, _target: target, video_visual, ui_visual, video: None, glass_layer, glass_visuals: vec![], glass: Default::default(), glass_shown: vec![], blur: false, blur_failed: false, swap, waitable, factory, dc, bound: false, attached: false, brush, round, dwrite,
                family: if found.as_bool() { variable } else { w!("Segoe UI") }, formats: HashMap::new(), tabular, icons: HashMap::new(),
                images: vec![], alpha: 1.0, size, scale,
            })
        }
    }
    pub fn set_video(&mut self, swap: Option<&IDXGISwapChain3>) {
        self.video = swap.cloned();
        unsafe {
            let _ = match swap { Some(s) => self.video_visual.SetContent(s), None => self.video_visual.SetContent(None) };
            let _ = self.dcomp.Commit();
        }
    }
    pub fn resize(&mut self, size: (u32, u32), scale: f32) -> Result<()> {
        self.scale = scale;
        // Tamanho ou escala novos: todas as regiões são refeitas no próximo quadro.
        self.glass_shown = vec![Glass { r: Rect::default(), radius: 0.0, alpha: -1.0 }];
        if size == self.size { return Ok(()); }
        self.size = size;
        let _g = self.gpu.lock();
        unsafe {
            self.dc.SetTarget(None);
            self.bound = false;
            self.swap.ResizeBuffers(0, size.0.max(1), size.1.max(1), DXGI_FORMAT_UNKNOWN, SWAP_FLAGS)
        }
    }
    /// Retira a interface da composição.
    pub fn hide(&mut self) {
        if self.attached {
            self.attached = false;
            unsafe {
                let _ = self.ui_visual.SetContent(None);
                self.glass.get_mut().clear();
                let _ = self.sync_glass();
                let _ = self.dcomp.Commit();
            }
        }
    }
    /// Leva à composição as regiões do quadro atual. Devolve se algo mudou.
    fn sync_glass(&mut self) -> Result<bool> {
        let want = self.glass.take();
        if want == self.glass_shown { return Ok(false); }
        if let Some(video) = &self.video {
            for (i, g) in want.iter().enumerate() {
                if i == self.glass_visuals.len() { self.glass_visuals.push(GlassVisual::new(&self.dcomp, &self.glass_layer)?); }
                if self.glass_shown.get(i) != Some(g) { self.glass_visuals[i].show(video, *g, self.scale, self.size)?; }
            }
        }
        for v in self.glass_visuals.iter().skip(want.len()) { unsafe { v.source.SetContent(None)? } }
        self.glass_shown = want;
        Ok(true)
    }
    /// Desenha um quadro completo da interface.
    pub fn frame(&mut self, video: bool, f: impl FnOnce(&mut Self)) -> Result<()> {
        self.blur = video && self.video.is_some() && !self.blur_failed;
        self.glass.get_mut().clear();
        unsafe {
            // Espera a vez fora do bloqueio, para não atrasar a thread de vídeo.
            WaitForSingleObject(self.waitable, 30);
            let gpu = self.gpu.clone();
            let _g = gpu.lock();
            if !self.bound {
                let surface: IDXGISurface = self.swap.GetBuffer(0)?;
                let props = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                    dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default()
                };
                let bmp = self.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
                self.dc.SetTarget(&bmp);
                self.bound = true;
            }
            self.dc.BeginDraw();
            self.dc.SetTransform(&Matrix3x2::scale(self.scale, self.scale));
            self.dc.Clear(None);
            self.alpha = 1.0;
            f(self);
            self.dc.EndDraw(None, None)?;
            self.swap.Present(1, DXGI_PRESENT(0)).ok()?;
        }
        // Sem o efeito, a interface continua: o próximo quadro usa painéis quase opacos.
        let mut changed = self.sync_glass().unwrap_or_else(|_| {
            self.blur_failed = true;
            unsafe { let _ = self.glass_layer.RemoveAllVisuals(); }
            true
        });
        if !self.attached {
            self.attached = true;
            unsafe { self.ui_visual.SetContent(&self.swap)?; }
            changed = true;
        }
        if changed { unsafe { self.dcomp.Commit()? } }
        Ok(())
    }
    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c.d2d(self.alpha)) };
        &self.brush
    }
    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.ink(c)) }
    }
    pub fn stroke(&self, r: Rect, radius: f32, c: Color, width: f32) {
        let r = r.inset(width / 2.0);
        unsafe { self.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.ink(c), width, None) }
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: Color) {
        unsafe { self.dc.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: r, radiusY: r }, self.ink(c)) }
    }
    /// Superfície flutuante: sombra tênue, fundo e borda.
    pub fn panel(&self, r: Rect, radius: f32, c: Color) {
        for i in 1..=4 {
            let d = i as f32 * 2.0;
            self.fill(Rect::new(r.x - d, r.y - d + 2.0, r.w + 2.0 * d, r.h + 2.0 * d), radius + d, Color(0.0, 0.0, 0.0, 0.045));
        }
        self.glass(r, radius, c);
        self.stroke(r, radius, Color::white(0.10), 1.0);
    }
    /// Fundo translúcido `c` sobre o vídeo desfocado. Substitui o que houver embaixo na interface.
    pub fn glass(&self, r: Rect, radius: f32, c: Color) {
        if !self.blur { return self.fill(r, radius, Color(c.0, c.1, c.2, 0.96)); }
        self.glass.borrow_mut().push(Glass { r, radius, alpha: self.alpha });
        unsafe {
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            self.fill(r, radius, c);
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        }
    }
    /// Degradê vertical preto, do topo (`a0`) à base (`a1`).
    pub fn shade(&self, r: Rect, a0: f32, a1: f32) {
        let stop = |position, a| D2D1_GRADIENT_STOP { position, color: Color(0.0, 0.0, 0.0, a).d2d(self.alpha) };
        unsafe {
            let Ok(s) = self.dc.cast::<ID2D1RenderTarget>().and_then(|t| t.CreateGradientStopCollection(&[stop(0.0, a0), stop(1.0, a1)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)) else { return };
            let p = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: 0.0, Y: r.y }, endPoint: Vector2 { X: 0.0, Y: r.bottom() } };
            if let Ok(b) = self.dc.CreateLinearGradientBrush(&p, None, &s) { self.dc.FillRectangle(&r.d2d(), &b) }
        }
    }
    pub fn push_clip(&self, r: Rect) { unsafe { self.dc.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) } }
    pub fn pop_clip(&self) { unsafe { self.dc.PopAxisAlignedClip() } }
    fn format(&mut self, size: f32, weight: Weight, align: Align) -> IDWriteTextFormat {
        let (dw, family) = (&self.dwrite, self.family);
        self.formats.entry(((size * 4.0) as u32, weight, align)).or_insert_with(|| unsafe {
            let f = dw.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(weight as i32), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("pt-BR")).expect("fonte do sistema");
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetTextAlignment(match align { Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING, Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER, Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING });
            if let Ok(sign) = dw.CreateEllipsisTrimmingSign(&f) {
                let _ = f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &sign);
            }
            f
        }).clone()
    }
    fn layout(&mut self, t: &str, w: f32, h: f32, size: f32, weight: Weight, align: Align) -> Option<IDWriteTextLayout> {
        let s: Vec<u16> = t.encode_utf16().collect();
        let f = self.format(size, weight, align);
        unsafe { self.dwrite.CreateTextLayout(&s, &f, w.max(0.0), h) }.ok().map(|l| {
            let n = s.len() as u32;
            // Algarismos tabulares também na medição: são mais largos que os proporcionais.
            unsafe { let _ = l.SetTypography(&self.tabular, DWRITE_TEXT_RANGE { startPosition: 0, length: n }); }
            l
        })
    }
    /// Uma linha, centralizada na vertical e truncada com reticências.
    pub fn text(&mut self, t: &str, r: Rect, size: f32, weight: Weight, align: Align, c: Color) {
        let Some(l) = self.layout(t, r.w, r.h, size, weight, align) else { return };
        unsafe {
            self.dc.DrawTextLayout(Vector2 { X: r.x, Y: r.y }, &l, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_CLIP);
        }
    }
    pub fn measure(&mut self, t: &str, size: f32, weight: Weight) -> f32 {
        let Some(l) = self.layout(t, 10000.0, 40.0, size, weight, Align::Left) else { return 0.0 };
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe { let _ = l.GetMetrics(&mut m); }
        m.width.ceil()
    }
    fn geometry(&mut self, i: Icon) -> Result<ID2D1PathGeometry> {
        if let Some(g) = self.icons.get(&i) { return Ok(g.clone()); }
        unsafe {
            let g: ID2D1PathGeometry = self.factory.CreatePathGeometry()?.cast()?;
            let s = g.Open()?;
            s.SetFillMode(D2D1_FILL_MODE_WINDING);
            let mut open = false;
            for seg in svgpath::parse(i.path()) {
                match seg {
                    Seg::Move(x, y) => {
                        if open { s.EndFigure(D2D1_FIGURE_END_OPEN); }
                        s.BeginFigure(Vector2 { X: x, Y: y }, if i.filled() { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                        open = true;
                    }
                    Seg::Line(x, y) => s.AddLine(Vector2 { X: x, Y: y }),
                    Seg::Cubic(p) => s.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: Vector2 { X: p[0], Y: p[1] }, point2: Vector2 { X: p[2], Y: p[3] }, point3: Vector2 { X: p[4], Y: p[5] } }),
                    Seg::Arc { r, large, sweep, x, y } => s.AddArc(&D2D1_ARC_SEGMENT {
                        point: Vector2 { X: x, Y: y }, size: D2D_SIZE_F { width: r, height: r }, rotationAngle: 0.0,
                        sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                        arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } }),
                    Seg::Close => { s.EndFigure(D2D1_FIGURE_END_CLOSED); open = false }
                }
            }
            if open { s.EndFigure(D2D1_FIGURE_END_OPEN); }
            s.Close()?;
            self.icons.insert(i, g.clone());
            Ok(g)
        }
    }
    /// Ícone centralizado em `r`; o traço mantém ~1,6 px em qualquer tamanho.
    pub fn icon(&mut self, i: Icon, r: Rect, size: f32, c: Color) {
        let Ok(g) = self.geometry(i) else { return };
        let k = size / 24.0;
        let (x, y) = (r.cx() - size / 2.0, r.cy() - size / 2.0);
        unsafe {
            let m = Matrix3x2 { M11: k * self.scale, M12: 0.0, M21: 0.0, M22: k * self.scale, M31: x * self.scale, M32: y * self.scale };
            self.dc.SetTransform(&m);
            if i.filled() { self.dc.FillGeometry(&g, self.ink(c), None) } else { self.dc.DrawGeometry(&g, self.ink(c), 1.6 / k, &self.round) }
            self.dc.SetTransform(&Matrix3x2::scale(self.scale, self.scale));
        }
    }
    /// `id` identifica o conteúdo, para enviar a textura à GPU uma única vez.
    pub fn image(&mut self, id: u64, p: &Pixels, r: Rect) {
        if !self.images.iter().any(|i| i.0 == id) {
            let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: 96.0, dpiY: 96.0 };
            let new = unsafe {
                self.dc.cast::<ID2D1RenderTarget>().and_then(|t| t.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.data.as_ptr().cast()), p.w * 4, &props))
            };
            if self.images.len() >= 24 { self.images.remove(0); }
            if let Ok(b) = new { self.images.push((id, b)); }
        }
        if let Some((_, b)) = self.images.iter().find(|i| i.0 == id) {
            unsafe { self.dc.cast::<ID2D1RenderTarget>().unwrap().DrawBitmap(b, Some(&r.d2d()), self.alpha, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) }
        }
    }
    pub fn drop_images(&mut self) { self.images.clear(); }
}
impl Drop for Painter {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.waitable); }
    }
}

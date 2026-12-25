//! API segura sobre o libmpv.
//!
//! A DLL é carregada em tempo de execução a partir de um caminho absoluto: a janela
//! aparece antes do motor, e uma DLL ausente vira mensagem de erro, não falha do loader.
mod ffi;
use ffi::*;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

/// Valor dinâmico devolvido pelo mpv.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Node {
    #[default]
    None,
    Str(String),
    Flag(bool),
    Int(i64),
    Double(f64),
    Array(Vec<Node>),
    Map(BTreeMap<String, Node>),
}
impl Node {
    pub fn get(&self, key: &str) -> &Node {
        static NONE: Node = Node::None;
        match self {
            Node::Map(m) => m.get(key).unwrap_or(&NONE),
            _ => &NONE,
        }
    }
    pub fn str(&self) -> Option<&str> {
        if let Node::Str(s) = self { Some(s) } else { None }
    }
    pub fn flag(&self) -> bool {
        matches!(self, Node::Flag(true))
    }
    pub fn f64(&self) -> Option<f64> {
        match self {
            Node::Double(d) => Some(*d),
            Node::Int(i) => Some(*i as f64),
            _ => None,
        }
    }
    pub fn i64(&self) -> Option<i64> {
        match self {
            Node::Int(i) => Some(*i),
            Node::Double(d) => Some(*d as i64),
            _ => None,
        }
    }
    pub fn array(&self) -> &[Node] {
        if let Node::Array(a) = self { a } else { &[] }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason { Eof, Stop, Quit, Error, Redirect }

#[derive(Debug, Clone)]
pub enum Event {
    Shutdown,
    StartFile,
    FileLoaded,
    EndFile { reason: EndReason, error: Option<String> },
    PlaybackRestart,
    Property { id: u64, value: Node },
    Reply { id: u64, error: Option<String> },
    Log { level: String, text: String },
    Other,
}

unsafe fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}
fn cstr(s: &str) -> CString {
    // NUL interno não é representável na API C.
    CString::new(s.replace('\0', "")).unwrap()
}
unsafe fn convert(n: &mpv_node) -> Node {
    match n.format {
        FORMAT_STRING => Node::Str(text(n.u.string)),
        FORMAT_FLAG => Node::Flag(n.u.flag != 0),
        FORMAT_INT64 => Node::Int(n.u.int64),
        FORMAT_DOUBLE => Node::Double(n.u.double_),
        FORMAT_NODE_ARRAY | FORMAT_NODE_MAP if !n.u.list.is_null() => {
            let l = &*n.u.list;
            let count = l.num.max(0) as usize;
            if n.format == FORMAT_NODE_ARRAY {
                Node::Array((0..count).map(|i| convert(&*l.values.add(i))).collect())
            } else {
                Node::Map((0..count).map(|i| (text(*l.keys.add(i)), convert(&*l.values.add(i)))).collect())
            }
        }
        _ => Node::None,
    }
}

struct Core { api: Api, handle: *mut mpv_handle }
// SAFETY: a API client.h é thread-safe para um mesmo handle; `poll` é restrito por contrato.
unsafe impl Send for Core {}
unsafe impl Sync for Core {}
impl Core {
    fn check(&self, code: c_int) -> Result<()> {
        if code >= 0 { Ok(()) } else { Err(Error(unsafe { text((self.api.mpv_error_string)(code)) })) }
    }
}
impl Drop for Core {
    fn drop(&mut self) {
        unsafe { (self.api.mpv_terminate_destroy)(self.handle) }
    }
}

/// Instância do motor. Clonar compartilha o mesmo núcleo; o último clone o encerra.
#[derive(Clone)]
pub struct Mpv(Arc<Core>);

impl Mpv {
    #[cfg(windows)]
    pub fn load(dll: &Path) -> Result<Self> {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::{PCSTR, PCWSTR};
        use windows::Win32::System::LibraryLoader::*;
        let wide: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let module = LoadLibraryExW(PCWSTR(wide.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH)
                .map_err(|e| Error(format!("não foi possível carregar {}: {}", dll.display(), e.message())))?;
            let api = Api::load(|n| GetProcAddress(module, PCSTR(n.as_ptr().cast())).map(|f| f as *const c_void)).map_err(Error)?;
            let version = (api.mpv_client_api_version)();
            if version >> 16 != 2 {
                return Err(Error(format!("versão incompatível da API do libmpv: {}.{}", version >> 16, version & 0xffff)));
            }
            let handle = (api.mpv_create)();
            if handle.is_null() {
                return Err(Error("mpv_create falhou".into()));
            }
            Ok(Self(Arc::new(Core { api, handle })))
        }
    }
    pub fn set_option(&self, name: &str, value: &str) -> Result<()> {
        let (n, v) = (cstr(name), cstr(value));
        self.0.check(unsafe { (self.0.api.mpv_set_option_string)(self.0.handle, n.as_ptr(), v.as_ptr()) })
            .map_err(|e| Error(format!("{name}={value}: {e}")))
    }
    pub fn initialize(&self) -> Result<()> {
        self.0.check(unsafe { (self.0.api.mpv_initialize)(self.0.handle) })
    }
    fn with_args<R>(args: &[&str], f: impl FnOnce(*const *const c_char) -> R) -> R {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect();
        let ptrs: Vec<*const c_char> = owned.iter().map(|a| a.as_ptr()).chain([std::ptr::null()]).collect();
        f(ptrs.as_ptr())
    }
    pub fn command(&self, args: &[&str]) -> Result<()> {
        self.0.check(Self::with_args(args, |p| unsafe { (self.0.api.mpv_command)(self.0.handle, p) }))
    }
    /// Não bloqueia; o resultado chega como `Event::Reply { id }`.
    pub fn command_async(&self, id: u64, args: &[&str]) -> Result<()> {
        self.0.check(Self::with_args(args, |p| unsafe { (self.0.api.mpv_command_async)(self.0.handle, id, p) }))
    }
    pub fn set_async(&self, id: u64, name: &str, value: &str) -> Result<()> {
        let (n, v) = (cstr(name), cstr(value));
        let mut p = v.as_ptr();
        self.0.check(unsafe {
            (self.0.api.mpv_set_property_async)(self.0.handle, id, n.as_ptr(), FORMAT_STRING, (&raw mut p).cast())
        })
    }
    /// Leitura síncrona. Nunca chamar na thread de renderização.
    pub fn get(&self, name: &str) -> Result<Node> {
        let n = cstr(name);
        unsafe {
            let mut node = mpv_node { u: mpv_node_u { int64: 0 }, format: FORMAT_NONE };
            self.0.check((self.0.api.mpv_get_property)(self.0.handle, n.as_ptr(), FORMAT_NODE, (&raw mut node).cast()))?;
            let out = convert(&node);
            (self.0.api.mpv_free_node_contents)(&mut node);
            Ok(out)
        }
    }
    pub fn observe(&self, id: u64, name: &str) -> Result<()> {
        let n = cstr(name);
        self.0.check(unsafe { (self.0.api.mpv_observe_property)(self.0.handle, id, n.as_ptr(), FORMAT_NODE) })
    }
    pub fn request_log(&self, level: &str) -> Result<()> {
        let l = cstr(level);
        self.0.check(unsafe { (self.0.api.mpv_request_log_messages)(self.0.handle, l.as_ptr()) })
    }
    /// Relógio do mpv em microssegundos. Seguro na thread de renderização.
    pub fn time_us(&self) -> i64 {
        unsafe { (self.0.api.mpv_get_time_us)(self.0.handle) }
    }
    /// Retira um evento da fila. Deve ser chamado sempre pela mesma thread.
    pub fn poll(&self, timeout: f64) -> Option<Event> {
        unsafe {
            let e = &*(self.0.api.mpv_wait_event)(self.0.handle, timeout);
            let error = (e.error < 0).then(|| text((self.0.api.mpv_error_string)(e.error)));
            Some(match e.event_id {
                0 => return None,
                1 => Event::Shutdown,
                2 => {
                    let m = &*(e.data as *const mpv_event_log_message);
                    Event::Log { level: text(m.level), text: format!("[{}] {}", text(m.prefix), text(m.text).trim_end()) }
                }
                4 | 5 => Event::Reply { id: e.reply_userdata, error },
                6 => Event::StartFile,
                7 => {
                    let d = &*(e.data as *const mpv_event_end_file);
                    let reason = match d.reason {
                        0 => EndReason::Eof,
                        3 => EndReason::Quit,
                        4 => EndReason::Error,
                        5 => EndReason::Redirect,
                        _ => EndReason::Stop,
                    };
                    Event::EndFile { reason, error: (d.error < 0).then(|| text((self.0.api.mpv_error_string)(d.error))) }
                }
                8 => Event::FileLoaded,
                21 => Event::PlaybackRestart,
                22 => {
                    let p = &*(e.data as *const mpv_event_property);
                    let value = if p.format == FORMAT_NODE { convert(&*(p.data as *const mpv_node)) } else { Node::None };
                    Event::Property { id: e.reply_userdata, value }
                }
                _ => Event::Other,
            })
        }
    }
    /// # Safety
    /// `ctx` deve permanecer válido até o callback ser removido ou o motor encerrado.
    /// O callback roda em threads internas do mpv e não pode chamar o mpv.
    pub unsafe fn set_wakeup(&self, f: Option<unsafe extern "C" fn(*mut c_void)>, ctx: *mut c_void) {
        (self.0.api.mpv_set_wakeup_callback)(self.0.handle, f, ctx)
    }

    /// Cria o renderizador `gpu-next` sobre um dispositivo Direct3D 11 do aplicativo.
    /// # Safety
    /// `device` deve ser um `ID3D11Device*` válido.
    pub unsafe fn render_d3d11(&self, device: *mut c_void) -> Result<RenderContext> {
        let mut init = mpv_d3d11_init_params { device };
        let mut advanced: c_int = 1;
        self.create_render(&mut [
            param(RP_API_TYPE, c"d3d11".as_ptr() as *mut c_void),
            param(RP_RENDERER, c"gpu-next".as_ptr() as *mut c_void),
            param(RP_D3D11_INIT_PARAMS, (&raw mut init).cast()),
            param(RP_ADVANCED_CONTROL, (&raw mut advanced).cast()),
            param(0, std::ptr::null_mut()),
        ])
    }
    /// Renderizador em memória, usado somente para miniaturas.
    pub fn render_software(&self) -> Result<RenderContext> {
        unsafe { self.create_render(&mut [param(RP_API_TYPE, c"sw".as_ptr() as *mut c_void), param(0, std::ptr::null_mut())]) }
    }
    unsafe fn create_render(&self, params: &mut [mpv_render_param]) -> Result<RenderContext> {
        let mut ctx = std::ptr::null_mut();
        self.0.check((self.0.api.mpv_render_context_create)(&mut ctx, self.0.handle, params.as_mut_ptr()))?;
        Ok(RenderContext { core: self.0.clone(), ctx })
    }
}

fn param(kind: c_int, data: *mut c_void) -> mpv_render_param {
    mpv_render_param { kind, data }
}

/// Contexto de renderização; os métodos exigem `&mut` porque a API não admite concorrência.
pub struct RenderContext { core: Arc<Core>, ctx: *mut mpv_render_context }
unsafe impl Send for RenderContext {}

#[derive(Debug, Clone, Copy)]
pub struct FrameInfo { pub present: bool, pub redraw: bool, pub target_time: i64 }

/// O header promete microssegundos, mas o backend D3D11 entrega nanossegundos (visto no build
/// af4a2cd749). O quadro é sempre para daqui a poucos milissegundos: vale a unidade mais próxima de agora.
fn target_us(target: i64, now_us: i64) -> i64 {
    let as_ns = target / 1000;
    if (as_ns - now_us).abs() < (target - now_us).abs() { as_ns } else { target }
}

impl RenderContext {
    /// # Safety
    /// Mesmas exigências de [`Mpv::set_wakeup`].
    pub unsafe fn set_update_callback(&mut self, f: Option<unsafe extern "C" fn(*mut c_void)>, ctx: *mut c_void) {
        (self.core.api.mpv_render_context_set_update_callback)(self.ctx, f, ctx)
    }
    /// Verdadeiro quando há um quadro a desenhar.
    pub fn update(&mut self) -> bool {
        unsafe { (self.core.api.mpv_render_context_update)(self.ctx) & 1 != 0 }
    }
    pub fn next_frame(&mut self) -> FrameInfo {
        let mut i = mpv_render_frame_info::default();
        unsafe { (self.core.api.mpv_render_context_get_info)(self.ctx, param(RP_NEXT_FRAME_INFO, (&raw mut i).cast())) };
        let now = unsafe { (self.core.api.mpv_get_time_us)(self.core.handle) };
        FrameInfo { present: i.flags & 1 != 0, redraw: i.flags & 2 != 0, target_time: target_us(i.target_time, now) }
    }
    /// Desenha sem bloquear; quem chama espera por `target_time` antes de apresentar.
    /// # Safety
    /// `texture` deve ser um `ID3D11Texture2D*` do mesmo dispositivo, e o contexto imediato
    /// não pode estar em uso por outra thread.
    pub unsafe fn render_d3d11(&mut self, texture: *mut c_void) -> Result<()> {
        let mut fbo = mpv_d3d11_fbo { tex: texture };
        let mut block: c_int = 0;
        let mut p = [
            param(RP_D3D11_FBO, (&raw mut fbo).cast()),
            param(RP_BLOCK_FOR_TARGET_TIME, (&raw mut block).cast()),
            param(0, std::ptr::null_mut()),
        ];
        self.core.check((self.core.api.mpv_render_context_render)(self.ctx, p.as_mut_ptr()))
    }
    /// Consome o quadro sem desenhar (janela minimizada).
    pub fn skip(&mut self) {
        let mut one: c_int = 1;
        let mut zero: c_int = 0;
        let mut p = [
            param(RP_SKIP_RENDERING, (&raw mut one).cast()),
            param(RP_BLOCK_FOR_TARGET_TIME, (&raw mut zero).cast()),
            param(0, std::ptr::null_mut()),
        ];
        unsafe { (self.core.api.mpv_render_context_render)(self.ctx, p.as_mut_ptr()) };
    }
    /// Desenha em BGRX de 8 bits num buffer do chamador.
    pub fn render_bgr0(&mut self, w: usize, h: usize, buf: &mut [u8]) -> Result<()> {
        assert!(buf.len() >= w * h * 4);
        let mut size = [w as c_int, h as c_int];
        let mut stride = w * 4;
        let mut block: c_int = 0;
        let mut p = [
            param(RP_SW_SIZE, size.as_mut_ptr().cast()),
            param(RP_SW_FORMAT, c"bgr0".as_ptr() as *mut c_void),
            param(RP_SW_STRIDE, (&raw mut stride).cast()),
            param(RP_SW_POINTER, buf.as_mut_ptr().cast()),
            param(RP_BLOCK_FOR_TARGET_TIME, (&raw mut block).cast()),
            param(0, std::ptr::null_mut()),
        ];
        self.core.check(unsafe { (self.core.api.mpv_render_context_render)(self.ctx, p.as_mut_ptr()) })
    }
    pub fn report_swap(&mut self) {
        unsafe { (self.core.api.mpv_render_context_report_swap)(self.ctx) }
    }
}
impl Drop for RenderContext {
    fn drop(&mut self) {
        unsafe {
            (self.core.api.mpv_render_context_set_update_callback)(self.ctx, None, std::ptr::null_mut());
            (self.core.api.mpv_render_context_free)(self.ctx)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::target_us;
    #[test]
    fn target_accepts_both_units() {
        let now = 5_000_000;
        assert_eq!(target_us(5_040_000, now), 5_040_000);
        assert_eq!(target_us(5_040_000_000, now), 5_040_000);
        assert_eq!(target_us(0, now), 0);
    }
}

//! Declarações brutas da API C do libmpv (client.h, render.h, render_d3d11.h).
#![allow(non_camel_case_types)]
use std::ffi::{c_char, c_int, c_void};

pub enum mpv_handle {}
pub enum mpv_render_context {}

pub const FORMAT_NONE: c_int = 0;
pub const FORMAT_STRING: c_int = 1;
pub const FORMAT_FLAG: c_int = 3;
pub const FORMAT_INT64: c_int = 4;
pub const FORMAT_DOUBLE: c_int = 5;
pub const FORMAT_NODE: c_int = 6;
pub const FORMAT_NODE_ARRAY: c_int = 7;
pub const FORMAT_NODE_MAP: c_int = 8;

#[repr(C)]
#[derive(Clone, Copy)]
pub union mpv_node_u {
    pub string: *mut c_char,
    pub flag: c_int,
    pub int64: i64,
    pub double_: f64,
    pub list: *mut mpv_node_list,
    pub ba: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mpv_node {
    pub u: mpv_node_u,
    pub format: c_int,
}
#[repr(C)]
pub struct mpv_node_list {
    pub num: c_int,
    pub values: *mut mpv_node,
    pub keys: *mut *mut c_char,
}
#[repr(C)]
pub struct mpv_event {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct mpv_event_property {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct mpv_event_log_message {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}
#[repr(C)]
pub struct mpv_event_end_file {
    pub reason: c_int,
    pub error: c_int,
    pub playlist_entry_id: i64,
    pub playlist_insert_id: i64,
    pub playlist_insert_num_entries: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct mpv_render_param {
    pub kind: c_int,
    pub data: *mut c_void,
}
#[repr(C)]
pub struct mpv_d3d11_init_params {
    pub device: *mut c_void,
}
#[repr(C)]
pub struct mpv_d3d11_fbo {
    pub tex: *mut c_void,
}
#[repr(C)]
#[derive(Default)]
pub struct mpv_render_frame_info {
    pub flags: u64,
    pub target_time: i64,
}

pub const RP_API_TYPE: c_int = 1;
pub const RP_ADVANCED_CONTROL: c_int = 10;
pub const RP_NEXT_FRAME_INFO: c_int = 11;
pub const RP_BLOCK_FOR_TARGET_TIME: c_int = 12;
pub const RP_SKIP_RENDERING: c_int = 13;
pub const RP_SW_SIZE: c_int = 17;
pub const RP_SW_FORMAT: c_int = 18;
pub const RP_SW_STRIDE: c_int = 19;
pub const RP_SW_POINTER: c_int = 20;
pub const RP_D3D11_INIT_PARAMS: c_int = 21;
pub const RP_D3D11_FBO: c_int = 22;
pub const RP_RENDERER: c_int = 23;

pub type Callback = unsafe extern "C" fn(*mut c_void);

macro_rules! api {
    ($($name:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        /// Tabela de funções resolvidas na DLL.
        pub struct Api { $(pub $name: unsafe extern "C" fn($($t),*) $(-> $r)?,)* }
        impl Api {
            /// # Safety
            /// `get` deve devolver endereços das funções homônimas do libmpv.
            pub unsafe fn load(get: impl Fn(&std::ffi::CStr) -> Option<*const c_void>) -> Result<Self, String> {
                Ok(Self { $($name: {
                    let sym = std::ffi::CString::new(stringify!($name)).unwrap();
                    let p = get(&sym).ok_or_else(|| format!("função ausente no libmpv: {}", stringify!($name)))?;
                    std::mem::transmute::<*const c_void, unsafe extern "C" fn($($t),*) $(-> $r)?>(p)
                },)* })
            }
        }
    };
}
api! {
    mpv_client_api_version: fn() -> std::ffi::c_ulong;
    mpv_error_string: fn(c_int) -> *const c_char;
    mpv_create: fn() -> *mut mpv_handle;
    mpv_initialize: fn(*mut mpv_handle) -> c_int;
    mpv_terminate_destroy: fn(*mut mpv_handle);
    mpv_get_time_us: fn(*mut mpv_handle) -> i64;
    mpv_free_node_contents: fn(*mut mpv_node);
    mpv_set_option_string: fn(*mut mpv_handle, *const c_char, *const c_char) -> c_int;
    mpv_command: fn(*mut mpv_handle, *const *const c_char) -> c_int;
    mpv_command_async: fn(*mut mpv_handle, u64, *const *const c_char) -> c_int;
    mpv_set_property_async: fn(*mut mpv_handle, u64, *const c_char, c_int, *mut c_void) -> c_int;
    mpv_get_property: fn(*mut mpv_handle, *const c_char, c_int, *mut c_void) -> c_int;
    mpv_observe_property: fn(*mut mpv_handle, u64, *const c_char, c_int) -> c_int;
    mpv_request_log_messages: fn(*mut mpv_handle, *const c_char) -> c_int;
    mpv_wait_event: fn(*mut mpv_handle, f64) -> *mut mpv_event;
    mpv_set_wakeup_callback: fn(*mut mpv_handle, Option<Callback>, *mut c_void);
    mpv_render_context_create: fn(*mut *mut mpv_render_context, *mut mpv_handle, *mut mpv_render_param) -> c_int;
    mpv_render_context_get_info: fn(*mut mpv_render_context, mpv_render_param) -> c_int;
    mpv_render_context_set_update_callback: fn(*mut mpv_render_context, Option<Callback>, *mut c_void);
    mpv_render_context_update: fn(*mut mpv_render_context) -> u64;
    mpv_render_context_render: fn(*mut mpv_render_context, *mut mpv_render_param) -> c_int;
    mpv_render_context_report_swap: fn(*mut mpv_render_context);
    mpv_render_context_free: fn(*mut mpv_render_context);
}

//! Minimal binding to libmpv, loaded at run time so no -dev package is needed.
//! Layouts and numbers come from mpv/client.h, render.h and render_gl.h (0.37).

#[cfg(unix)]
use libloading::os::unix::{Library, RTLD_GLOBAL, RTLD_NOW};
#[cfg(windows)]
use libloading::os::windows::{Library, LOAD_WITH_ALTERED_SEARCH_PATH};

#[cfg(target_os = "linux")]
const LIBRARY: &str = "libmpv.so.2";
#[cfg(target_os = "macos")]
const LIBRARY: &str = "libmpv.2.dylib";
#[cfg(windows)]
const LIBRARY: &str = "libmpv-2.dll";
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::ptr;

type Handle = *mut c_void;
type RenderCtx = *mut c_void;
type Callback = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
struct Event {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct GlInit {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ctx: *mut c_void,
    /// only read by the previous library version (libmpv.so.1), which crashes without it
    extra_exts: *const c_char,
}

#[repr(C)]
struct GlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

macro_rules! api {
    ($($name:ident : fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Api { $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)* }
        impl Api {
            unsafe fn load(lib: &Library) -> Result<Self, libloading::Error> {
                Ok(Api { $($name: *lib.get(concat!(stringify!($name), "\0").as_bytes())?,)* })
            }
        }
    };
}

api! {
    mpv_create: fn() -> Handle;
    mpv_initialize: fn(Handle) -> c_int;
    mpv_terminate_destroy: fn(Handle);
    mpv_set_option_string: fn(Handle, *const c_char, *const c_char) -> c_int;
    mpv_command_async: fn(Handle, u64, *const *const c_char) -> c_int;
    mpv_get_property_string: fn(Handle, *const c_char) -> *mut c_char;
    mpv_free: fn(*mut c_void);
    mpv_wait_event: fn(Handle, f64) -> *const Event;
    mpv_set_wakeup_callback: fn(Handle, Option<Callback>, *mut c_void);
    mpv_error_string: fn(c_int) -> *const c_char;
    mpv_render_context_create: fn(*mut RenderCtx, Handle, *mut RenderParam) -> c_int;
    mpv_render_context_render: fn(RenderCtx, *mut RenderParam) -> c_int;
    mpv_render_context_set_update_callback: fn(RenderCtx, Option<Callback>, *mut c_void);
    mpv_render_context_free: fn(RenderCtx);
}

pub enum PlayerEvent {
    FileLoaded,
    Failed(String),
}

pub type ProcLoader<'a> = &'a dyn Fn(&CStr) -> *const c_void;

pub struct Mpv {
    api: Api,
    handle: Handle,
    render: std::sync::Mutex<usize>,
    _libs: Vec<Library>,
}

// The mpv client API is thread safe; the render context is only touched from the GL thread.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

/// Folders that may hold a private copy of libmpv and its small dependencies.
fn private_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("LIGHTPLAY_LIBDIR") {
        dirs.push(PathBuf::from(d));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(folder) = exe.parent() {
            if cfg!(windows) {
                dirs.push(folder.to_path_buf());
            } else if cfg!(target_os = "macos") {
                dirs.push(folder.join("../Frameworks"));
            } else if let Some(prefix) = folder.parent() {
                dirs.push(prefix.join("lib/lightplay"));
            }
        }
    }
    dirs
}

fn open(path: PathBuf) -> Result<Library, libloading::Error> {
    // SAFETY: these are libraries shipped with LightPlay or installed on the system
    #[cfg(unix)]
    unsafe {
        Library::open(Some(path), RTLD_NOW | RTLD_GLOBAL)
    }
    #[cfg(windows)]
    unsafe {
        // a full path also lets the library find its neighbours
        let flags = if path.is_absolute() { LOAD_WITH_ALTERED_SEARCH_PATH } else { 0 };
        Library::load_with_flags(path, flags)
    }
}

fn load_libs() -> Result<Vec<Library>, String> {
    for dir in private_dirs() {
        if !dir.join(LIBRARY).exists() {
            continue;
        }
        let mut libs = Vec::new();
        // Linux only: our private folder is not searched, so load the dependencies first.
        if cfg!(target_os = "linux") {
            for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.contains(".so") && !name.starts_with("libmpv") {
                    libs.push(open(entry.path()).map_err(|e| e.to_string())?);
                }
            }
        }
        libs.push(open(dir.join(LIBRARY)).map_err(|e| e.to_string())?);
        return Ok(libs);
    }
    // Older Linux systems, and the package built on one, have the previous library name.
    open(PathBuf::from(LIBRARY))
        .or_else(|e| if cfg!(target_os = "linux") { open(PathBuf::from("libmpv.so.1")).map_err(|_| e) } else { Err(e) })
        .map(|l| vec![l])
        .map_err(|e| format!("{LIBRARY} not found: {e}"))
}

unsafe extern "C" fn proc_trampoline(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let loader = &*(ctx as *const ProcLoader);
    loader(CStr::from_ptr(name)) as *mut c_void
}

unsafe extern "C" fn wake(data: *mut c_void) {
    (*(data as *const Box<dyn Fn() + Send + Sync>))();
}

fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

impl Mpv {
    pub fn new(options: &[(&str, &str)]) -> Result<Self, String> {
        let libs = load_libs()?;
        let api = unsafe { Api::load(libs.last().unwrap()) }.map_err(|e| e.to_string())?;
        unsafe {
            // libmpv refuses to start unless numbers use a dot.
            libc::setlocale(libc::LC_NUMERIC, c"C".as_ptr());
            let handle = (api.mpv_create)();
            if handle.is_null() {
                return Err("mpv_create failed".into());
            }
            for (name, value) in options {
                let rc = (api.mpv_set_option_string)(handle, c(name).as_ptr(), c(value).as_ptr());
                if rc < 0 {
                    eprintln!("lightplay: option {name}={value} was rejected ({rc})");
                }
            }
            if (api.mpv_initialize)(handle) < 0 {
                (api.mpv_terminate_destroy)(handle);
                return Err("mpv_initialize failed".into());
            }
            Ok(Mpv { api, handle, render: Default::default(), _libs: libs })
        }
    }

    /// `repaint` is called from mpv threads and must only ask the UI to redraw.
    pub fn init_gl(&self, loader: ProcLoader, repaint: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
        let repaint = Box::into_raw(Box::new(repaint)) as *mut c_void; // lives as long as the program
        unsafe {
            let mut init = GlInit {
                get_proc_address: proc_trampoline,
                ctx: &loader as *const ProcLoader as *mut c_void,
                extra_exts: ptr::null(),
            };
            let mut params = [
                RenderParam { kind: 1, data: c"opengl".as_ptr() as *mut c_void },
                RenderParam { kind: 2, data: &mut init as *mut GlInit as *mut c_void },
                RenderParam { kind: 0, data: ptr::null_mut() },
            ];
            let mut ctx: RenderCtx = ptr::null_mut();
            let rc = (self.api.mpv_render_context_create)(&mut ctx, self.handle, params.as_mut_ptr());
            if rc < 0 {
                return Err(format!("cannot set up video output: {}", self.error_text(rc)));
            }
            (self.api.mpv_render_context_set_update_callback)(ctx, Some(wake), repaint);
            (self.api.mpv_set_wakeup_callback)(self.handle, Some(wake), repaint);
            *self.render.lock().unwrap() = ctx as usize;
        }
        Ok(())
    }

    /// Draw the current video frame into `fbo`. Call only with the GL context current.
    pub fn render(&self, fbo: u32, width: i32, height: i32) {
        let ctx = *self.render.lock().unwrap() as RenderCtx;
        if ctx.is_null() {
            return;
        }
        let mut target = GlFbo { fbo: fbo as c_int, w: width, h: height, internal_format: 0 };
        let mut flip: c_int = 1;
        let mut block: c_int = 0;
        let mut params = [
            RenderParam { kind: 3, data: &mut target as *mut GlFbo as *mut c_void },
            RenderParam { kind: 4, data: &mut flip as *mut c_int as *mut c_void },
            RenderParam { kind: 12, data: &mut block as *mut c_int as *mut c_void },
            RenderParam { kind: 0, data: ptr::null_mut() },
        ];
        unsafe {
            (self.api.mpv_render_context_render)(ctx, params.as_mut_ptr());
        }
    }

    /// Must run before the GL context goes away.
    pub fn free_gl(&self) {
        let ctx = std::mem::take(&mut *self.render.lock().unwrap()) as RenderCtx;
        if !ctx.is_null() {
            unsafe { (self.api.mpv_render_context_free)(ctx) }
        }
    }

    /// Commands are asynchronous so the UI thread never waits on the video thread.
    pub fn command(&self, args: &[&str]) {
        let owned: Vec<CString> = args.iter().map(|a| c(a)).collect();
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|a| a.as_ptr()).collect();
        ptrs.push(ptr::null());
        unsafe {
            (self.api.mpv_command_async)(self.handle, 0, ptrs.as_ptr());
        }
    }

    pub fn set(&self, name: &str, value: impl ToString) {
        self.command(&["set", name, &value.to_string()]);
    }

    pub fn get(&self, name: &str) -> Option<String> {
        unsafe {
            let p = (self.api.mpv_get_property_string)(self.handle, c(name).as_ptr());
            if p.is_null() {
                return None;
            }
            let s = CStr::from_ptr(p).to_string_lossy().into_owned();
            (self.api.mpv_free)(p.cast());
            Some(s)
        }
    }

    pub fn number(&self, name: &str) -> Option<f64> {
        self.get(name)?.parse().ok()
    }

    pub fn flag(&self, name: &str) -> bool {
        self.get(name).as_deref() == Some("yes")
    }

    fn error_text(&self, code: c_int) -> String {
        unsafe { CStr::from_ptr((self.api.mpv_error_string)(code)).to_string_lossy().into_owned() }
    }

    pub fn events(&self) -> Vec<PlayerEvent> {
        let mut out = Vec::new();
        loop {
            let event = unsafe { &*(self.api.mpv_wait_event)(self.handle, 0.0) };
            match event.id {
                0 => break,
                // command reply
                5 if event.error < 0 => eprintln!("lightplay: command failed: {}", self.error_text(event.error)),
                // end of file, reason "error"
                7 if !event.data.is_null() => {
                    let end = unsafe { &*(event.data as *const EndFile) };
                    if end.reason == 4 {
                        out.push(PlayerEvent::Failed(self.error_text(end.error)));
                    }
                }
                8 => out.push(PlayerEvent::FileLoaded),
                _ => {}
            }
        }
        out
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        self.free_gl();
        unsafe { (self.api.mpv_terminate_destroy)(self.handle) }
    }
}

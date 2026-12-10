//! Paths, files and window capture, shared by every part of the mod.
//!
//! Files go through the game's own imports (`viper_rt::sys`). The window capture needs
//! `user32.dll` and `gdi32.dll`, which the game doesn't import: their functions are looked up in
//! the already loaded modules (`viper::host`), and only loaded through the framework's loader if
//! they are not there yet.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Normalizes slashes to backslashes, drops quotes and trailing separators.
pub fn normalize_dir(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"');
    let mut out = String::with_capacity(trimmed.len());
    for c in trimmed.chars() {
        out.push(if c == '/' { '\\' } else { c });
    }
    while out.len() > 3 && out.ends_with('\\') {
        out.pop();
    }
    out
}

/// Joins `dir` and `child` with a single `\`.
pub fn join_path(dir: &str, child: &str) -> String {
    let child = child.trim_start_matches(['\\', '/']);
    if dir.is_empty() {
        return child.to_string();
    }
    if dir.ends_with('\\') {
        format!("{dir}{child}")
    } else {
        format!("{dir}\\{child}")
    }
}

/// The folder that holds `path` (`None` for a drive root or a bare name).
pub fn parent_dir(path: &str) -> Option<String> {
    let norm = normalize_dir(path);
    let (parent, _) = norm.rsplit_once('\\')?;
    if parent.is_empty() {
        return None;
    }
    if parent.len() == 2 && parent.as_bytes()[1] == b':' {
        return Some(format!("{parent}\\"));
    }
    Some(parent.to_string())
}

/// Strips trailing `.viper-rt-*` runtime folders, so a path names the game folder itself.
pub fn strip_viper_rt_dir(path: &str) -> String {
    let mut cur = normalize_dir(path);
    loop {
        let Some((parent, leaf)) = cur.rsplit_once('\\') else {
            if starts_with_ignore_ascii_case(&cur, ".viper-rt-") {
                return String::new();
            }
            return cur;
        };
        if starts_with_ignore_ascii_case(leaf, ".viper-rt-") {
            if parent.len() == 2 && parent.as_bytes()[1] == b':' {
                cur = format!("{parent}\\");
            } else {
                cur = parent.to_string();
            }
        } else {
            return cur;
        }
    }
}

fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// Expands `%VAR%` placeholders with `lookup`; unknown variables stay as they are.
pub fn expand_env_vars<F>(template: &str, lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len() + 32);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == b'%') {
                let var_start = i + 1;
                let var_end = var_start + rel_end;
                let var_name = &template[var_start..var_end];
                if !var_name.is_empty() {
                    if let Some(val) = lookup(var_name) {
                        out.push_str(&val);
                        i = var_end + 1;
                        continue;
                    }
                }
                out.push_str(&template[i..=var_end]);
                i = var_end + 1;
                continue;
            }
        }
        let ch = template[i..].chars().next().unwrap_or('?');
        out.push(ch);
        i += ch.len_utf8();
    }
    normalize_dir(&out)
}

/// A local date and time (the layout of Win32 `SYSTEMTIME`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

/// True when every BGRA pixel has the same colour (a blank surface, not a game frame).
pub fn uniform(bgra: &[u8]) -> bool {
    let Some(first) = bgra.get(..3) else { return true };
    bgra.chunks_exact(4).all(|p| &p[..3] == first)
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod imp {
    use super::*;
    use alloc::vec;
    use core::ffi::c_void;
    use viper_rt::sys::{self, WidePath};

    const SRCCOPY: u32 = 0x00CC_0020;
    const DIB_RGB_COLORS: u32 = 0;

    fn wide(path: &str) -> WidePath {
        WidePath::join(&[], path)
    }

    /// Whether a file or folder exists at `path`.
    pub fn path_exists(path: &str) -> bool {
        let norm = normalize_dir(path);
        !norm.is_empty() && sys::file_attributes(&wide(&norm)).is_some()
    }

    fn dir_exists(path: &str) -> bool {
        sys::is_dir(&wide(path))
    }

    /// Creates `path` and every missing folder above it. True if it exists afterwards.
    pub fn ensure_dir_all(path: &str) -> bool {
        let norm = normalize_dir(path);
        if norm.is_empty() {
            return false;
        }
        if dir_exists(&norm) {
            return true;
        }
        let mut acc = String::new();
        for (idx, part) in norm.split('\\').enumerate() {
            if part.is_empty() {
                continue;
            }
            if idx == 0 && part.ends_with(':') {
                acc.push_str(part);
                acc.push('\\');
                continue;
            }
            if !acc.is_empty() && !acc.ends_with('\\') {
                acc.push('\\');
            }
            acc.push_str(part);
            if !dir_exists(&acc) {
                let _ = sys::create_dir(&wide(&acc));
            }
        }
        dir_exists(&norm)
    }

    /// Writes a whole file (a reader sees the old or the new contents).
    pub fn write_bytes(path: &str, data: &[u8]) -> bool {
        sys::write_file_atomic(&wide(path), data)
    }

    pub fn read_bytes(path: &str, max: usize) -> Option<Vec<u8>> {
        sys::read_file(&wide(path), max)
    }

    pub fn read_text(path: &str, max: usize) -> Option<String> {
        read_bytes(path, max).and_then(|b| String::from_utf8(b).ok())
    }

    pub fn delete_path(path: &str) -> bool {
        sys::delete_file(&wide(path))
    }

    /// The folder of the game executable (may be a `.viper-rt-*` runtime folder).
    pub fn exe_dir() -> String {
        normalize_dir(&viper::files::game_folder())
    }

    /// The game folder: where `mods\` lives.
    pub fn resolve_game_dir() -> Option<String> {
        let mut candidates: Vec<String> = Vec::new();
        for raw in [viper::host::env_var("VIPER_GAME_DIR"), Some(exe_dir())].into_iter().flatten() {
            let cleaned = strip_viper_rt_dir(&raw);
            if !cleaned.is_empty() && !candidates.iter().any(|c| c.eq_ignore_ascii_case(&cleaned)) {
                candidates.push(cleaned);
            }
        }
        candidates
            .iter()
            .find(|c| dir_exists(&join_path(c, "mods")))
            .or_else(|| candidates.iter().find(|c| dir_exists(c)))
            .or(candidates.first())
            .cloned()
    }

    /// Expands `%USERPROFILE%`-style placeholders in a folder setting.
    pub fn expand_path(template: &str) -> String {
        expand_env_vars(template.trim(), viper::host::env_var)
    }

    pub fn local_time() -> SystemTime {
        type FnGetLocalTime = unsafe extern "system" fn(*mut SystemTime);
        let mut st = SystemTime::default();
        // SAFETY: walks PEB.Ldr; the export has the documented GetLocalTime signature.
        let f = unsafe {
            viper::host::resolve_proc("kernelbase.dll", "GetLocalTime")
                .or_else(|| viper::host::resolve_proc("kernel32.dll", "GetLocalTime"))
        };
        if let Some(p) = f {
            // SAFETY: `p` is GetLocalTime; `st` is a writable SYSTEMTIME.
            unsafe { core::mem::transmute::<*const c_void, FnGetLocalTime>(p)(&mut st) };
        }
        st
    }

    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    #[repr(C)]
    #[derive(Default)]
    struct Point {
        x: i32,
        y: i32,
    }

    type Handle = *mut c_void;

    /// `PW_CLIENTONLY | PW_RENDERFULLCONTENT`: the client area as DWM composes it, which also
    /// works for flip-model swap chains (GDI's copy of such a window is blank, often white).
    const PW_CLIENT_FULL_CONTENT: u32 = 3;

    struct CaptureProcs {
        get_foreground_window: unsafe extern "system" fn() -> Handle,
        get_client_rect: unsafe extern "system" fn(Handle, *mut Rect) -> i32,
        get_dc: unsafe extern "system" fn(Handle) -> Handle,
        release_dc: unsafe extern "system" fn(Handle, Handle) -> i32,
        create_compatible_dc: unsafe extern "system" fn(Handle) -> Handle,
        delete_dc: unsafe extern "system" fn(Handle) -> i32,
        create_compatible_bitmap: unsafe extern "system" fn(Handle, i32, i32) -> Handle,
        select_object: unsafe extern "system" fn(Handle, Handle) -> Handle,
        delete_object: unsafe extern "system" fn(Handle) -> i32,
        bit_blt: unsafe extern "system" fn(Handle, i32, i32, i32, i32, Handle, i32, i32, u32) -> i32,
        print_window: Option<unsafe extern "system" fn(Handle, Handle, u32) -> i32>,
        client_to_screen: Option<unsafe extern "system" fn(Handle, *mut Point) -> i32>,
        get_di_bits: unsafe extern "system" fn(Handle, Handle, u32, u32, *mut c_void, *mut BitmapInfo, u32) -> i32,
    }

    /// A loaded system DLL: found among the loaded modules, else loaded by the framework.
    unsafe fn module(dll: &str) -> Option<*const u8> {
        viper::host::find_module(dll).or_else(|| {
            let base = sys::load_library(&wide(dll), Some(dll.as_bytes()))?;
            (base != 0).then_some(base as *const u8)
        })
    }

    /// `name` from `module` as a function pointer of type `F`.
    unsafe fn export<F: Copy>(module: *const u8, name: &str) -> Option<F> {
        const { assert!(core::mem::size_of::<F>() == core::mem::size_of::<*const c_void>()) };
        let p = viper::host::find_export(module, name)?;
        Some(core::mem::transmute_copy::<*const c_void, F>(&p))
    }

    unsafe fn resolve_capture() -> Option<CaptureProcs> {
        let user32 = module("user32.dll")?;
        let gdi32 = module("gdi32.dll")?;
        Some(CaptureProcs {
            get_foreground_window: export(user32, "GetForegroundWindow")?,
            get_client_rect: export(user32, "GetClientRect")?,
            get_dc: export(user32, "GetDC")?,
            release_dc: export(user32, "ReleaseDC")?,
            create_compatible_dc: export(gdi32, "CreateCompatibleDC")?,
            delete_dc: export(gdi32, "DeleteDC")?,
            create_compatible_bitmap: export(gdi32, "CreateCompatibleBitmap")?,
            select_object: export(gdi32, "SelectObject")?,
            delete_object: export(gdi32, "DeleteObject")?,
            bit_blt: export(gdi32, "BitBlt")?,
            print_window: export(user32, "PrintWindow"),
            client_to_screen: export(user32, "ClientToScreen"),
            get_di_bits: export(gdi32, "GetDIBits")?,
        })
    }

    struct Procs(core::cell::UnsafeCell<Option<Option<CaptureProcs>>>);
    // SAFETY: VIper calls the mod's callbacks on one thread.
    unsafe impl Sync for Procs {}
    static PROCS: Procs = Procs(core::cell::UnsafeCell::new(None));

    fn procs() -> Option<&'static CaptureProcs> {
        // SAFETY: only touched from the mod's home thread (see `Procs`).
        unsafe {
            let slot = &mut *PROCS.0.get();
            if slot.is_none() {
                *slot = Some(resolve_capture());
            }
            slot.as_ref().and_then(|p| p.as_ref())
        }
    }

    /// How a capture got its pixels (shown in the log).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Method {
        PrintWindow,
        ScreenBlt,
        WindowBlt,
    }

    impl Method {
        fn name(self) -> &'static str {
            match self {
                Method::PrintWindow => "PrintWindow (full content)",
                Method::ScreenBlt => "screen BitBlt",
                Method::WindowBlt => "window BitBlt",
            }
        }
    }

    struct LastMethod(core::cell::UnsafeCell<Option<Method>>);
    // SAFETY: VIper calls the mod's callbacks on one thread.
    unsafe impl Sync for LastMethod {}
    static LAST_METHOD: LastMethod = LastMethod(core::cell::UnsafeCell::new(None));

    /// One capture of `hwnd`'s client area (`width` x `height`) with `method`, as top-down BGRA.
    unsafe fn grab(c: &CaptureProcs, hwnd: Handle, width: i32, height: i32, method: Method) -> Option<Vec<u8>> {
        // The screen DC for a screen copy (what DWM shows), else the window's own DC.
        let src_wnd = if method == Method::ScreenBlt { core::ptr::null_mut() } else { hwnd };
        let mut origin = Point::default();
        if method == Method::ScreenBlt && (c.client_to_screen?)(hwnd, &mut origin) == 0 {
            return None;
        }
        let src_dc = (c.get_dc)(src_wnd);
        if src_dc.is_null() {
            return None;
        }
        let mem_dc = (c.create_compatible_dc)(src_dc);
        if mem_dc.is_null() {
            let _ = (c.release_dc)(src_wnd, src_dc);
            return None;
        }
        let bmp = (c.create_compatible_bitmap)(src_dc, width, height);
        if bmp.is_null() {
            let _ = (c.delete_dc)(mem_dc);
            let _ = (c.release_dc)(src_wnd, src_dc);
            return None;
        }
        let old_obj = (c.select_object)(mem_dc, bmp);
        let copied = match method {
            Method::PrintWindow => c.print_window.is_some_and(|pw| pw(hwnd, mem_dc, PW_CLIENT_FULL_CONTENT) != 0),
            Method::ScreenBlt => (c.bit_blt)(mem_dc, 0, 0, width, height, src_dc, origin.x, origin.y, SRCCOPY) != 0,
            Method::WindowBlt => (c.bit_blt)(mem_dc, 0, 0, width, height, src_dc, 0, 0, SRCCOPY) != 0,
        };
        let mut pixels: Option<Vec<u8>> = None;
        if copied {
            if !old_obj.is_null() {
                // GetDIBits wants the bitmap deselected.
                let _ = (c.select_object)(mem_dc, old_obj);
            }
            if let Some(len) = (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)) {
                let mut buf = vec![0u8; len];
                let mut bmi = BitmapInfo {
                    bmi_header: BitmapInfoHeader {
                        bi_size: core::mem::size_of::<BitmapInfoHeader>() as u32,
                        bi_width: width,
                        bi_height: -height, // top-down
                        bi_planes: 1,
                        bi_bit_count: 32,
                        bi_compression: 0,
                        bi_size_image: 0,
                        bi_x_pels_per_meter: 0,
                        bi_y_pels_per_meter: 0,
                        bi_clr_used: 0,
                        bi_clr_important: 0,
                    },
                    bmi_colors: [0],
                };
                let lines = (c.get_di_bits)(
                    mem_dc,
                    bmp,
                    0,
                    height as u32,
                    buf.as_mut_ptr() as *mut c_void,
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                if lines > 0 {
                    pixels = Some(buf);
                }
            }
        } else if !old_obj.is_null() {
            let _ = (c.select_object)(mem_dc, old_obj);
        }
        let _ = (c.delete_object)(bmp);
        let _ = (c.delete_dc)(mem_dc);
        let _ = (c.release_dc)(src_wnd, src_dc);
        pixels
    }

    /// The foreground window's client area at full resolution, as top-down 32-bit BGRA.
    /// `None` if the window is minimized or capture is blocked (e.g. exclusive fullscreen).
    ///
    /// Tries a copy of the screen at the window's position first (what DWM shows; no window
    /// messages, so it can't stall on the game's window thread), then PrintWindow with full
    /// content (works while covered), then the window's own GDI surface, which is what 0.2.0 and
    /// Screenshot Mod used and is blank (white) for a flip-model swap chain. A result
    /// that is one flat colour is treated as blank and the next way is tried; if all are flat, the
    /// last image is kept (a black loading screen is a real frame).
    pub fn capture_window_bgra() -> Option<(u32, u32, Vec<u8>)> {
        let c = procs()?;
        // SAFETY: plain GDI calls on handles we own; every handle is released on all paths.
        unsafe {
            let hwnd = (c.get_foreground_window)();
            if hwnd.is_null() {
                return None;
            }
            let mut rect = Rect::default();
            if (c.get_client_rect)(hwnd, &mut rect) == 0 {
                return None;
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width <= 0 || height <= 0 || width > 7680 || height > 4320 {
                return None;
            }
            let mut fallback: Option<(Method, Vec<u8>)> = None;
            let mut chosen: Option<(Method, Vec<u8>)> = None;
            for method in [Method::ScreenBlt, Method::PrintWindow, Method::WindowBlt] {
                let Some(buf) = grab(c, hwnd, width, height, method) else {
                    continue;
                };
                if uniform(&buf) {
                    viper::log!(
                        "photo-screenshot: {} gave one flat colour (BGR {},{},{}), trying the next way",
                        method.name(),
                        buf[0],
                        buf[1],
                        buf[2]
                    );
                    fallback = Some((method, buf));
                    continue;
                }
                chosen = Some((method, buf));
                break;
            }
            let (method, buf) = chosen.or(fallback)?;
            let last = &mut *LAST_METHOD.0.get();
            if *last != Some(method) {
                *last = Some(method);
                viper::log!(
                    "photo-screenshot: capturing with {} ({width}x{height}, first pixel BGR {},{},{})",
                    method.name(),
                    buf[0],
                    buf[1],
                    buf[2]
                );
            }
            Some((width as u32, height as u32, buf))
        }
    }
}

// Host unit tests have no game: files and capture do nothing.
#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
mod imp {
    use super::*;

    pub fn path_exists(_path: &str) -> bool {
        false
    }
    pub fn ensure_dir_all(_path: &str) -> bool {
        false
    }
    pub fn write_bytes(_path: &str, _data: &[u8]) -> bool {
        false
    }
    pub fn read_bytes(_path: &str, _max: usize) -> Option<Vec<u8>> {
        None
    }
    pub fn read_text(_path: &str, _max: usize) -> Option<String> {
        None
    }
    pub fn delete_path(_path: &str) -> bool {
        false
    }
    pub fn exe_dir() -> String {
        String::new()
    }
    pub fn resolve_game_dir() -> Option<String> {
        None
    }
    pub fn expand_path(template: &str) -> String {
        normalize_dir(template)
    }
    pub fn local_time() -> SystemTime {
        SystemTime::default()
    }
    pub fn capture_window_bgra() -> Option<(u32, u32, Vec<u8>)> {
        None
    }
}

pub use imp::{
    capture_window_bgra, delete_path, ensure_dir_all, exe_dir, expand_path, local_time, path_exists, read_bytes, read_text,
    resolve_game_dir, write_bytes,
};

//! Windows integration: single instance, launch at login, notifications, the
//! colour dialog and monitor work areas.

pub const APP_USER_MODEL_ID: &str = "com.sir.latencymonitor";
/// Run value and AppUserModelId used before the rename (NetPulse 1.3.x).
const LEGACY_APP_ID: &str = "com.netpulse.monitor";
const INSTANCE_MUTEX: &str = "Local\\SiRLatencyMonitor.Instance";
const QUIT_EVENT: &str = "Local\\SiRLatencyMonitor.Quit";
const SHOW_EVENT: &str = "Local\\SiRLatencyMonitor.Show";

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(text).encode_wide().chain(Some(0)).collect()
}

/* ---------------------------- single instance ---------------------------- */

#[cfg(windows)]
mod instance {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE};

    pub struct InstanceGuard {
        mutex: HANDLE,
        quit: HANDLE,
        show: HANDLE,
    }
    unsafe impl Send for InstanceGuard {}
    unsafe impl Sync for InstanceGuard {}

    impl InstanceGuard {
        /// `None` when another copy already runs.
        pub fn acquire() -> Option<Self> {
            unsafe {
                let mutex = CreateMutexW(std::ptr::null(), 0, wide(INSTANCE_MUTEX).as_ptr());
                if mutex.is_null() {
                    return None;
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(mutex);
                    return None;
                }
                let quit = CreateEventW(std::ptr::null(), 1, 0, wide(QUIT_EVENT).as_ptr());
                let show = CreateEventW(std::ptr::null(), 0, 0, wide(SHOW_EVENT).as_ptr());
                Some(Self { mutex, quit, show })
            }
        }
        /// An instance that owns nothing (isolated test runs).
        pub fn none() -> Self {
            Self { mutex: std::ptr::null_mut(), quit: std::ptr::null_mut(), show: std::ptr::null_mut() }
        }
        pub fn quit_requested(&self) -> bool {
            !self.quit.is_null() && unsafe { WaitForSingleObject(self.quit, 0) } == WAIT_OBJECT_0
        }
        pub fn show_requested(&self) -> bool {
            !self.show.is_null() && unsafe { WaitForSingleObject(self.show, 0) } == WAIT_OBJECT_0
        }
    }

    impl Drop for InstanceGuard {
        fn drop(&mut self) {
            unsafe {
                for handle in [self.show, self.quit, self.mutex] {
                    if !handle.is_null() {
                        CloseHandle(handle);
                    }
                }
            }
        }
    }

    fn signal(name: &str) -> bool {
        unsafe {
            let handle = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
            if handle.is_null() {
                return false;
            }
            let ok = SetEvent(handle) != 0;
            CloseHandle(handle);
            ok
        }
    }
    pub fn signal_existing_show() -> bool {
        signal(SHOW_EVENT)
    }
    /// Also asks a running NetPulse 1.3.x to quit (the installer replaces it).
    pub fn signal_existing_quit() -> bool {
        let legacy = signal("Local\\NetPulse.Monitor.Quit");
        signal(QUIT_EVENT) || legacy
    }
}
#[cfg(windows)]
pub use instance::{signal_existing_quit, signal_existing_show, InstanceGuard};

/* ----------------------------- launch at login --------------------------- */

/// `app.setLoginItemSettings`: HKCU Run value named after the AppUserModelId,
/// exactly like the Electron build wrote it.
#[cfg(windows)]
pub fn set_login_item(enabled: bool) {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(run) = hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_READ | KEY_SET_VALUE) else {
        return;
    };
    // The pre-rename entry would start the old exe (or nothing) at sign-in.
    let _ = run.delete_value(LEGACY_APP_ID);
    if enabled {
        if let Ok(exe) = std::env::current_exe() {
            let value = format!("\"{}\"", exe.display());
            let current: Option<String> = run.get_value(APP_USER_MODEL_ID).ok();
            if current.as_deref() != Some(value.as_str()) {
                let _ = run.set_value(APP_USER_MODEL_ID, &value);
            }
        }
    } else {
        let _ = run.delete_value(APP_USER_MODEL_ID);
    }
}

/* ------------------------------ notifications ---------------------------- */

/// Registers the AppUserModelId so toasts show the app name with its icon
/// (`app.setAppUserModelId` in the Electron build).
#[cfg(windows)]
pub fn register_app_id() {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    unsafe {
        let id = wide(APP_USER_MODEL_ID);
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if !crate::core::isolated() {
        let _ = hkcu.delete_subkey_all(format!(r"Software\Classes\AppUserModelId\{LEGACY_APP_ID}"));
    }
    if let Ok((key, _)) = hkcu.create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_USER_MODEL_ID}")) {
        let _ = key.set_value("DisplayName", &crate::core::APP_NAME);
        if let Some(icon) = icon_file() {
            let _ = key.set_value("IconUri", &icon.to_string_lossy().to_string());
        }
    }
}

/// The PNG icon written next to the data folder for the notification registration.
#[cfg(windows)]
fn icon_file() -> Option<std::path::PathBuf> {
    let path = crate::core::user_data_dir().join("notification-icon.png");
    if !path.is_file() {
        std::fs::create_dir_all(path.parent()?).ok()?;
        std::fs::write(&path, include_bytes!("../assets/icon.png")).ok()?;
    }
    Some(path)
}

#[cfg(windows)]
pub fn notify(title: &str, body: &str) {
    let (title, body) = (title.to_string(), body.to_string());
    std::thread::spawn(move || {
        use tauri_winrt_notification::{Sound, Toast};
        let _ = Toast::new(APP_USER_MODEL_ID).title(&title).text1(&body).sound(None::<Sound>).show();
    });
}

/* ------------------------------ colour dialog ---------------------------- */

/// The Win32 colour dialog Chromium opens for `<input type="color">`.
/// Blocks until the dialog closes; returns `#rrggbb` or `None` when cancelled.
#[cfg(windows)]
pub fn choose_color(owner: isize, initial: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{ChooseColorW, CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW};
    static CUSTOM: std::sync::Mutex<[u32; 16]> = std::sync::Mutex::new([0x00ffffff; 16]);
    let (r, g, b) = parse_hex(initial);
    let mut custom = *CUSTOM.lock().unwrap();
    let mut cc: CHOOSECOLORW = unsafe { std::mem::zeroed() };
    cc.lStructSize = std::mem::size_of::<CHOOSECOLORW>() as u32;
    cc.hwndOwner = owner as _;
    cc.rgbResult = (r as u32) | ((g as u32) << 8) | ((b as u32) << 16);
    cc.lpCustColors = custom.as_mut_ptr();
    cc.Flags = CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR;
    let ok = unsafe { ChooseColorW(&mut cc) } != 0;
    *CUSTOM.lock().unwrap() = custom;
    if !ok {
        return None;
    }
    let c = cc.rgbResult;
    Some(format!("#{:02x}{:02x}{:02x}", c & 0xff, (c >> 8) & 0xff, (c >> 16) & 0xff))
}

pub fn parse_hex(color: &str) -> (u8, u8, u8) {
    let v = color.trim().trim_start_matches('#');
    if v.len() == 6 {
        if let Ok(n) = u32::from_str_radix(v, 16) {
            return ((n >> 16) as u8, (n >> 8) as u8, n as u8);
        }
    }
    (148, 163, 184)
}

/* ------------------------------- monitors ------------------------------- */

/// Work areas of all monitors in logical pixels (DIPs), like Electron's
/// `screen.getAllDisplays()[].workArea`.
#[cfg(windows)]
pub fn work_areas() -> Vec<[f32; 4]> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
        let list = unsafe { &mut *(data as *mut Vec<[f32; 4]>) };
        let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return 1;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
        let scale = dx.max(1) as f32 / 96.0;
        let w = info.rcWork;
        list.push([
            w.left as f32 / scale,
            w.top as f32 / scale,
            (w.right - w.left) as f32 / scale,
            (w.bottom - w.top) as f32 / scale,
        ]);
        1
    }
    let mut list: Vec<[f32; 4]> = vec![];
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(collect), &mut list as *mut _ as LPARAM) };
    list
}

/// The top-level window of this process titled with the app name (for dialogs).
#[cfg(windows)]
pub fn main_hwnd() -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
    let title = wide(crate::core::APP_NAME);
    // The class name is winit's; matching on the title alone is enough here
    // because FindWindow returns the first top-level window of any process,
    // so confirm the process id.
    let hwnd = unsafe { FindWindowW(std::ptr::null(), title.as_ptr()) };
    if hwnd.is_null() {
        return 0;
    }
    let mut pid = 0u32;
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == std::process::id() { hwnd as isize } else { 0 }
}

/// Removes the 1 px accent-coloured border Windows 11 draws around an
/// undecorated window, so the frameless window looks like Electron's.
pub fn hide_window_border(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};
    let none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
    unsafe {
        DwmSetWindowAttribute(hwnd as _, DWMWA_BORDER_COLOR as u32, &none as *const u32 as *const _, 4);
    }
}
/// winit keeps a 1 px non-client strip at the top of an undecorated window
/// (DWM paints it as a thin line). Electron's frameless window has none, so
/// make the client area cover the whole window while it is not maximized.
pub fn fill_client_area(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER};
    unsafe {
        SetWindowSubclass(hwnd as _, Some(nc_subclass), 0x4e50, 0);
        SetWindowPos(hwnd as _, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

unsafe extern "system" fn nc_subclass(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::Shell::DefSubclassProc;
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsZoomed, WM_NCCALCSIZE};
    if msg == WM_NCCALCSIZE && wparam != 0 && IsZoomed(hwnd) == 0 {
        // Client rect = proposed window rect.
        return 0;
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}
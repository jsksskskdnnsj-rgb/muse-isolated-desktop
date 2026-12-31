use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::os::windows::ffi::OsStrExt;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::strings::t;
use crate::win32::*;

const REG_TSC_PATH: &str = "Software\\Microsoft\\Terminal Server Client";
const REG_SUPPRESS_VALUE: &str = "RemoteDesktop_SuppressWhenMinimized";

const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
const INFINITE: u32 = 0xFFFF_FFFF;
const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_SERVICE_ALREADY_RUNNING: u32 = 1056;
const ERROR_CANCELLED: u32 = 1223;
const ERROR_TIMEOUT_WIN32: i32 = 1460;
const KEY_WOW64_64KEY: u32 = 0x0100;
const REG_EXPAND_SZ: u32 = 2;
const SC_STATUS_PROCESS_INFO: i32 = 0;
const CO_E_NOTINITIALIZED: HRESULT = 0x8004_01F0u32 as i32;

const CLSID_TASKBAR_LIST: GUID = GUID { data1: 0x56FD_F344, data2: 0xFD6D, data3: 0x11d0, data4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90] };
const IID_ITASKBAR_LIST: GUID = GUID { data1: 0x56FD_F342, data2: 0xFD6D, data3: 0x11d0, data4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90] };

#[repr(C)]
#[derive(Default)]
#[allow(non_snake_case)]
struct SYSTEMTIME {
    wYear: u16, wMonth: u16, wDayOfWeek: u16, wDay: u16,
    wHour: u16, wMinute: u16, wSecond: u16, wMilliseconds: u16,
}

#[repr(C)]
#[allow(dead_code)]
struct ITaskbarListVtbl {
    base: IUnknownVtbl,
    hr_init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    add_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    delete_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    activate_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    set_activate_alt: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
}

extern "system" {
    fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
    fn GetSystemDirectoryW(lpBuffer: *mut u16, uSize: u32) -> u32;
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) { if self.0 != 0 { unsafe { CloseHandle(self.0); } } }
}

struct ScHandleGuard(SC_HANDLE);
impl Drop for ScHandleGuard {
    fn drop(&mut self) { if self.0 != 0 { unsafe { CloseServiceHandle(self.0); } } }
}

struct RegKeyGuard(HKEY);
impl Drop for RegKeyGuard {
    fn drop(&mut self) { if self.0 != 0 { unsafe { RegCloseKey(self.0); } } }
}

/// Returns true if the current process token is elevated (Administrator).
pub fn is_administrator() -> bool {
    let mut token: HANDLE = 0;
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 || token == 0 {
        return false;
    }
    let _guard = HandleGuard(token);
    let (mut elevation, mut ret_len) = (0u32, 0u32);
    let ok = unsafe {
        GetTokenInformation(token, TOKEN_ELEVATION, &mut elevation as *mut u32 as *mut c_void, std::mem::size_of::<u32>() as u32, &mut ret_len)
    };
    ok != 0 && elevation != 0
}

/// Returns true if Windows Terminal Services Child Sessions are enabled.
pub fn is_child_session_enabled() -> bool {
    let mut enabled: i32 = 0;
    unsafe { WTSIsChildSessionsEnabled(&mut enabled) != 0 && enabled != 0 }
}

/// Queries the active Child Session ID if one exists.
pub fn get_child_session_id() -> Option<u32> {
    let mut sid: u32 = u32::MAX;
    (unsafe { WTSGetChildSessionId(&mut sid) } != 0 && sid != u32::MAX).then_some(sid)
}

/// Queries WTSConnectState for the specified session ID.
pub fn get_session_connect_state(sid: u32) -> Option<i32> {
    let mut buf: *mut c_void = std::ptr::null_mut();
    let mut bytes: u32 = 0;
    if unsafe { WTSQuerySessionInformationW(0, sid, WTS_CONNECT_STATE, &mut buf, &mut bytes) } == 0 || buf.is_null() {
        return None;
    }
    let state = (bytes >= 4).then(|| unsafe { std::ptr::read_unaligned(buf as *const i32) });
    unsafe { WTSFreeMemory(buf); }
    state
}

/// Logs off any existing Child Session asynchronously on a background thread.
pub fn logoff_existing_child_session_async() {
    if let Some(sid) = get_child_session_id() {
        std::thread::spawn(move || unsafe { WTSLogoffSession(0, sid, 0); });
    }
}

/// Logs off any existing Child Session and polls every 50 ms up to `max_wait_ms` until cleared.
pub fn logoff_existing_child_session(max_wait_ms: u64) {
    let Some(sid) = get_child_session_id() else { return };
    unsafe { WTSLogoffSession(0, sid, 0); }
    let start = Instant::now();
    while (start.elapsed().as_millis() as u64) < max_wait_ms && get_child_session_id().is_some() {
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn with_term_service<T>(access: u32, f: impl FnOnce(SC_HANDLE) -> Result<T, i32>) -> Result<T, i32> {
    let scm = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
    if scm == 0 {
        return Err(unsafe { GetLastError() as i32 });
    }
    let _scm_guard = ScHandleGuard(scm);
    let svc = with_wide("TermService", |svc_name, _| unsafe { OpenServiceW(scm, svc_name, access) });
    if svc == 0 {
        return Err(unsafe { GetLastError() as i32 });
    }
    let _svc_guard = ScHandleGuard(svc);
    f(svc)
}

fn query_term_service_status(h_svc: SC_HANDLE) -> Result<u32, i32> {
    let mut ssp: SERVICE_STATUS_PROCESS = unsafe { std::mem::zeroed() };
    let mut needed: u32 = 0;
    let ok = unsafe {
        QueryServiceStatusEx(h_svc, SC_STATUS_PROCESS_INFO, &mut ssp as *mut SERVICE_STATUS_PROCESS as *mut u8, std::mem::size_of::<SERVICE_STATUS_PROCESS>() as u32, &mut needed)
    };
    if ok == 0 { Err(unsafe { GetLastError() as i32 }) } else { Ok(ssp.dwCurrentState) }
}

fn wait_service_state(svc: SC_HANDLE, target_check: impl Fn(u32) -> bool, timeout: Duration) -> Result<u32, i32> {
    let mut state = query_term_service_status(svc)?;
    let start = Instant::now();
    while !target_check(state) && start.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(100));
        state = query_term_service_status(svc)?;
    }
    Ok(state)
}

fn query_term_service_state() -> Option<u32> {
    with_term_service(SERVICE_QUERY_STATUS, query_term_service_status).ok()
}

struct CachedTaskbarList { ptr: *mut c_void, com_init_here: bool }

impl Drop for CachedTaskbarList {
    fn drop(&mut self) {
        unsafe {
            if !self.ptr.is_null() {
                let vtbl = &*(*(self.ptr as *const *const ITaskbarListVtbl));
                (vtbl.base.release)(self.ptr);
                self.ptr = std::ptr::null_mut();
            }
            if self.com_init_here {
                CoUninitialize();
                self.com_init_here = false;
            }
        }
    }
}

thread_local! {
    static TASKBAR_LIST_CACHE: RefCell<Option<CachedTaskbarList>> = RefCell::new(None);
}

fn init_taskbar_list() -> Option<CachedTaskbarList> {
    unsafe {
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut hr = CoCreateInstance(&CLSID_TASKBAR_LIST, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ITASKBAR_LIST, &mut ptr);
        let mut com_init_here = false;
        if hr == CO_E_NOTINITIALIZED && CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) >= 0 {
            com_init_here = true;
            hr = CoCreateInstance(&CLSID_TASKBAR_LIST, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ITASKBAR_LIST, &mut ptr);
        }
        if hr < 0 || ptr.is_null() {
            if com_init_here { CoUninitialize(); }
            return None;
        }
        let cached = CachedTaskbarList { ptr, com_init_here };
        let vtbl = &*(*(cached.ptr as *const *const ITaskbarListVtbl));
        ((vtbl.hr_init)(cached.ptr) >= 0).then_some(cached)
    }
}

/// Returns true if Remote Desktop Services (`TermService`) is currently running.
pub fn is_term_service_running() -> bool {
    query_term_service_state() == Some(SERVICE_RUNNING)
}

/// Returns `(is_running, localized_state_text)` for `TermService`.
pub fn get_term_service_state_text() -> (bool, String) {
    match query_term_service_state() {
        Some(SERVICE_RUNNING) => (true, t("运行中", "Running").to_string()),
        Some(SERVICE_STOPPED) => (false, String::from("Stopped")),
        Some(SERVICE_START_PENDING) => (false, String::from("StartPending")),
        Some(SERVICE_STOP_PENDING) => (false, String::from("StopPending")),
        Some(5) => (false, String::from("ContinuePending")),
        Some(6) => (false, String::from("PausePending")),
        Some(7) => (false, String::from("Paused")),
        _ => (false, t("未知", "Unknown").to_string()),
    }
}

fn open_reg_key(root: HKEY, subkey: &str, access: u32, create: bool) -> Result<RegKeyGuard, i32> {
    with_wide(subkey, |sk, _| {
        let mut hkey: HKEY = 0;
        let rc = unsafe {
            if create {
                RegCreateKeyExW(root, sk, 0, std::ptr::null_mut(), 0, access, std::ptr::null_mut(), &mut hkey, std::ptr::null_mut())
            } else {
                RegOpenKeyExW(root, sk, 0, access, &mut hkey)
            }
        };
        if rc != 0 || hkey == 0 { Err(rc) } else { Ok(RegKeyGuard(hkey)) }
    })
}

/// Returns true if `RemoteDesktop_SuppressWhenMinimized` is set to DWORD 2 in HKCU.
pub fn is_suppress_when_minimized_enabled() -> bool {
    read_reg_dword(HKEY_CURRENT_USER, REG_TSC_PATH, REG_SUPPRESS_VALUE, 0) == 2
}

/// Sets or removes `RemoteDesktop_SuppressWhenMinimized = 2` in HKCU.
pub fn set_suppress_when_minimized(enable: bool) -> Result<(), String> {
    let key = match open_reg_key(HKEY_CURRENT_USER, REG_TSC_PATH, KEY_WRITE, enable) {
        Ok(k) => k,
        Err(ERROR_FILE_NOT_FOUND) if !enable => return Ok(()),
        Err(rc) => {
            let api = if enable { "RegCreateKeyExW" } else { "RegOpenKeyExW" };
            return Err(format!("{} failed: Win32 error {}", api, rc));
        }
    };
    with_wide(REG_SUPPRESS_VALUE, |val_name, _| {
        if enable {
            let val: u32 = 2;
            let rc = unsafe { RegSetValueExW(key.0, val_name, 0, REG_DWORD, &val as *const u32 as *const u8, 4) };
            if rc != 0 { return Err(format!("RegSetValueExW failed: Win32 error {}", rc)); }
        } else {
            let rc = unsafe { RegDeleteValueW(key.0, val_name) };
            if rc != 0 && rc != ERROR_FILE_NOT_FOUND {
                return Err(format!("RegDeleteValueW failed: Win32 error {}", rc));
            }
        }
        Ok(())
    })
}

/// Enables Child Sessions and ensures `TermService` is started. Returns 0 on success or Win32 error code.
pub fn enable_child_session_and_service() -> i32 {
    if unsafe { WTSEnableChildSessions(1) } == 0 {
        return unsafe { GetLastError() as i32 };
    }
    let timeout = Duration::from_secs(15);
    match with_term_service(SERVICE_QUERY_STATUS | SERVICE_START, |svc| {
        let mut state = wait_service_state(svc, |s| s != SERVICE_STOP_PENDING, timeout)?;
        if state == SERVICE_STOPPED {
            if unsafe { StartServiceW(svc, 0, std::ptr::null()) } == 0 {
                let err = unsafe { GetLastError() };
                if err != ERROR_SERVICE_ALREADY_RUNNING {
                    return Err(err as i32);
                }
            }
            state = query_term_service_status(svc)?;
        }
        if state != SERVICE_RUNNING {
            state = wait_service_state(svc, |s| s == SERVICE_RUNNING, timeout)?;
        }
        if state == SERVICE_RUNNING { Ok(()) } else { Err(ERROR_TIMEOUT_WIN32) }
    }) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

/// Disables Child Sessions. Returns 0 on success or Win32 error code.
pub fn disable_child_session() -> i32 {
    if unsafe { WTSEnableChildSessions(0) } != 0 { 0 } else { unsafe { GetLastError() as i32 } }
}

/// Prevents or allows system idle sleep via `SetThreadExecutionState`.
pub fn set_keep_awake(keep: bool) {
    let flags = if keep { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    unsafe { SetThreadExecutionState(flags); }
}

/// Async non-blocking TCP reachability probe for Tailscale / LAN / VM hosts.
/// Posts `(req_id as usize, result)` to `notify_hwnd` with `msg`:
/// `result >= 0` is TCP connect latency in ms, `-1` = invalid/DNS fail, `-2` = timeout/refused.
pub fn probe_tcp_reachability_async(notify_hwnd: HWND, raw_host: String, msg: u32, req_id: u64, latest_id: Arc<AtomicU64>) {
    static ACTIVE_PROBES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    // Cap concurrent probe threads so rapid typing or repeated clicks cannot exhaust OS threads
    if ACTIVE_PROBES.fetch_add(1, Ordering::AcqRel) >= 4 {
        ACTIVE_PROBES.fetch_sub(1, Ordering::AcqRel);
        if latest_id.load(Ordering::Acquire) == req_id && unsafe { IsWindow(notify_hwnd) != 0 } {
            unsafe { PostMessageW(notify_hwnd, msg, req_id as usize, -2); }
        }
        return;
    }
    struct ProbeSlotGuard;
    impl Drop for ProbeSlotGuard {
        fn drop(&mut self) { ACTIVE_PROBES.fetch_sub(1, Ordering::AcqRel); }
    }
    std::thread::spawn(move || {
        let _guard = ProbeSlotGuard;
        let is_stale = || latest_id.load(Ordering::Acquire) != req_id || unsafe { IsWindow(notify_hwnd) == 0 };
        if is_stale() { return; }
        let (host, port_opt) = crate::com_rdp::parse_host_port(&raw_host);
        if host.is_empty() {
            if !is_stale() { unsafe { PostMessageW(notify_hwnd, msg, req_id as usize, -1); } }
            return;
        }
        let port = port_opt.unwrap_or(3389) as u16;
        let deadline = Instant::now() + Duration::from_millis(1500);
        let lookup = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
        let Ok(iter) = lookup.to_socket_addrs() else {
            if !is_stale() { unsafe { PostMessageW(notify_hwnd, msg, req_id as usize, -1); } }
            return;
        };
        let addrs: Vec<_> = iter.take(6).collect();
        if addrs.is_empty() {
            if !is_stale() { unsafe { PostMessageW(notify_hwnd, msg, req_id as usize, -1); } }
            return;
        }
        let mut best_ms: Option<isize> = None;
        for (idx, addr) in addrs.iter().enumerate() {
            if is_stale() { return; }
            let now = Instant::now();
            if now >= deadline { break; }
            let rem = deadline - now;
            let left = (addrs.len() - idx) as u32;
            // Share deadline across multi-stack addresses so a blackholed IPv6 never starves IPv4
            let slice = if left > 1 { (rem / left).max(Duration::from_millis(250)).min(rem) } else { rem };
            let t0 = Instant::now();
            if TcpStream::connect_timeout(addr, slice).is_ok() {
                best_ms = Some(t0.elapsed().as_millis().min(99_999) as isize);
                break;
            }
        }
        if !is_stale() {
            unsafe { PostMessageW(notify_hwnd, msg, req_id as usize, best_ms.unwrap_or(-2)); }
        }
    });
}

/// Shows or hides `hwnd` in the Windows taskbar via a thread-local cached `ITaskbarList`.
pub fn set_taskbar_visible(hwnd: HWND, visible: bool) {
    if hwnd == 0 {
        return;
    }
    TASKBAR_LIST_CACHE.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return };
        if slot.is_none() {
            *slot = init_taskbar_list();
        }
        if let Some(ref cached) = *slot {
            unsafe {
                let vtbl = &*(*(cached.ptr as *const *const ITaskbarListVtbl));
                if visible { (vtbl.add_tab)(cached.ptr, hwnd); } else { (vtbl.delete_tab)(cached.ptr, hwnd); }
            }
        }
    });
}

/// Releases the thread-local cached `ITaskbarList` pointer before `CoUninitialize()`.
pub fn release_cached_taskbar_list() {
    TASKBAR_LIST_CACHE.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            *slot = None;
        }
    });
}

/// Toggles a bitmask flag on `GWL_STYLE` or `GWL_EXSTYLE` without recreating HWND.
/// Only emits `SWP_FRAMECHANGED` for `GWL_STYLE` so toggling `WS_EX_LAYERED` never triggers legacy NC frame redraw.
pub fn set_window_style_flag(hwnd: HWND, style_index: i32, mask: isize, enable: bool) {
    if hwnd == 0 { return; }
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, style_index);
        let next = if enable { cur | mask } else { cur & !mask };
        if next == cur { return; }
        SetWindowLongPtrW(hwnd, style_index, next);
        if style_index == GWL_STYLE {
            SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
}

/// Launches the current executable elevated (`runas`) with `args` and waits for exit.
/// Returns `Ok(())` if the child exited or the user cancelled the UAC prompt (Win32 error 1223).
pub fn run_elevated_action(hwnd: HWND, args: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {}", e))?;
    let mut exe_wide: Vec<u16> = exe.as_os_str().encode_wide().collect();
    exe_wide.push(0);

    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS;
    sei.hwnd = hwnd;
    sei.lpFile = exe_wide.as_ptr();
    sei.nShow = SW_SHOWNORMAL;

    let ok = with_wide("runas", |verb, _| {
        with_wide(args, |params, _| {
            sei.lpVerb = verb;
            sei.lpParameters = params;
            unsafe { ShellExecuteExW(&mut sei) }
        })
    });
    if ok == 0 {
        let err = unsafe { GetLastError() };
        return if err == ERROR_CANCELLED { Ok(()) } else { Err(format!("ShellExecuteExW failed: Win32 error {}", err)) };
    }
    if sei.hProcess != 0 {
        let _proc_guard = HandleGuard(sei.hProcess);
        unsafe { WaitForSingleObject(sei.hProcess, INFINITE); }
    }
    Ok(())
}

/// Builds a multi-line environment diagnostic report matching C# `SystemState.BuildDiagnosticReport`.
pub fn build_diagnostic_report() -> String {
    let mut st = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut st); }
    let (domain, username) = (current_domain(), current_username());
    let cv = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let (product, edition, build) = (
        read_reg_string(HKEY_LOCAL_MACHINE, cv, "ProductName", "Unknown"),
        read_reg_string(HKEY_LOCAL_MACHINE, cv, "EditionID", "Unknown"),
        read_reg_string(HKEY_LOCAL_MACHINE, cv, "CurrentBuildNumber", "Unknown"),
    );
    let is_home = edition.to_ascii_lowercase().contains("core");

    let mut sb = String::with_capacity(1024);
    let _ = write!(
        sb,
        "=== PipDesktop Environment Diagnostics ===\r\nTime: {:04}-{:02}-{:02} {:02}:{:02}:{:02}\r\nUser: {}\\{}\r\n",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, domain, username
    );
    let os_suffix = if is_home { " -> Home edition does not support Child Session; VM/Remote mode still works" } else { "" };
    append_line_item(&mut sb, !is_home, "OS Edition", &format!("{} (Edition={}, Build={}){}", product, edition, build, os_suffix));

    let mstsc_ok = Path::new(&get_system_directory()).join("mstscax.dll").exists();
    append_line_item(&mut sb, mstsc_ok, "mstscax.dll", if mstsc_ok { "Present" } else { "Missing" });

    let child_enabled = is_child_session_enabled();
    append_line_item(&mut sb, child_enabled, "WTSEnableChildSessions", if child_enabled { "Enabled" } else { "Disabled" });

    let (svc_ok, svc_state) = get_term_service_state_text();
    append_line_item(&mut sb, svc_ok, "TermService", &svc_state);

    let sid = get_child_session_id();
    let sid_text = match sid {
        Some(s) => format!("{} (State={})", s, get_session_connect_state(s).map_or_else(|| "?".into(), |c| c.to_string())),
        None => "None".into(),
    };
    let suppress_min = is_suppress_when_minimized_enabled();
    let limit_blank = read_reg_dword(HKEY_LOCAL_MACHINE, "SYSTEM\\CurrentControlSet\\Control\\Lsa", "LimitBlankPasswordUse", -1);
    let _ = write!(sb, "[INFO] Active ChildSessionId: {}\r\n", sid_text);
    append_line_item(&mut sb, suppress_min, "RemoteDesktop_SuppressWhenMinimized=2", if suppress_min { "Configured" } else { "Not configured" });
    let _ = write!(
        sb,
        "[INFO] LimitBlankPasswordUse: {}{}\r\n\r\n--- Troubleshooting Tips ---\r\n\
         1. If prompted for credentials after first enabling Child Session, sign out of Windows and sign back in.\r\n\
         2. If local account has no password and LimitBlankPasswordUse=1, set a Windows password and use .\\{}\r\n\
         3. For 2+ simultaneous desktops, open a new window in VM/Remote mode targeting Hyper-V or LAN VMs.\r\n",
        limit_blank,
        if limit_blank == 1 { " (blank-password RDP blocked)" } else { "" },
        username
    );
    sb
}

fn append_line_item(sb: &mut String, ok: bool, label: &str, detail: &str) {
    let _ = write!(sb, "[{}] {}: {}\r\n", if ok { "OK" } else { "WARN" }, label, detail);
}

fn get_system_directory() -> String {
    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) };
    if len == 0 {
        return std::env::var("SystemRoot")
            .map(|r| format!("{}\\System32", r))
            .unwrap_or_else(|_| String::from("C:\\Windows\\System32"));
    }
    if (len as usize) >= buf.len() {
        let mut big = vec![0u16; len as usize + 1];
        let len2 = unsafe { GetSystemDirectoryW(big.as_mut_ptr(), big.len() as u32) };
        if len2 > 0 && (len2 as usize) < big.len() {
            return String::from_utf16_lossy(&big[..len2 as usize]);
        }
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn read_reg_string(root: HKEY, subkey: &str, name: &str, fallback: &str) -> String {
    let Ok(key) = open_reg_key(root, subkey, KEY_READ | KEY_WOW64_64KEY, false) else { return fallback.to_string(); };
    with_wide(name, |vn, _| {
        let (mut reg_type, mut cb_data) = (0u32, 0u32);
        let rc1 = unsafe { RegQueryValueExW(key.0, vn, std::ptr::null_mut(), &mut reg_type, std::ptr::null_mut(), &mut cb_data) };
        if rc1 != 0 || cb_data == 0 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) { return fallback.to_string(); }
        let mut buf = vec![0u16; (cb_data as usize + 1) / 2];
        let mut cb2 = (buf.len() * 2) as u32;
        if unsafe { RegQueryValueExW(key.0, vn, std::ptr::null_mut(), &mut reg_type, buf.as_mut_ptr() as *mut u8, &mut cb2) } != 0 {
            return fallback.to_string();
        }
        buf.truncate(((cb2 as usize) / 2).min(buf.len()));
        while buf.last() == Some(&0) { buf.pop(); }
        String::from_utf16_lossy(&buf)
    })
}

fn read_reg_dword(root: HKEY, subkey: &str, name: &str, fallback: i32) -> i32 {
    let Ok(key) = open_reg_key(root, subkey, KEY_READ | KEY_WOW64_64KEY, false) else { return fallback; };
    with_wide(name, |vn, _| {
        let (mut reg_type, mut val, mut cb) = (0u32, 0u32, 4u32);
        let rc = unsafe { RegQueryValueExW(key.0, vn, std::ptr::null_mut(), &mut reg_type, &mut val as *mut u32 as *mut u8, &mut cb) };
        if rc != 0 || reg_type != REG_DWORD || cb < 4 { fallback } else { val as i32 }
    })
}

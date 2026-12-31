use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::model::RDP_CLSIDS;
use crate::strings::t;
use crate::win32::*;

const LOCALE_USER_DEFAULT: u32 = 0x0400;
const CO_E_NOTINITIALIZED: HRESULT = 0x8004_01F0u32 as i32;
const DISP_E_EXCEPTION: HRESULT = 0x8002_0009u32 as i32;
const E_POINTER: HRESULT = -2147467261;
const E_NOINTERFACE: HRESULT = -2147467262;

const IID_NULL: GUID = GUID { data1: 0, data2: 0, data3: 0, data4: [0; 8] };
const IID_IUNKNOWN: GUID = GUID { data1: 0x0000_0000, data2: 0, data3: 0, data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const IID_IDISPATCH: GUID = GUID { data1: 0x0002_0400, data2: 0, data3: 0, data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const IID_IMSRDP_EXTENDED_SETTINGS: GUID = GUID {
    data1: 0x302D_8188, data2: 0x0052, data3: 0x4807,
    data4: [0x80, 0x6A, 0x36, 0x2B, 0x62, 0x8F, 0x9A, 0xC5],
};

type FnAtlAxWinInit = unsafe extern "system" fn() -> i32;
type FnAtlAxAttachControl = unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> HRESULT;

static ATL_INIT_FN: AtomicUsize = AtomicUsize::new(0);
static ATL_ATTACH_FN: AtomicUsize = AtomicUsize::new(0);
static ATL_WIN_INIT_CALLED: AtomicBool = AtomicBool::new(false);

/// Compact STA-thread DISPID cache eliminating repeated `GetIDsOfNames` calls on every poll tick.
/// `owner` tracks the root RDP `IDispatch` so sub-object (`AdvancedSettings9/8`) entries are also
/// evicted cleanly in `release_rdp_host`.
struct DispidEntry { owner: usize, disp: usize, name: &'static str, dispid: i32 }

thread_local! {
    static DISPID_CACHE: RefCell<Vec<DispidEntry>> = RefCell::new(Vec::with_capacity(16));
}

#[repr(C)]
#[allow(dead_code)]
struct IDispatchVtbl {
    base: IUnknownVtbl,
    get_type_info_count: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    get_type_info: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HRESULT,
    get_ids_of_names: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *const u16, u32, u32, *mut i32) -> HRESULT,
    invoke: unsafe extern "system" fn(*mut c_void, i32, *const GUID, u32, u16, *mut DISPPARAMS, *mut VARIANT, *mut EXCEPINFO, *mut u32) -> HRESULT,
}

#[repr(C)]
#[allow(dead_code)]
struct IMsRdpExtendedSettingsVtbl {
    base: IUnknownVtbl,
    set_property: unsafe extern "system" fn(*mut c_void, BSTR, *mut VARIANT) -> HRESULT,
    get_property: unsafe extern "system" fn(*mut c_void, BSTR, *mut VARIANT) -> HRESULT,
}

/// Configuration parameters used when creating and initializing an RDP ActiveX host.
#[derive(Clone, Debug)]
pub struct RdpControlConfig {
    pub is_remote: bool,
    pub host: String,
    pub user: String,
    pub width: i32,
    pub height: i32,
    pub smart_sizing: bool,
    pub mute_audio: bool,
    pub redirect_clipboard: bool,
}

unsafe fn com_release(ptr: *mut c_void) {
    if !ptr.is_null() {
        let vtbl = &*(*(ptr as *const *const IUnknownVtbl));
        (vtbl.release)(ptr);
    }
}

struct ComPtr(*mut c_void);
impl ComPtr {
    unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> { (!ptr.is_null()).then_some(Self(ptr)) }
    fn as_ptr(&self) -> *mut c_void { self.0 }
    fn into_raw(self) -> *mut c_void { let p = self.0; std::mem::forget(self); p }
}
impl Drop for ComPtr { fn drop(&mut self) { unsafe { com_release(self.0); } } }

struct HwndGuard(HWND);
impl HwndGuard {
    fn as_hwnd(&self) -> HWND { self.0 }
    fn into_raw(self) -> HWND { let h = self.0; std::mem::forget(self); h }
}
impl Drop for HwndGuard {
    fn drop(&mut self) {
        if self.0 != 0 && unsafe { IsWindow(self.0) != 0 } { unsafe { DestroyWindow(self.0); } }
    }
}

struct VariantGuard(VARIANT);
impl VariantGuard {
    fn into_dispatch(self) -> Result<ComPtr, String> {
        let vt = self.0.vt;
        if vt == VT_DISPATCH {
            if let Some(cp) = unsafe { ComPtr::from_raw(self.0.data1 as usize as *mut c_void) } {
                std::mem::forget(self);
                return Ok(cp);
            }
        }
        Err(format!("Expected VT_DISPATCH result, got vt={}", vt))
    }
}
impl Drop for VariantGuard { fn drop(&mut self) { unsafe { let _ = VariantClear(&mut self.0); } } }

fn load_atl() -> Result<(FnAtlAxWinInit, FnAtlAxAttachControl), String> {
    let (mut p_init, mut p_attach) = (ATL_INIT_FN.load(Ordering::Acquire), ATL_ATTACH_FN.load(Ordering::Acquire));
    if p_init == 0 || p_attach == 0 {
        let hmod = with_wide("atl.dll", |dll, _| unsafe { LoadLibraryW(dll) });
        if hmod == 0 {
            return Err(format!("LoadLibraryW(atl.dll) failed: Win32 error {}", unsafe { GetLastError() }));
        }
        let raw_init = unsafe { GetProcAddress(hmod, b"AtlAxWinInit\0".as_ptr()) };
        let raw_attach = unsafe { GetProcAddress(hmod, b"AtlAxAttachControl\0".as_ptr()) };
        if raw_init.is_null() || raw_attach.is_null() {
            unsafe { FreeLibrary(hmod); }
            return Err("atl.dll missing AtlAxWinInit or AtlAxAttachControl".to_string());
        }
        (p_init, p_attach) = (raw_init as usize, raw_attach as usize);
        ATL_INIT_FN.store(p_init, Ordering::Release);
        ATL_ATTACH_FN.store(p_attach, Ordering::Release);
    }
    unsafe { Ok((std::mem::transmute(p_init), std::mem::transmute(p_attach))) }
}

unsafe fn com_query_interface(obj: *mut c_void, iid: &GUID) -> Result<ComPtr, HRESULT> {
    if obj.is_null() { return Err(E_POINTER); }
    let mut out: *mut c_void = std::ptr::null_mut();
    let vtbl = &*(*(obj as *const *const IUnknownVtbl));
    let hr = (vtbl.query_interface)(obj, iid, &mut out);
    if hr < 0 { return Err(hr); }
    ComPtr::from_raw(out).ok_or(E_NOINTERFACE)
}

unsafe fn free_excep_info(excep: &mut EXCEPINFO) {
    for bstr in [&mut excep.bstrSource, &mut excep.bstrDescription, &mut excep.bstrHelpFile] {
        if !bstr.is_null() {
            SysFreeString(*bstr);
            *bstr = std::ptr::null_mut();
        }
    }
}

unsafe fn format_com_error(context: &str, hr: HRESULT, excep: &mut EXCEPINFO) -> String {
    if hr == DISP_E_EXCEPTION && !excep.pfnDeferredFillIn.is_null() {
        let fill: unsafe extern "system" fn(*mut EXCEPINFO) -> HRESULT = std::mem::transmute(excep.pfnDeferredFillIn);
        let _ = fill(excep);
        excep.pfnDeferredFillIn = std::ptr::null_mut();
    }
    let (desc, src, scode) = (from_wide_ptr(excep.bstrDescription), from_wide_ptr(excep.bstrSource), excep.scode as u32);
    free_excep_info(excep);
    match (desc.is_empty(), src.is_empty()) {
        (false, false) => format!("{}: {} ({}, 0x{:08X})", context, desc, src, scode),
        (false, true) => format!("{}: {} (0x{:08X})", context, desc, scode),
        _ => format!("{}: HRESULT 0x{:08X}", context, hr as u32),
    }
}

fn make_variant(vt: u16, data1: u64) -> VARIANT {
    VARIANT { vt, data1, ..VARIANT::default() }
}
fn variant_bool(b: bool) -> VARIANT { make_variant(VT_BOOL, if b { (-1i16) as u16 as u64 } else { 0 }) }
fn variant_i4(n: i32) -> VARIANT { make_variant(VT_I4, (n as u32) as u64) }
fn variant_ui4(n: u32) -> VARIANT { make_variant(VT_UI4, n as u64) }
fn variant_bstr(s: &str) -> VARIANT { make_variant(VT_BSTR, bstr_from_str(s) as usize as u64) }

fn variant_to_bool(v: &VARIANT) -> Option<bool> {
    match v.vt {
        VT_BOOL | VT_I2 => Some(((v.data1 & 0xFFFF) as u16 as i16) != 0),
        VT_I4 | VT_UI4 => Some((v.data1 & 0xFFFF_FFFF) != 0),
        _ => None,
    }
}

fn variant_to_i32(v: &VARIANT) -> Option<i32> {
    match v.vt {
        VT_I4 | VT_UI4 => Some((v.data1 & 0xFFFF_FFFF) as u32 as i32),
        VT_I2 => Some(((v.data1 & 0xFFFF) as u16 as i16) as i32),
        VT_BOOL => Some(if (v.data1 & 0xFFFF) != 0 { 1 } else { 0 }),
        _ => None,
    }
}

fn variant_to_u32(v: &VARIANT) -> Option<u32> {
    match v.vt {
        VT_UI4 | VT_I4 => Some((v.data1 & 0xFFFF_FFFF) as u32),
        VT_I2 => Some((v.data1 & 0xFFFF) as u32),
        _ => None,
    }
}

unsafe fn disp_get_dispid_cached(owner: usize, disp: *mut c_void, name: &'static str) -> Result<i32, String> {
    if disp.is_null() { return Err("Null IDispatch".to_string()); }
    let key = disp as usize;
    if let Some(hit) = DISPID_CACHE.with(|c| c.borrow().iter().find(|e| e.disp == key && e.name == name).map(|e| e.dispid)) {
        return Ok(hit);
    }
    let dispid = with_wide(name, |wptr, _| {
        let (mut name_ptr, mut id) = (wptr, -1i32);
        let vtbl = &*(*(disp as *const *const IDispatchVtbl));
        let hr = (vtbl.get_ids_of_names)(disp, &IID_NULL, &mut name_ptr, 1, LOCALE_USER_DEFAULT, &mut id);
        if hr < 0 { Err(format!("GetIDsOfNames('{}') failed: HRESULT 0x{:08X}", name, hr as u32)) } else { Ok(id) }
    })?;
    DISPID_CACHE.with(|c| {
        let mut v = c.borrow_mut();
        if v.len() >= 64 { v.clear(); }
        v.push(DispidEntry { owner, disp: key, name, dispid });
    });
    Ok(dispid)
}

unsafe fn disp_invoke_raw(
    owner: usize, disp: *mut c_void, name: &'static str, flags: u16,
    args_rev: &mut [VARIANT], named_args: &mut [i32], label: &str,
) -> Result<VariantGuard, String> {
    let dispid = match disp_get_dispid_cached(owner, disp, name) {
        Ok(id) => id,
        Err(e) => {
            for a in args_rev.iter_mut() { let _ = VariantClear(a); }
            return Err(e);
        }
    };
    let mut params = DISPPARAMS {
        rgvarg: if args_rev.is_empty() { std::ptr::null_mut() } else { args_rev.as_mut_ptr() },
        rgdispidNamedArgs: if named_args.is_empty() { std::ptr::null_mut() } else { named_args.as_mut_ptr() },
        cArgs: args_rev.len() as u32,
        cNamedArgs: named_args.len() as u32,
    };
    let (mut result, mut excep, mut arg_err) = (VARIANT::default(), std::mem::zeroed::<EXCEPINFO>(), 0u32);
    let res_ptr = if flags == DISPATCH_PROPERTYPUT { std::ptr::null_mut() } else { &mut result };
    let vtbl = &*(*(disp as *const *const IDispatchVtbl));
    let hr = (vtbl.invoke)(disp, dispid, &IID_NULL, LOCALE_USER_DEFAULT, flags, &mut params, res_ptr, &mut excep, &mut arg_err);
    for a in args_rev.iter_mut() { let _ = VariantClear(a); }
    if hr < 0 {
        let _ = VariantClear(&mut result);
        return Err(format_com_error(&format!("{}('{}')", label, name), hr, &mut excep));
    }
    free_excep_info(&mut excep);
    Ok(VariantGuard(result))
}

unsafe fn disp_get_variant(owner: usize, disp: *mut c_void, name: &'static str) -> Result<VariantGuard, String> {
    disp_invoke_raw(owner, disp, name, DISPATCH_PROPERTYGET, &mut [], &mut [], "Get")
}

unsafe fn disp_put_variant(owner: usize, disp: *mut c_void, name: &'static str, val: VARIANT) -> Result<(), String> {
    let mut args = [val];
    let mut named = [DISPID_PROPERTYPUT];
    disp_invoke_raw(owner, disp, name, DISPATCH_PROPERTYPUT, &mut args, &mut named, "Put").map(|_| ())
}

unsafe fn disp_invoke_method(disp: *mut c_void, name: &'static str, args_rev: &mut [VARIANT]) -> Result<(), String> {
    disp_invoke_raw(disp as usize, disp, name, DISPATCH_METHOD, args_rev, &mut [], "Invoke").map(|_| ())
}

unsafe fn get_advanced_settings_dispatch(disp: *mut c_void) -> Result<ComPtr, String> {
    let owner = disp as usize;
    disp_get_variant(owner, disp, "AdvancedSettings9")
        .or_else(|e9| disp_get_variant(owner, disp, "AdvancedSettings8").map_err(|_| e9))
        .and_then(VariantGuard::into_dispatch)
}

fn disp_get_i32(disp: usize, name: &'static str) -> i32 {
    if disp == 0 { return 0; }
    unsafe { disp_get_variant(disp, disp as *mut c_void, name).ok().and_then(|v| variant_to_i32(&v.0)).unwrap_or(0) }
}

fn disp_get_str(disp: usize, name: &'static str) -> String {
    if disp == 0 { return String::new(); }
    unsafe {
        match disp_get_variant(disp, disp as *mut c_void, name) {
            Ok(v) if v.0.vt == VT_BSTR => from_wide_ptr(v.0.data1 as usize as *const u16),
            _ => String::new(),
        }
    }
}

fn adv_get_var(disp: usize, name: &'static str) -> Option<VariantGuard> {
    if disp == 0 { return None; }
    unsafe {
        let adv = get_advanced_settings_dispatch(disp as *mut c_void).ok()?;
        disp_get_variant(disp, adv.as_ptr(), name).ok()
    }
}

unsafe fn with_ext_settings<T>(
    obj: *mut c_void,
    f: impl FnOnce(*mut c_void, &IMsRdpExtendedSettingsVtbl, BSTR) -> T,
) -> Result<T, HRESULT> {
    let ext = com_query_interface(obj, &IID_IMSRDP_EXTENDED_SETTINGS)?;
    let bstr_name = bstr_from_str("ConnectToChildSession");
    let vtbl = &*(*(ext.as_ptr() as *const *const IMsRdpExtendedSettingsVtbl));
    let res = f(ext.as_ptr(), vtbl, bstr_name);
    SysFreeString(bstr_name);
    Ok(res)
}

unsafe fn set_child_session_ext_prop(obj: *mut c_void, enabled: bool) -> Result<(), String> {
    let hr = with_ext_settings(obj, |ptr, vtbl, name| {
        let mut val = variant_bool(enabled);
        let hr = (vtbl.set_property)(ptr, name, &mut val);
        let _ = VariantClear(&mut val);
        hr
    }).map_err(|hr| format!("IMsRdpExtendedSettings unavailable (0x{:08X}).", hr as u32))?;
    if hr < 0 {
        return Err(format!("IMsRdpExtendedSettings::SetProperty('ConnectToChildSession') failed: HRESULT 0x{:08X}", hr as u32));
    }
    Ok(())
}

unsafe fn try_create_host_for_clsid(
    parent_hwnd: HWND,
    cw: i32,
    ch: i32,
    hinst: HINSTANCE,
    clsid_str: &str,
    atl_attach: FnAtlAxAttachControl,
) -> Result<(HwndGuard, ComPtr, ComPtr), String> {
    let mut clsid = IID_NULL;
    let hr_clsid = with_wide(clsid_str, |w, _| CLSIDFromString(w, &mut clsid));
    if hr_clsid < 0 {
        return Err(format!("CLSIDFromString({}) failed: 0x{:08X}", clsid_str, hr_clsid as u32));
    }
    let mut raw_unk: *mut c_void = std::ptr::null_mut();
    let mut hr_co = CoCreateInstance(&clsid, std::ptr::null_mut(), CLSCTX_ALL, &IID_IUNKNOWN, &mut raw_unk);
    if hr_co == CO_E_NOTINITIALIZED {
        let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
        hr_co = CoCreateInstance(&clsid, std::ptr::null_mut(), CLSCTX_ALL, &IID_IUNKNOWN, &mut raw_unk);
    }
    if hr_co < 0 {
        return Err(format!("CoCreateInstance({}) failed: 0x{:08X}", clsid_str, hr_co as u32));
    }
    let unk = ComPtr::from_raw(raw_unk)
        .ok_or_else(|| format!("CoCreateInstance({}) returned null pointer", clsid_str))?;

    let hwnd = with_wide("STATIC", |static_cls, _| {
        with_wide("", |empty, _| {
            CreateWindowExW(
                0, static_cls, empty,
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0, 0, cw, ch, parent_hwnd, 0, hinst, std::ptr::null_mut(),
            )
        })
    });
    if hwnd == 0 {
        return Err(format!("CreateWindowExW failed: Win32 error {}", GetLastError()));
    }
    let host_guard = HwndGuard(hwnd);

    let mut raw_cont: *mut c_void = std::ptr::null_mut();
    let hr_attach = atl_attach(unk.as_ptr(), host_guard.as_hwnd(), &mut raw_cont);
    if hr_attach < 0 {
        return Err(format!("AtlAxAttachControl({}) failed: 0x{:08X}", clsid_str, hr_attach as u32));
    }
    let cont_unk = ComPtr::from_raw(raw_cont)
        .ok_or_else(|| format!("AtlAxAttachControl({}) returned null container (0x{:08X})", clsid_str, hr_attach as u32))?;
    let disp = com_query_interface(unk.as_ptr(), &IID_IDISPATCH)
        .map_err(|hr| format!("QueryInterface(IDispatch, {}) failed: 0x{:08X}", clsid_str, hr as u32))?;
    Ok((host_guard, disp, cont_unk))
}

/// Creates a child host HWND inside `parent_hwnd`, instantiates and attaches an RDP ActiveX
/// control from `RDP_CLSIDS`, configures Child Session / Remote and AdvancedSettings9 properties,
/// and returns `(host_hwnd, disp_ptr, container_unk_ptr)`.
pub fn create_and_configure_host(
    parent_hwnd: HWND,
    cfg: &RdpControlConfig,
    preferred_clsid_idx: &mut usize,
) -> Result<(HWND, usize, usize), String> {
    if parent_hwnd == 0 || unsafe { IsWindow(parent_hwnd) == 0 } {
        return Err("Invalid parent window handle".to_string());
    }
    let (atl_ax_win_init, atl_ax_attach_control) = load_atl()?;
    if !ATL_WIN_INIT_CALLED.load(Ordering::Acquire) {
        if unsafe { atl_ax_win_init() } == 0 {
            return Err(format!("AtlAxWinInit failed: Win32 error {}", unsafe { GetLastError() }));
        }
        ATL_WIN_INIT_CALLED.store(true, Ordering::Release);
    }

    let mut rc = RECT::default();
    unsafe { GetClientRect(parent_hwnd, &mut rc); }
    let (cw, ch) = ((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1));
    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };

    let start_idx = (*preferred_clsid_idx) % RDP_CLSIDS.len();
    let mut last_err = String::new();
    let mut created = None;
    for attempt in 0..RDP_CLSIDS.len() {
        let clsid_idx = (start_idx + attempt) % RDP_CLSIDS.len();
        match unsafe { try_create_host_for_clsid(parent_hwnd, cw, ch, hinst, RDP_CLSIDS[clsid_idx], atl_ax_attach_control) } {
            Ok(res) => {
                *preferred_clsid_idx = clsid_idx;
                created = Some(res);
                break;
            }
            Err(e) => last_err = e,
        }
    }
    let Some((host_guard, disp, cont_unk)) = created else {
        return Err(format!("{}{}", t("创建远程桌面控件失败: ", "Failed to create RDP ActiveX: "), last_err));
    };

    let (host_raw, disp_raw, cont_raw) = (host_guard.into_raw(), disp.into_raw() as usize, cont_unk.into_raw() as usize);
    unsafe {
        SetWindowPos(host_raw, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        if let Err(e) = configure_rdp_properties(disp_raw as *mut c_void, cfg) {
            release_rdp_host(host_raw, disp_raw, cont_raw, true);
            return Err(e);
        }
    }
    Ok((host_raw, disp_raw, cont_raw))
}

/// Parses `host`, `host:port`, `[ipv6]`, or `[ipv6]:port` (Tailscale IPv4, MagicDNS, IPv6).
/// Bare IPv6 (`fd7a::1`) is never split. Rejects empty host, port 0, `>65535`, or non-digits (like `+3390`).
pub fn parse_host_port(raw: &str) -> (String, Option<u32>) {
    let s = raw.trim();
    if s.is_empty() { return (String::new(), None); }
    if let Some(rest) = s.strip_prefix('[') {
        let Some(end) = rest.find(']') else { return (s.to_string(), None); };
        let host = rest[..end].trim();
        let after = rest[end + 1..].trim();
        if host.is_empty() { return (String::new(), None); }
        if after.is_empty() { return (host.to_string(), None); }
        if let Some(port_str) = after.strip_prefix(':') {
            if let Some(p) = parse_valid_port(port_str.trim()) { return (host.to_string(), Some(p)); }
        }
        return (s.to_string(), None);
    }
    if s.find(':') == s.rfind(':') {
        if let Some((h, p_str)) = s.split_once(':') {
            let h = h.trim();
            if h.is_empty() { return (String::new(), None); }
            if let Some(p) = parse_valid_port(p_str.trim()) { return (h.to_string(), Some(p)); }
        }
    }
    (s.to_string(), None)
}

#[inline]
fn parse_valid_port(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let p = s.parse::<u32>().ok()?;
    (1..=65535).contains(&p).then_some(p)
}

/// Maps Windows RDP disconnect / extended reason codes to clear localized messages.
pub fn describe_disconnect_reason(code: i32) -> &'static str {
    match code {
        0 => t("会话已断开。", "Session disconnected."),
        1 | 11 => t("用户或控制端主动断开了连接。", "Disconnected by user or client."),
        2 | 12 => t("远程会话已注销。", "Remote session logged off."),
        3 => t("由于空闲超时，会话已断开。", "Disconnected due to idle timeout."),
        4 => t("登录超时，请重试。", "Logon timed out. Please retry."),
        5 => t("该会话被新的连接接管。", "Session was replaced by another connection."),
        260 => t("无法解析目标主机名或 Tailscale DNS。", "DNS name lookup failed."),
        516 => t("无法连接到目标端口（请检查防火墙、Tailscale 连通性或家庭版未开启 RDP）。", "Connection failed (check firewall, Tailscale, or Windows Home edition)."),
        768 | 2055 => t("凭据验证失败或账号无远程桌面权限。", "Authentication failed or account lacks RDP access."),
        1028 | 2308 => t("网络连接已中断（Socket 断开）。", "Network connection lost."),
        1796 => t("连接超时，目标主机无响应。", "Connection timed out."),
        2825 => t("目标主机要求网络级别身份验证 (NLA)。", "Remote computer requires Network Level Authentication (NLA)."),
        3078 => t("加密/解密错误，请检查安全设置。", "Decryption error occurred."),
        _ => t("远程连接异常断开。", "Remote session disconnected unexpectedly."),
    }
}

/// Returns true when an unexpected disconnect code should NOT trigger auto-reconnect.
pub fn is_terminal_disconnect_reason(code: i32) -> bool {
    matches!(code, 1 | 2 | 5 | 11 | 12 | 260 | 768 | 2055 | 2825 | 3078)
}

/// Returns true when the disconnect reason warrants an actionable modal dialog instead of a toast.
pub fn is_error_disconnect_reason(code: i32) -> bool {
    matches!(code, 260 | 516 | 768 | 1796 | 2055 | 2825 | 3078)
}

unsafe fn configure_rdp_properties(disp: *mut c_void, cfg: &RdpControlConfig) -> Result<(), String> {
    let owner = disp as usize;
    let mut remote_port: Option<u32> = None;
    if !cfg.is_remote {
        set_child_session_ext_prop(disp, true)?;
        disp_put_variant(owner, disp, "Server", variant_bstr("localhost"))?;
        let local_user = current_username();
        if !local_user.is_empty() {
            disp_put_variant(owner, disp, "UserName", variant_bstr(&local_user))?;
        }
    } else {
        let (server, port) = parse_host_port(&cfg.host);
        remote_port = port;
        disp_put_variant(owner, disp, "Server", variant_bstr(&server))?;
        if !cfg.user.is_empty() {
            disp_put_variant(owner, disp, "UserName", variant_bstr(&cfg.user))?;
        }
    }
    for (name, val) in [("DesktopWidth", variant_i4(cfg.width)), ("DesktopHeight", variant_i4(cfg.height)), ("ColorDepth", variant_i4(32))] {
        disp_put_variant(owner, disp, name, val)?;
    }
    let adv = get_advanced_settings_dispatch(disp)?;
    if let Some(p) = remote_port {
        disp_put_variant(owner, adv.as_ptr(), "RDPPort", variant_i4(p as i32))?;
    }
    for (name, val) in [
        ("SmartSizing", variant_bool(cfg.smart_sizing)), ("DisplayConnectionBar", variant_bool(false)),
        ("GrabFocusOnConnect", variant_bool(false)), ("RedirectClipboard", variant_bool(cfg.redirect_clipboard)),
        ("EnableCredSspSupport", variant_bool(true)), ("AudioRedirectionMode", variant_ui4(if cfg.mute_audio { 2 } else { 0 })),
    ] {
        disp_put_variant(owner, adv.as_ptr(), name, val)?;
    }
    Ok(())
}

/// Calls `Connect()` on the RDP COM `IDispatch`.
pub fn rdp_connect(disp: usize) -> Result<(), String> {
    if disp == 0 { return Err("Null RDP IDispatch".to_string()); }
    unsafe { disp_invoke_method(disp as *mut c_void, "Connect", &mut []) }
}

/// Calls `Disconnect()` on the RDP COM `IDispatch` if currently connected/connecting.
pub fn rdp_disconnect(disp: usize) {
    if disp != 0 && rdp_get_connected(disp) != 0 {
        unsafe { let _ = disp_invoke_method(disp as *mut c_void, "Disconnect", &mut []); }
    }
}

/// Reads `Connected` state (`0` = disconnected, `1` = connected, `2` = connecting).
pub fn rdp_get_connected(disp: usize) -> i16 { disp_get_i32(disp, "Connected") as i16 }

/// Reads `ExtendedDisconnectReason` (`0` on normal/unknown).
pub fn rdp_get_ext_reason(disp: usize) -> i32 { disp_get_i32(disp, "ExtendedDisconnectReason") }

/// Reads `ConnectToChildSession` via `IMsRdpExtendedSettings::GetProperty`.
pub fn rdp_get_child_session_prop(disp: usize) -> Option<bool> {
    if disp == 0 { return None; }
    unsafe {
        let (hr, guard) = with_ext_settings(disp as *mut c_void, |ptr, vtbl, name| {
            let mut out = VARIANT::default();
            ((vtbl.get_property)(ptr, name, &mut out), VariantGuard(out))
        }).ok()?;
        (hr >= 0).then(|| variant_to_bool(&guard.0)).flatten()
    }
}

/// Reads `Server` property from the RDP COM `IDispatch`.
pub fn rdp_get_server(disp: usize) -> String { disp_get_str(disp, "Server") }

/// Reads `UserName` property from the RDP COM `IDispatch`.
pub fn rdp_get_user(disp: usize) -> String { disp_get_str(disp, "UserName") }

/// Reads `(DesktopWidth, DesktopHeight)` from the RDP COM `IDispatch`.
pub fn rdp_get_desktop_size(disp: usize) -> (i32, i32) {
    (disp_get_i32(disp, "DesktopWidth"), disp_get_i32(disp, "DesktopHeight"))
}

/// Reads `AdvancedSettings9.AudioRedirectionMode`.
pub fn rdp_get_audio_mode(disp: usize) -> Option<u32> {
    adv_get_var(disp, "AudioRedirectionMode").and_then(|v| variant_to_u32(&v.0))
}

/// Reads `AdvancedSettings9.RedirectClipboard`.
pub fn rdp_get_redirect_clipboard(disp: usize) -> Option<bool> {
    adv_get_var(disp, "RedirectClipboard").and_then(|v| variant_to_bool(&v.0))
}

/// Updates `AdvancedSettings9.SmartSizing` dynamically.
pub fn rdp_set_smart_sizing(disp: usize, enabled: bool) {
    if disp == 0 { return; }
    unsafe {
        if let Ok(adv) = get_advanced_settings_dispatch(disp as *mut c_void) {
            let _ = disp_put_variant(disp, adv.as_ptr(), "SmartSizing", variant_bool(enabled));
        }
    }
}

/// Calls `UpdateSessionDisplaySettings(w, h, w, h, 0, 100, 100)` for live resolution switching.
pub fn rdp_update_display_settings(disp: usize, w: i32, h: i32) -> Result<(), String> {
    if disp == 0 { return Err("Null RDP IDispatch".to_string()); }
    if w <= 0 || h <= 0 { return Err("Invalid display size".to_string()); }
    let mut args_rev = [
        variant_ui4(100), variant_ui4(100), variant_ui4(0),
        variant_ui4(h as u32), variant_ui4(w as u32), variant_ui4(h as u32), variant_ui4(w as u32),
    ];
    unsafe { disp_invoke_method(disp as *mut c_void, "UpdateSessionDisplaySettings", &mut args_rev) }
}

/// Calls `SendRemoteAction(action_id)` (e.g., 3 = Start Menu, 4 = App Switcher, 5 = Action Center).
pub fn rdp_send_remote_action(disp: usize, action_id: i32) -> Result<(), String> {
    if disp == 0 { return Err("Null RDP IDispatch".to_string()); }
    let mut args_rev = [variant_i4(action_id)];
    unsafe { disp_invoke_method(disp as *mut c_void, "SendRemoteAction", &mut args_rev) }
}

/// Cleanly tears down the ActiveX host window and releases retained COM pointers.
pub fn release_rdp_host(host_hwnd: HWND, disp: usize, cont_unk: usize, destroy_hwnd: bool) {
    if disp != 0 {
        DISPID_CACHE.with(|c| c.borrow_mut().retain(|e| e.owner != disp && e.disp != disp));
    }
    unsafe {
        if destroy_hwnd && host_hwnd != 0 && IsWindow(host_hwnd) != 0 {
            DestroyWindow(host_hwnd);
        }
        com_release(disp as *mut c_void);
        com_release(cont_unk as *mut c_void);
    }
}

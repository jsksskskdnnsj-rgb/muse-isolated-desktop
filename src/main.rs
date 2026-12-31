#![windows_subsystem = "windows"]

mod com_rdp;
mod commands;
mod d2d;
mod dialogs;
mod ini_store;
mod main_window;
mod model;
mod new_page;
mod popovers;
mod strings;
mod system_state;
mod tab_strip;
mod theme;
mod ui_widgets;
mod win32;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use main_window::{LaunchOptions, create_main_window, run_message_loop, with_state};
use win32::{
    BITMAPINFO, BITMAPINFOHEADER, COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    DIB_RGB_COLORS, DispatchMessageW, EnableWindow, GetClientRect, GetUserDefaultUILanguage,
    GetWindowLongPtrW, IsWindowEnabled, MSG, PW_RENDERFULLCONTENT, PeekMessageW, PrintWindow,
    RECT, SC_CLOSE, SW_HIDE, SW_SHOW, SendMessageW, ShowWindow, TranslateMessage, WM_CLOSE,
    WM_SYSCOMMAND, current_exe_dir, current_username, msg_box, set_dpi_awareness_per_monitor_v2,
};

fn main() {
    set_dpi_awareness_per_monitor_v2();
    let sys_en = unsafe { (GetUserDefaultUILanguage() & 0x03FF) != 0x0004 };
    strings::init_system_language(sys_en);
    let co_ok = unsafe { CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED) } >= 0;
    let args: Vec<String> = std::env::args().collect();
    let exit_code = dispatch_args(&args);
    d2d::release_factories();
    system_state::release_cached_taskbar_list();
    if co_ok { unsafe { CoUninitialize(); } }
    if exit_code != 0 {
        std::process::exit(exit_code);
    }
}

fn dispatch_args(args: &[String]) -> i32 {
    let cli = if args.len() > 1 { &args[1..] } else { &[] };
    let has = |f: &str| cli.iter().any(|a| a.eq_ignore_ascii_case(f));
    let idx = |f: &str| cli.iter().position(|a| a.eq_ignore_ascii_case(f));
    let val = |f: &str| idx(f)
        .and_then(|i| cli.get(i + 1))
        .filter(|v| !v.is_empty() && !v.starts_with('-'))
        .cloned();

    if has("--enable-child-session") { return run_admin_action(true); }
    if has("--disable-child-session") { return run_admin_action(false); }
    if idx("--self-test").is_some() { return run_self_test(val("--self-test").as_deref()); }
    if idx("--preview-dir").is_some() { return run_preview_capture(val("--preview-dir").as_deref().unwrap_or(".")); }

    let opts = LaunchOptions {
        profile_name: val("--profile").unwrap_or_else(|| "default".into()),
        cli_host: val("--host"),
        cli_user: val("--user"),
        cli_res: val("--res").and_then(|v| v.parse().ok()),
        auto_connect: has("--autoconnect"),
        start_mini: has("--mini"),
        ..LaunchOptions::default()
    };
    if create_main_window(opts) == 0 { return 1; }
    run_message_loop();
    0
}

fn run_admin_action(enable: bool) -> i32 {
    if !system_state::is_administrator() {
        msg_box(0, strings::t("需要管理员权限。", "Administrator privileges required."), "PipDesktop", win32::MB_OK | win32::MB_ICONWARNING);
        return 5;
    }
    let err = if enable { system_state::enable_child_session_and_service() } else { system_state::disable_child_session() };
    if err != 0 { msg_box(0, &format!("Win32 Error {}", err), "PipDesktop", win32::MB_OK | win32::MB_ICONERROR); }
    err
}

fn pump_events(ms: u64) {
    let start = Instant::now();
    let mut msg = MSG::default();
    while (start.elapsed().as_millis() as u64) < ms {
        unsafe {
            while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(12));
    }
}

struct IniRestoreGuard {
    path: PathBuf,
    orig: Option<Vec<u8>>,
}
impl IniRestoreGuard {
    fn backup_and_clear(path: PathBuf) -> Result<Self, String> {
        let orig = match fs::read(&path) {
            Ok(b) => Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("Failed reading existing PipDesktop.ini: {e}")),
        };
        let _ = fs::remove_file(&path);
        Ok(Self { path, orig })
    }
}
impl Drop for IniRestoreGuard {
    fn drop(&mut self) {
        match &self.orig {
            Some(bytes) => { let _ = fs::write(&self.path, bytes); }
            None => { let _ = fs::remove_file(&self.path); }
        }
    }
}

fn rdp_cfg(is_remote: bool, host: &str, user: &str, width: i32, height: i32) -> com_rdp::RdpControlConfig {
    com_rdp::RdpControlConfig {
        is_remote, host: host.into(), user: user.into(), width, height,
        smart_sizing: true, mute_audio: true, redirect_clipboard: true,
    }
}

fn run_self_test(log_path: Option<&str>) -> i32 {
    let ini_path = current_exe_dir().join("PipDesktop.ini");
    let write_log = |s: &str| { if let Some(lp) = log_path { let _ = fs::write(lp, s); } };
    let Ok(_ini_guard) = IniRestoreGuard::backup_and_clear(ini_path.clone()) else {
        write_log("SELF_TEST_RS_FAIL: failed reading existing PipDesktop.ini");
        return 1;
    };

    let opts = LaunchOptions { profile_name: "selftest".into(), skip_tray_and_hotkey: true, headless_test: true, ..Default::default() };
    let hwnd = create_main_window(opts);
    if hwnd == 0 {
        write_log("SELF_TEST_RS_FAIL: create_main_window returned 0");
        return 1;
    }
    pump_events(60);
    let (idle_ws, idle_priv, _, _, _) = sample_self_process_metrics();

    struct Snap {
        start_new: bool, default_light: bool, theme_toggle: bool, tray_hide: bool, tray_pop: bool, tray_restore: bool,
        child_sess: Option<bool>, child_user: String, w1: i32, h1: i32, audio: Option<u32>, clip: Option<bool>,
        locked: bool, ghost: bool, mini_no_cap: bool, no_cap_ever: bool, zero_nc_inset: bool, zero_win7_blue: bool,
        keep_hwnd: bool, two_tabs: bool, r_srv: String, r_usr: String,
    }

    let report = with_state(hwnd, |st| {
        let start_new = st.active_tab_id != 0 && st.tabs.len() == 1 && st.tabs[0].is_new_page;
        let default_light = !theme::is_dark();
        st.set_dark_theme(true);
        let dark_on = theme::is_dark();
        st.set_dark_theme(false);
        let theme_toggle = dark_on && !theme::is_dark();

        st.minimize_to_tray();
        let tray_hide = st.hidden_in_tray;
        st.show_tray_popover();
        let pop_hwnd = st.tray_pop_hwnd;
        let pop_px = st.tray_pop_surf.has_rendered_pixels();
        let pos0 = st.tray_pop_pos;
        st.tray_pop_hover = Some(7);
        st.paint_tray_popover();
        let pos1 = st.tray_pop_pos;
        let hit_ok = popovers::hit_tray_pop(140, 240) == Some(7) && popovers::hit_tray_pop(240, 32) == Some(0);
        st.restore_from_tray_or_back();
        let pop_hidden_after = pop_hwnd != 0 && unsafe { win32::IsWindowVisible(pop_hwnd) == 0 };
        let tray_pop = pop_hwnd != 0 && pop_px && pos0.x == pos1.x && pos0.y == pos1.y && hit_ok && pop_hidden_after;
        let tray_restore = !st.hidden_in_tray;

        // Child Session ActiveX setup on Tab 1
        st.tabs[0].is_new_page = false;
        st.tabs[0].is_remote_mode = false;
        st.tabs[0].res_index = 3;
        let mut cidx = st.cached_clsid_idx;
        let r1 = com_rdp::create_and_configure_host(st.tabs[0].container_hwnd, &rdp_cfg(false, "", "", 1920, 1080), &mut cidx);
        st.cached_clsid_idx = cidx;
        let (child_sess, child_user, w1, h1, audio, clip, locked) = match r1 {
            Ok((hh, disp, cu)) => {
                (st.tabs[0].host_hwnd, st.tabs[0].rdp_dispatch, st.tabs[0].atl_container) = (hh, disp, cu);
                let (dw, dh) = com_rdp::rdp_get_desktop_size(disp);
                unsafe { EnableWindow(hh, 0); }
                let locked = unsafe { IsWindowEnabled(hh) == 0 };
                unsafe { EnableWindow(hh, 1); }
                (com_rdp::rdp_get_child_session_prop(disp), com_rdp::rdp_get_user(disp), dw, dh, com_rdp::rdp_get_audio_mode(disp), com_rdp::rdp_get_redirect_clipboard(disp), locked)
            }
            Err(_) => (None, String::new(), 0, 0, None, None, false),
        };

        // Ghost & Borderless Mini without HWND recreation + verify WS_CAPTION | WS_SYSMENU are NEVER set (even under real WS_EX_LAYERED & WM_NCUAHDRAW*)
        let h_before = st.hwnd;
        let has_cap_or_sys = || (unsafe { GetWindowLongPtrW(h_before, win32::GWL_STYLE) } as u32 & (win32::WS_CAPTION | win32::WS_SYSMENU)) != 0;
        let check_nc_zero = || unsafe {
            let (mut wr, mut cr) = (RECT::default(), RECT::default());
            let mut pt = win32::POINT::default();
            win32::GetWindowRect(h_before, &mut wr);
            GetClientRect(h_before, &mut cr);
            win32::ClientToScreen(h_before, &mut pt);
            (wr.right - wr.left) == (cr.right - cr.left)
                && (wr.bottom - wr.top) == (cr.bottom - cr.top)
                && pt.x == wr.left && pt.y == wr.top
        };
        let c0 = !has_cap_or_sys();
        let zero_nc_0 = check_nc_zero();
        let blue_0 = check_no_win7_blue_top_strip(h_before);
        // Exercise real WS_EX_LAYERED + NC torture messages (bypassing headless_test early-return)
        unsafe {
            let ex = GetWindowLongPtrW(h_before, win32::GWL_EXSTYLE);
            win32::SetWindowLongPtrW(h_before, win32::GWL_EXSTYLE, ex | (win32::WS_EX_LAYERED as isize));
            win32::SetLayeredWindowAttributes(h_before, 0, 178, win32::LWA_ALPHA);
            theme::apply_backdrop(h_before);
            // Attempt injecting WS_CAPTION to confirm WM_STYLECHANGING strips it
            let cur = GetWindowLongPtrW(h_before, win32::GWL_STYLE);
            win32::SetWindowLongPtrW(h_before, win32::GWL_STYLE, cur | (win32::WS_CAPTION as isize));
            SendMessageW(h_before, win32::WM_NCUAHDRAWCAPTION, 0, 0);
            SendMessageW(h_before, win32::WM_NCUAHDRAWFRAME, 0, 0);
            SendMessageW(h_before, win32::WM_NCACTIVATE, 0, 0);
            SendMessageW(h_before, win32::WM_NCACTIVATE, 1, 0);
            win32::RedrawWindow(h_before, std::ptr::null(), 0, 0x0501);
        }
        let c1 = !has_cap_or_sys();
        let zero_nc_1 = check_nc_zero();
        let blue_1 = check_no_win7_blue_top_strip(h_before);
        unsafe {
            let ex = GetWindowLongPtrW(h_before, win32::GWL_EXSTYLE);
            win32::SetWindowLongPtrW(h_before, win32::GWL_EXSTYLE, ex & !(win32::WS_EX_LAYERED as isize));
            theme::apply_backdrop(h_before);
        }
        st.apply_ghost_mode(true);
        let ghost = (unsafe { GetWindowLongPtrW(h_before, win32::GWL_EXSTYLE) } as u32 & win32::WS_EX_TRANSPARENT) != 0;
        let c2 = !has_cap_or_sys();
        st.apply_ghost_mode(false);
        st.toggle_mini_mode(true);
        let mini_no_cap = !has_cap_or_sys();
        st.toggle_mini_mode(false);
        let c3 = !has_cap_or_sys();
        let no_cap_ever = c0 && c1 && c2 && mini_no_cap && c3;
        let zero_nc_inset = zero_nc_0 && zero_nc_1;
        let zero_win7_blue = blue_0 && blue_1;

        // Tab 2 Remote RDP host
        let t2_id = st.open_new_page_tab();
        let mut t2_cont = 0;
        if let Some(t2) = st.tabs.iter_mut().find(|t| t.id == t2_id) {
            t2.is_new_page = false;
            t2.is_remote_mode = true;
            t2.remote_host = "192.168.1.50".into();
            t2.remote_user = "vmuser".into();
            t2.res_index = 0;
            t2_cont = t2.container_hwnd;
        }
        let (r_srv, r_usr) = match com_rdp::create_and_configure_host(t2_cont, &rdp_cfg(true, "192.168.1.50", "vmuser", 1280, 800), &mut cidx) {
            Ok((hh, disp, cu)) => {
                if let Some(t2) = st.tabs.iter_mut().find(|t| t.id == t2_id) {
                    (t2.host_hwnd, t2.rdp_dispatch, t2.atl_container) = (hh, disp, cu);
                }
                (com_rdp::rdp_get_server(disp), com_rdp::rdp_get_user(disp))
            }
            Err(_) => (String::new(), String::new()),
        };

        Snap {
            start_new, default_light, theme_toggle, tray_hide, tray_pop, tray_restore, child_sess, child_user, w1, h1,
            audio, clip, locked, ghost, mini_no_cap, no_cap_ever, zero_nc_inset, zero_win7_blue,
            keep_hwnd: st.hwnd == h_before, two_tabs: st.tabs.len() == 2, r_srv, r_usr,
        }
    });

    let Some(r) = report else {
        write_log("SELF_TEST_RS_FAIL: window state unavailable");
        return 1;
    };
    let (tab2_ws, tab2_priv, _, _, _) = sample_self_process_metrics();

    // 1st SC_CLOSE resets to single NewPage; 2nd SC_CLOSE exits cleanly
    let t_close = Instant::now();
    unsafe { SendMessageW(hwnd, WM_SYSCOMMAND, SC_CLOSE, 0); }
    let close_ms = t_close.elapsed().as_millis();
    let (closed_to_new, ini_saved, diag_ok, sid_str) = with_state(hwnd, |st| {
        st.save_config();
        let diag = system_state::build_diagnostic_report();
        let sid = system_state::get_child_session_id()
            .map(|s| format!("{}/{}", s, system_state::get_session_connect_state(s).map(|v| v.to_string()).unwrap_or_else(|| "none".into())))
            .unwrap_or_else(|| "none/none".into());
        (st.tabs.len() == 1 && st.tabs[0].is_new_page, ini_path.exists(), diag.contains("PipDesktop") && diag.contains("LimitBlankPasswordUse"), sid)
    }).unwrap_or((false, false, false, "err".into()));

    let t_exit = Instant::now();
    unsafe { SendMessageW(hwnd, WM_SYSCOMMAND, SC_CLOSE, 0); }
    let exit_ms = t_exit.elapsed().as_millis();
    pump_events(30);
    drop(_ini_guard);

    let (d2d_ok, dwrite_ok) = d2d::probe_available();
    let d2d_w = d2d::measure_text_dip("PipDesktop 1440×900", d2d::TextStyle::UI_13_MED);
    let mut test_surf = d2d::D2dSurface::new();
    let mut d2d_px = false;
    if d2d_ok && test_surf.begin(160, 48, 96, false) {
        test_surf.clear(theme::Rgba::rgb(247, 247, 248));
        test_surf.fill_rounded_rect(8.0, 8.0, 144.0, 32.0, 8.0, theme::Rgba::rgb(24, 24, 27));
        test_surf.draw_text("D2D OK", d2d::TextStyle::UI_13_MED, 8.0, 8.0, 144.0, 32.0, theme::Rgba::rgb(255, 255, 255), d2d::AlignH::Center, d2d::AlignV::Center);
        test_surf.end_and_blit(0, 0, 0);
        d2d_px = test_surf.has_rendered_pixels();
        test_surf.release_resources();
    }

    let port_parse = com_rdp::parse_host_port("100.88.12.34:13389") == ("100.88.12.34".into(), Some(13389))
        && com_rdp::parse_host_port("[fd7a::1]:3390") == ("fd7a::1".into(), Some(3390))
        && com_rdp::parse_host_port("fd7a::1") == ("fd7a::1".into(), None)
        && com_rdp::parse_host_port("office-pc.tailnet.ts.net") == ("office-pc.tailnet.ts.net".into(), None)
        && com_rdp::parse_host_port("100.1.2.3:+3390").1.is_none()
        && com_rdp::parse_host_port("[]") == (String::new(), None)
        && com_rdp::parse_host_port("[]:3390") == (String::new(), None)
        && com_rdp::parse_host_port(":3390") == (String::new(), None)
        && com_rdp::parse_host_port("host: 3390") == ("host".into(), Some(3390))
        && com_rdp::parse_host_port("host:99999").1.is_none();
    let (tab_bounds_safe, tab_overflow_ok, narrow_session_ok, tab_ctx_ok) = {
        let mut ts = tab_strip::TabStrip::new();
        let many: Vec<tab_strip::TabEntry> = (1..=10).map(|i| tab_strip::TabEntry {
            id: i, title: format!("Tab-{i}"), is_new_page: i == 1, connected_state: 1,
            connecting_requested: false, lock_input: false,
        }).collect();
        ts.sync_tabs(many.clone(), 5, 360, false);
        let (r360, rx360) = ts.debug_max_tab_right_and_rx();
        ts.sync_tabs(many.clone(), 5, 480, false);
        let (r480, rx480) = ts.debug_max_tab_right_and_rx();
        let (ov480, _) = ts.debug_has_overflow_and_compact();
        ts.sync_tabs(many.clone(), 5, 600, true);
        let (r600, rx600) = ts.debug_max_tab_right_and_rx();
        let (_, compact600) = ts.debug_has_overflow_and_compact();
        ts.sync_tabs(many, 5, 1180, true);
        let (r1180, rx1180) = ts.debug_max_tab_right_and_rx();
        let ctx_ok = ts.debug_first_tab_center().is_some_and(|(id, cx, cy)| {
            ts.on_click_up(cx, cy, true, false) == tab_strip::TitlebarAction::TabContextMenu(id)
        });
        (
            r360 <= rx360 + 0.5 && r480 <= rx480 + 0.5 && r600 <= rx600 + 0.5 && r1180 <= rx1180 + 0.5,
            ov480 && r480 <= rx480 + 0.5,
            compact600 && r600 <= rx600 + 0.5,
            ctx_ok,
        )
    };
    let pure_d2d_icon = {
        let ic = theme::IconCache::new();
        ic.window_icon != 0 && ic.tray_icons.iter().all(|&h| h != 0)
    };
    let manifest_ok = unsafe {
        win32::FindResourceW(win32::GetModuleHandleW(std::ptr::null()), 1 as *const u16, 24 as *const u16) != 0
    };
    let zero_gdiplus = win32::with_wide("gdiplus.dll", |w, _| unsafe { win32::GetModuleHandleW(w) }) == 0;
    let reason_ok = !com_rdp::describe_disconnect_reason(2055).is_empty() && com_rdp::is_terminal_disconnect_reason(2055);

    let expected_user = current_username();
    let ok = d2d_ok && dwrite_ok && d2d_w > 50.0 && d2d_px
        && port_parse && tab_bounds_safe && tab_overflow_ok && narrow_session_ok && tab_ctx_ok
        && pure_d2d_icon && zero_gdiplus && reason_ok && manifest_ok
        && r.start_new && r.default_light && r.theme_toggle && r.tray_hide && r.tray_pop && r.tray_restore
        && r.child_sess == Some(true) && r.child_user == expected_user && r.w1 == 1920 && r.h1 == 1080 && r.audio == Some(2)
        && r.clip == Some(true) && r.locked && r.ghost && r.mini_no_cap && r.no_cap_ever
        && r.zero_nc_inset && r.zero_win7_blue && r.keep_hwnd
        && r.two_tabs && closed_to_new && r.r_srv == "192.168.1.50" && r.r_usr == "vmuser"
        && ini_saved && diag_ok;
    let (ws_mb, priv_mb, gdi_cnt, usr_cnt, hnd_cnt) = sample_self_process_metrics();
    write_log(&format!(
        "{} D2D={} DWrite={} D2dPx={} D2dW={:.1} ZeroGdiplus={} ManifestOk={} PortParse={} TabBoundsSafe={} TabOverflowOk={} NarrowSessionOk={} TabCtxOk={} PureD2dIcon={} ReasonText={} StartNewPage={} DefaultLight={} ThemeToggle={} TrayHide={} TrayPop={} TrayRestore={} ChildSess={:?} ChildUser={} Res={}x{} Audio={:?} Clip={:?} Lock={} Ghost={} MiniBorderless={} NoCaptionEver={} ZeroNcInset={} ZeroWin7Blue={} KeepHandle={} TwoTabs={} ClosedToNewPage={} CloseMs={}ms ExitMs={}ms Remote={}/{} Ini={} Diag={} Sid={} | IdleWS={:.2}MB IdlePriv={:.2}MB Peak2TabWS={:.2}MB Peak2TabPriv={:.2}MB FinalWS={:.2}MB FinalPriv={:.2}MB GDI={} USER={} Handles={}",
        if ok { "SELF_TEST_RS_OK" } else { "SELF_TEST_RS_WARN" },
        d2d_ok, dwrite_ok, d2d_px, d2d_w, zero_gdiplus, manifest_ok, port_parse, tab_bounds_safe, tab_overflow_ok, narrow_session_ok, tab_ctx_ok, pure_d2d_icon, reason_ok,
        r.start_new, r.default_light, r.theme_toggle, r.tray_hide, r.tray_pop, r.tray_restore, r.child_sess, r.child_user,
        r.w1, r.h1, r.audio, r.clip, r.locked, r.ghost, r.mini_no_cap, r.no_cap_ever, r.zero_nc_inset, r.zero_win7_blue, r.keep_hwnd, r.two_tabs,
        closed_to_new, close_ms, exit_ms, r.r_srv, r.r_usr, ini_saved, diag_ok, sid_str,
        idle_ws, idle_priv, tab2_ws, tab2_priv, ws_mb, priv_mb, gdi_cnt, usr_cnt, hnd_cnt
    ));
    if ok { 0 } else { 2 }
}

#[repr(C)]
#[derive(Default)]
struct ProcessMemoryCountersEx {
    cb: u32, page_fault_count: u32, peak_working_set_size: usize, working_set_size: usize,
    quota_peak_paged_pool_usage: usize, quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize, quota_non_paged_pool_usage: usize,
    pagefile_usage: usize, peak_pagefile_usage: usize, private_usage: usize,
}

fn sample_self_process_metrics() -> (f64, f64, u32, u32, u32) {
    extern "system" {
        fn K32GetProcessMemoryInfo(h: win32::HANDLE, p: *mut ProcessMemoryCountersEx, cb: u32) -> i32;
        fn GetGuiResources(h: win32::HANDLE, flags: u32) -> u32;
        fn GetProcessHandleCount(h: win32::HANDLE, out: *mut u32) -> i32;
    }
    unsafe {
        let hp = win32::GetCurrentProcess();
        let mut pmc = ProcessMemoryCountersEx { cb: std::mem::size_of::<ProcessMemoryCountersEx>() as u32, ..Default::default() };
        K32GetProcessMemoryInfo(hp, &mut pmc, pmc.cb);
        let mut hnd = 0u32;
        GetProcessHandleCount(hp, &mut hnd);
        (pmc.working_set_size as f64 / 1048576.0, pmc.private_usage as f64 / 1048576.0, GetGuiResources(hp, 0), GetGuiResources(hp, 1), hnd)
    }
}

fn run_preview_capture(out_dir: &str) -> i32 {
    let dir = PathBuf::from(out_dir);
    if fs::create_dir_all(&dir).is_err() { return 1; }
    let ini_path = current_exe_dir().join("PipDesktop.ini");
    let Ok(_ini_guard) = IniRestoreGuard::backup_and_clear(ini_path) else { return 1; };
    let opts = LaunchOptions { skip_tray_and_hotkey: true, headless_test: true, ..Default::default() };
    let hwnd = create_main_window(opts);
    if hwnd == 0 {
        return 1;
    }
    let mut ok = true;
    let mut snap = |name: &str, with_prefs: bool| {
        pump_events(120);
        with_state(hwnd, |st| unsafe {
            st.layout_all();
            win32::RedrawWindow(hwnd, std::ptr::null(), 0, 0x0001 | 0x0080 | 0x0100);
        });
        pump_events(80);
        ok &= capture_hwnd_bmp(hwnd, &dir.join(name), with_prefs);
    };

    // Warm up DWM off-screen redirection before capturing Snapshot #1
    with_state(hwnd, |st| { strings::set_mode_str("zh"); st.apply_language(); });
    // Torture-test focus/title updates to verify DefWindowProcW never flashes the legacy Win7 blue titlebar.
    unsafe {
        let test_title = win32::to_wide("PipDesktop · Active");
        win32::SetWindowTextW(hwnd, test_title.as_ptr());
        SendMessageW(hwnd, win32::WM_NCACTIVATE, 0, 0);
        SendMessageW(hwnd, win32::WM_NCACTIVATE, 1, 0);
    }
    pump_events(40);
    let _ = capture_hwnd_bmp(hwnd, &dir.join("_warmup.bmp"), false);
    let _ = fs::remove_file(dir.join("_warmup.bmp"));

    // 1. Default Bright L1 Alabaster — Local Child Hero (ZH)
    with_state(hwnd, |st| {
        strings::set_mode_str("zh");
        if let Some(t0) = st.tabs.first().filter(|t| t.new_page_hwnd != 0) {
            new_page::set_remote_mode_for_preview(t0.new_page_hwnd, false);
        }
        st.apply_language();
    });
    snap("pip_rs_light_newpage_zh.bmp", false);

    // 2. Default Bright L1 Alabaster — Expanded Remote/VM inline card (ZH)
    with_state(hwnd, |st| {
        if let Some(t0) = st.tabs.first().filter(|t| t.new_page_hwnd != 0) {
            new_page::set_remote_mode_for_preview(t0.new_page_hwnd, true);
        }
    });
    snap("pip_rs_light_remote_zh.bmp", false);

    // 3. Default Bright L1 Alabaster — 2 Tabs + Floating 328px Preferences Popover (ZH)
    with_state(hwnd, |st| {
        if let Some(t0) = st.tabs.first_mut() {
            (t0.title, t0.is_new_page, t0.connected_state) = ("本机隔离桌面".into(), false, 1);
            if t0.new_page_hwnd != 0 { unsafe { ShowWindow(t0.new_page_hwnd, SW_HIDE); } }
        }
        st.open_new_page_tab();
        if let Some(t1) = st.tabs.get(1).filter(|t| t.new_page_hwnd != 0) {
            new_page::set_remote_mode_for_preview(t1.new_page_hwnd, false);
        }
        st.toggle_prefs_popover(true);
    });
    snap("pip_rs_light_drawer_zh.bmp", true);

    // 4. Default Bright L1 Alabaster — English (2 Tabs + Floating Preferences Popover)
    with_state(hwnd, |st| { strings::set_mode_str("en"); st.apply_language(); });
    snap("pip_rs_light_drawer_en.bmp", true);

    // 5. Optional Linear Carbon Dark companion theme — Tab 1 NewPage, popover closed (ZH)
    with_state(hwnd, |st| {
        strings::set_mode_str("zh");
        st.toggle_prefs_popover(false);
        while st.tabs.len() > 1 { let id = st.tabs[1].id; st.close_tab(id); }
        if let Some((t0_id, np)) = st.tabs.first_mut().map(|t0| {
            t0.is_new_page = true;
            t0.connected_state = 0;
            t0.title = strings::t("新建工作页", "New Workspace").to_string();
            (t0.id, t0.new_page_hwnd)
        }) {
            if np != 0 {
                new_page::set_remote_mode_for_preview(np, false);
                unsafe { ShowWindow(np, SW_SHOW); }
            }
            st.switch_to_tab(t0_id);
        }
        st.apply_language();
        st.set_dark_theme(true);
        st.layout_all();
    });
    snap("pip_rs_dark_newpage_zh.bmp", false);

    // 6. Real WS_EX_LAYERED 70% alpha + NC torture full-window check
    with_state(hwnd, |st| {
        st.set_dark_theme(false);
        st.layout_all();
    });
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, win32::GWL_EXSTYLE);
        win32::SetWindowLongPtrW(hwnd, win32::GWL_EXSTYLE, ex | (win32::WS_EX_LAYERED as isize));
        win32::SetLayeredWindowAttributes(hwnd, 0, 178, win32::LWA_ALPHA);
        theme::apply_backdrop(hwnd);
        SendMessageW(hwnd, win32::WM_NCUAHDRAWCAPTION, 0, 0);
        SendMessageW(hwnd, win32::WM_NCUAHDRAWFRAME, 0, 0);
        SendMessageW(hwnd, win32::WM_NCACTIVATE, 0, 0);
        SendMessageW(hwnd, win32::WM_NCACTIVATE, 1, 0);
        win32::RedrawWindow(hwnd, std::ptr::null(), 0, 0x0501);
    }
    snap("pip_rs_layered70_zh.bmp", false);

    with_state(hwnd, |st| { st.force_exit = true; });
    unsafe { SendMessageW(hwnd, WM_CLOSE, 0, 0); }
    pump_events(30);
    drop(_ini_guard);
    if ok { 0 } else { 2 }
}

fn capture_window_dib(hwnd: win32::HWND, top_down: bool, flags: u32, with_prefs: bool) -> Option<(i32, i32, Vec<u8>)> {
    let mut out = None;
    unsafe {
        let mut wr = RECT::default();
        win32::GetWindowRect(hwnd, &mut wr);
        let (w, h) = (wr.right - wr.left, wr.bottom - wr.top);
        if w <= 0 || h <= 0 { return None; }
        let hdc = win32::GetDC(0);
        let mem = win32::CreateCompatibleDC(hdc);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w, biHeight: if top_down { -h } else { h }, biPlanes: 1, biBitCount: 32, ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = win32::CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
        if bmp != 0 && !bits.is_null() {
            let old = win32::SelectObject(mem, bmp);
            PrintWindow(hwnd, mem, flags);
            if with_prefs {
                with_state(hwnd, |st| st.composite_prefs_for_preview(mem));
            }
            let len = (w as usize) * (h as usize) * 4;
            out = Some((w, h, std::slice::from_raw_parts(bits as *const u8, len).to_vec()));
            win32::SelectObject(mem, old);
            win32::DeleteObject(bmp);
        }
        win32::DeleteDC(mem);
        win32::ReleaseDC(0, hdc);
    }
    out
}

fn check_no_win7_blue_top_strip(hwnd: win32::HWND) -> bool {
    let Some((w, h, px)) = capture_window_dib(hwnd, true, 0, false) else { return false };
    if w < 220 || h < 48 { return false; }
    let mut blue_hits = 0usize;
    for y in 0..5usize {
        for x in 42usize..(w as usize - 150) {
            let i = (y * w as usize + x) * 4;
            let (b, g, r) = (px[i] as i32, px[i + 1] as i32, px[i + 2] as i32);
            if b > r + 25 && b > g + 15 { blue_hits += 1; }
        }
    }
    blue_hits <= 12
}

fn capture_hwnd_bmp(hwnd: win32::HWND, path: &Path, with_prefs: bool) -> bool {
    // Full window capture (NO PW_CLIENTONLY!) so any legacy Win7 non-client bar is exposed truthfully
    let Some((w, h, px)) = capture_window_dib(hwnd, false, PW_RENDERFULLCONTENT, with_prefs) else { return false };
    let mut buf = Vec::with_capacity(54 + px.len());
    buf.extend_from_slice(b"BM");
    for v in [(54 + px.len()) as u32, 0, 54, 40, w as u32, h as u32] { buf.extend_from_slice(&v.to_le_bytes()); }
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&32u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&(px.len() as u32).to_le_bytes());
    buf.extend_from_slice(&[0u8; 16]);
    buf.extend_from_slice(&px);
    fs::write(path, &buf).is_ok()
}

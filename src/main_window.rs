#![allow(non_snake_case, non_camel_case_types, dead_code)]

//! L1 + R1-A + H1 Frameless Window Shell (`Direct2D` + `Win11 Mica Alt`).
//! - Single 40px integrated title-tab bar (0px redundant toolbar, 0px debug footer).
//! - Zero-reflow 320px floating Preferences Popover (`WS_POPUP | WS_EX_LAYERED`).
//! - Frameless Mini PiP (`MINI_H = 0`) + Dynamic Island hover pill (`PipMiniHud`).
//! - 280px Control-Center Tray Popover (`PipTrayPopover`).

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Once;
use std::time::{Duration, Instant};

use crate::com_rdp::{self, RdpControlConfig};
use crate::d2d::D2dSurface;
use crate::dialogs;
use crate::ini_store::IniStore;
use crate::model::{IconBadgeState, LaunchRequest, LaunchTargetKind, PRESETS, PRESET_LABELS, TIMER_MINUTES, TabSession};
use crate::new_page::{self, CreateProfilePayload, WM_NEWPAGE_CREATE_PROFILE, WM_NEWPAGE_DELETE_PROFILE, WM_NEWPAGE_LAUNCH, WM_NEWPAGE_MANAGE};
use crate::popovers::ToastKind;
use crate::strings::{self, t};
use crate::system_state;
use crate::tab_strip::{TITLEBAR_H, TabEntry, TabStrip, TitlebarAction, TitlebarChromeState};
use crate::theme;
use crate::ui_widgets::{MenuItem, SegmentedControl, ToggleSwitch, UiAnimator, show_popup_menu};
use crate::win32::*;

pub(crate) const WM_DEFERRED_CMD: u32 = WM_APP + 120;
pub(crate) const CMD_OPEN_DIAGNOSTICS: usize = 1;
const CMD_OPEN_PROFILE_MANAGER: usize = 2;
const CMD_NEW_TAB_PROMPT_PROFILE: usize = 3;
const CMD_DISABLE_CHILD_UAC: usize = 4;
pub(crate) const CMD_SHOW_ACTIONS_MENU: usize = 5;
pub(crate) const CMD_TRIGGER_RESTART: usize = 6;
pub(crate) const CMD_EXIT_APP: usize = 7;
const CMD_SHOW_BRAND_MENU: usize = 8;
const CMD_SHOW_HEALTH_MENU: usize = 9;
const CMD_SHOW_RES_MENU: usize = 10;
const CMD_SHOW_ALERT: usize = 12;

const TIMER_POLL: usize = 1001;
const TIMER_RECONNECT: usize = 1002;
pub(crate) const TIMER_ANIM: usize = 1003;
const TIMER_DEFERRED_DISPOSE: usize = 1004;
const TIMER_MINI_HUD: usize = 1005;
pub(crate) const TIMER_TOOLTIP: usize = 1006;
pub(crate) const TIMER_TOAST: usize = 1007;

const HK_VISIBILITY: i32 = 0x5049;
const HK_MINI: i32 = 0x504D;
const HK_LOCK: i32 = 0x504C;
const HK_GHOST: i32 = 0x5047;

pub(crate) const PREFS_W: i32 = 328;
pub(crate) const OPACITY_STOPS: [i32; 4] = [100, 85, 70, 50];

// Switch indices (0..4 core, 4..9 advanced)
#[allow(non_snake_case)]
pub(crate) mod Sw {
    pub const MUTE: usize = 0;
    pub const CLIP: usize = 1;
    pub const TOPMOST: usize = 2;
    pub const TRAYMIN: usize = 3;
    pub const SMART: usize = 4;
    pub const AUTORECONN: usize = 5;
    pub const KEEPAWAKE: usize = 6;
    pub const ANTIMIN: usize = 7;
    pub const CLOSENEWPAGE: usize = 8;
}
const SW_LABELS: [(&str, &str, bool); 9] = [
    ("子桌面静音", "Mute Audio", true),
    ("共享剪贴板", "Shared Clipboard", true),
    ("窗口置顶", "Always on Top", false),
    ("最小化进托盘", "Minimize to Tray", true),
    ("缩放适应", "Smart Sizing", true),
    ("断线自动重连", "Auto Reconnect", false),
    ("防系统休眠", "Keep Awake", false),
    ("防最小化黑屏", "No-Freeze Min", false),
    ("关窗回新建页", "Close to Launchpad", true),
];

static REG_MAIN_ONCE: Once = Once::new();
static REG_CONT_ONCE: Once = Once::new();

#[derive(Clone)]
pub struct LaunchOptions {
    pub profile_name: String,
    pub skip_tray_and_hotkey: bool,
    pub auto_connect: bool,
    pub start_mini: bool,
    pub cli_host: Option<String>,
    pub cli_user: Option<String>,
    pub cli_res: Option<usize>,
    pub headless_test: bool,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            profile_name: "default".into(), skip_tray_and_hotkey: false, auto_connect: false,
            start_mini: false, cli_host: None, cli_user: None, cli_res: None, headless_test: false,
        }
    }
}

#[derive(Clone)]
struct ClosedTabInfo {
    profile_name: String, is_remote_mode: bool, remote_host: String, remote_user: String,
    res_index: usize, timer_index: usize, smart_sizing: bool, mute_audio: bool,
    redirect_clipboard: bool, auto_reconnect: bool,
}

pub(crate) struct RetiredHost { host_hwnd: HWND, rdp_dispatch: usize, atl_container: usize }

pub struct AppWindowState {
    pub hwnd: HWND,
    pub hinst: HINSTANCE,
    pub opts: LaunchOptions,
    pub ini: IniStore,
    pub icons: theme::IconCache,
    pub tabs: Vec<TabSession>,
    pub active_tab_id: u32,
    pub hidden_in_tray: bool,
    pub force_exit: bool,
    pub cached_clsid_idx: usize,

    pub prefs_hwnd: HWND,
    pub prefs_visible: bool,
    pub(crate) prefs_closed_at: u64,
    pub(crate) prefs_tracking: bool,
    pub(crate) prefs_surf: D2dSurface,
    pub(crate) prefs_advanced_open: bool,
    pub(crate) prefs_hover: Option<usize>,
    pub(crate) prefs_pos: POINT,
    pub(crate) prefs_size: (i32, i32),
    pub(crate) prefs_lang_rect: RECT,
    pub(crate) prefs_corner_rects: [RECT; 4],
    pub(crate) prefs_adv_hdr_rect: RECT,
    pub(crate) prefs_diag_rect: RECT,
    pub(crate) prefs_actions_rect: RECT,
    pub(crate) prefs_timer_rect: RECT,
    pub(crate) opacity_seg: SegmentedControl,
    pub(crate) switches: [ToggleSwitch; 9],
    pub(crate) corner_index: usize,
    pub(crate) opacity_stop_idx: usize,
    pub(crate) opacity_pct: i32,

    pub(crate) mini_hud_hwnd: HWND,
    pub(crate) mini_hud_visible: bool,
    pub(crate) mini_hud_tracking: bool,
    pub(crate) mini_hud_surf: D2dSurface,
    pub(crate) mini_hud_hover: Option<usize>,
    pub(crate) mini_hud_leave_ms: u64,
    pub(crate) mini_hud_pos: POINT,

    pub(crate) tray_pop_hwnd: HWND,
    pub(crate) tray_pop_tracking: bool,
    pub(crate) tray_pop_surf: D2dSurface,
    pub(crate) tray_pop_hover: Option<usize>,
    pub(crate) tray_pop_pos: POINT,
    pub(crate) tray_pop_opened_at: u64,
    taskbar_created_msg: u32,
    pub(crate) tip_hwnd: HWND,
    pub(crate) tip_surf: D2dSurface,
    pub(crate) tip_text: &'static str,
    pub(crate) tip_anchor: POINT,
    pub(crate) toast_hwnd: HWND,
    pub(crate) toast_surf: D2dSurface,
    pub(crate) toast_text: String,
    pub(crate) toast_kind: ToastKind,
    closed_tabs: Vec<ClosedTabInfo>,
    pending_alerts: VecDeque<(String, u32)>,

    title_surf: D2dSurface,
    pub(crate) tab_strip: TabStrip,
    pending_profile_payload: Option<CreateProfilePayload>,
    next_tab_id: u32,
    pub(crate) animator: UiAnimator,
    pub(crate) is_mini_mode: bool,
    pub(crate) ghost_on: bool,
    pub(crate) topmost_on: bool,
    saved_normal_bounds: RECT,
    saved_normal_topmost: bool,
    pre_ghost_opacity_pct: i32,
    pre_ghost_topmost: bool,
    tracking_mouse: bool,
    tray_added: bool,
    tray_balloon_shown: bool,
    last_badge: Option<IconBadgeState>,
    hotkeys_reg: [bool; 4],
    last_sys_query_ms: u64,
    cached_child_enabled: bool,
    cached_svc_running: bool,
    cached_svc_text: String,
    cached_child_sid: Option<u32>,
    last_window_title: String,
    next_slot_hint: u32,
    pending_reconnect_tab_id: Option<u32>,
    retired_hosts: VecDeque<RetiredHost>,
}

impl AppWindowState {
    fn new(hwnd: HWND, hinst: HINSTANCE, opts: LaunchOptions) -> Self {
        let ini = IniStore::new(current_exe_dir().join("PipDesktop.ini"));
        strings::set_mode_str(&ini.get_str("app", "Language", "auto"));
        // Default BRIGHT Light (L1 Alabaster Neutral); Dark is 1-click toggle.
        theme::set_dark(ini.get_str("app", "Theme", "light").eq_ignore_ascii_case("dark"));
        let switches = std::array::from_fn(|i| ToggleSwitch::new("", SW_LABELS[i].2));
        let opacity_seg = SegmentedControl::new(OPACITY_STOPS.iter().map(|v| format!("{v}%")).collect(), 0);
        Self {
            hwnd, hinst, opts, ini, icons: theme::IconCache::new(),
            tabs: Vec::new(), active_tab_id: 0, hidden_in_tray: false, force_exit: false, cached_clsid_idx: 0,
            prefs_hwnd: 0, prefs_visible: false, prefs_closed_at: 0, prefs_tracking: false, prefs_surf: D2dSurface::new(), prefs_advanced_open: false,
            prefs_hover: None, prefs_pos: POINT::default(), prefs_size: (PREFS_W, 380),
            prefs_lang_rect: RECT::default(), prefs_corner_rects: [RECT::default(); 4],
            prefs_adv_hdr_rect: RECT::default(), prefs_diag_rect: RECT::default(),
            prefs_actions_rect: RECT::default(), prefs_timer_rect: RECT::default(),
            opacity_seg, switches, corner_index: 0, opacity_stop_idx: 0, opacity_pct: 100,
            mini_hud_hwnd: 0, mini_hud_visible: false, mini_hud_tracking: false, mini_hud_surf: D2dSurface::new(),
            mini_hud_hover: None, mini_hud_leave_ms: 0, mini_hud_pos: POINT::default(),
            tray_pop_hwnd: 0, tray_pop_tracking: false, tray_pop_surf: D2dSurface::new(), tray_pop_hover: None,
            tray_pop_pos: POINT::default(), tray_pop_opened_at: 0,
            taskbar_created_msg: with_wide("TaskbarCreated", |w, _| unsafe { RegisterWindowMessageW(w) }),
            tip_hwnd: 0, tip_surf: D2dSurface::new(), tip_text: "", tip_anchor: POINT::default(),
            toast_hwnd: 0, toast_surf: D2dSurface::new(), toast_text: String::new(), toast_kind: ToastKind::Info,
            closed_tabs: Vec::with_capacity(8),
            pending_alerts: VecDeque::new(),
            title_surf: D2dSurface::new(), tab_strip: TabStrip::new(), pending_profile_payload: None,
            next_tab_id: 1, animator: UiAnimator::new(),
            is_mini_mode: false, ghost_on: false, topmost_on: false,
            saved_normal_bounds: rc(100, 100, 1180, 760), saved_normal_topmost: false,
            pre_ghost_opacity_pct: 100, pre_ghost_topmost: false,
            tracking_mouse: false, tray_added: false, tray_balloon_shown: false, last_badge: None,
            hotkeys_reg: [false; 4], last_sys_query_ms: 0, cached_child_enabled: false,
            cached_svc_running: false, cached_svc_text: String::new(), cached_child_sid: None,
            last_window_title: String::new(), next_slot_hint: 2,
            pending_reconnect_tab_id: None, retired_hosts: VecDeque::new(),
        }
    }

    fn init_child_windows_and_config(&mut self) {
        disable_window_theme(self.hwnd);
        theme::apply_backdrop(self.hwnd);
        self.refresh_system_cache();
        self.load_global_and_initial_tab();
        self.apply_language();
        if !self.opts.skip_tray_and_hotkey {
            self.add_tray_icon();
            self.register_hotkeys();
        }
        self.layout_all();
        self.refresh_status();
    }

    pub(crate) fn active_tab(&self) -> Option<&TabSession> { self.tabs.iter().find(|t| t.id == self.active_tab_id) }
    pub(crate) fn active_tab_mut(&mut self) -> Option<&mut TabSession> { let id = self.active_tab_id; self.tabs.iter_mut().find(|t| t.id == id) }
    fn tab_by_id_mut(&mut self, id: u32) -> Option<&mut TabSession> { self.tabs.iter_mut().find(|t| t.id == id) }
    fn is_active_new_page(&self) -> bool { self.active_tab().map(|t| t.is_new_page).unwrap_or(true) }
    pub(crate) fn any_tab_connected(&self) -> bool { self.tabs.iter().any(|t| t.connected_state == 1) }

    fn viewport_rect(&self) -> RECT {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut r); }
        let top = if self.is_mini_mode { 0 } else { TITLEBAR_H };
        RECT { left: 0, top, right: (r.right - r.left).max(1), bottom: (r.bottom - r.top).max(top + 1) }
    }

    pub fn layout_all(&mut self) {
        let mut crc = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut crc); }
        let w = (crc.right - crc.left).max(100);
        let show_session = !self.is_active_new_page();
        self.tab_strip.set_layout(w, show_session);

        let vp = self.viewport_rect();
        let (vp_w, vp_h) = ((vp.right - vp.left).max(1), (vp.bottom - vp.top).max(1));
        for tab in &self.tabs {
            if tab.container_hwnd != 0 {
                unsafe {
                    MoveWindow(tab.container_hwnd, vp.left, vp.top, vp_w, vp_h, 1);
                    if tab.new_page_hwnd != 0 {
                        MoveWindow(tab.new_page_hwnd, 0, 0, vp_w, vp_h, 1);
                    }
                }
            }
        }
        if self.prefs_visible && self.prefs_hwnd != 0 { self.position_and_paint_prefs(); }
        if self.mini_hud_visible && self.mini_hud_hwnd != 0 { self.position_and_paint_mini_hud(); }
    }

    pub fn apply_language(&mut self) {
        for (i, sw) in self.switches.iter_mut().enumerate() {
            sw.text = t(SW_LABELS[i].0, SW_LABELS[i].1).into();
        }
        for tab in &mut self.tabs {
            if tab.is_new_page { tab.title = t("新建工作页", "New Workspace").into(); }
            if tab.new_page_hwnd != 0 { new_page::apply_language(tab.new_page_hwnd, &mut self.ini); }
        }
        self.update_badges_and_title();
        self.sync_tab_strip();
        self.layout_all();
        self.refresh_status();
        self.invalidate_chrome();
        if self.prefs_visible { self.position_and_paint_prefs(); }
    }

    fn set_sw(&mut self, i: usize, on: bool) {
        self.switches[i].checked = on;
        self.switches[i].thumb_anim = if on { 1.0 } else { 0.0 };
    }

    fn load_global_and_initial_tab(&mut self) {
        let prof = self.opts.profile_name.clone();
        let saved_op = self.ini.get_i32(&prof, "OpacityPercent", 100);
        self.opacity_pct = saved_op.clamp(35, 100);
        self.opacity_stop_idx = OPACITY_STOPS.iter().enumerate().min_by_key(|(_, &v)| (v - self.opacity_pct).abs()).map(|(i, _)| i).unwrap_or(0);
        self.opacity_seg.selected_index = self.opacity_stop_idx;
        self.opacity_seg.anim_pos = self.opacity_stop_idx as f32;
        self.apply_window_opacity(self.opacity_pct);
        self.corner_index = self.ini.get_i32(&prof, "MiniCorner", 0).clamp(0, 3) as usize;

        let topmost = self.ini.get_bool(&prof, "TopMost", false);
        self.set_sw(Sw::TOPMOST, topmost);
        self.topmost_on = !self.opts.headless_test && topmost;
        self.apply_topmost();
        self.set_sw(Sw::ANTIMIN, system_state::is_suppress_when_minimized_enabled());
        self.set_sw(Sw::TRAYMIN, self.ini.get_bool(&prof, "MinimizeToTray", true));
        self.set_sw(Sw::KEEPAWAKE, self.ini.get_bool(&prof, "KeepAwake", false));
        self.set_sw(Sw::CLOSENEWPAGE, self.ini.get_bool("app", "CloseToNewPage", true));

        if !self.opts.headless_test {
            let (l, tp, w, h) = (
                self.ini.get_i32(&prof, "NormalLeft", i32::MIN),
                self.ini.get_i32(&prof, "NormalTop", i32::MIN),
                self.ini.get_i32(&prof, "NormalWidth", 0),
                self.ini.get_i32(&prof, "NormalHeight", 0),
            );
            if l != i32::MIN && tp != i32::MIN && w >= 460 && h >= 320 && is_rect_on_any_screen(rc(l, tp, w, h)) {
                unsafe { MoveWindow(self.hwnd, l, tp, w, h, 0); }
            }
        }

        let init_id = self.create_tab_from_profile(&prof, true);
        let (ch, cu, cr) = (self.opts.cli_host.clone(), self.opts.cli_user.clone(), self.opts.cli_res);
        if let Some(tab) = self.tab_by_id_mut(init_id) {
            if let Some(h) = ch.filter(|s| !s.trim().is_empty()) { tab.is_remote_mode = true; tab.remote_host = h.trim().into(); }
            if let Some(u) = cu.filter(|s| !s.trim().is_empty()) { tab.remote_user = u.trim().into(); }
            if let Some(ri) = cr.filter(|&r| r < PRESETS.len()) { tab.res_index = ri; }
        }
        self.switch_to_tab(init_id);
    }

    pub fn create_tab_from_profile(&mut self, profile_name: &str, start_as_new_page: bool) -> u32 {
        unsafe { register_wnd_class(&REG_CONT_ONCE, self.hinst, "PipTabContainer", tab_container_wnd_proc); }
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let mut tab = TabSession::new(id, profile_name.into(), start_as_new_page);
        let def_rem = !profile_name.eq_ignore_ascii_case("default");
        tab.is_remote_mode = self.ini.get_i32(profile_name, "Mode", i32::from(def_rem)) == 1;
        tab.remote_host = self.ini.get_str(profile_name, "RemoteHost", "");
        tab.remote_user = self.ini.get_str(profile_name, "RemoteUser", "");
        tab.res_index = (self.ini.get_i32(profile_name, "ResIndex", 1).max(0) as usize).min(PRESETS.len() - 1);
        tab.timer_index = (self.ini.get_i32(profile_name, "TimerIndex", 0).max(0) as usize).min(TIMER_MINUTES.len() - 1);
        tab.smart_sizing = self.ini.get_bool(profile_name, "SmartSizing", true);
        tab.mute_audio = self.ini.get_bool(profile_name, "AudioMute", true);
        tab.redirect_clipboard = self.ini.get_bool(profile_name, "RedirectClipboard", true);
        tab.auto_reconnect = self.ini.get_bool(profile_name, "AutoReconnect", false);
        tab.title = if start_as_new_page { t("新建工作页", "New Workspace").into() } else { compute_tab_title(profile_name, tab.is_remote_mode, &tab.remote_host) };

        let vp = self.viewport_rect();
        let (vp_w, vp_h) = ((vp.right - vp.left).max(1), (vp.bottom - vp.top).max(1));
        let (cls, empty) = (to_wide("PipTabContainer"), to_wide(""));
        tab.container_hwnd = unsafe {
            CreateWindowExW(
                0, cls.as_ptr(), empty.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                vp.left, vp.top, vp_w, vp_h, self.hwnd, 0, self.hinst, std::ptr::null_mut(),
            )
        };
        if tab.container_hwnd != 0 {
            tab.new_page_hwnd = new_page::create(tab.container_hwnd, self.hinst, self.icons.window_icon);
            unsafe {
                MoveWindow(tab.new_page_hwnd, 0, 0, vp_w, vp_h, 1);
                ShowWindow(tab.new_page_hwnd, if start_as_new_page { SW_SHOW } else { SW_HIDE });
            }
        }
        self.tabs.push(tab);
        id
    }

    pub fn open_new_page_tab(&mut self) -> u32 {
        let id = self.create_tab_from_profile("default", true);
        self.switch_to_tab(id);
        id
    }

    pub fn switch_to_tab(&mut self, id: u32) {
        let Some((cont, is_npv, npv, mu, cl, sm, ar)) = self.tabs.iter().find(|t| t.id == id).map(|t| {
            (t.container_hwnd, t.is_new_page, t.new_page_hwnd, t.mute_audio, t.redirect_clipboard, t.smart_sizing, t.auto_reconnect)
        }) else { return };
        self.active_tab_id = id;
        self.set_sw(Sw::MUTE, mu);
        self.set_sw(Sw::CLIP, cl);
        self.set_sw(Sw::SMART, sm);
        self.set_sw(Sw::AUTORECONN, ar);
        unsafe {
            if cont != 0 { SetWindowPos(cont, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
            if is_npv && npv != 0 { ShowWindow(npv, SW_SHOW); }
        }
        if is_npv && npv != 0 { new_page::refresh_presets(npv, &mut self.ini, false); }
        self.update_border_color();
        self.sync_tab_strip();
        self.layout_all();
        self.update_badges_and_title();
        self.refresh_status();
        self.invalidate_chrome();
    }

    pub fn close_tab(&mut self, id: u32) {
        self.push_closed_tab_snapshot(id);
        self.disconnect_tab(id, true, false, false);
        if self.tabs.len() <= 1 {
            self.reset_tab_to_new_page(id);
            self.switch_to_tab(id);
            return;
        }
        let idx = self.tabs.iter().position(|t| t.id == id).unwrap_or(0);
        let removed = self.tabs.remove(idx);
        if removed.container_hwnd != 0 { unsafe { DestroyWindow(removed.container_hwnd); } }
        if self.active_tab_id == id {
            let nid = self.tabs[idx.min(self.tabs.len() - 1)].id;
            self.switch_to_tab(nid);
        } else {
            self.sync_tab_strip();
            self.refresh_status();
            self.invalidate_chrome();
        }
    }

    fn push_closed_tab_snapshot(&mut self, id: u32) {
        if let Some(t) = self.tabs.iter().find(|t| t.id == id).filter(|t| !t.is_new_page) {
            if self.closed_tabs.len() >= 12 { self.closed_tabs.remove(0); }
            self.closed_tabs.push(ClosedTabInfo {
                profile_name: t.profile_name.clone(), is_remote_mode: t.is_remote_mode,
                remote_host: t.remote_host.clone(), remote_user: t.remote_user.clone(),
                res_index: t.res_index, timer_index: t.timer_index,
                smart_sizing: t.smart_sizing, mute_audio: t.mute_audio,
                redirect_clipboard: t.redirect_clipboard, auto_reconnect: t.auto_reconnect,
            });
        }
    }

    pub fn reopen_last_closed_tab(&mut self) {
        let Some(info) = self.closed_tabs.pop() else {
            self.show_toast(t("没有可恢复的已关闭标签页", "No closed tabs to reopen"), ToastKind::Info);
            return;
        };
        let id = if self.tabs.len() == 1 && self.tabs[0].is_new_page {
            self.tabs[0].id
        } else {
            self.create_tab_from_profile(&info.profile_name, false)
        };
        if let Some(tab) = self.tab_by_id_mut(id) {
            tab.profile_name = info.profile_name;
            tab.is_remote_mode = info.is_remote_mode;
            tab.remote_host = info.remote_host;
            tab.remote_user = info.remote_user;
            tab.res_index = info.res_index;
            tab.timer_index = info.timer_index;
            tab.smart_sizing = info.smart_sizing;
            tab.mute_audio = info.mute_audio;
            tab.redirect_clipboard = info.redirect_clipboard;
            tab.auto_reconnect = info.auto_reconnect;
            tab.title = compute_tab_title(&tab.profile_name, tab.is_remote_mode, &tab.remote_host);
        }
        self.switch_to_tab(id);
        self.connect_tab(id);
        if self.tabs.iter().any(|tab| tab.id == id && !tab.is_new_page) {
            self.show_toast(t("已恢复上次关闭的标签页", "Reopened closed tab"), ToastKind::Success);
        }
    }

    pub(crate) fn reset_tab_to_new_page(&mut self, id: u32) {
        let detached = self.tab_by_id_mut(id).and_then(|tab| {
            let d = detach_tab_rdp_host(tab);
            (tab.is_new_page, tab.connected_state, tab.connecting_requested, tab.connected_since, tab.auto_disconnect_deadline, tab.active_child_session_mode, tab.lock_input) = (true, 0, false, None, None, false, false);
            tab.title = t("新建工作页", "New Workspace").into();
            if tab.new_page_hwnd != 0 { unsafe { ShowWindow(tab.new_page_hwnd, SW_SHOW); } }
            d
        });
        if let Some(rh) = detached { self.schedule_host_release(rh); }
    }

    fn handle_launch_request(&mut self, req: LaunchRequest) {
        if req.target_kind == LaunchTargetKind::NewWindow {
            let prof = if req.profile_name.is_empty() || req.profile_name == "custom" {
                self.find_next_window_profile()
            } else { req.profile_name };
            self.launch_profile_window(&prof, true, req.is_remote_mode.then_some(req.remote_host.as_str()), Some(req.remote_user.as_str()), Some(req.res_index));
            return;
        }
        let target_id = if req.target_kind == LaunchTargetKind::NewTab {
            self.create_tab_from_profile(if req.profile_name == "custom" { "default" } else { &req.profile_name }, false)
        } else { self.active_tab_id };
        let exists = !req.profile_name.eq_ignore_ascii_case("custom") && self.ini.has_section(&req.profile_name);
        let (sm, mu, cl, ar, ti) = if exists {
            (
                self.ini.get_bool(&req.profile_name, "SmartSizing", true),
                self.ini.get_bool(&req.profile_name, "AudioMute", true),
                self.ini.get_bool(&req.profile_name, "RedirectClipboard", true),
                self.ini.get_bool(&req.profile_name, "AutoReconnect", false),
                (self.ini.get_i32(&req.profile_name, "TimerIndex", 0).max(0) as usize).min(TIMER_MINUTES.len() - 1),
            )
        } else { (true, true, true, false, 0) };
        if let Some(tab) = self.tab_by_id_mut(target_id) {
            tab.profile_name = req.profile_name;
            tab.is_remote_mode = req.is_remote_mode;
            tab.remote_host = req.remote_host;
            tab.remote_user = req.remote_user;
            tab.res_index = req.res_index.min(PRESETS.len() - 1);
            if exists { (tab.smart_sizing, tab.mute_audio, tab.redirect_clipboard, tab.auto_reconnect, tab.timer_index) = (sm, mu, cl, ar, ti); }
            tab.title = compute_tab_title(&tab.profile_name, tab.is_remote_mode, &tab.remote_host);
        }
        self.switch_to_tab(target_id);
        self.connect_tab(target_id);
    }

    fn sync_tab_strip(&mut self) {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut r); }
        let entries = self.tabs.iter().map(|t| TabEntry {
            id: t.id, title: t.title.clone(), is_new_page: t.is_new_page,
            connected_state: t.connected_state, connecting_requested: t.connecting_requested, lock_input: t.lock_input,
        }).collect();
        self.tab_strip.sync_tabs(entries, self.active_tab_id, (r.right - r.left).max(1), !self.is_active_new_page());
    }

    fn update_border_color(&self) {
        let p = theme::palette();
        let locked = self.active_tab().is_some_and(|t| t.lock_input);
        let border = if self.ghost_on {
            p.purple
        } else if locked {
            p.warn
        } else if self.is_mini_mode {
            p.border_strong
        } else {
            p.border_window
        };
        theme::apply_window_chrome(self.hwnd, border);
    }

    fn update_badges_and_title(&mut self) {
        let locked = self.active_tab().is_some_and(|t| t.lock_input);
        let prefix = if self.ghost_on { t("[穿透] ", "[Ghost] ") } else if locked { t("[只读] ", "[Locked] ") } else { "" };
        let suffix = if self.opts.profile_name.eq_ignore_ascii_case("default") { String::new() } else { format!(" [{}]", self.opts.profile_name) };
        let title = format!("{prefix}PipDesktop{suffix}");
        if self.last_window_title != title {
            self.last_window_title = title.clone();
            let wt = to_wide(&title);
            unsafe { SetWindowTextW(self.hwnd, wt.as_ptr()); }
        }
        self.update_border_color();
    }

    pub(crate) fn apply_keep_awake(&mut self) {
        system_state::set_keep_awake(self.switches[Sw::KEEPAWAKE].checked && self.any_tab_connected());
    }

    fn refresh_system_cache(&mut self) {
        self.last_sys_query_ms = unsafe { GetTickCount64() };
        self.cached_child_enabled = system_state::is_child_session_enabled();
        (self.cached_svc_running, self.cached_svc_text) = system_state::get_term_service_state_text();
        self.cached_child_sid = system_state::get_child_session_id();
    }

    fn update_poll_speed(&self) {
        let ms = if self.tabs.iter().any(|t| t.connecting_requested || t.connected_state == 2) { 250 } else if self.any_tab_connected() { 1000 } else { 8000 };
        unsafe { SetTimer(self.hwnd, TIMER_POLL, ms, 0); }
    }

    fn refresh_status(&mut self) {
        let mut badge = IconBadgeState::Idle;
        if let Some(tab) = self.active_tab() {
            if !tab.is_new_page && tab.connected_state == 1 {
                badge = if self.ghost_on { IconBadgeState::Ghost } else if tab.lock_input { IconBadgeState::Locked } else { IconBadgeState::Connected };
            }
        }
        self.update_tray_badge(badge);
    }

    pub fn save_config(&mut self) {
        let prof = self.opts.profile_name.clone();
        if !self.opts.headless_test && unsafe { IsIconic(self.hwnd) == 0 && IsZoomed(self.hwnd) == 0 } {
            let mut nb = self.saved_normal_bounds;
            if !self.is_mini_mode { unsafe { GetWindowRect(self.hwnd, &mut nb); } }
            if nb.right - nb.left >= 340 && nb.bottom - nb.top >= 220 {
                for (k, v) in [("NormalLeft", nb.left), ("NormalTop", nb.top), ("NormalWidth", nb.right - nb.left), ("NormalHeight", nb.bottom - nb.top)] {
                    self.ini.set_i32(&prof, k, v);
                }
            }
        }
        if let Some(tab) = self.active_tab().filter(|t| !t.is_new_page) {
            let (rm, rh, ru, ri, ti, sm, mu, cl, ar) = (i32::from(tab.is_remote_mode), tab.remote_host.clone(), tab.remote_user.clone(), tab.res_index as i32, tab.timer_index as i32, tab.smart_sizing, tab.mute_audio, tab.redirect_clipboard, tab.auto_reconnect);
            self.ini.set_i32(&prof, "Mode", rm); self.ini.set(&prof, "RemoteHost", &rh); self.ini.set(&prof, "RemoteUser", &ru);
            self.ini.set_i32(&prof, "ResIndex", ri); self.ini.set_i32(&prof, "TimerIndex", ti);
            self.ini.set_bool(&prof, "SmartSizing", sm); self.ini.set_bool(&prof, "AudioMute", mu);
            self.ini.set_bool(&prof, "RedirectClipboard", cl); self.ini.set_bool(&prof, "AutoReconnect", ar);
        }
        let op = if self.ghost_on { self.pre_ghost_opacity_pct } else { self.opacity_pct };
        self.ini.set_i32(&prof, "OpacityPercent", op);
        self.ini.set_i32(&prof, "MiniCorner", self.corner_index as i32);
        let tm = if self.is_mini_mode { self.saved_normal_topmost } else if self.ghost_on { self.pre_ghost_topmost } else { self.switches[Sw::TOPMOST].checked };
        self.ini.set_bool(&prof, "TopMost", tm);
        self.ini.set_bool(&prof, "MinimizeToTray", self.switches[Sw::TRAYMIN].checked);
        self.ini.set_bool(&prof, "KeepAwake", self.switches[Sw::KEEPAWAKE].checked);
        self.ini.set_bool("app", "CloseToNewPage", self.switches[Sw::CLOSENEWPAGE].checked);
        self.ini.set("app", "Theme", if theme::is_dark() { "dark" } else { "light" });
        self.ini.save(false);
    }

    pub fn set_dark_theme(&mut self, dark: bool) {
        theme::set_dark(dark);
        theme::apply_backdrop(self.hwnd);
        self.update_border_color();
        for tab in &self.tabs {
            if tab.new_page_hwnd != 0 { new_page::refresh_theme(tab.new_page_hwnd); }
            if tab.container_hwnd != 0 { unsafe { InvalidateRect(tab.container_hwnd, std::ptr::null(), 0); } }
        }
        self.ini.set("app", "Theme", if dark { "dark" } else { "light" });
        self.ini.save(false);
        self.invalidate_chrome();
        if self.prefs_visible { self.position_and_paint_prefs(); }
        if self.mini_hud_visible { self.position_and_paint_mini_hud(); }
    }

    pub(crate) fn apply_window_opacity(&self, pct: i32) {
        if self.opts.headless_test { return; }
        let has = (unsafe { GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) } & (WS_EX_LAYERED as isize)) != 0;
        if pct >= 100 && !self.ghost_on {
            if has {
                system_state::set_window_style_flag(self.hwnd, GWL_EXSTYLE, WS_EX_LAYERED as isize, false);
                theme::apply_backdrop(self.hwnd);
            }
            return;
        }
        if !has {
            system_state::set_window_style_flag(self.hwnd, GWL_EXSTYLE, WS_EX_LAYERED as isize, true);
            theme::apply_backdrop(self.hwnd);
        }
        unsafe { SetLayeredWindowAttributes(self.hwnd, 0, ((pct.clamp(25, 100) as f32 / 100.0) * 255.0).round() as u8, LWA_ALPHA); }
    }

    pub(crate) fn apply_topmost(&self) {
        if !self.opts.headless_test {
            unsafe { SetWindowPos(self.hwnd, if self.topmost_on { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
    }

    fn set_topmost_switch(&mut self, on: bool) {
        self.set_sw(Sw::TOPMOST, on);
        self.topmost_on = !self.opts.headless_test && on;
        self.apply_topmost();
    }

    pub fn toggle_mini_mode(&mut self, enter: bool) {
        if enter == self.is_mini_mode { return; }
        if self.prefs_visible { self.toggle_prefs_popover(false); }
        if enter {
            if !self.opts.headless_test {
                if unsafe { IsZoomed(self.hwnd) != 0 } { unsafe { ShowWindow(self.hwnd, SW_RESTORE); } }
                unsafe { GetWindowRect(self.hwnd, &mut self.saved_normal_bounds); }
            }
            self.saved_normal_topmost = self.switches[Sw::TOPMOST].checked;
            self.is_mini_mode = true;
            self.set_topmost_switch(true);
            if let Some(tab) = self.active_tab_mut() { tab.smart_sizing = true; }
            self.set_sw(Sw::SMART, true);
            system_state::set_window_style_flag(self.hwnd, GWL_STYLE, WS_THICKFRAME as isize, false);
            if !self.opts.headless_test {
                unsafe { MoveWindow(self.hwnd, self.saved_normal_bounds.left, self.saved_normal_bounds.top, 520, 310, 1); }
                self.snap_window_to_corner(self.corner_index);
                unsafe { SetTimer(self.hwnd, TIMER_MINI_HUD, 60, 0); }
            }
        } else {
            self.is_mini_mode = false;
            self.hide_mini_hud();
            unsafe { KillTimer(self.hwnd, TIMER_MINI_HUD); }
            system_state::set_window_style_flag(self.hwnd, GWL_STYLE, WS_THICKFRAME as isize, true);
            self.set_topmost_switch(self.saved_normal_topmost);
            let nb = self.saved_normal_bounds;
            if !self.opts.headless_test && nb.right - nb.left >= 460 && nb.bottom - nb.top >= 320 {
                unsafe { MoveWindow(self.hwnd, nb.left, nb.top, nb.right - nb.left, nb.bottom - nb.top, 1); }
            }
        }
        self.update_border_color();
        self.layout_all();
        self.invalidate_chrome();
    }

    pub(crate) fn snap_window_to_corner(&self, c: usize) {
        if self.opts.headless_test { return; }
        let hm = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let area = if hm != 0 && unsafe { GetMonitorInfoW(hm, &mut mi) != 0 } { mi.rcWork } else { rc(0, 0, unsafe { GetSystemMetrics(SM_CXSCREEN) }, unsafe { GetSystemMetrics(SM_CYSCREEN) }) };
        let mut wr = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut wr); }
        let x = if c == 2 || c == 3 { area.left + 12 } else { area.right - (wr.right - wr.left) - 12 };
        let y = if c == 1 || c == 3 { area.top + 12 } else { area.bottom - (wr.bottom - wr.top) - 12 };
        unsafe { SetWindowPos(self.hwnd, 0, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
    }

    fn queue_alert(&mut self, msg: impl Into<String>, flags: u32) {
        self.pending_alerts.push_back((msg.into(), flags));
        unsafe { PostMessageW(self.hwnd, WM_DEFERRED_CMD, CMD_SHOW_ALERT, 0); }
    }

    pub fn apply_ghost_mode(&mut self, enable: bool) {
        if enable == self.ghost_on { return; }
        if enable && !self.opts.headless_test && !self.hotkeys_reg[3] && !self.is_mini_mode {
            self.show_toast(
                t("Ctrl+Alt+G 热键被占用，请先切到迷你模式再开穿透（或托盘关闭）", "Ctrl+Alt+G unavailable; enter Mini PiP first to toggle Ghost safely"),
                ToastKind::Warn,
            );
            return;
        }
        self.ghost_on = enable;
        if enable {
            if self.prefs_visible { self.toggle_prefs_popover(false); }
            self.pre_ghost_opacity_pct = self.opacity_pct;
            self.pre_ghost_topmost = self.switches[Sw::TOPMOST].checked;
            let op = if self.opacity_pct >= 90 { 70 } else { self.opacity_pct };
            self.opacity_pct = op;
            system_state::set_window_style_flag(self.hwnd, GWL_EXSTYLE, (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize, true);
            theme::apply_backdrop(self.hwnd);
            if !self.opts.headless_test {
                unsafe { SetLayeredWindowAttributes(self.hwnd, 0, ((op.clamp(25, 100) as f32 / 100.0) * 255.0).round() as u8, LWA_ALPHA); }
            }
            self.set_topmost_switch(true);
        } else {
            system_state::set_window_style_flag(self.hwnd, GWL_EXSTYLE, WS_EX_TRANSPARENT as isize, false);
            self.opacity_pct = self.pre_ghost_opacity_pct;
            self.apply_window_opacity(self.opacity_pct);
            theme::apply_backdrop(self.hwnd);
            self.set_topmost_switch(self.pre_ghost_topmost);
        }
        self.update_badges_and_title();
        self.refresh_status();
        self.invalidate_chrome();
        if self.mini_hud_visible { self.position_and_paint_mini_hud(); }
    }

    pub(crate) fn toggle_input_lock(&mut self) {
        if let Some(tab) = self.active_tab_mut() {
            tab.lock_input = !tab.lock_input;
            if tab.host_hwnd != 0 { unsafe { EnableWindow(tab.host_hwnd, i32::from(!tab.lock_input)); } }
        }
        self.update_badges_and_title();
        self.sync_tab_strip();
        self.refresh_status();
        self.invalidate_chrome();
        if self.mini_hud_visible { self.position_and_paint_mini_hud(); }
    }

    // ========================================================================
    // Connection Lifecycle
    // ========================================================================

    fn schedule_host_release(&mut self, rh: RetiredHost) {
        if self.opts.headless_test {
            com_rdp::release_rdp_host(rh.host_hwnd, rh.rdp_dispatch, rh.atl_container, true);
            return;
        }
        self.retired_hosts.push_back(rh);
        unsafe { SetTimer(self.hwnd, TIMER_DEFERRED_DISPOSE, 350, 0); }
    }

    pub fn connect_tab(&mut self, id: u32) {
        if self.prefs_visible { self.toggle_prefs_popover(false); }
        let Some((rm, rh, ru, ri, sm, mu, cl, prof)) = self.tabs.iter().find(|t| t.id == id).map(|t| (t.is_remote_mode, t.remote_host.clone(), t.remote_user.clone(), t.res_index, t.smart_sizing, t.mute_audio, t.redirect_clipboard, t.profile_name.clone())) else { return; };
        if rm && rh.trim().is_empty() {
            self.queue_alert(t("请先填写目标虚拟机或远程电脑地址。", "Enter target VM/host address first."), MB_OK | MB_ICONINFORMATION);
            return;
        }
        if !rm {
            if !system_state::is_child_session_enabled() {
                if msg_box(self.hwnd, t("系统尚未开启子会话支持，是否弹出管理员授权开启？", "Child Session is disabled. Enable via UAC now?"), "PipDesktop", MB_YESNO | MB_ICONINFORMATION) != IDYES { return; }
                let _ = system_state::run_elevated_action(self.hwnd, "--enable-child-session");
                if !system_state::is_child_session_enabled() { return; }
            }
            if !system_state::is_term_service_running() { let _ = system_state::run_elevated_action(self.hwnd, "--enable-child-session"); }
            if let Some(sid) = system_state::get_child_session_id() {
                if system_state::get_session_connect_state(sid) == Some(0) {
                    self.queue_alert(format!("{}{sid}{}", t("当前本机子桌面（会话 ID=", "Child Session (ID="), t("）已被占用。要多开请连接虚拟机或远程主机。", ") is already active. Use VM/Remote for multiple desktops.")), MB_OK | MB_ICONINFORMATION);
                    return;
                }
                system_state::logoff_existing_child_session(1800);
            }
        }
        if let Some(old) = self.tab_by_id_mut(id).and_then(detach_tab_rdp_host) { self.schedule_host_release(old); }
        let title = compute_tab_title(&prof, rm, &rh);
        let cont = self.tab_by_id_mut(id).map(|t| {
            (t.is_new_page, t.title, t.user_disconnecting, t.active_child_session_mode) = (false, title, false, !rm);
            if t.new_page_hwnd != 0 { unsafe { ShowWindow(t.new_page_hwnd, SW_HIDE); } }
            t.container_hwnd
        }).unwrap_or(0);
        let res = PRESETS[ri.min(PRESETS.len() - 1)];
        let cfg = RdpControlConfig { is_remote: rm, host: rh, user: ru, width: res.0, height: res.1, smart_sizing: sm, mute_audio: mu, redirect_clipboard: cl };
        let mut cidx = self.cached_clsid_idx;
        let created = com_rdp::create_and_configure_host(cont, &cfg, &mut cidx);
        self.cached_clsid_idx = cidx;
        match created {
            Ok((hh, disp, cu)) => {
                if let Some(t) = self.tab_by_id_mut(id) { (t.host_hwnd, t.rdp_dispatch, t.atl_container, t.connecting_requested) = (hh, disp, cu, true); }
                self.sync_tab_strip(); self.update_poll_speed(); self.refresh_system_cache(); self.refresh_status(); self.invalidate_chrome();
                if let Err(e) = com_rdp::rdp_connect(disp) {
                    self.disconnect_tab(id, false, true, false); self.reset_tab_to_new_page(id);
                    if self.active_tab_id == id { self.switch_to_tab(id); }
                    self.queue_alert(e, MB_OK | MB_ICONERROR);
                }
            }
            Err(e) => { self.reset_tab_to_new_page(id); if self.active_tab_id == id { self.switch_to_tab(id); } self.queue_alert(e, MB_OK | MB_ICONERROR); }
        }
    }

    pub fn disconnect_tab(&mut self, id: u32, explicit_user: bool, refresh_ui: bool, immediate: bool) {
        let Some((disp, det, wc)) = self.tab_by_id_mut(id).map(|t| {
            (t.user_disconnecting, t.connecting_requested, t.connected_since, t.auto_disconnect_deadline) = (explicit_user, false, None, None);
            let (d, det, wc) = (t.rdp_dispatch, detach_tab_rdp_host(t), t.active_child_session_mode);
            (t.active_child_session_mode, t.connected_state) = (false, 0);
            (d, det, wc)
        }) else { return; };
        if disp != 0 && com_rdp::rdp_get_connected(disp) == 1 { com_rdp::rdp_disconnect(disp); }
        if let Some(rh) = det {
            if immediate { com_rdp::release_rdp_host(rh.host_hwnd, rh.rdp_dispatch, rh.atl_container, true); } else { self.schedule_host_release(rh); }
        }
        if wc { system_state::logoff_existing_child_session_async(); }
        if refresh_ui { self.apply_keep_awake(); self.update_poll_speed(); self.sync_tab_strip(); self.refresh_status(); self.invalidate_chrome(); }
    }

    fn disconnect_all_tabs_to_new_page(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_RECONNECT); }
        self.pending_reconnect_tab_id = None;
        while self.tabs.len() > 1 {
            let extra = self.tabs.pop().unwrap();
            if extra.rdp_dispatch != 0 && com_rdp::rdp_get_connected(extra.rdp_dispatch) == 1 { com_rdp::rdp_disconnect(extra.rdp_dispatch); }
            if let Some(rh) = detach_host_snapshot(&extra) { self.schedule_host_release(rh); }
            if extra.active_child_session_mode { system_state::logoff_existing_child_session_async(); }
            if extra.container_hwnd != 0 { unsafe { DestroyWindow(extra.container_hwnd); } }
        }
        if self.tabs.is_empty() { self.open_new_page_tab(); }
        else { let fid = self.tabs[0].id; self.disconnect_tab(fid, true, false, false); self.reset_tab_to_new_page(fid); self.apply_keep_awake(); self.update_poll_speed(); self.switch_to_tab(fid); }
    }

    fn on_poll_tick(&mut self) {
        if unsafe { GetTickCount64() }.saturating_sub(self.last_sys_query_ms) >= if self.any_tab_connected() { 3000 } else { 8000 } {
            self.refresh_system_cache();
        }
        let mut strip_dirty = false;
        let ids: Vec<u32> = self.tabs.iter().map(|t| t.id).collect();
        for id in ids {
            let Some((npv, dl, cs, disp, creq, lk)) = self.tabs.iter().find(|t| t.id == id).map(|t| (t.is_new_page, t.auto_disconnect_deadline, t.connected_state, t.rdp_dispatch, t.connecting_requested, t.lock_input)) else { continue; };
            if npv { continue; }
            if dl.is_some_and(|d| cs == 1 && Instant::now() >= d) {
                if let Some(t) = self.tab_by_id_mut(id) { t.auto_disconnect_deadline = None; }
                self.disconnect_tab(id, true, true, false); self.reset_tab_to_new_page(id);
                if self.active_tab_id == id { self.switch_to_tab(id); }
                continue;
            }
            if disp == 0 { continue; }
            let cur = com_rdp::rdp_get_connected(disp);
            if cur == cs { continue; }
            strip_dirty = true;
            if cur == 1 {
                if let Some(t) = self.tab_by_id_mut(id) {
                    (t.connected_state, t.connecting_requested, t.reconnect_attempts, t.connected_since) = (1, false, 0, Some(Instant::now()));
                    let mins = TIMER_MINUTES[t.timer_index.min(TIMER_MINUTES.len() - 1)];
                    t.auto_disconnect_deadline = (mins > 0).then(|| Instant::now() + Duration::from_secs(mins as u64 * 60));
                    if lk && t.host_hwnd != 0 { unsafe { EnableWindow(t.host_hwnd, 0); } }
                }
                self.apply_keep_awake(); self.refresh_system_cache(); self.update_poll_speed();
            } else if cur == 0 && (cs == 1 || cs == 2 || creq) {
                let reason = com_rdp::rdp_get_ext_reason(disp);
                let (unexp, wc, retry) = self.tab_by_id_mut(id).map(|t| {
                    let (u, w) = (!t.user_disconnecting, t.active_child_session_mode);
                    (t.connected_state, t.user_disconnecting, t.connecting_requested, t.connected_since, t.auto_disconnect_deadline, t.active_child_session_mode) = (0, false, false, None, None, false);
                    let r = u && t.auto_reconnect && t.reconnect_attempts < 3 && !com_rdp::is_terminal_disconnect_reason(reason);
                    if r { t.reconnect_attempts += 1; }
                    (u, w, r)
                }).unwrap_or((false, false, false));
                if let Some(rh) = self.tab_by_id_mut(id).and_then(detach_tab_rdp_host) { self.schedule_host_release(rh); }
                if wc && unexp { system_state::logoff_existing_child_session_async(); }
                self.apply_keep_awake(); self.update_poll_speed(); self.refresh_system_cache();
                if retry {
                    self.pending_reconnect_tab_id = Some(id);
                    unsafe { SetTimer(self.hwnd, TIMER_RECONNECT, 2000, 0); }
                    self.show_toast(t("连接中断，正在自动重连...", "Connection dropped, reconnecting..."), ToastKind::Warn);
                } else {
                    self.reset_tab_to_new_page(id);
                    if self.active_tab_id == id { self.switch_to_tab(id); }
                    if unexp && (cs == 2 || reason != 0) {
                        let desc = com_rdp::describe_disconnect_reason(reason);
                        if com_rdp::is_error_disconnect_reason(reason) {
                            self.queue_alert(format!("{desc}\r\n(Code {reason})"), MB_OK | MB_ICONWARNING);
                        } else {
                            self.show_toast(desc, ToastKind::Info);
                        }
                    }
                }
            } else if let Some(t) = self.tab_by_id_mut(id) { t.connected_state = cur; }
        }
        if strip_dirty { self.sync_tab_strip(); self.invalidate_chrome(); }
        else if !self.is_active_new_page() && self.active_tab().is_some_and(|t| t.connected_state == 1) {
            self.invalidate_chrome(); // Update live session timer badge once per second
        }
        self.refresh_status();
    }

    pub(crate) fn invalidate_chrome(&self) {
        if !self.is_mini_mode {
            let mut r = RECT::default();
            unsafe { GetClientRect(self.hwnd, &mut r); InvalidateRect(self.hwnd, &rc(0, 0, r.right, TITLEBAR_H), 0); }
        }
    }

    fn tray_nid(&self, flags: u32) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        (nid.cbSize, nid.hWnd, nid.uID, nid.uFlags) = (std::mem::size_of::<NOTIFYICONDATAW>() as u32, self.hwnd, 1, flags);
        nid
    }

    fn add_tray_icon(&mut self) {
        if self.tray_added { return; }
        let mut nid = self.tray_nid(NIF_MESSAGE | NIF_ICON | NIF_TIP);
        (nid.uCallbackMessage, nid.hIcon) = (WM_TRAYICON, self.icons.tray(IconBadgeState::Idle));
        write_wide_fixed(&mut nid.szTip, &format!("PipDesktop ({}) - Ctrl+Alt+P", self.opts.profile_name));
        if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) != 0 } { self.tray_added = true; self.last_badge = Some(IconBadgeState::Idle); }
    }

    fn update_tray_badge(&mut self, state: IconBadgeState) {
        if !self.tray_added || self.last_badge == Some(state) { return; }
        self.last_badge = Some(state);
        let mut nid = self.tray_nid(NIF_ICON);
        nid.hIcon = self.icons.tray(state);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid); }
    }

    fn remove_tray_icon(&mut self) {
        if self.tray_added { unsafe { Shell_NotifyIconW(NIM_DELETE, &self.tray_nid(0)); } self.tray_added = false; }
    }

    fn register_hotkeys(&mut self) {
        for (i, (id, vk)) in [(HK_VISIBILITY, VK_P), (HK_MINI, VK_M), (HK_LOCK, VK_L), (HK_GHOST, VK_G)].into_iter().enumerate() {
            if !self.hotkeys_reg[i] { self.hotkeys_reg[i] = unsafe { RegisterHotKey(self.hwnd, id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, vk) != 0 }; }
        }
    }

    fn unregister_hotkeys(&mut self) {
        for (i, id) in [HK_VISIBILITY, HK_MINI, HK_LOCK, HK_GHOST].into_iter().enumerate() {
            if self.hotkeys_reg[i] { unsafe { UnregisterHotKey(self.hwnd, id); } self.hotkeys_reg[i] = false; }
        }
    }

    pub fn minimize_to_tray(&mut self) {
        if self.prefs_visible { self.toggle_prefs_popover(false); }
        self.hide_mini_hud();
        unsafe { KillTimer(self.hwnd, TIMER_MINI_HUD); }
        if self.tray_pop_hwnd != 0 { unsafe { ShowWindow(self.tray_pop_hwnd, SW_HIDE); } }
        if !self.opts.headless_test && !self.switches[Sw::ANTIMIN].checked {
            self.set_sw(Sw::ANTIMIN, true);
            let _ = system_state::set_suppress_when_minimized(true);
        }
        if !self.opts.skip_tray_and_hotkey { self.add_tray_icon(); }
        self.hidden_in_tray = true;
        // Release GPU/D2D surfaces while hidden to minimize resident memory
        self.hide_tooltip();
        self.hide_toast();
        self.title_surf.release_resources();
        self.prefs_surf.release_resources();
        self.mini_hud_surf.release_resources();
        self.tray_pop_surf.release_resources();
        self.tip_surf.release_resources();
        self.toast_surf.release_resources();
        for tab in &self.tabs {
            if tab.new_page_hwnd != 0 { new_page::release_render_resources(tab.new_page_hwnd); }
        }
        if !self.opts.headless_test {
            system_state::set_taskbar_visible(self.hwnd, false);
            unsafe { ShowWindow(self.hwnd, SW_HIDE); }
            if self.tray_added && !self.tray_balloon_shown {
                self.tray_balloon_shown = true;
                let mut nid = self.tray_nid(NIF_INFO);
                nid.dwInfoFlags = NIIF_INFO;
                write_wide_fixed(&mut nid.szInfoTitle, "PipDesktop");
                write_wide_fixed(&mut nid.szInfo, t("已最小化到系统托盘，单击图标或按 Ctrl+Alt+P 恢复。", "Minimized to tray. Click icon or press Ctrl+Alt+P to restore."));
                unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid); }
            }
        }
    }

    pub fn restore_from_tray_or_back(&mut self) {
        if self.tray_pop_hwnd != 0 { unsafe { ShowWindow(self.tray_pop_hwnd, SW_HIDE); } }
        if self.hidden_in_tray {
            self.hidden_in_tray = false;
        }
        if self.is_mini_mode && !self.switches[Sw::TOPMOST].checked { self.set_topmost_switch(true); }
        if self.is_mini_mode && !self.opts.headless_test { unsafe { SetTimer(self.hwnd, TIMER_MINI_HUD, 60, 0); } }
        if !self.opts.headless_test {
            unsafe {
                ShowWindow(self.hwnd, if IsIconic(self.hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
                system_state::set_taskbar_visible(self.hwnd, true);
                SetForegroundWindow(self.hwnd); SetActiveWindow(self.hwnd);
            }
        }
        self.layout_all();
        self.invalidate_chrome();
        if let Some(tab) = self.active_tab() {
            unsafe {
                if tab.container_hwnd != 0 { InvalidateRect(tab.container_hwnd, std::ptr::null(), 0); }
                if tab.is_new_page && tab.new_page_hwnd != 0 { InvalidateRect(tab.new_page_hwnd, std::ptr::null(), 0); }
            }
        }
    }

    fn send_behind_host_windows(&mut self) {
        if self.switches[Sw::TOPMOST].checked { self.set_topmost_switch(false); }
        if self.switches[Sw::TRAYMIN].checked && self.tray_added { self.minimize_to_tray(); }
        else { unsafe { SetWindowPos(self.hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }
    }

    fn find_next_window_profile(&mut self) -> String {
        self.ini.reload_if_changed();
        for n in self.next_slot_hint..100 {
            let cand = format!("win{n}");
            if !cand.eq_ignore_ascii_case(&self.opts.profile_name) && !self.ini.has_section(&cand) { self.next_slot_hint = n + 1; return cand; }
        }
        format!("win{}", unsafe { GetTickCount64() } % 100000)
    }

    fn launch_profile_window(&self, profile: &str, auto_connect: bool, host: Option<&str>, user: Option<&str>, res: Option<usize>) {
        if let Ok(exe) = std::env::current_exe() {
            let mut cmd = std::process::Command::new(exe);
            cmd.arg("--profile").arg(profile);
            if auto_connect { cmd.arg("--autoconnect"); }
            if let Some(h) = host.filter(|s| !s.is_empty()) { cmd.arg("--host").arg(h); }
            if let Some(u) = user.filter(|s| !s.is_empty()) { cmd.arg("--user").arg(u); }
            if let Some(r) = res { cmd.arg("--res").arg(r.to_string()); }
            if let Err(e) = cmd.spawn() { msg_box(self.hwnd, &e.to_string(), "PipDesktop", MB_OK | MB_ICONERROR); }
        }
    }

    fn paint_titlebar(&mut self, hdc: HDC) {
        if self.is_mini_mode { return; }
        let mut r = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut r); }
        let w = (r.right - r.left).max(1);
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        if !self.title_surf.begin(w, TITLEBAR_H, dpi, false) { return; }
        let p = theme::palette();
        self.title_surf.clear(p.tabstrip);

        let (locked, res_idx, s_dot, s_timer) = self.active_tab().map(|t| {
            let dot = if t.connected_state == 1 { if t.lock_input { p.warn } else { p.success } }
                else if t.connected_state == 2 || t.connecting_requested { p.warn }
                else { p.text_muted };
            let timer = if t.connected_state == 1 {
                if let Some(dl) = t.auto_disconnect_deadline {
                    let rem = dl.saturating_duration_since(Instant::now()).as_secs();
                    format!("-{:02}:{:02}", rem / 60, rem % 60)
                } else if let Some(since) = t.connected_since {
                    let s = since.elapsed().as_secs();
                    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60) }
                    else { format!("{:02}:{:02}", s / 60, s % 60) }
                } else { String::new() }
            } else { String::new() };
            (t.lock_input, t.res_index, Some(dot), timer)
        }).unwrap_or((false, 1, None, String::new()));
        let h_dot = if self.cached_child_enabled && self.cached_svc_running { p.success } else { p.warn };
        let cs = TitlebarChromeState {
            res_label: PRESET_LABELS[res_idx.min(3)],
            session_timer: s_timer,
            locked, ghost: self.ghost_on, options_open: self.prefs_visible,
            health_dot: Some(h_dot),
            maximized: unsafe { IsZoomed(self.hwnd) != 0 },
            dark: theme::is_dark(),
            session_dot: s_dot,
        };
        self.tab_strip.paint_d2d(&mut self.title_surf, cs);
        self.title_surf.end_and_blit(hdc, 0, 0);
    }

}

fn detach_host_snapshot(t: &TabSession) -> Option<RetiredHost> {
    if t.host_hwnd == 0 && t.rdp_dispatch == 0 && t.atl_container == 0 { return None; }
    if t.host_hwnd != 0 {
        unsafe {
            EnableWindow(t.host_hwnd, 1);
            ShowWindow(t.host_hwnd, SW_HIDE);
            // Reparent to HWND_MESSAGE so DestroyWindow(container_hwnd) never synchronously tears down ActiveX RDP.
            SetParent(t.host_hwnd, HWND_MESSAGE);
        }
    }
    Some(RetiredHost { host_hwnd: t.host_hwnd, rdp_dispatch: t.rdp_dispatch, atl_container: t.atl_container })
}
fn detach_tab_rdp_host(t: &mut TabSession) -> Option<RetiredHost> { let rh = detach_host_snapshot(t)?; (t.host_hwnd, t.rdp_dispatch, t.atl_container) = (0, 0, 0); Some(rh) }
fn compute_tab_title(prof: &str, rm: bool, host: &str) -> String { if !rm && prof.eq_ignore_ascii_case("default") { t("本机隔离桌面", "Local Desktop").into() } else if !host.is_empty() { host.into() } else { prof.into() } }
fn is_rect_on_any_screen(r: RECT) -> bool {
    let hm = unsafe { MonitorFromPoint(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    hm != 0 && unsafe { GetMonitorInfoW(hm, &mut mi) != 0 } && r.right.min(mi.rcWork.right) - r.left.max(mi.rcWork.left) >= 100 && r.bottom.min(mi.rcWork.bottom) - r.top.max(mi.rcWork.top) >= 80
}
pub(crate) unsafe fn state_mut<'a>(hwnd: HWND) -> Option<&'a mut AppWindowState> {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppWindowState;
    (!p.is_null()).then(|| &mut *p)
}
pub(crate) unsafe fn register_wnd_class(once: &Once, hinst: HINSTANCE, name: &str, proc: WndProc) {
    once.call_once(|| {
        let cls = to_wide(name);
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW, lpfnWndProc: proc,
            cbClsExtra: 0, cbWndExtra: 0, hInstance: hinst,
            hIcon: 0, hCursor: LoadCursorW(0, IDC_ARROW as *const u16),
            hbrBackground: 0, lpszMenuName: std::ptr::null(),
            lpszClassName: cls.as_ptr(), hIconSm: 0,
        });
    });
}

// ============================================================================
// Tab Container WndProc
// ============================================================================

unsafe extern "system" fn tab_container_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            unsafe extern "system" fn resize_direct(c: HWND, lp: isize) -> i32 {
                let d = &*(lp as *const (HWND, i32, i32));
                if GetParent(c) == d.0 { MoveWindow(c, 0, 0, d.1.max(1), d.2.max(1), 1); }
                1
            }
            let (cw, ch) = unpack_point(lp);
            let payload = (hwnd, cw, ch);
            EnumChildWindows(hwnd, resize_direct, &payload as *const _ as isize);
            0
        }
        WM_NEWPAGE_LAUNCH | WM_NEWPAGE_MANAGE | WM_NEWPAGE_CREATE_PROFILE | WM_NEWPAGE_DELETE_PROFILE => {
            let p = GetParent(hwnd);
            if p != 0 {
                SendMessageW(p, msg, wp, lp)
            } else {
                // Free boxed payloads if container is orphaned to prevent leaks
                if lp != 0 {
                    match msg {
                        WM_NEWPAGE_LAUNCH => drop(Box::from_raw(lp as *mut LaunchRequest)),
                        WM_NEWPAGE_CREATE_PROFILE => drop(Box::from_raw(lp as *mut CreateProfilePayload)),
                        WM_NEWPAGE_DELETE_PROFILE => drop(Box::from_raw(lp as *mut String)),
                        _ => {}
                    }
                }
                0
            }
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let br = CreateSolidBrush(theme::palette().canvas.colorref());
            if br != 0 { FillRect(hdc, &ps.rcPaint, br); DeleteObject(br); }
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

// ============================================================================
// Main Frameless Window WndProc
// ============================================================================

unsafe extern "system" fn main_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_NCCREATE => {
            let cs = &*(lp as *const CREATESTRUCTW);
            let opts = if !cs.lpCreateParams.is_null() { (*Box::from_raw(cs.lpCreateParams as *mut LaunchOptions)).clone() } else { LaunchOptions::default() };
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(AppWindowState::new(hwnd, cs.hInstance, opts))) as isize);
            1
        }
        WM_NCCALCSIZE => {
            if wp != 0 && IsZoomed(hwnd) != 0 {
                let ncc = &mut *(lp as *mut NCCALCSIZE_PARAMS);
                let hm = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                if hm != 0 && GetMonitorInfoW(hm, &mut mi) != 0 {
                    ncc.rgrc[0] = mi.rcWork;
                }
            }
            0
        }
        WM_NCPAINT | WM_SYNCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => 0,
        WM_STYLECHANGING => {
            if wp == (GWL_STYLE as usize) && lp != 0 {
                let ss = &mut *(lp as *mut STYLESTRUCT);
                ss.styleNew &= !(WS_CAPTION | WS_SYSMENU);
            }
            0
        }
        WM_STYLECHANGED => 0,
        WM_DWMCOMPOSITIONCHANGED | WM_THEMECHANGED => {
            if msg == WM_DWMCOMPOSITIONCHANGED { disable_window_theme(hwnd); }
            theme::apply_backdrop(hwnd);
            if let Some(st) = state_mut(hwnd) {
                st.update_border_color();
                st.invalidate_chrome();
            }
            0
        }
        WM_NCACTIVATE => {
            // Never delegate WM_NCACTIVATE to DefWindowProcW (even when iconic) so uxtheme can never draw a Win7 caption bar.
            if let Some(st) = state_mut(hwnd) {
                if wp == 0 { st.hide_tooltip(); }
                st.invalidate_chrome();
            }
            1
        }
        WM_SETTEXT | WM_SETICON => {
            // Classic Chromium guard: temporarily clear WS_VISIBLE so DefWindowProcW never flashes a legacy Win7 titlebar.
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
            if (style & WS_VISIBLE) != 0 {
                SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !WS_VISIBLE) as isize);
                let res = DefWindowProcW(hwnd, msg, wp, lp);
                SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
                return res;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_NCHITTEST => {
            if let Some(st) = state_mut(hwnd) {
                let (sx, sy) = unpack_point(lp);
                let mut pt = POINT { x: sx, y: sy };
                ScreenToClient(hwnd, &mut pt);
                let mut rc_c = RECT::default();
                GetClientRect(hwnd, &mut rc_c);
                let (w, h) = (rc_c.right - rc_c.left, rc_c.bottom - rc_c.top);
                if !st.is_mini_mode && IsZoomed(hwnd) == 0 {
                    let b = 6;
                    let (left, right, top, bottom) = (pt.x < b, pt.x >= w - b, pt.y < b, pt.y >= h - b);
                    if top && left { return HTTOPLEFT; }
                    if top && right { return HTTOPRIGHT; }
                    if bottom && left { return HTBOTTOMLEFT; }
                    if bottom && right { return HTBOTTOMRIGHT; }
                    if left { return HTLEFT; }
                    if right { return HTRIGHT; }
                    if top { return HTTOP; }
                    if bottom { return HTBOTTOM; }
                }
                if !st.is_mini_mode && (0..TITLEBAR_H).contains(&pt.y) {
                    return st.tab_strip.hit_test_nc(pt.x, pt.y);
                }
                return HTCLIENT;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_NCRBUTTONDOWN | WM_NCRBUTTONUP | WM_NCLBUTTONUP => 0,
        WM_NCLBUTTONDBLCLK => {
            if (wp as isize) == HTCAPTION {
                ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
            }
            0
        }
        WM_NCLBUTTONDOWN => {
            let ht = wp as isize;
            let is_mini = state_mut(hwnd).is_some_and(|st| st.is_mini_mode);
            if ht == HTCAPTION || (!is_mini && (HTLEFT..=HTBOTTOMRIGHT).contains(&ht)) {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            0
        }
        WM_SETTINGCHANGE => {
            if let Some(st) = state_mut(hwnd) {
                st.animator.refresh_a11y();
                theme::apply_backdrop(hwnd);
                st.invalidate_chrome();
            }
            0
        }
        WM_DPICHANGED => {
            let dpi = (wp & 0xFFFF) as u32;
            if lp != 0 {
                let nr = &*(lp as *const RECT);
                SetWindowPos(hwnd, 0, nr.left, nr.top, nr.right - nr.left, nr.bottom - nr.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            if let Some(st) = state_mut(hwnd) {
                for tab in &st.tabs {
                    if tab.new_page_hwnd != 0 { new_page::on_dpi_changed(tab.new_page_hwnd, dpi); }
                }
                st.layout_all();
                st.invalidate_chrome();
            }
            0
        }
        WM_WINDOWPOSCHANGED => {
            if let Some(st) = state_mut(hwnd) {
                st.hide_tooltip();
                if st.mini_hud_visible { st.position_and_paint_mini_hud(); }
                if st.prefs_visible { st.position_and_paint_prefs(); }
                if !st.toast_text.is_empty() { st.position_and_paint_toast(); }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_ERASEBKGND => 1,
        WM_GETMINMAXINFO => {
            let m = &mut *(lp as *mut MINMAXINFO);
            (m.ptMinTrackSize.x, m.ptMinTrackSize.y) = (360, 240);
            let hm = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if hm != 0 && GetMonitorInfoW(hm, &mut mi) != 0 {
                m.ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                m.ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                m.ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                m.ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
                m.ptMaxTrackSize = m.ptMaxSize;
            }
            0
        }
        WM_SIZE => {
            if let Some(st) = state_mut(hwnd) {
                if wp == SIZE_MINIMIZED && st.switches[Sw::TRAYMIN].checked && st.tray_added && !st.hidden_in_tray {
                    st.minimize_to_tray();
                    return 0;
                }
                if wp != SIZE_MINIMIZED && st.hidden_in_tray {
                    st.hidden_in_tray = false;
                    system_state::set_taskbar_visible(hwnd, true);
                }
                st.layout_all();
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = unpack_point(lp);
            if let Some(st) = state_mut(hwnd) {
                ensure_mouse_leave(hwnd, &mut st.tracking_mouse);
                let (dirty, hand) = if !st.is_mini_mode && (0..TITLEBAR_H).contains(&y) {
                    st.tab_strip.on_mouse_move(x, y)
                } else {
                    (st.tab_strip.on_mouse_leave(), false)
                };
                set_hand_cursor(hand);
                if !st.is_mini_mode && (0..TITLEBAR_H).contains(&y) {
                    let hz = st.tab_strip.hovered_zone();
                    if let Some((txt, cx, by)) = st.tab_strip.tooltip_for_zone(hz) {
                        st.schedule_tooltip(txt, cx, by);
                    } else {
                        st.hide_tooltip();
                    }
                } else {
                    st.hide_tooltip();
                }
                if dirty { st.invalidate_chrome(); }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(st) = state_mut(hwnd) {
                st.tracking_mouse = false;
                st.hide_tooltip();
                if st.tab_strip.on_mouse_leave() { st.invalidate_chrome(); }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = unpack_point(lp);
            if let Some(st) = state_mut(hwnd) {
                if !st.is_mini_mode && (0..TITLEBAR_H).contains(&y) {
                    st.tab_strip.on_mouse_down(x, y);
                }
            }
            0
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let (x, y) = unpack_point(lp);
            let act = state_mut(hwnd).and_then(|st| {
                st.hide_tooltip();
                (!st.is_mini_mode && (0..TITLEBAR_H).contains(&y)).then(|| {
                    st.tab_strip.on_click_up(x, y, msg == WM_RBUTTONUP, msg == WM_MBUTTONUP)
                })
            }).unwrap_or(TitlebarAction::None);
            handle_titlebar_action(hwnd, act);
            0
        }
        WM_KEYDOWN => {
            if wp == VK_ESCAPE { if let Some(st) = state_mut(hwnd) { if st.prefs_visible { st.toggle_prefs_popover(false); } } }
            0
        }
        WM_HOTKEY => {
            if let Some(st) = state_mut(hwnd) {
                let hidden_or_min = st.hidden_in_tray || IsIconic(hwnd) != 0;
                match wp as i32 {
                    HK_VISIBILITY => if hidden_or_min || IsWindowVisible(hwnd) == 0 || GetForegroundWindow() != hwnd { st.restore_from_tray_or_back(); } else { st.send_behind_host_windows(); },
                    HK_MINI if !hidden_or_min => { let n = !st.is_mini_mode; st.toggle_mini_mode(n); }
                    HK_LOCK if !hidden_or_min => st.toggle_input_lock(),
                    HK_GHOST if !hidden_or_min || st.ghost_on => { let n = !st.ghost_on; st.apply_ghost_mode(n); }
                    _ => {}
                }
            }
            0
        }
        WM_TRAYICON => {
            match lp as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => if let Some(st) = state_mut(hwnd) {
                    if st.hidden_in_tray || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                        st.restore_from_tray_or_back();
                    } else if (lp as u32) == WM_LBUTTONUP {
                        st.minimize_to_tray();
                    }
                },
                WM_RBUTTONUP | WM_CONTEXTMENU => if let Some(st) = state_mut(hwnd) {
                    st.show_tray_popover();
                },
                _ => {}
            }
            0
        }
        WM_TIMER => {
            if let Some(st) = state_mut(hwnd) {
                match wp {
                    TIMER_ANIM => {
                        let mut dirty_prefs = false;
                        let active = st.animator.step_each(|k, v| {
                            if k == 90 { st.opacity_seg.anim_pos = v; dirty_prefs = true; }
                            else if (100..109).contains(&k) { st.switches[(k - 100) as usize].thumb_anim = v; dirty_prefs = true; }
                        });
                        if dirty_prefs && st.prefs_visible { st.position_and_paint_prefs(); }
                        if !active || !st.animator.is_active() { KillTimer(hwnd, TIMER_ANIM); }
                    }
                    TIMER_POLL => st.on_poll_tick(),
                    TIMER_MINI_HUD => st.poll_mini_hud_hover(),
                    TIMER_TOOLTIP => st.show_tooltip_now(),
                    TIMER_TOAST => st.hide_toast(),
                    TIMER_RECONNECT => {
                        KillTimer(hwnd, TIMER_RECONNECT);
                        if let Some(id) = st.pending_reconnect_tab_id.take() {
                            if st.tabs.iter().any(|t| t.id == id && !t.is_new_page && !t.is_active_or_connecting()) { st.connect_tab(id); }
                        }
                    }
                    TIMER_DEFERRED_DISPOSE => {
                        if let Some(rh) = st.retired_hosts.pop_front() { com_rdp::release_rdp_host(rh.host_hwnd, rh.rdp_dispatch, rh.atl_container, true); }
                        if st.retired_hosts.is_empty() { KillTimer(hwnd, TIMER_DEFERRED_DISPOSE); }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_NEWPAGE_LAUNCH => {
            if lp != 0 {
                let req = *Box::from_raw(lp as *mut LaunchRequest);
                if let Some(st) = state_mut(hwnd) { st.handle_launch_request(req); }
            }
            0
        }
        WM_NEWPAGE_MANAGE => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_OPEN_PROFILE_MANAGER, 0); 0 }
        WM_NEWPAGE_CREATE_PROFILE => {
            if lp != 0 {
                let payload = *Box::from_raw(lp as *mut CreateProfilePayload);
                if let Some(st) = state_mut(hwnd) { st.pending_profile_payload = Some(payload); }
            }
            PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_NEW_TAB_PROMPT_PROFILE, 0);
            0
        }
        WM_NEWPAGE_DELETE_PROFILE => {
            if lp != 0 {
                let name = *Box::from_raw(lp as *mut String);
                if let Some(st) = state_mut(hwnd) {
                    if !name.eq_ignore_ascii_case("default") && st.ini.remove_section(&name) {
                        st.ini.save(false);
                        for tab in &st.tabs {
                            if tab.new_page_hwnd != 0 { new_page::refresh_presets(tab.new_page_hwnd, &mut st.ini, true); }
                        }
                        st.show_toast(&format!("{}: {name}", t("已删除预设", "Deleted profile")), ToastKind::Info);
                    }
                }
            }
            0
        }
        WM_DEFERRED_CMD => { handle_deferred_cmd(hwnd, wp); 0 }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(st) = state_mut(hwnd) { st.paint_titlebar(hdc); }
            EndPaint(hwnd, &ps);
            0
        }
        WM_SYSCOMMAND => {
            match wp & 0xFFF0 {
                SC_KEYMENU | SC_MOUSEMENU => return 0,
                SC_CLOSE => if handle_close_request(hwnd) { return 0; },
                SC_MINIMIZE => if let Some(st) = state_mut(hwnd) {
                    if st.switches[Sw::TRAYMIN].checked && st.tray_added && !st.hidden_in_tray {
                        st.minimize_to_tray();
                        return 0;
                    }
                },
                _ => {}
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_CLOSE => { if !handle_close_request(hwnd) { DestroyWindow(hwnd); } 0 }
        WM_DESTROY => {
            // Take popup HWNDs out and drop `state_mut(hwnd)` BEFORE DestroyWindow so WA_INACTIVE never aliases `&mut AppWindowState`
            let popups = if let Some(st) = state_mut(hwnd) {
                for tid in [TIMER_POLL, TIMER_RECONNECT, TIMER_ANIM, TIMER_DEFERRED_DISPOSE, TIMER_MINI_HUD, TIMER_TOOLTIP, TIMER_TOAST] { KillTimer(hwnd, tid); }
                st.unregister_hotkeys(); st.remove_tray_icon(); system_state::set_keep_awake(false);
                [
                    std::mem::take(&mut st.prefs_hwnd),
                    std::mem::take(&mut st.mini_hud_hwnd),
                    std::mem::take(&mut st.tray_pop_hwnd),
                    std::mem::take(&mut st.tip_hwnd),
                    std::mem::take(&mut st.toast_hwnd),
                ]
            } else { [0; 5] };
            for ph in popups {
                if ph != 0 { DestroyWindow(ph); }
            }
            if let Some(st) = state_mut(hwnd) {
                let ids: Vec<u32> = st.tabs.iter().map(|t| t.id).collect();
                for id in ids { st.disconnect_tab(id, true, false, true); }
                while let Some(rh) = st.retired_hosts.pop_front() { com_rdp::release_rdp_host(rh.host_hwnd, rh.rdp_dispatch, rh.atl_container, true); }
                st.title_surf.release_resources();
                st.prefs_surf.release_resources();
                st.mini_hud_surf.release_resources();
                st.tray_pop_surf.release_resources();
                st.tip_surf.release_resources();
                st.toast_surf.release_resources();
            }
            PostQuitMessage(0);
            0
        }
        WM_NCDESTROY => {
            let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppWindowState;
            if !p.is_null() { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); drop(Box::from_raw(p)); }
            0
        }
        _ => {
            if msg != 0 {
                if let Some(st) = state_mut(hwnd) {
                    if st.taskbar_created_msg == msg && !st.opts.skip_tray_and_hotkey {
                        st.tray_added = false;
                        st.last_badge = None;
                        st.add_tray_icon();
                        st.refresh_status();
                        return 0;
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

unsafe fn handle_close_request(hwnd: HWND) -> bool {
    let Some(st) = state_mut(hwnd) else { return false };
    st.save_config();
    if st.force_exit { return false; }
    let has_sess = st.tabs.iter().any(|t| !t.is_new_page);
    if st.switches[Sw::CLOSENEWPAGE].checked && has_sess {
        if st.is_mini_mode { st.toggle_mini_mode(false); }
        st.disconnect_all_tabs_to_new_page();
        return true;
    }
    false
}

unsafe fn handle_titlebar_action(hwnd: HWND, act: TitlebarAction) {
    match act {
        TitlebarAction::None => {}
        TitlebarAction::BrandMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_BRAND_MENU, 0); }
        TitlebarAction::SelectTab(id) => if let Some(st) = state_mut(hwnd) { st.switch_to_tab(id); },
        TitlebarAction::CloseTab(id) => if let Some(st) = state_mut(hwnd) { st.close_tab(id); },
        TitlebarAction::NewTab => if let Some(st) = state_mut(hwnd) { st.open_new_page_tab(); },
        TitlebarAction::NewWindow => if let Some(st) = state_mut(hwnd) { let p = st.find_next_window_profile(); st.launch_profile_window(&p, false, None, None, None); },
        TitlebarAction::SessionResMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_RES_MENU, 0); }
        TitlebarAction::SessionLock => if let Some(st) = state_mut(hwnd) { st.toggle_input_lock(); },
        TitlebarAction::SessionGhost => if let Some(st) = state_mut(hwnd) { let n = !st.ghost_on; st.apply_ghost_mode(n); },
        TitlebarAction::SessionMini => if let Some(st) = state_mut(hwnd) { let n = !st.is_mini_mode; st.toggle_mini_mode(n); },
        TitlebarAction::SessionDisconnect => if let Some(st) = state_mut(hwnd) {
            let id = st.active_tab_id;
            st.disconnect_tab(id, true, true, false);
            st.reset_tab_to_new_page(id);
            st.switch_to_tab(id);
        },
        TitlebarAction::HealthMenu => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_SHOW_HEALTH_MENU, 0); }
        TitlebarAction::ToggleTheme => if let Some(st) = state_mut(hwnd) { let n = !theme::is_dark(); st.set_dark_theme(n); },
        TitlebarAction::ToggleOptions => if let Some(st) = state_mut(hwnd) {
            if !st.prefs_visible && unsafe { GetTickCount64() }.saturating_sub(st.prefs_closed_at) < 220 {
                return;
            }
            let n = !st.prefs_visible;
            st.toggle_prefs_popover(n);
        },
        TitlebarAction::MinimizeToTray => if let Some(st) = state_mut(hwnd) { st.minimize_to_tray(); },
        TitlebarAction::WinMinimize => if let Some(st) = state_mut(hwnd) {
            if st.switches[Sw::TRAYMIN].checked && st.tray_added {
                st.minimize_to_tray();
            } else {
                unsafe { ShowWindow(hwnd, SW_MINIMIZE); }
            }
        },
        TitlebarAction::WinMaximize => unsafe {
            ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
        },
        TitlebarAction::WinClose => unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0); },
    }
}

unsafe fn handle_deferred_cmd(hwnd: HWND, cmd: usize) {
    match cmd {
        CMD_SHOW_BRAND_MENU => {
            let Some((ax, ay)) = state_mut(hwnd).map(|st| st.tab_strip.brand_anchor()) else { return };
            let mut pt = POINT { x: ax, y: ay + 2 }; ClientToScreen(hwnd, &mut pt);
            let items = [
                MenuItem::item(1, t("新建工作页 (Tab)", "New Workspace Tab"), false),
                MenuItem::item(2, t("新建独立窗口", "New Window"), false),
                MenuItem::item(3, t("管理已保存预设...", "Manage Profiles..."), false),
                MenuItem::separator(),
                MenuItem::item(4, t("打开程序目录", "Open App Folder"), false),
                MenuItem::danger_item(5, t("彻底退出程序", "Exit Completely")),
            ];
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 196, &items) {
                match pick {
                    1 => if let Some(st) = state_mut(hwnd) { st.open_new_page_tab(); },
                    2 => if let Some(st) = state_mut(hwnd) { let p = st.find_next_window_profile(); st.launch_profile_window(&p, false, None, None, None); },
                    3 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_OPEN_PROFILE_MANAGER, 0); }
                    4 => { let _ = std::process::Command::new("explorer.exe").arg(current_exe_dir()).spawn(); }
                    5 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_EXIT_APP, 0); }
                    _ => {}
                }
            }
        }
        CMD_SHOW_HEALTH_MENU => {
            let Some((ax, ay, ce, sr, stxt, sid, ntabs)) = state_mut(hwnd).map(|st| {
                st.refresh_system_cache();
                let (ax, ay) = st.tab_strip.health_anchor();
                (ax, ay, st.cached_child_enabled, st.cached_svc_running, st.cached_svc_text.clone(), st.cached_child_sid, st.tabs.len())
            }) else { return };
            let mut pt = POINT { x: ax - 210, y: ay + 2 }; ClientToScreen(hwnd, &mut pt);
            let sid_s = sid.map(|s| s.to_string()).unwrap_or_else(|| "-".into());
            let items = [
                MenuItem::item(1, &format!("{} {}", t("子会话:", "Child Session:"), if ce { t("已启用", "On") } else { t("未启用", "Off") }), ce),
                MenuItem::item(2, &format!("TermService: {stxt} · SID {sid_s}"), sr),
                MenuItem::item(3, &format!("{} {ntabs}", t("打开标签页:", "Open tabs:")), false),
                MenuItem::separator(),
                MenuItem::item(4, t("开启子会话支持 (UAC)", "Enable Child Session (UAC)"), false),
                MenuItem::item(5, t("打开环境诊断...", "Open Diagnostics..."), false),
            ];
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 224, &items) {
                match pick {
                    4 => { let _ = system_state::run_elevated_action(hwnd, "--enable-child-session"); if let Some(st) = state_mut(hwnd) { st.refresh_system_cache(); st.invalidate_chrome(); } }
                    5 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_OPEN_DIAGNOSTICS, 0); }
                    _ => {}
                }
            }
        }
        CMD_SHOW_RES_MENU => {
            let Some((ax, ay, cur)) = state_mut(hwnd).map(|st| {
                let (ax, ay) = st.tab_strip.res_anchor();
                (ax, ay, st.active_tab().map(|t| t.res_index).unwrap_or(1))
            }) else { return };
            let mut pt = POINT { x: ax, y: ay }; ClientToScreen(hwnd, &mut pt);
            let items: Vec<MenuItem> = PRESETS.iter().enumerate().map(|(i, (w, h))| MenuItem::item(i + 1, &format!("{w}×{h}"), i == cur)).collect();
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 136, &items) {
                let idx = pick - 1;
                if let Some(st) = state_mut(hwnd) {
                    if let Some(tab) = st.active_tab_mut() {
                        if tab.connected_state == 1 && tab.rdp_dispatch != 0 {
                            let (tw, th) = PRESETS[idx];
                            if com_rdp::rdp_update_display_settings(tab.rdp_dispatch, tw, th).is_ok() { tab.res_index = idx; }
                        } else { tab.res_index = idx; }
                    }
                    st.invalidate_chrome();
                }
            }
        }
        CMD_TRIGGER_RESTART => if let Some(st) = state_mut(hwnd) {
            if let Some(id) = st.active_tab().filter(|t| !t.is_new_page).map(|t| t.id) {
                let was_c = st.tab_by_id_mut(id).map(|t| { t.reconnect_attempts = 0; t.active_child_session_mode }).unwrap_or(false);
                st.disconnect_tab(id, true, true, true);
                if was_c { system_state::logoff_existing_child_session(1500); }
                st.connect_tab(id);
            }
        },
        CMD_OPEN_DIAGNOSTICS => {
            let Some((hinst, icon)) = state_mut(hwnd).map(|st| (st.hinst, st.icons.window_icon)) else { return };
            dialogs::show_diagnostics_dialog(hwnd, hinst, icon, system_state::build_diagnostic_report);
        }
        CMD_DISABLE_CHILD_UAC => {
            let _ = system_state::run_elevated_action(hwnd, "--disable-child-session");
            if let Some(st) = state_mut(hwnd) { st.refresh_system_cache(); st.invalidate_chrome(); }
        }
        CMD_NEW_TAB_PROMPT_PROFILE => {
            let Some((hinst, def, payload)) = state_mut(hwnd).map(|st| {
                let pl = st.pending_profile_payload.take();
                let d = st.find_next_window_profile();
                (st.hinst, d, pl)
            }) else { return };
            // Borrow ended BEFORE modal dialog loop (zero re-entrant &mut AppWindowState aliasing)
            if let Some(name) = dialogs::show_prompt_profile_dialog(hwnd, hinst, &def) {
                if let Some(st) = state_mut(hwnd) {
                    st.ini.set_i32(&name, "Mode", 1);
                    if let Some(pl) = payload {
                        st.ini.set(&name, "RemoteHost", &pl.host);
                        if !pl.user.is_empty() { st.ini.set(&name, "RemoteUser", &pl.user); }
                        st.ini.set_i32(&name, "ResIndex", pl.res_index.min(PRESETS.len() - 1) as i32);
                    }
                    st.ini.save(false);
                    for tab in &st.tabs { if tab.new_page_hwnd != 0 { new_page::refresh_presets(tab.new_page_hwnd, &mut st.ini, true); } }
                    st.show_toast(&format!("{}: {name}", t("已保存预设", "Saved profile")), ToastKind::Success);
                }
            }
        },
        CMD_OPEN_PROFILE_MANAGER => {
            let Some((hinst, icon, cur_prof)) = state_mut(hwnd).map(|st| (st.hinst, st.icons.window_icon, st.opts.profile_name.clone())) else { return };
            let mut local_ini = crate::ini_store::IniStore::new(current_exe_dir().join("PipDesktop.ini"));
            let chosen = dialogs::show_profiles_dialog(hwnd, hinst, icon, &mut local_ini, &cur_prof);
            if let Some(st) = state_mut(hwnd) {
                st.ini.reload();
                for tab in &st.tabs { if tab.new_page_hwnd != 0 { new_page::refresh_presets(tab.new_page_hwnd, &mut st.ini, true); } }
                if let Some(p) = chosen { st.launch_profile_window(&p, true, None, None, None); }
            }
        },
        CMD_SHOW_ACTIONS_MENU => {
            let mut pt = POINT::default(); GetCursorPos(&mut pt);
            let user = current_username();
            let items = [
                MenuItem::item(1, t("打开子桌面开始菜单 (Win)", "Send Start Menu (Win)"), false),
                MenuItem::item(2, t("切换子桌面窗口 (AppSwitch)", "Send App Switcher"), false),
                MenuItem::item(3, t("打开子桌面通知中心", "Send Action Center"), false),
                MenuItem::separator(),
                MenuItem::item(4, &format!("{} ({user})", t("复制本机用户名", "Copy Username")), false),
                MenuItem::item(5, t("打开程序目录", "Open App Folder"), false),
                MenuItem::separator(),
                MenuItem::item(6, t("关闭系统子会话开关 (UAC)", "Disable Child Sessions (UAC)"), false),
                MenuItem::danger_item(7, t("彻底退出程序", "Exit Completely")),
            ];
            if let Some(pick) = show_popup_menu(hwnd, pt.x, pt.y, 224, &items) {
                match pick {
                    1..=3 => {
                        let d = state_mut(hwnd).and_then(|st| st.active_tab()).filter(|t| t.connected_state == 1).map(|t| t.rdp_dispatch).unwrap_or(0);
                        if d != 0 { let _ = com_rdp::rdp_send_remote_action(d, (pick + 2) as i32); }
                        else { msg_box(hwnd, t("请先连接桌面后再发送快捷操作。", "Connect to a desktop first."), "PipDesktop", MB_OK | MB_ICONINFORMATION); }
                    }
                    4 => {
                        copy_text_to_clipboard(&user);
                        if let Some(st) = state_mut(hwnd) { st.show_toast(&format!("{}: {user}", t("已复制用户名", "Copied username")), ToastKind::Success); }
                    }
                    5 => { let _ = std::process::Command::new("explorer.exe").arg(current_exe_dir()).spawn(); }
                    6 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_DISABLE_CHILD_UAC, 0); }
                    7 => { PostMessageW(hwnd, WM_DEFERRED_CMD, CMD_EXIT_APP, 0); }
                    _ => {}
                }
            }
        }
        CMD_SHOW_ALERT => {
            let alert = state_mut(hwnd).and_then(|st| st.pending_alerts.pop_front());
            if let Some((text, flags)) = alert {
                msg_box(hwnd, &text, "PipDesktop", flags);
            }
        }
        CMD_EXIT_APP => { if let Some(st) = state_mut(hwnd) { st.force_exit = true; } SendMessageW(hwnd, WM_CLOSE, 0, 0); }
        _ => {}
    }
}

pub fn create_main_window(opts: LaunchOptions) -> HWND {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        register_wnd_class(&REG_MAIN_ONCE, hinst, "PipDesktopMain", main_wnd_proc);
        let (headless, auto_conn, start_mini) = (opts.headless_test, opts.auto_connect, opts.start_mini);
        let (sx, sy, w, h) = (GetSystemMetrics(SM_CXSCREEN).max(1280), GetSystemMetrics(SM_CYSCREEN).max(800), 1160, 740);
        let (x, y) = if headless { (-32000, -32000) } else { ((sx - w) / 2, (sy - h) / 2) };
        let (cls, title) = (to_wide("PipDesktopMain"), to_wide("PipDesktop"));
        let hwnd = CreateWindowExW(
            if headless { WS_EX_TOOLWINDOW } else { WS_EX_APPWINDOW },
            cls.as_ptr(), title.as_ptr(),
            // Never include WS_CAPTION or WS_SYSMENU: eliminates every Windows/uxtheme path that paints a legacy Win7 Aero Basic titlebar.
            WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            x, y, w, h, 0, 0, hinst, Box::into_raw(Box::new(opts)) as *mut c_void,
        );
        if hwnd == 0 { return 0; }
        if let Some(st) = state_mut(hwnd) {
            SendMessageW(hwnd, WM_SETICON, 1, st.icons.window_icon as isize);
            SendMessageW(hwnd, WM_SETICON, 0, st.icons.window_icon as isize);
            st.init_child_windows_and_config();
            st.update_poll_speed();
        }
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE);
        ShowWindow(hwnd, if headless { SW_SHOWNOACTIVATE } else { SW_SHOWNORMAL });
        UpdateWindow(hwnd);
        if let Some(st) = state_mut(hwnd) {
            if start_mini && !st.is_mini_mode { st.toggle_mini_mode(true); }
            if auto_conn && st.active_tab_id != 0 && st.is_active_new_page() { let id = st.active_tab_id; st.connect_tab(id); }
            st.layout_all();
            RedrawWindow(hwnd, std::ptr::null(), 0, 0x0001 | 0x0080 | 0x0100); // RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW
        }
        hwnd
    }
}

pub fn run_message_loop() -> i32 {
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            if msg.message == WM_KEYDOWN && GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0 {
                let main_h = GetAncestor_root_main(msg.hwnd);
                if main_h != 0 {
                    let shift = GetKeyState(VK_SHIFT) < 0;
                    if handle_main_shortcut(main_h, msg.hwnd, msg.wParam, shift) { continue; }
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        msg.wParam as i32
    }
}

unsafe fn GetAncestor_root_main(mut h: HWND) -> HWND {
    let cls_target = to_wide("PipDesktopMain");
    let mut buf = [0u16; 32];
    extern "system" { fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32; }
    while h != 0 {
        let len = GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) as usize;
        if len > 0 && buf[..len] == cls_target[..len] { return h; }
        h = GetParent(h);
    }
    0
}

unsafe fn is_edit_hwnd(h: HWND) -> bool {
    if h == 0 { return false; }
    extern "system" { fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32; }
    let mut buf = [0u16; 16];
    let len = GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) as usize;
    len == 4
        && buf[..4].iter().zip(b"edit").all(|(&c, &b)| c < 128 && (c as u8).to_ascii_lowercase() == b)
}

unsafe fn handle_main_shortcut(main_h: HWND, focus_hwnd: HWND, vk: usize, shift: bool) -> bool {
    let Some(st) = state_mut(main_h) else { return false };
    // Never steal Ctrl+T/W/Tab from an active embedded RDP session
    if let Some(tab) = st.active_tab().filter(|t| !t.is_new_page && t.host_hwnd != 0) {
        if focus_hwnd == tab.host_hwnd || IsChild(tab.host_hwnd, focus_hwnd) != 0 { return false; }
    }
    // Preserve native Ctrl editing shortcuts inside EDIT inputs while still allowing Ctrl+Tab tab switching
    if vk != VK_TAB && is_edit_hwnd(focus_hwnd) { return false; }
    match vk {
        0x54 /* T */ if shift => { st.reopen_last_closed_tab(); true }
        0x54 /* T */ => { st.open_new_page_tab(); true }
        0x57 /* W */ => { let id = st.active_tab_id; st.close_tab(id); true }
        VK_TAB if !st.tabs.is_empty() => {
            let cur = st.tabs.iter().position(|t| t.id == st.active_tab_id).unwrap_or(0);
            let n = st.tabs.len();
            let next = if shift { (cur + n - 1) % n } else { (cur + 1) % n };
            let nid = st.tabs[next].id;
            st.switch_to_tab(nid);
            true
        }
        0x31..=0x39 /* 1..=9 */ => {
            let idx = (vk - 0x31).min(st.tabs.len().saturating_sub(1));
            if let Some(nid) = st.tabs.get(idx).map(|t| t.id) { st.switch_to_tab(nid); }
            true
        }
        _ => false,
    }
}

pub fn with_state<R>(hwnd: HWND, f: impl FnOnce(&mut AppWindowState) -> R) -> Option<R> {
    unsafe { state_mut(hwnd).map(f) }
}

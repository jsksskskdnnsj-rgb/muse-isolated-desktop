#![allow(non_snake_case, non_camel_case_types, dead_code)]

//! S3-Adaptive Centered Command Deck (`Direct2D` + `DirectWrite`).
//! Replaces the old 880×440 twin-card WinForms dialog with a single serene
//! Alabaster/Carbon focal deck: Local Child Hero + live aspect-ratio schematic,
//! inline expandable Remote/VM card with `EM_SETCUEBANNER`, and dynamic preset tiles.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Once};

use crate::d2d::{self, AlignH, AlignV, D2dSurface, TextStyle};
use crate::ini_store::IniStore;
use crate::model::{LaunchRequest, LaunchTargetKind, PRESETS, PRESET_LABELS};
use crate::strings::{is_english, t};
use crate::system_state;
use crate::theme::{self, Rgba};
use crate::ui_widgets::{MenuItem, PillBtn, PillVariant, Spring, UiAnimator, point_in_rect, show_popup_menu};
use crate::win32::*;

pub const WM_NEWPAGE_LAUNCH: u32 = WM_APP + 101;
pub const WM_NEWPAGE_MANAGE: u32 = WM_APP + 102;
pub const WM_NEWPAGE_CREATE_PROFILE: u32 = WM_APP + 103;
pub const WM_NEWPAGE_PROBE_RESULT: u32 = WM_APP + 104;
pub const WM_NEWPAGE_DELETE_PROFILE: u32 = WM_APP + 105;

pub struct CreateProfilePayload {
    pub host: String,
    pub user: String,
    pub res_index: usize,
}

const ANIM_TIMER_ID: usize = 1;
const PROBE_TIMER_ID: usize = 2;
const ID_HOST_EDIT: usize = 2001;
const ID_USER_EDIT: usize = 2002;
const EN_SETFOCUS: u32 = 0x0100;
const EN_KILLFOCUS: u32 = 0x0200;
const EN_CHANGE: u32 = 0x0300;
const WM_CHAR: u32 = 0x0102;

const RES_ASPECT: [f32; 4] = [1.60, 1.60, 1.778, 1.778];

const KEY_LAUNCH_PRIMARY: u64 = 1;
const KEY_LAUNCH_SPLIT: u64 = 2;
const KEY_REMOTE_TOGGLE: u64 = 3;
const KEY_REMOTE_CONN: u64 = 4;
const KEY_REMOTE_SAVE: u64 = 5;
const KEY_MANAGE: u64 = 6;
const KEY_EXPAND_ANIM: u64 = 7;
const KEY_REMOTE_TEST: u64 = 8;

#[derive(Clone)]
enum ProbeState { Idle, Probing, Ok(isize), Fail(isize) }

static REGISTER_ONCE: Once = Once::new();

struct CreateParams { hinst: HINSTANCE, parent: HWND }
struct EditSubState { prev_proc: usize, owner: HWND, buddy: HWND }

#[derive(Clone)]
struct RemotePreset {
    profile_name: String,
    title: String,
    host: String,
    user: String,
    res_index: usize,
    tile_rect: RECT,
    more_rect: RECT,
}

struct NewPageState {
    hwnd: HWND,
    parent_hwnd: HWND,
    hinst: HINSTANCE,
    surf: D2dSurface,
    edit_font: HFONT,
    edit_brush: HBRUSH,
    edit_brush_cr: u32,
    host_edit: HWND,
    user_edit: HWND,
    host_focused: bool,
    user_focused: bool,
    host_rect: RECT,
    user_rect: RECT,

    res_index: usize,
    res_chips: [RECT; 4],
    remote_expanded: bool,
    expand_anim: f32,
    pending_focus_host: bool,
    validation_err: String,

    hero_rect: RECT,
    schematic_rect: RECT,
    launch_btn: PillBtn,
    launch_split_btn: PillBtn,
    remote_card_rect: RECT,
    remote_hdr_rect: RECT,
    remote_conn_btn: PillBtn,
    remote_save_btn: PillBtn,
    remote_test_btn: PillBtn,
    probe_seq: Arc<AtomicU64>,
    probe_state: ProbeState,

    presets: Vec<RemotePreset>,
    presets_hdr_rect: RECT,
    manage_btn: PillBtn,
    hovered_preset: Option<usize>,
    hovered_more: Option<usize>,
    hovered_chip: Option<usize>,
    hovered_hdr: bool,

    animator: UiAnimator,
    hovered_key: Option<u64>,
    pressed_key: Option<u64>,
    tracking_mouse: bool,
    scroll_y: i32,
    max_scroll: i32,
    last_lang_en: bool,
    last_dpi: u32,
}

impl NewPageState {
    fn new(hwnd: HWND, params: &CreateParams) -> Self {
        let dpi = unsafe { GetDpiForWindow(hwnd).max(96) };
        let mut st = Self {
            hwnd, parent_hwnd: params.parent, hinst: params.hinst,
            surf: D2dSurface::new(),
            edit_font: theme::make_ui_font_weight_dpi(13, 400, false, dpi),
            edit_brush: 0, edit_brush_cr: 0,
            host_edit: 0, user_edit: 0, host_focused: false, user_focused: false,
            host_rect: RECT::default(), user_rect: RECT::default(),
            res_index: 1, res_chips: [RECT::default(); 4],
            remote_expanded: false, expand_anim: 0.0, pending_focus_host: false, validation_err: String::new(),
            hero_rect: RECT::default(), schematic_rect: RECT::default(),
            launch_btn: PillBtn::new(KEY_LAUNCH_PRIMARY as u32, "", PillVariant::Accent),
            launch_split_btn: PillBtn::new(KEY_LAUNCH_SPLIT as u32, "", PillVariant::Accent),
            remote_card_rect: RECT::default(), remote_hdr_rect: RECT::default(),
            remote_conn_btn: PillBtn::new(KEY_REMOTE_CONN as u32, "", PillVariant::Accent),
            remote_save_btn: PillBtn::new(KEY_REMOTE_SAVE as u32, "", PillVariant::Neutral),
            remote_test_btn: PillBtn::new(KEY_REMOTE_TEST as u32, "", PillVariant::Neutral),
            probe_seq: Arc::new(AtomicU64::new(0)),
            probe_state: ProbeState::Idle,
            presets: Vec::new(), presets_hdr_rect: RECT::default(),
            manage_btn: PillBtn::new(KEY_MANAGE as u32, "", PillVariant::Ghost),
            hovered_preset: None, hovered_more: None, hovered_chip: None, hovered_hdr: false,
            animator: UiAnimator::new(), hovered_key: None, pressed_key: None,
            tracking_mouse: false, scroll_y: 0, max_scroll: 0,
            last_lang_en: is_english(), last_dpi: dpi,
        };
        st.sync_theme_brush();
        st.create_edits();
        st.apply_labels();
        st
    }

    fn sync_theme_brush(&mut self) {
        let p = theme::palette();
        let bg = if p.dark { p.surface_alt } else { p.surface };
        let cr = bg.colorref();
        if self.edit_brush == 0 || self.edit_brush_cr != cr {
            unsafe {
                if self.edit_brush != 0 { DeleteObject(self.edit_brush); }
                self.edit_brush = CreateSolidBrush(cr);
            }
            self.edit_brush_cr = cr;
        }
    }

    fn create_edits(&mut self) {
        let (cls, empty) = (to_wide("EDIT"), to_wide(""));
        unsafe {
            self.host_edit = CreateWindowExW(
                0, cls.as_ptr(), empty.as_ptr(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL,
                0, 0, 120, 20, self.hwnd, ID_HOST_EDIT as HMENU, self.hinst, std::ptr::null_mut(),
            );
            self.user_edit = CreateWindowExW(
                0, cls.as_ptr(), empty.as_ptr(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL,
                0, 0, 120, 20, self.hwnd, ID_USER_EDIT as HMENU, self.hinst, std::ptr::null_mut(),
            );
            for ed in [self.host_edit, self.user_edit] {
                if ed != 0 { SendMessageW(ed, WM_SETFONT, self.edit_font as usize, 1); }
            }
            if self.host_edit != 0 && self.user_edit != 0 {
                install_edit_sub(self.host_edit, self.hwnd, self.user_edit);
                install_edit_sub(self.user_edit, self.hwnd, self.host_edit);
            }
        }
        self.apply_cue_banners();
    }

    fn apply_cue_banners(&self) {
        set_edit_cue_banner(self.host_edit, t("IP:端口 / Tailscale IP", "host:port or Tailscale IP"));
        set_edit_cue_banner(self.user_edit, t("远程用户名（留空由系统询问）", "Username (optional, prompted)"));
    }

    fn apply_labels(&mut self) {
        self.launch_btn.set_text(t("启动隔离桌面", "Launch Desktop"));
        self.launch_btn.radius = 8.0;
        self.launch_split_btn.radius = 8.0;
        self.remote_conn_btn.set_text(t("连接远程桌面", "Connect Remote"));
        self.remote_conn_btn.radius = 8.0;
        self.remote_save_btn.set_text(t("保存为预设", "Save Preset"));
        self.remote_save_btn.radius = 8.0;
        self.remote_test_btn.set_text(t("测试连通", "Test Port"));
        self.remote_test_btn.radius = 8.0;
        self.manage_btn.set_text(t("管理预设", "Manage"));
        self.apply_cue_banners();
        self.last_lang_en = is_english();
    }

    fn refresh_presets_from_ini(&mut self, ini: &mut IniStore) {
        ini.reload_if_changed();
        self.presets.clear();
        for sec in ini.section_names() {
            if sec.eq_ignore_ascii_case("app") || sec.eq_ignore_ascii_case("selftest") || sec.eq_ignore_ascii_case("default") {
                continue;
            }
            let mode = ini.get_i32(&sec, "Mode", 1);
            if mode != 1 { continue; }
            let host = ini.get_str(&sec, "RemoteHost", "");
            let user = ini.get_str(&sec, "RemoteUser", "");
            let ri = (ini.get_i32(&sec, "ResIndex", 1).max(0) as usize).min(PRESETS.len() - 1);
            self.presets.push(RemotePreset {
                profile_name: sec.clone(), title: sec, host, user, res_index: ri,
                tile_rect: RECT::default(), more_rect: RECT::default(),
            });
        }
        self.layout();
    }

    fn layout(&mut self) {
        let mut crc = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut crc); }
        let cw = (crc.right - crc.left).max(320);
        let ch = (crc.bottom - crc.top).max(260);

        let deck_max = if self.presets.len() >= 2 { 860 } else { 740 };
        let deck_w = (cw - 48).clamp(320, deck_max);
        let dx = (cw - deck_w) / 2;

        let wide_hero = deck_w >= 620;
        let hero_h = if wide_hero { 226 } else { 256 };
        let rem_hdr_h = 54;
        let rem_body_h = (186.0 * self.expand_anim.clamp(0.0, 1.0)).round() as i32;
        let rem_h = rem_hdr_h + rem_body_h;

        let preset_cols = if deck_w >= 640 { 2 } else { 1 };
        let preset_rows = if self.presets.is_empty() { 0 } else { (self.presets.len() + preset_cols - 1) / preset_cols };
        let presets_h = if preset_rows > 0 { 38 + preset_rows as i32 * 82 } else { 0 };

        let gap = 14;
        let total_h = hero_h + gap + rem_h + if presets_h > 0 { 22 + presets_h } else { 0 };
        let base_y = if total_h + 64 < ch { ((ch - total_h) / 2 - 12).max(28) } else { 28 };
        self.max_scroll = (total_h + 56 - ch).max(0);
        self.scroll_y = self.scroll_y.clamp(0, self.max_scroll);
        let y0 = base_y - self.scroll_y;

        // 1. Hero Card
        self.hero_rect = rc(dx, y0, deck_w, hero_h);
        let (hx, hy) = (self.hero_rect.left, self.hero_rect.top);
        let left_w = if wide_hero { ((deck_w as f32 * 0.56).round() as i32).max(340) } else { deck_w - 48 };
        let pad_x = 26;

        // Inline resolution chips
        let chip_y = hy + 102;
        let mut cx = hx + pad_x;
        let chip_h = 28;
        for (i, label) in PRESET_LABELS.iter().enumerate() {
            let tw = (d2d::measure_text_dip(label, TextStyle::UI_12_TNUM) + 18.0).ceil() as i32;
            self.res_chips[i] = rc(cx, chip_y, tw, chip_h);
            cx += tw + 6;
        }

        // Single flat Graphite split-CTA: [启动隔离桌面 | ▾]
        let btn_y = hy + hero_h - 66;
        let cta_w = (d2d::measure_text_dip(&self.launch_btn.text, TextStyle::UI_13_MED) + 40.0).ceil() as i32;
        let cta_w = cta_w.clamp(138, (left_w - 42).max(120));
        self.launch_btn.rect = rc(hx + pad_x, btn_y, cta_w, 38);
        self.launch_split_btn.rect = rc(hx + pad_x + cta_w + 1, btn_y, 34, 38);

        // Right schematic stage
        if wide_hero {
            let sx = hx + left_w + 8;
            let sw = (hx + deck_w - 22 - sx).max(160);
            self.schematic_rect = rc(sx, hy + 22, sw, hero_h - 44);
        } else {
            self.schematic_rect = RECT::default();
        }

        // 2. Inline Expandable Remote / VM Card
        let ry = hy + hero_h + gap;
        self.remote_card_rect = rc(dx, ry, deck_w, rem_h);
        self.remote_hdr_rect = rc(dx, ry, deck_w, rem_hdr_h);
        let form_y = ry + rem_hdr_h + 6;
        let half_gap = 12;
        let field_w = ((deck_w - pad_x * 2 - half_gap) / 2).max(120);
        self.host_rect = rc(dx + pad_x, form_y + 22, field_w, 36);
        self.user_rect = rc(dx + pad_x + field_w + half_gap, form_y + 22, field_w, 36);

        let show_edits = self.remote_expanded && self.expand_anim > 0.65;
        unsafe {
            for (ed, er) in [(self.host_edit, self.host_rect), (self.user_edit, self.user_rect)] {
                if ed != 0 {
                    MoveWindow(ed, er.left + 10, er.top + 8, (er.right - er.left - 20).max(20), 20, 1);
                    ShowWindow(ed, if show_edits { SW_SHOW } else { SW_HIDE });
                }
            }
            if show_edits && self.pending_focus_host && self.host_edit != 0 {
                self.pending_focus_host = false;
                SetFocus(self.host_edit);
            }
        }

        let rbtn_y = form_y + 94;
        let rcw = (d2d::measure_text_dip(&self.remote_conn_btn.text, TextStyle::UI_13_MED) + 34.0).ceil() as i32;
        self.remote_conn_btn.rect = rc(dx + pad_x, rbtn_y, rcw.max(122), 36);
        let rsw = (d2d::measure_text_dip(&self.remote_save_btn.text, TextStyle::UI_13_MED) + 28.0).ceil() as i32;
        self.remote_save_btn.rect = rc(self.remote_conn_btn.rect.right + 10, rbtn_y, rsw.max(96), 36);
        let rtw = (d2d::measure_text_dip(&self.remote_test_btn.text, TextStyle::UI_13_MED) + 24.0).ceil() as i32;
        if deck_w >= 460 {
            self.remote_test_btn.rect = rc(self.remote_save_btn.rect.right + 8, rbtn_y, rtw.max(82), 36);
        } else {
            self.remote_test_btn.rect = rc(dx + pad_x, rbtn_y + 42, rtw.max(82), 30);
        }

        // 3. Saved Remote Presets Grid (hidden when empty — zero void!)
        if !self.presets.is_empty() {
            let py = ry + rem_h + 24;
            self.presets_hdr_rect = rc(dx, py, deck_w, 28);
            self.manage_btn.rect = rc(dx + deck_w - 72, py, 72, 26);
            let tgap = 12;
            let tw = (deck_w - tgap * (preset_cols as i32 - 1)) / preset_cols as i32;
            for (i, pr) in self.presets.iter_mut().enumerate() {
                let (r, c) = (i / preset_cols, i % preset_cols);
                let tx = dx + c as i32 * (tw + tgap);
                let ty = py + 36 + r as i32 * 82;
                pr.tile_rect = rc(tx, ty, tw, 70);
                pr.more_rect = rc(tx + tw - 38, ty + 20, 28, 30);
            }
        } else {
            self.presets_hdr_rect = RECT::default();
            self.manage_btn.rect = RECT::default();
        }
    }

    fn post_launch(&self, req: LaunchRequest) {
        unsafe {
            KillTimer(self.hwnd, PROBE_TIMER_ID);
            KillTimer(self.hwnd, ANIM_TIMER_ID);
        }
        self.probe_seq.fetch_add(1, Ordering::AcqRel);
        let boxed = Box::new(req);
        unsafe { PostMessageW(self.parent_hwnd, WM_NEWPAGE_LAUNCH, 0, Box::into_raw(boxed) as isize); }
    }

    fn trigger_local_launch(&self, kind: LaunchTargetKind) {
        self.post_launch(LaunchRequest {
            target_kind: kind, profile_name: "default".into(),
            is_remote_mode: false, remote_host: String::new(), remote_user: String::new(),
            res_index: self.res_index,
        });
    }

    fn trigger_remote_launch(&mut self, kind: LaunchTargetKind) -> Option<HWND> {
        let host = get_window_text_trimmed(self.host_edit);
        if host.is_empty() {
            self.validation_err = t("请先输入远程 IP 地址或主机名", "Enter a remote host or IP first").into();
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0); }
            return (self.host_edit != 0).then_some(self.host_edit);
        }
        self.validation_err.clear();
        let user = get_window_text_trimmed(self.user_edit);
        self.post_launch(LaunchRequest {
            target_kind: kind, profile_name: "custom".into(),
            is_remote_mode: true, remote_host: host, remote_user: user,
            res_index: self.res_index,
        });
        None
    }

    fn start_probe(&mut self, raw_host: String) {
        let host = raw_host.trim().to_string();
        if host.is_empty() {
            self.probe_state = ProbeState::Idle;
            self.validation_err = t("请先输入远程地址再测试连通", "Enter a host before testing").into();
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0); }
            return;
        }
        self.validation_err.clear();
        let req_id = self.probe_seq.fetch_add(1, Ordering::AcqRel) + 1;
        self.probe_state = ProbeState::Probing;
        system_state::probe_tcp_reachability_async(self.hwnd, host, WM_NEWPAGE_PROBE_RESULT, req_id, Arc::clone(&self.probe_seq));
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0); }
    }

    fn toggle_remote_expand(&mut self, expand: bool) {
        self.remote_expanded = expand;
        self.pending_focus_host = expand;
        self.validation_err.clear();
        self.probe_state = ProbeState::Idle;
        self.probe_seq.fetch_add(1, Ordering::AcqRel);
        self.animator.to(KEY_EXPAND_ANIM, self.expand_anim, if expand { 1.0 } else { 0.0 }, Spring::DRAWER);
        if self.animator.reduced { self.expand_anim = if expand { 1.0 } else { 0.0 }; }
        self.layout();
        self.ensure_timer();
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0); }
    }

    fn ensure_timer(&self) {
        if self.animator.is_active() { unsafe { SetTimer(self.hwnd, ANIM_TIMER_ID, 8, 0); } }
    }

    fn paint(&mut self) {
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        let hdc = unsafe { BeginPaint(self.hwnd, &mut ps) };
        let mut r = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut r); }
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };

        if w > 0 && h > 0 && self.surf.begin(w, h, dpi, false) {
            let p = theme::palette();
            self.surf.clear(p.canvas);

            // 1. Hero Card: Local Isolated Desktop
            let hr = self.hero_rect;
            let (hx, hy, hw, hh) = (hr.left as f32, hr.top as f32, (hr.right - hr.left) as f32, (hr.bottom - hr.top) as f32);
            self.surf.draw_card_shadow(hx, hy, hw, hh, 14.0, p.dark);
            self.surf.card(hx, hy, hw, hh, 14.0, p.surface, Some(p.border));
            if p.dark { self.surf.draw_line(hx + 16.0, hy + 0.5, hx + hw - 16.0, hy + 0.5, p.catchlight, 1.0, false); }

            let text_w = if self.schematic_rect.right > self.schematic_rect.left {
                (self.schematic_rect.left as f32 - hx - 40.0).max(200.0)
            } else {
                hw - 52.0
            };
            self.surf.draw_text(t("本机隔离桌面", "Isolated Local Desktop"), TextStyle::HERO_26, hx + 26.0, hy + 26.0, text_w, 34.0, p.text, AlignH::Left, AlignV::Center);
            self.surf.draw_text(t("独立后台桌面，AI 不抢主鼠标", "Dedicated background desktop · your cursor stays free"), TextStyle::UI_13, hx + 26.0, hy + 64.0, text_w, 22.0, p.text_secondary, AlignH::Left, AlignV::Center);

            // Resolution chips (connected tactile selector style)
            for (i, label) in PRESET_LABELS.iter().enumerate() {
                let cr = self.res_chips[i];
                let (cx, cy, cw_i, ch_i) = (cr.left as f32, cr.top as f32, (cr.right - cr.left) as f32, (cr.bottom - cr.top) as f32);
                let sel = self.res_index == i;
                let hov = self.hovered_chip == Some(i) && !sel;
                if sel {
                    self.surf.card(cx, cy, cw_i, ch_i, 7.0, if p.dark { p.accent_soft } else { p.accent_soft }, Some(Rgba(if p.dark { 140 } else { 90 }, p.accent.1, p.accent.2, p.accent.3)));
                    self.surf.draw_text(label, TextStyle::UI_12_TNUM, cx, cy, cw_i, ch_i, p.accent_text, AlignH::Center, AlignV::Center);
                } else {
                    if hov { self.surf.fill_rounded_rect(cx, cy, cw_i, ch_i, 7.0, p.surface_alt); }
                    else { self.surf.stroke_rounded_rect(cx + 0.5, cy + 0.5, cw_i - 1.0, ch_i - 1.0, 6.5, p.border, 1.0, false); }
                    self.surf.draw_text(label, TextStyle::UI_12_TNUM, cx, cy, cw_i, ch_i, if hov { p.text } else { p.text_muted }, AlignH::Center, AlignV::Center);
                }
            }

            // Primary split-CTA: flat #18181B Graphite (Light) / #F4F4F5 (Dark)
            self.launch_btn.paint_d2d(&mut self.surf, TextStyle::UI_13_MED);
            self.launch_split_btn.paint_d2d(&mut self.surf, TextStyle::UI_13_MED);
            let sr = self.launch_split_btn.rect;
            d2d::draw_icon_chevron(&self.surf, (sr.left + sr.right) as f32 * 0.5, (sr.top + sr.bottom) as f32 * 0.5, 11.5, 0, p.cta_ink());

            // Live aspect-ratio Dual-Cursor Schematic
            if self.schematic_rect.right > self.schematic_rect.left {
                let s = self.schematic_rect;
                d2d::draw_isolation_schematic(
                    &mut self.surf,
                    s.left as f32, s.top as f32,
                    (s.right - s.left) as f32, (s.bottom - s.top) as f32,
                    RES_ASPECT[self.res_index], self.remote_expanded, p.dark,
                );
            }

            // 2. Inline Expandable Remote / VM Card
            let rc_r = self.remote_card_rect;
            let (rx, ry, rw, rh) = (rc_r.left as f32, rc_r.top as f32, (rc_r.right - rc_r.left) as f32, (rc_r.bottom - rc_r.top) as f32);
            self.surf.draw_card_shadow(rx, ry, rw, rh, 14.0, p.dark);
            self.surf.card(rx, ry, rw, rh, 14.0, p.surface, Some(p.border));
            if self.hovered_hdr && !self.remote_expanded {
                self.surf.fill_rounded_rect(rx + 2.0, ry + 2.0, rw - 4.0, rh - 4.0, 12.0, p.hover_wash());
            }
            d2d::draw_icon_server(&self.surf, rx + 32.0, ry + 27.0, 16.0, if self.remote_expanded { p.accent } else { p.text_secondary });
            self.surf.draw_text(t("连接远程桌面 / 虚拟机", "Connect Remote Desktop / VM"), TextStyle::UI_14_SEMI, rx + 50.0, ry, rw - 110.0, 54.0, p.text, AlignH::Left, AlignV::Center);
            d2d::draw_icon_chevron(&self.surf, rx + rw - 28.0, ry + 27.0, 13.0, if self.remote_expanded { 1 } else { 0 }, p.text_muted);

            if self.expand_anim > 0.05 {
                self.surf.push_clip(rx, ry + 54.0, rw, (rh - 54.0).max(0.0));
                self.surf.draw_line(rx + 24.0, ry + 54.0, rx + rw - 24.0, ry + 54.0, p.border, 1.0, false);

                let lbl_y = ry + 60.0;
                let (h_r, u_r) = (self.host_rect, self.user_rect);
                self.surf.draw_text(t("目标地址", "Host / IP"), TextStyle::UI_12_MED, h_r.left as f32, lbl_y, 180.0, 18.0, p.text_secondary, AlignH::Left, AlignV::Center);
                self.surf.draw_text(t("用户名（可选）", "Username (optional)"), TextStyle::UI_12_MED, u_r.left as f32, lbl_y, 200.0, 18.0, p.text_secondary, AlignH::Left, AlignV::Center);

                for (er, foc, has_err) in [(h_r, self.host_focused, !self.validation_err.is_empty()), (u_r, self.user_focused, false)] {
                    let (ex, ey, ew, eh) = (er.left as f32, er.top as f32, (er.right - er.left) as f32, (er.bottom - er.top) as f32);
                    let bc = if has_err { p.danger } else if foc { p.accent_ring } else { p.border_strong };
                    let bg = if p.dark { p.surface_alt } else { p.surface };
                    self.surf.card(ex, ey, ew, eh, 8.0, bg, Some(bc));
                    if foc && !has_err { self.surf.stroke_rounded_rect(ex - 0.5, ey - 0.5, ew + 1.0, eh + 1.0, 8.5, Rgba(55, p.accent_ring.1, p.accent_ring.2, p.accent_ring.3), 2.0, false); }
                }

                let note_y = h_r.bottom as f32 + 6.0;
                if !self.validation_err.is_empty() {
                    self.surf.draw_text(&self.validation_err, TextStyle::UI_12_MED, rx + 26.0, note_y, rw - 52.0, 18.0, p.danger_text, AlignH::Left, AlignV::Center);
                } else {
                    match self.probe_state {
                        ProbeState::Probing => {
                            self.surf.draw_text(t("正在探测 TCP 端口连通性...", "Probing TCP reachability..."), TextStyle::UI_12_MED, rx + 26.0, note_y, rw - 52.0, 18.0, p.accent_text, AlignH::Left, AlignV::Center);
                        }
                        ProbeState::Ok(ms) => {
                            let msg = format!("{} · {} ms", t("端口连通", "Reachable"), ms);
                            self.surf.draw_text(&msg, TextStyle::UI_12_TNUM, rx + 26.0, note_y, rw - 52.0, 18.0, p.success_text, AlignH::Left, AlignV::Center);
                        }
                        ProbeState::Fail(code) => {
                            let msg = if code == -1 {
                                t("地址无效或 DNS 无法解析", "Invalid host or DNS lookup failed")
                            } else {
                                t("端口不可达（检查防火墙 / Tailscale / 家庭版未开 RDP）", "Port unreachable (check firewall, Tailscale, or Windows Home)")
                            };
                            self.surf.draw_text(msg, TextStyle::UI_12_MED, rx + 26.0, note_y, rw - 52.0, 18.0, p.warn_text, AlignH::Left, AlignV::Center);
                        }
                        ProbeState::Idle => {
                            self.surf.draw_text(t("支持 Tailscale IP:端口 · 凭据由 Windows 安全中心验证，密码不落盘", "Tailscale host:port supported · verified by Windows Security"), TextStyle::UI_12, rx + 26.0, note_y, rw - 52.0, 18.0, p.text_muted, AlignH::Left, AlignV::Center);
                        }
                    }
                }

                self.remote_conn_btn.paint_d2d(&mut self.surf, TextStyle::UI_13_MED);
                self.remote_save_btn.paint_d2d(&mut self.surf, TextStyle::UI_13_MED);
                self.remote_test_btn.paint_d2d(&mut self.surf, TextStyle::UI_13_MED);
                self.surf.pop_clip();
            }

            // 3. Saved Remote Presets Grid (zero dead void when empty!)
            if !self.presets.is_empty() {
                let ph = self.presets_hdr_rect;
                self.surf.draw_text(t("已保存的远程预设", "Saved Remote Profiles"), TextStyle::UI_13_SEMI, ph.left as f32 + 4.0, ph.top as f32, 300.0, 26.0, p.text_secondary, AlignH::Left, AlignV::Center);
                self.manage_btn.paint_d2d(&mut self.surf, TextStyle::UI_12_5_MED);

                for (i, pr) in self.presets.iter().enumerate() {
                    let tr = pr.tile_rect;
                    let (tx, ty, tw, th) = (tr.left as f32, tr.top as f32, (tr.right - tr.left) as f32, (tr.bottom - tr.top) as f32);
                    let hov = self.hovered_preset == Some(i) || self.hovered_more == Some(i);
                    self.surf.card(tx, ty, tw, th, 11.0, if hov { p.surface_alt } else { p.surface }, Some(if hov { p.border_strong } else { p.border }));
                    d2d::draw_icon_server(&self.surf, tx + 24.0, ty + th * 0.5, 16.0, p.accent);
                    self.surf.draw_text(&pr.title, TextStyle::UI_13_SEMI, tx + 44.0, ty + 14.0, tw - 92.0, 20.0, p.text, AlignH::Left, AlignV::Center);
                    let sub = format!("{} · {}", if pr.host.is_empty() { "RDP" } else { &pr.host }, PRESET_LABELS[pr.res_index.min(3)]);
                    self.surf.draw_text(&sub, TextStyle::UI_12_TNUM, tx + 44.0, ty + 36.0, tw - 92.0, 18.0, p.text_muted, AlignH::Left, AlignV::Center);
                    if hov {
                        let mr = pr.more_rect;
                        if self.hovered_more == Some(i) {
                            self.surf.fill_rounded_rect(mr.x_f(), mr.y_f(), mr.w_f(), mr.h_f(), 6.0, p.hover_wash_strong());
                        }
                        d2d::draw_icon_more(&self.surf, (mr.left + mr.right) as f32 * 0.5, (mr.top + mr.bottom) as f32 * 0.5, 15.0, p.text_secondary);
                    }
                }
            }

            self.surf.end_and_blit(hdc, 0, 0);
        }
        unsafe { EndPaint(self.hwnd, &ps); }
    }
}

trait RectFExt { fn x_f(self) -> f32; fn y_f(self) -> f32; fn w_f(self) -> f32; fn h_f(self) -> f32; }
impl RectFExt for RECT {
    fn x_f(self) -> f32 { self.left as f32 }
    fn y_f(self) -> f32 { self.top as f32 }
    fn w_f(self) -> f32 { (self.right - self.left) as f32 }
    fn h_f(self) -> f32 { (self.bottom - self.top) as f32 }
}

unsafe fn state_mut<'a>(hwnd: HWND) -> Option<&'a mut NewPageState> {
    let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NewPageState;
    (!p.is_null()).then(|| &mut *p)
}

unsafe fn install_edit_sub(edit: HWND, owner: HWND, buddy: HWND) {
    let prev = GetWindowLongPtrW(edit, GWLP_WNDPROC) as usize;
    let st = Box::new(EditSubState { prev_proc: prev, owner, buddy });
    SetWindowLongPtrW(edit, GWLP_USERDATA, Box::into_raw(st) as isize);
    SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_sub_proc as *const () as usize as isize);
}

unsafe extern "system" fn edit_sub_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let sp = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditSubState;
    if sp.is_null() { return DefWindowProcW(hwnd, msg, wp, lp); }
    let (prev, owner, buddy) = ((*sp).prev_proc, (*sp).owner, (*sp).buddy);
    match msg {
        WM_KEYDOWN if wp == VK_RETURN => {
            let focus_target = state_mut(owner).and_then(|st| st.trigger_remote_launch(LaunchTargetKind::CurrentTab));
            if let Some(he) = focus_target { SetFocus(he); }
            0
        }
        WM_KEYDOWN if wp == VK_TAB && GetKeyState(VK_CONTROL) >= 0 => { if buddy != 0 { SetFocus(buddy); } 0 }
        WM_CHAR if wp == VK_RETURN || (wp == VK_TAB && GetKeyState(VK_CONTROL) >= 0) => 0,
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev as isize);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(sp));
            CallWindowProcW(prev, hwnd, msg, wp, lp)
        }
        _ => CallWindowProcW(prev, hwnd, msg, wp, lp),
    }
}

fn hit_key(st: &NewPageState, x: i32, y: i32) -> Option<u64> {
    if point_in_rect(st.launch_btn.rect, x, y) { return Some(KEY_LAUNCH_PRIMARY); }
    if point_in_rect(st.launch_split_btn.rect, x, y) { return Some(KEY_LAUNCH_SPLIT); }
    if point_in_rect(st.remote_hdr_rect, x, y) { return Some(KEY_REMOTE_TOGGLE); }
    if st.remote_expanded && st.expand_anim > 0.65 {
        if point_in_rect(st.remote_conn_btn.rect, x, y) { return Some(KEY_REMOTE_CONN); }
        if point_in_rect(st.remote_save_btn.rect, x, y) { return Some(KEY_REMOTE_SAVE); }
        if point_in_rect(st.remote_test_btn.rect, x, y) { return Some(KEY_REMOTE_TEST); }
    }
    if !st.presets.is_empty() && point_in_rect(st.manage_btn.rect, x, y) { return Some(KEY_MANAGE); }
    None
}

unsafe fn set_btn_hover(st: &mut NewPageState, key: u64, target: f32) {
    match key {
        KEY_LAUNCH_PRIMARY => st.animator.to(key, st.launch_btn.hover, target, Spring::HOVER),
        KEY_LAUNCH_SPLIT => st.animator.to(key, st.launch_split_btn.hover, target, Spring::HOVER),
        KEY_REMOTE_CONN => st.animator.to(key, st.remote_conn_btn.hover, target, Spring::HOVER),
        KEY_REMOTE_SAVE => st.animator.to(key, st.remote_save_btn.hover, target, Spring::HOVER),
        KEY_REMOTE_TEST => st.animator.to(key, st.remote_test_btn.hover, target, Spring::HOVER),
        KEY_MANAGE => st.animator.to(key, st.manage_btn.hover, target, Spring::HOVER),
        _ => {}
    }
}

unsafe fn set_btn_press(st: &mut NewPageState, key: u64, down: bool) {
    let to = if down { 1.0 } else { 0.0 };
    let pk = 1000 + key;
    match key {
        KEY_LAUNCH_PRIMARY => st.animator.to(pk, st.launch_btn.press, to, Spring::PRESS),
        KEY_LAUNCH_SPLIT => st.animator.to(pk, st.launch_split_btn.press, to, Spring::PRESS),
        KEY_REMOTE_CONN => st.animator.to(pk, st.remote_conn_btn.press, to, Spring::PRESS),
        KEY_REMOTE_SAVE => st.animator.to(pk, st.remote_save_btn.press, to, Spring::PRESS),
        KEY_REMOTE_TEST => st.animator.to(pk, st.remote_test_btn.press, to, Spring::PRESS),
        KEY_MANAGE => st.animator.to(pk, st.manage_btn.press, to, Spring::PRESS),
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_NCCREATE => {
            let cs = &*(lp as *const CREATESTRUCTW);
            let params = &*(cs.lpCreateParams as *const CreateParams);
            let st = Box::new(NewPageState::new(hwnd, params));
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
            1
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => { if let Some(st) = state_mut(hwnd) { st.layout(); InvalidateRect(hwnd, std::ptr::null(), 0); } 0 }
        WM_CTLCOLOREDIT => {
            if let Some(st) = state_mut(hwnd) {
                let p = theme::palette();
                let bg = if p.dark { p.surface_alt } else { p.surface };
                SetBkMode(wp as HDC, OPAQUE);
                SetBkColor(wp as HDC, bg.colorref());
                SetTextColor(wp as HDC, p.text.colorref());
                return st.edit_brush;
            }
            0
        }
        WM_COMMAND => {
            let (cid, code) = ((wp & 0xFFFF) as usize, ((wp >> 16) & 0xFFFF) as u32);
            if let Some(st) = state_mut(hwnd) {
                if cid == ID_HOST_EDIT || cid == ID_USER_EDIT {
                    if code == EN_SETFOCUS || code == EN_KILLFOCUS {
                        if cid == ID_HOST_EDIT { st.host_focused = code == EN_SETFOCUS; } else { st.user_focused = code == EN_SETFOCUS; }
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    } else if code == EN_CHANGE && cid == ID_HOST_EDIT {
                        st.probe_seq.fetch_add(1, Ordering::AcqRel);
                        st.probe_state = ProbeState::Idle;
                        st.validation_err.clear();
                        let host = get_window_text_trimmed(st.host_edit);
                        if !host.is_empty() && st.remote_expanded {
                            SetTimer(hwnd, PROBE_TIMER_ID, 420, 0);
                        } else {
                            KillTimer(hwnd, PROBE_TIMER_ID);
                        }
                        InvalidateRect(hwnd, std::ptr::null(), 0);
                    }
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp >> 16) as i16) as i32;
            if let Some(st) = state_mut(hwnd) {
                if st.max_scroll > 0 {
                    st.scroll_y = (st.scroll_y - delta / 2).clamp(0, st.max_scroll);
                    st.layout();
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = unpack_point(lp);
            if let Some(st) = state_mut(hwnd) {
                ensure_mouse_leave(hwnd, &mut st.tracking_mouse);
                let hchip = st.res_chips.iter().position(|&r| point_in_rect(r, x, y));
                let hkey = hit_key(st, x, y);
                let hhdr = !st.remote_expanded && point_in_rect(st.remote_hdr_rect, x, y);
                let mut hp = None;
                let mut hm = None;
                for (i, pr) in st.presets.iter().enumerate() {
                    if point_in_rect(pr.more_rect, x, y) { hm = Some(i); hp = Some(i); break; }
                    if point_in_rect(pr.tile_rect, x, y) { hp = Some(i); break; }
                }
                let in_edit_pad = st.remote_expanded && st.expand_anim > 0.65
                    && (point_in_rect(st.host_rect, x, y) || point_in_rect(st.user_rect, x, y));
                let hand = hchip.is_some() || hkey.is_some() || hp.is_some() || hm.is_some();
                if in_edit_pad {
                    SetCursor(LoadCursorW(0, IDC_IBEAM as *const u16));
                } else {
                    set_hand_cursor(hand);
                }
                let mut dirty = hchip != st.hovered_chip || hhdr != st.hovered_hdr || hp != st.hovered_preset || hm != st.hovered_more;
                st.hovered_chip = hchip; st.hovered_hdr = hhdr; st.hovered_preset = hp; st.hovered_more = hm;
                if hkey != st.hovered_key {
                    if let Some(old) = st.hovered_key { set_btn_hover(st, old, 0.0); }
                    if let Some(n) = hkey { set_btn_hover(st, n, 1.0); }
                    st.hovered_key = hkey;
                    st.ensure_timer();
                    dirty = true;
                }
                if dirty { InvalidateRect(hwnd, std::ptr::null(), 0); }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(st) = state_mut(hwnd) {
                st.tracking_mouse = false;
                st.hovered_chip = None; st.hovered_hdr = false; st.hovered_preset = None; st.hovered_more = None;
                if let Some(old) = st.hovered_key.take() { set_btn_hover(st, old, 0.0); st.ensure_timer(); }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = unpack_point(lp);
            if let Some(st) = state_mut(hwnd) {
                if st.remote_expanded && st.expand_anim > 0.65 {
                    if point_in_rect(st.host_rect, x, y) && st.host_edit != 0 {
                        SetFocus(st.host_edit);
                        return 0;
                    }
                    if point_in_rect(st.user_rect, x, y) && st.user_edit != 0 {
                        SetFocus(st.user_edit);
                        return 0;
                    }
                }
                if let Some(k) = hit_key(st, x, y) {
                    st.pressed_key = Some(k);
                    set_btn_press(st, k, true);
                    st.ensure_timer();
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = unpack_point(lp);
            let mut deferred_split = None;
            let mut deferred_more = None;
            let mut focus_target = None;
            if let Some(st) = state_mut(hwnd) {
                if let Some(pk) = st.pressed_key.take() {
                    set_btn_press(st, pk, false);
                    st.ensure_timer();
                    if hit_key(st, x, y) == Some(pk) {
                        match pk {
                            KEY_LAUNCH_PRIMARY => st.trigger_local_launch(LaunchTargetKind::CurrentTab),
                            KEY_LAUNCH_SPLIT => {
                                let mut pt = POINT { x: st.launch_btn.rect.left, y: st.launch_btn.rect.bottom + 4 };
                                ClientToScreen(hwnd, &mut pt);
                                deferred_split = Some((pt.x, pt.y));
                            }
                            KEY_REMOTE_TOGGLE => { let next = !st.remote_expanded; st.toggle_remote_expand(next); }
                            KEY_REMOTE_CONN => { focus_target = st.trigger_remote_launch(LaunchTargetKind::CurrentTab); }
                            KEY_REMOTE_SAVE => {
                                let host = get_window_text_trimmed(st.host_edit);
                                if host.is_empty() {
                                    st.validation_err = t("请先输入远程地址再保存预设", "Enter host before saving preset").into();
                                } else {
                                    st.validation_err.clear();
                                    let payload = Box::new(CreateProfilePayload {
                                        host,
                                        user: get_window_text_trimmed(st.user_edit),
                                        res_index: st.res_index,
                                    });
                                    SendMessageW(st.parent_hwnd, WM_NEWPAGE_CREATE_PROFILE, 0, Box::into_raw(payload) as isize);
                                }
                            }
                            KEY_REMOTE_TEST => {
                                KillTimer(hwnd, PROBE_TIMER_ID);
                                let host = get_window_text_trimmed(st.host_edit);
                                st.start_probe(host);
                            }
                            KEY_MANAGE => { SendMessageW(st.parent_hwnd, WM_NEWPAGE_MANAGE, 0, 0); }
                            _ => {}
                        }
                    }
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                } else if let Some(ci) = st.res_chips.iter().position(|&r| point_in_rect(r, x, y)) {
                    st.res_index = ci;
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                } else {
                    for pr in st.presets.clone() {
                        if point_in_rect(pr.more_rect, x, y) {
                            let mut pt = POINT { x: pr.more_rect.left, y: pr.more_rect.bottom + 4 };
                            ClientToScreen(hwnd, &mut pt);
                            deferred_more = Some((pt.x, pt.y, pr));
                            break;
                        }
                        if point_in_rect(pr.tile_rect, x, y) {
                            st.post_launch(LaunchRequest {
                                target_kind: LaunchTargetKind::CurrentTab,
                                profile_name: pr.profile_name, is_remote_mode: true,
                                remote_host: pr.host, remote_user: pr.user, res_index: pr.res_index,
                            });
                            break;
                        }
                    }
                }
            }
            if let Some(he) = focus_target { SetFocus(he); }
            if let Some((sx, sy)) = deferred_split {
                let items = [
                    MenuItem::item(1, t("在当前页打开", "Launch in this tab"), false),
                    MenuItem::item(2, t("在新标签页打开", "Open in new tab"), false),
                    MenuItem::item(3, t("在独立新窗口打开", "Open in new window"), false),
                ];
                if let Some(pick) = show_popup_menu(hwnd, sx, sy, 176, &items) {
                    if let Some(st) = state_mut(hwnd) {
                        st.trigger_local_launch(match pick { 2 => LaunchTargetKind::NewTab, 3 => LaunchTargetKind::NewWindow, _ => LaunchTargetKind::CurrentTab });
                    }
                }
            }
            if let Some((sx, sy, pr)) = deferred_more {
                let items = [
                    MenuItem::item(1, t("在当前页打开", "Open here"), false),
                    MenuItem::item(2, t("在新标签页打开", "Open in new tab"), false),
                    MenuItem::item(3, t("在独立窗口打开", "Open in new window"), false),
                    MenuItem::separator(),
                    MenuItem::item(4, t("测试端口连通", "Test port"), false),
                    MenuItem::item(5, t("管理预设...", "Manage profiles..."), false),
                    MenuItem::separator(),
                    MenuItem::danger_item(6, t("删除预设", "Delete preset")),
                ];
                if let Some(pick) = show_popup_menu(hwnd, sx, sy, 188, &items) {
                    if let Some(st) = state_mut(hwnd) {
                        match pick {
                            1..=3 => st.post_launch(LaunchRequest {
                                target_kind: match pick { 2 => LaunchTargetKind::NewTab, 3 => LaunchTargetKind::NewWindow, _ => LaunchTargetKind::CurrentTab },
                                profile_name: pr.profile_name, is_remote_mode: true,
                                remote_host: pr.host, remote_user: pr.user, res_index: pr.res_index,
                            }),
                            4 => {
                                if !st.remote_expanded { st.toggle_remote_expand(true); }
                                let w = to_wide(&pr.host);
                                if st.host_edit != 0 { SetWindowTextW(st.host_edit, w.as_ptr()); }
                                st.start_probe(pr.host);
                            }
                            5 => { SendMessageW(st.parent_hwnd, WM_NEWPAGE_MANAGE, 0, 0); }
                            6 => {
                                let name = Box::new(pr.profile_name);
                                SendMessageW(st.parent_hwnd, WM_NEWPAGE_DELETE_PROFILE, 0, Box::into_raw(name) as isize);
                            }
                            _ => {}
                        }
                    }
                }
            }
            0
        }
        WM_TIMER if wp == ANIM_TIMER_ID => {
            if let Some(st) = state_mut(hwnd) {
                let mut relayout = false;
                let active = st.animator.step_each(|k, v| match k {
                    KEY_EXPAND_ANIM => { st.expand_anim = v; relayout = true; }
                    KEY_LAUNCH_PRIMARY => st.launch_btn.hover = v,
                    KEY_LAUNCH_SPLIT => st.launch_split_btn.hover = v,
                    KEY_REMOTE_CONN => st.remote_conn_btn.hover = v,
                    KEY_REMOTE_SAVE => st.remote_save_btn.hover = v,
                    KEY_MANAGE => st.manage_btn.hover = v,
                    1001 => st.launch_btn.press = v,
                    1002 => st.launch_split_btn.press = v,
                    1004 => st.remote_conn_btn.press = v,
                    1005 => st.remote_save_btn.press = v,
                    1006 => st.manage_btn.press = v,
                    1008 => st.remote_test_btn.press = v,
                    KEY_REMOTE_TEST => st.remote_test_btn.hover = v,
                    _ => {}
                });
                if relayout { st.layout(); }
                if !active || !st.animator.is_active() { KillTimer(hwnd, ANIM_TIMER_ID); }
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            0
        }
        WM_TIMER if wp == PROBE_TIMER_ID => {
            KillTimer(hwnd, PROBE_TIMER_ID);
            if let Some(st) = state_mut(hwnd) {
                let host = get_window_text_trimmed(st.host_edit);
                if !host.is_empty() && st.remote_expanded {
                    st.start_probe(host);
                }
            }
            0
        }
        WM_NEWPAGE_PROBE_RESULT => {
            if let Some(st) = state_mut(hwnd) {
                if wp == st.probe_seq.load(Ordering::Acquire) as usize {
                    st.probe_state = if lp >= 0 { ProbeState::Ok(lp) } else { ProbeState::Fail(lp) };
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_SHOWWINDOW => {
            if wp == 0 {
                KillTimer(hwnd, PROBE_TIMER_ID);
                KillTimer(hwnd, ANIM_TIMER_ID);
                if let Some(st) = state_mut(hwnd) {
                    st.probe_seq.fetch_add(1, Ordering::AcqRel);
                }
            }
            0
        }
        WM_PAINT => { if let Some(st) = state_mut(hwnd) { st.paint(); } 0 }
        WM_NCDESTROY => {
            KillTimer(hwnd, PROBE_TIMER_ID);
            KillTimer(hwnd, ANIM_TIMER_ID);
            if let Some(ptr) = { let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NewPageState; (!p.is_null()).then_some(p) } {
                let mut b = Box::from_raw(ptr);
                b.probe_seq.fetch_add(1, Ordering::AcqRel);
                b.surf.release_resources();
                if b.edit_font != 0 { DeleteObject(b.edit_font); }
                if b.edit_brush != 0 { DeleteObject(b.edit_brush); }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn create(parent: HWND, hinst: HINSTANCE, _icon: HICON) -> HWND {
    unsafe {
        REGISTER_ONCE.call_once(|| {
            let cls = to_wide("PipNewPageD2D");
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: wnd_proc,
                cbClsExtra: 0, cbWndExtra: 0, hInstance: hinst,
                hIcon: 0, hCursor: LoadCursorW(0, IDC_ARROW as *const u16),
                hbrBackground: 0, lpszMenuName: std::ptr::null(),
                lpszClassName: cls.as_ptr(), hIconSm: 0,
            });
        });
        let cls = to_wide("PipNewPageD2D");
        let empty = to_wide("");
        let mut params = CreateParams { hinst, parent };
        CreateWindowExW(
            0, cls.as_ptr(), empty.as_ptr(),
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0, 0, 740, 480, parent, 0, hinst, &mut params as *mut _ as *mut c_void,
        )
    }
}

pub fn apply_language(hwnd: HWND, ini: &mut IniStore) {
    unsafe {
        if let Some(st) = state_mut(hwnd) {
            st.apply_labels();
            st.refresh_presets_from_ini(ini);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

pub fn refresh_presets(hwnd: HWND, ini: &mut IniStore, _force: bool) {
    unsafe {
        if let Some(st) = state_mut(hwnd) {
            st.refresh_presets_from_ini(ini);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

pub fn refresh_theme(hwnd: HWND) {
    unsafe {
        if let Some(st) = state_mut(hwnd) {
            st.sync_theme_brush();
            if st.host_edit != 0 { InvalidateRect(st.host_edit, std::ptr::null(), 1); }
            if st.user_edit != 0 { InvalidateRect(st.user_edit, std::ptr::null(), 1); }
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

pub fn release_render_resources(hwnd: HWND) {
    unsafe {
        if let Some(st) = state_mut(hwnd) { st.surf.release_resources(); }
    }
}

pub fn on_dpi_changed(hwnd: HWND, dpi: u32) {
    unsafe {
        let dpi = dpi.max(96);
        if let Some(st) = state_mut(hwnd) {
            if st.last_dpi == dpi { return; }
            let new_font = theme::make_ui_font_weight_dpi(13, 400, false, dpi);
            if new_font != 0 {
                let old_font = st.edit_font;
                st.edit_font = new_font;
                for ed in [st.host_edit, st.user_edit] {
                    if ed != 0 { SendMessageW(ed, WM_SETFONT, new_font as usize, 1); }
                }
                if old_font != 0 { DeleteObject(old_font); }
            }
            st.last_dpi = dpi;
            st.layout();
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

pub fn set_remote_mode_for_preview(hwnd: HWND, expanded: bool) {
    unsafe {
        if let Some(st) = state_mut(hwnd) {
            st.remote_expanded = expanded;
            st.expand_anim = if expanded { 1.0 } else { 0.0 };
            st.pending_focus_host = false;
            st.validation_err.clear();
            if expanded {
                if st.host_edit != 0 { let w = to_wide("192.168.1.50"); SetWindowTextW(st.host_edit, w.as_ptr()); }
                if st.user_edit != 0 { let w = to_wide("vmuser"); SetWindowTextW(st.user_edit, w.as_ptr()); }
            }
            st.layout();
            if expanded {
                if st.host_edit != 0 { InvalidateRect(st.host_edit, std::ptr::null(), 1); }
                if st.user_edit != 0 { InvalidateRect(st.user_edit, std::ptr::null(), 1); }
            }
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

#![allow(non_snake_case, non_camel_case_types)]

//! Extracted Direct2D popovers & overlays for `AppWindowState`:
//! - Floating 328px Preferences Popover (`PipPrefsPopover`)
//! - Frameless Mini PiP Dynamic Island Hover Pill (`PipMiniHud`)
//! - 280px Control-Center Tray Popover (`PipTrayPopover`)
//! - 420ms Delayed Click-Through Icon Tooltip (`PipTooltip`)
//! - 2.2s Non-Blocking Floating Toast Pill (`PipToast`)

use std::ffi::c_void;
use std::sync::Once;
use std::time::{Duration, Instant};

use crate::com_rdp;
use crate::d2d::{self, AlignH, AlignV, D2dSurface, TextStyle};
use crate::main_window::{
    AppWindowState, CMD_OPEN_DIAGNOSTICS, CMD_SHOW_ACTIONS_MENU, CMD_TRIGGER_RESTART,
    CMD_EXIT_APP, OPACITY_STOPS, PREFS_W, Sw, TIMER_ANIM, TIMER_TOAST, TIMER_TOOLTIP,
    WM_DEFERRED_CMD, register_wnd_class, state_mut,
};
use crate::model::TIMER_MINUTES;
use crate::strings::{self, t};
use crate::system_state;
use crate::theme::{self, Rgba};
use crate::ui_widgets::{MenuItem, Spring, ToggleSwitch, clamp_to_work_area, point_in_rect, show_popup_menu};
use crate::win32::*;

static REG_PREFS_ONCE: Once = Once::new();
static REG_HUD_ONCE: Once = Once::new();
static REG_TRAY_ONCE: Once = Once::new();
static REG_TIP_ONCE: Once = Once::new();
static REG_TOAST_ONCE: Once = Once::new();

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind { Info, Success, Warn }

fn create_popup(
    once: &Once,
    cls_name: &str,
    ex_style: u32,
    w: i32,
    h: i32,
    owner: HWND,
    hinst: HINSTANCE,
    proc: WndProc,
    ctx: *mut AppWindowState,
) -> HWND {
    unsafe {
        register_wnd_class(once, hinst, cls_name, proc);
        let (cls, empty) = (to_wide(cls_name), to_wide(""));
        CreateWindowExW(ex_style, cls.as_ptr(), empty.as_ptr(), WS_POPUP, 0, 0, w, h, owner, 0, hinst, ctx as *mut c_void)
    }
}

impl AppWindowState {
    // ========================================================================
    // Zero-Reflow Floating 328px Preferences Popover (`PipPrefsPopover`)
    // ========================================================================

    pub fn toggle_prefs_popover(&mut self, open: bool) {
        if open == self.prefs_visible { return; }
        self.hide_tooltip();
        self.prefs_visible = open;
        if open {
            if self.prefs_hwnd == 0 {
                let ctx = self as *mut Self;
                self.prefs_hwnd = create_popup(
                    &REG_PREFS_ONCE, "PipPrefsPopover",
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                    PREFS_W, 380, self.hwnd, self.hinst, prefs_wnd_proc, ctx,
                );
            }
            self.position_and_paint_prefs();
            let ph = self.prefs_hwnd;
            let headless = self.opts.headless_test;
            if ph != 0 {
                unsafe {
                    ShowWindow(ph, if headless { SW_SHOWNOACTIVATE } else { SW_SHOW });
                    if !headless { SetForegroundWindow(ph); }
                }
            }
        } else if self.prefs_hwnd != 0 {
            self.prefs_closed_at = unsafe { GetTickCount64() };
            self.prefs_tracking = false;
            let ph = self.prefs_hwnd;
            unsafe { ShowWindow(ph, SW_HIDE); }
        }
        self.invalidate_chrome();
    }

    fn compute_prefs_layout(&mut self) -> i32 {
        let mut y = 14;
        self.prefs_lang_rect = rc(PREFS_W - 16 - 76, y, 76, 26);
        y += 40;
        for i in 0..4 {
            self.switches[i].rect = rc(16, y, PREFS_W - 32, 34);
            self.switches[i].visible = true;
            y += 34;
        }
        y += 34;
        self.opacity_seg.rect = rc(16, y, PREFS_W - 32, 30);
        y += 64;
        let (cw, ch) = (32, 22);
        self.prefs_corner_rects[3] = rc(16, y, cw, ch);
        self.prefs_corner_rects[1] = rc(16 + cw + 4, y, cw, ch);
        self.prefs_corner_rects[2] = rc(16, y + ch + 4, cw, ch);
        self.prefs_corner_rects[0] = rc(16 + cw + 4, y + ch + 4, cw, ch);
        self.prefs_timer_rect = rc(104, y + 6, PREFS_W - 120, 34);
        y += ch * 2 + 20;

        self.prefs_adv_hdr_rect = rc(16, y, PREFS_W - 32, 32);
        y += 34;
        for i in 4..9 {
            self.switches[i].visible = self.prefs_advanced_open;
            if self.prefs_advanced_open {
                self.switches[i].rect = rc(16, y, PREFS_W - 32, 32);
                y += 32;
            }
        }
        if self.prefs_advanced_open {
            y += 8;
            self.prefs_diag_rect = rc(16, y, (PREFS_W - 40) / 2, 30);
            self.prefs_actions_rect = rc(16 + (PREFS_W - 40) / 2 + 8, y, (PREFS_W - 40) / 2, 30);
            y += 38;
        } else {
            self.prefs_diag_rect = RECT::default();
            self.prefs_actions_rect = RECT::default();
        }
        y + 12
    }

    pub(crate) fn position_and_paint_prefs(&mut self) {
        if self.prefs_hwnd == 0 { return; }
        let content_h = self.compute_prefs_layout();
        let (pw, ph) = (PREFS_W + 12, content_h + 12);
        self.prefs_size = (pw, ph);
        let (ax, ay) = self.tab_strip.options_anchor();
        let mut pt = POINT { x: ax - PREFS_W + 10, y: ay + 2 };
        unsafe { ClientToScreen(self.hwnd, &mut pt); }
        self.prefs_pos = clamp_to_work_area(pt, pw, ph, POINT { x: pt.x - 6, y: pt.y - 4 });

        let p = theme::palette();
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        if !self.prefs_surf.begin(pw, ph, dpi, true) { return; }
        self.prefs_surf.clear(Rgba(0, 0, 0, 0));
        let (ix, iy, iw, ih) = (6.0f32, 4.0f32, PREFS_W as f32, content_h as f32);
        if !p.dark { self.prefs_surf.draw_card_shadow(ix, iy, iw, ih, 12.0, false); }
        let bg = if p.dark { Rgba(244, 22, 22, 26) } else { Rgba(250, 255, 255, 255) };
        self.prefs_surf.card(ix, iy, iw, ih, 12.0, bg, Some(p.border_strong));

        self.prefs_surf.draw_text(t("偏好设置", "Preferences"), TextStyle::UI_14_SEMI, ix + 16.0, iy + 13.0, 180.0, 26.0, p.text, AlignH::Left, AlignV::Center);
        let lr = self.prefs_lang_rect;
        let lhov = self.prefs_hover == Some(1);
        self.prefs_surf.card(ix + lr.left as f32, iy + lr.top as f32, (lr.right - lr.left) as f32, (lr.bottom - lr.top) as f32, 6.0, if lhov { p.surface_alt } else { p.track }, Some(p.border));
        self.prefs_surf.draw_text(if strings::is_english() { "EN / 中" } else { "中 / EN" }, TextStyle::UI_12_MED, ix + lr.left as f32, iy + lr.top as f32, (lr.right - lr.left) as f32, (lr.bottom - lr.top) as f32, p.text, AlignH::Center, AlignV::Center);

        let draw_sw = |surf: &mut D2dSurface, sw: &ToggleSwitch, hov: bool| {
            let mut tmp = sw.clone();
            tmp.rect = rc(sw.rect.left + 6, sw.rect.top + 4, sw.rect.right - sw.rect.left, sw.rect.bottom - sw.rect.top);
            tmp.hover = if hov { 1.0 } else { 0.0 };
            tmp.paint_d2d(surf, TextStyle::UI_13);
        };
        for i in 0..4 { draw_sw(&mut self.prefs_surf, &self.switches[i], self.prefs_hover == Some(10 + i)); }

        let div1_y = iy + self.switches[3].rect.bottom as f32 + 6.0;
        self.prefs_surf.draw_line(ix + 16.0, div1_y, ix + iw - 16.0, div1_y, p.border, 1.0, false);
        self.prefs_surf.draw_text(t("窗口透明度", "Window Opacity"), TextStyle::UI_12_MED, ix + 16.0, div1_y + 8.0, 200.0, 18.0, p.text_secondary, AlignH::Left, AlignV::Center);

        let mut seg = self.opacity_seg.clone();
        seg.rect = rc(seg.rect.left + 6, seg.rect.top + 4, seg.rect.right - seg.rect.left, seg.rect.bottom - seg.rect.top);
        seg.paint_d2d(&mut self.prefs_surf, TextStyle::UI_12_TNUM);

        let c_lbl_y = iy + self.opacity_seg.rect.bottom as f32 + 12.0;
        self.prefs_surf.draw_text(t("迷你吸附角", "Mini Corner"), TextStyle::UI_12_MED, ix + 16.0, c_lbl_y, 90.0, 18.0, p.text_secondary, AlignH::Left, AlignV::Center);
        self.prefs_surf.draw_text(t("定时断开", "Auto-Disconnect"), TextStyle::UI_12_MED, ix + 104.0, c_lbl_y, 160.0, 18.0, p.text_secondary, AlignH::Left, AlignV::Center);

        for (ci, &cr) in self.prefs_corner_rects.iter().enumerate() {
            let sel = self.corner_index == ci;
            let hov = self.prefs_hover == Some(20 + ci);
            let bg_c = if sel { p.cta_bg() } else if hov { p.hover_wash_strong() } else { p.track };
            self.prefs_surf.card(ix + cr.left as f32, iy + cr.top as f32, (cr.right - cr.left) as f32, (cr.bottom - cr.top) as f32, 4.0, bg_c, Some(p.border));
            let rx = if ci == 0 || ci == 1 { 21.0 } else { 7.0 };
            let ry = if ci == 1 || ci == 3 { 6.0 } else { 14.0 };
            self.prefs_surf.fill_rounded_rect(ix + cr.left as f32 + rx - 2.0, iy + cr.top as f32 + ry - 1.5, 6.0, 4.0, 1.5, if sel { p.cta_ink() } else { p.text_muted });
        }

        let tr = self.prefs_timer_rect;
        let t_lbl = match self.active_tab().map(|t| t.timer_index).unwrap_or(0) {
            1 => t("15 分钟", "15 min"),
            2 => t("30 分钟", "30 min"),
            3 => t("1 小时", "1 hour"),
            4 => t("2 小时", "2 hours"),
            _ => t("不限时", "Unlimited"),
        };
        let thov = self.prefs_hover == Some(30);
        self.prefs_surf.card(ix + tr.left as f32, iy + tr.top as f32, (tr.right - tr.left) as f32, (tr.bottom - tr.top) as f32, 7.0, if thov { p.surface_alt } else { p.track }, Some(p.border));
        self.prefs_surf.draw_text(t_lbl, TextStyle::UI_12_5_MED, ix + tr.left as f32 + 10.0, iy + tr.top as f32, (tr.right - tr.left - 30) as f32, (tr.bottom - tr.top) as f32, p.text, AlignH::Left, AlignV::Center);
        d2d::draw_icon_chevron(&self.prefs_surf, ix + tr.right as f32 - 14.0, iy + (tr.top + tr.bottom) as f32 * 0.5, 10.5, 0, p.text_muted);

        let ah = self.prefs_adv_hdr_rect;
        self.prefs_surf.draw_line(ix + 16.0, iy + ah.top as f32 - 2.0, ix + iw - 16.0, iy + ah.top as f32 - 2.0, p.border, 1.0, false);
        if self.prefs_hover == Some(40) {
            self.prefs_surf.fill_rounded_rect(ix + 10.0, iy + ah.top as f32 + 2.0, iw - 20.0, 28.0, 6.0, p.hover_wash());
        }
        d2d::draw_icon_chevron(&self.prefs_surf, ix + 22.0, iy + (ah.top + ah.bottom) as f32 * 0.5, 10.5, if self.prefs_advanced_open { 0 } else { 2 }, p.text_muted);
        self.prefs_surf.draw_text(t("高级与诊断", "Advanced & Diagnostics"), TextStyle::UI_12_5_MED, ix + 34.0, iy + ah.top as f32, 220.0, 32.0, p.text_secondary, AlignH::Left, AlignV::Center);

        if self.prefs_advanced_open {
            for i in 4..9 { draw_sw(&mut self.prefs_surf, &self.switches[i], self.prefs_hover == Some(10 + i)); }
            for (rect, label, hid) in [
                (self.prefs_diag_rect, t("环境诊断", "Diagnostics"), 50),
                (self.prefs_actions_rect, t("快捷操作 ▾", "Actions ▾"), 51),
            ] {
                let hov = self.prefs_hover == Some(hid);
                self.prefs_surf.card(ix + rect.left as f32, iy + rect.top as f32, (rect.right - rect.left) as f32, (rect.bottom - rect.top) as f32, 7.0, if hov { p.control_hover } else { p.surface_alt }, Some(p.border));
                self.prefs_surf.draw_text(label, TextStyle::UI_12_5_MED, ix + rect.left as f32, iy + rect.top as f32, (rect.right - rect.left) as f32, (rect.bottom - rect.top) as f32, p.text, AlignH::Center, AlignV::Center);
            }
        }
        self.prefs_surf.end_to_layered_window(self.prefs_hwnd, self.prefs_pos.x, self.prefs_pos.y, 255);
    }

    pub fn composite_prefs_for_preview(&mut self, dst_hdc: HDC) {
        if !self.prefs_visible || self.prefs_hwnd == 0 { return; }
        let (ax, ay) = self.tab_strip.options_anchor();
        let dx = (ax - PREFS_W + 4).max(8);
        let dy = ay - 2;
        let (pw, ph) = self.prefs_size;
        let src_dc = self.prefs_surf.raw_dc();
        if src_dc != 0 && pw > 0 && ph > 0 {
            extern "system" {
                fn AlphaBlend(hdcDest: HDC, xoriginDest: i32, yoriginDest: i32, wDest: i32, hDest: i32, hdcSrc: HDC, xoriginSrc: i32, yoriginSrc: i32, wSrc: i32, hSrc: i32, ftn: BLENDFUNCTION) -> i32;
            }
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA };
            unsafe { AlphaBlend(dst_hdc, dx, dy, pw, ph, src_dc, 0, 0, pw, ph, bf); }
        }
    }

    // ========================================================================
    // Frameless Mini PiP Dynamic Island Hover Pill (`PipMiniHud`)
    // ========================================================================

    pub(crate) fn position_and_paint_mini_hud(&mut self) {
        if !self.is_mini_mode || self.opts.headless_test { return; }
        if self.mini_hud_hwnd == 0 {
            let ctx = self as *mut Self;
            self.mini_hud_hwnd = create_popup(
                &REG_HUD_ONCE, "PipMiniHud",
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE,
                236, 36, self.hwnd, self.hinst, mini_hud_wnd_proc, ctx,
            );
        }
        if self.mini_hud_hwnd == 0 { return; }
        let mut wr = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut wr); }
        let (pw, ph) = (236, 36);
        let px = wr.left + ((wr.right - wr.left) - pw) / 2;
        let py = wr.top + 8;
        self.mini_hud_pos = POINT { x: px, y: py };

        let p = theme::palette();
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        if !self.mini_hud_surf.begin(pw, ph, dpi, true) { return; }
        self.mini_hud_surf.clear(Rgba(0, 0, 0, 0));
        let bg = if p.dark { Rgba(230, 18, 18, 22) } else { Rgba(240, 255, 255, 255) };
        self.mini_hud_surf.card(1.0, 1.0, pw as f32 - 2.0, ph as f32 - 2.0, 17.0, bg, Some(p.border_strong));

        d2d::draw_icon_grip(&self.mini_hud_surf, 16.0, 12.0, p.text_muted);
        let locked = self.active_tab().is_some_and(|t| t.lock_input);
        let dot = if self.ghost_on { p.purple } else if locked { p.warn } else if self.any_tab_connected() { p.success } else { p.text_muted };
        self.mini_hud_surf.fill_ellipse(36.0, 18.0, 3.5, 3.5, dot);

        for (bx, bw, idx) in [(50.0, 42.0, 0usize), (96.0, 40.0, 1), (140.0, 40.0, 2), (184.0, 40.0, 3)] {
            let hov = self.mini_hud_hover == Some(idx);
            let active = (idx == 1 && locked) || (idx == 2 && self.ghost_on);
            if active || hov {
                let col = if active && idx == 1 { p.warn_soft } else if active && idx == 2 { p.purple_soft } else { p.hover_wash_strong() };
                self.mini_hud_surf.fill_rounded_rect(bx, 5.0, bw, 26.0, 12.0, col);
            }
            let ic = if active && idx == 1 { p.warn } else if active && idx == 2 { p.purple } else if hov { p.text } else { p.text_secondary };
            let (cx, cy) = (bx + bw * 0.5, 18.0);
            match idx {
                0 => d2d::draw_icon_restore(&self.mini_hud_surf, cx, cy, 14.0, ic),
                1 => d2d::draw_icon_lock(&self.mini_hud_surf, cx, cy, 14.0, ic),
                2 => d2d::draw_icon_ghost(&self.mini_hud_surf, cx, cy, 14.0, ic),
                _ => d2d::draw_icon_more(&self.mini_hud_surf, cx, cy, 15.0, ic),
            }
        }
        self.mini_hud_surf.end_to_layered_window(self.mini_hud_hwnd, px, py, 255);
    }

    pub(crate) fn hide_mini_hud(&mut self) {
        self.mini_hud_visible = false;
        self.mini_hud_tracking = false;
        if self.mini_hud_hwnd != 0 { unsafe { ShowWindow(self.mini_hud_hwnd, SW_HIDE); } }
    }

    pub(crate) fn poll_mini_hud_hover(&mut self) {
        if !self.is_mini_mode || self.opts.headless_test || self.hidden_in_tray { return; }
        let (mut pt, mut wr) = (POINT::default(), RECT::default());
        unsafe { GetCursorPos(&mut pt); GetWindowRect(self.hwnd, &mut wr); }
        let in_top_zone = pt.x >= wr.left && pt.x <= wr.right && pt.y >= wr.top && pt.y <= wr.top + 48;
        let now = unsafe { GetTickCount64() };
        if in_top_zone {
            self.mini_hud_leave_ms = 0;
            if !self.mini_hud_visible {
                self.mini_hud_visible = true;
                self.position_and_paint_mini_hud();
                if self.mini_hud_hwnd != 0 { unsafe { ShowWindow(self.mini_hud_hwnd, SW_SHOWNOACTIVATE); } }
            }
        } else if self.mini_hud_visible {
            if self.mini_hud_leave_ms == 0 { self.mini_hud_leave_ms = now; }
            else if now.saturating_sub(self.mini_hud_leave_ms) >= 1200 { self.hide_mini_hud(); }
        }
    }

    // ========================================================================
    // 280px Control-Center Tray Popover (`PipTrayPopover`)
    // ========================================================================

    pub(crate) fn show_tray_popover(&mut self) {
        let now = unsafe { GetTickCount64() };
        if self.tray_pop_hwnd != 0 && unsafe { IsWindowVisible(self.tray_pop_hwnd) != 0 } && now.saturating_sub(self.tray_pop_opened_at) < 150 {
            return;
        }
        if self.tray_pop_hwnd == 0 {
            let ctx = self as *mut Self;
            // Use owner = 0 so hiding/minimizing the main window never breaks or hides the tray popover
            self.tray_pop_hwnd = create_popup(
                &REG_TRAY_ONCE, "PipTrayPopover",
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                292, 268, 0, self.hinst, tray_pop_wnd_proc, ctx,
            );
        }
        if self.tray_pop_hwnd == 0 { return; }
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt); }
        self.tray_pop_pos = clamp_to_work_area(pt, 292, 268, POINT { x: pt.x - 146, y: pt.y - 268 - 10 });
        self.tray_pop_hover = None;
        self.tray_pop_opened_at = now;
        self.paint_tray_popover();
        let tp = self.tray_pop_hwnd;
        if !self.opts.headless_test {
            unsafe {
                SetForegroundWindow(tp);
                ShowWindow(tp, SW_SHOW);
                SetWindowPos(tp, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                SetForegroundWindow(tp);
                SetActiveWindow(tp);
            }
        }
    }

    pub(crate) fn paint_tray_popover(&mut self) {
        if self.tray_pop_hwnd == 0 { return; }
        let (pw, ph) = (292, 268);
        let pos = self.tray_pop_pos;

        let p = theme::palette();
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        if !self.tray_pop_surf.begin(pw, ph, dpi, true) { return; }
        self.tray_pop_surf.clear(Rgba(0, 0, 0, 0));
        let (ix, iy, iw, ih) = (6.0f32, 6.0f32, 280.0f32, 256.0f32);
        if !p.dark { self.tray_pop_surf.draw_card_shadow(ix, iy, iw, ih, 14.0, false); }
        let bg = if p.dark { Rgba(244, 22, 22, 26) } else { Rgba(250, 255, 255, 255) };
        self.tray_pop_surf.card(ix, iy, iw, ih, 14.0, bg, Some(p.border_strong));

        d2d::draw_brand_mark(&self.tray_pop_surf, ix + 24.0, iy + 27.0, 20.0, p.dark);
        self.tray_pop_surf.draw_text("PipDesktop", TextStyle::UI_13_SEMI, ix + 40.0, iy + 13.0, 120.0, 18.0, p.text, AlignH::Left, AlignV::Center);
        let sub = format!("{} {} · Ctrl+Alt+P", self.tabs.len(), t("标签页", "tabs"));
        self.tray_pop_surf.draw_text(&sub, TextStyle::UI_12_TNUM, ix + 40.0, iy + 30.0, 150.0, 16.0, p.text_muted, AlignH::Left, AlignV::Center);
        let rhov = self.tray_pop_hover == Some(0);
        self.tray_pop_surf.fill_rounded_rect(ix + iw - 74.0, iy + 15.0, 60.0, 26.0, 7.0, if rhov { p.cta_hover() } else { p.cta_bg() });
        self.tray_pop_surf.draw_text(t("打开", "Show"), TextStyle::UI_12_MED, ix + iw - 74.0, iy + 15.0, 60.0, 26.0, p.cta_ink(), AlignH::Center, AlignV::Center);

        let locked = self.active_tab().is_some_and(|t| t.lock_input);
        let tiles = [
            (1usize, ix + 14.0, iy + 58.0, t("迷你画中画", "Mini PiP"), self.is_mini_mode, p.accent),
            (2, ix + 144.0, iy + 58.0, t("只看防误触", "Read-Only"), locked, p.warn),
            (3, ix + 14.0, iy + 112.0, t("幽灵穿透", "Ghost Mode"), self.ghost_on, p.purple),
            (4, ix + 144.0, iy + 112.0, if p.dark { t("切到浅色", "Light Mode") } else { t("切到深色", "Dark Mode") }, false, p.text),
        ];
        for (id, tx, ty, lbl, on, acol) in tiles {
            let hov = self.tray_pop_hover == Some(id);
            let fill = if on { Rgba(if p.dark { 45 } else { 28 }, acol.1, acol.2, acol.3) } else if hov { p.hover_wash_strong() } else { p.surface_alt };
            self.tray_pop_surf.card(tx, ty, 122.0, 46.0, 9.0, fill, Some(if on { acol } else { p.border }));
            self.tray_pop_surf.draw_text(lbl, TextStyle::UI_12_5_MED, tx + 10.0, ty, 102.0, 46.0, if on { acol } else { p.text }, AlignH::Center, AlignV::Center);
        }

        self.tray_pop_surf.draw_line(ix + 14.0, iy + 168.0, ix + iw - 14.0, iy + 168.0, p.border, 1.0, false);
        for (id, ry, lbl, fg) in [
            (5usize, iy + 174.0, t("新建工作页", "New Workspace Tab"), p.text),
            (6, iy + 200.0, t("重启当前桌面", "Restart Active Desktop"), p.text),
            (7, iy + 226.0, t("彻底退出", "Exit Completely"), p.danger_text),
        ] {
            if self.tray_pop_hover == Some(id) {
                self.tray_pop_surf.fill_rounded_rect(ix + 10.0, ry, iw - 20.0, 24.0, 6.0, if id == 7 { p.danger_soft } else { p.hover_wash() });
            }
            self.tray_pop_surf.draw_text(lbl, TextStyle::UI_12_5, ix + 18.0, ry, iw - 36.0, 24.0, fg, AlignH::Left, AlignV::Center);
        }
        self.tray_pop_surf.end_to_layered_window(self.tray_pop_hwnd, pos.x, pos.y, 255);
    }

    // ========================================================================
    // 420ms Delayed Click-Through D2D Tooltip (`PipTooltip`)
    // ========================================================================

    pub(crate) fn schedule_tooltip(&mut self, text: &'static str, cx: i32, bottom_y: i32) {
        if self.opts.headless_test || self.hidden_in_tray || self.prefs_visible {
            self.hide_tooltip();
            return;
        }
        if self.tip_text == text && (self.tip_anchor.x - cx).abs() <= 2 { return; }
        self.hide_tooltip();
        self.tip_text = text;
        self.tip_anchor = POINT { x: cx, y: bottom_y };
        unsafe { SetTimer(self.hwnd, TIMER_TOOLTIP, 420, 0); }
    }

    pub(crate) fn show_tooltip_now(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_TOOLTIP); }
        if self.tip_text.is_empty() || self.opts.headless_test || self.hidden_in_tray || self.prefs_visible { return; }
        if self.tip_hwnd == 0 {
            let ctx = self as *mut Self;
            self.tip_hwnd = create_popup(
                &REG_TIP_ONCE, "PipTooltip",
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                160, 28, self.hwnd, self.hinst, overlay_wnd_proc, ctx,
            );
        }
        if self.tip_hwnd == 0 { return; }
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        let tw = (d2d::measure_text_dip(self.tip_text, TextStyle::UI_12) + 20.0).ceil() as i32;
        let (pw, ph) = (tw.max(48), 26);
        let mut pt = self.tip_anchor;
        unsafe { ClientToScreen(self.hwnd, &mut pt); }
        let pos = clamp_to_work_area(pt, pw, ph, POINT { x: pt.x - pw / 2, y: pt.y });

        if !self.tip_surf.begin(pw, ph, dpi, true) { return; }
        self.tip_surf.clear(Rgba(0, 0, 0, 0));
        let p = theme::palette();
        let (bg, bdr, fg) = if p.dark {
            (Rgba(244, 24, 24, 28), Rgba(46, 255, 255, 255), Rgba::rgb(244, 244, 245))
        } else {
            (Rgba(246, 24, 24, 27), Rgba(30, 255, 255, 255), Rgba::rgb(255, 255, 255))
        };
        self.tip_surf.card(1.0, 1.0, pw as f32 - 2.0, ph as f32 - 2.0, 7.0, bg, Some(bdr));
        self.tip_surf.draw_text(self.tip_text, TextStyle::UI_12, 0.0, 0.0, pw as f32, ph as f32, fg, AlignH::Center, AlignV::Center);
        self.tip_surf.end_to_layered_window(self.tip_hwnd, pos.x, pos.y, 255);
        unsafe { ShowWindow(self.tip_hwnd, SW_SHOWNOACTIVATE); }
    }

    pub(crate) fn hide_tooltip(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_TOOLTIP); }
        self.tip_text = "";
        if self.tip_hwnd != 0 { unsafe { ShowWindow(self.tip_hwnd, SW_HIDE); } }
    }

    // ========================================================================
    // 2.2s Non-Blocking Floating D2D Toast Pill (`PipToast`)
    // ========================================================================

    pub(crate) fn show_toast(&mut self, msg: &str, kind: ToastKind) {
        if self.opts.headless_test || self.hidden_in_tray { return; }
        self.toast_text = msg.to_string();
        self.toast_kind = kind;
        self.position_and_paint_toast();
        unsafe {
            if self.toast_hwnd != 0 { ShowWindow(self.toast_hwnd, SW_SHOWNOACTIVATE); }
            SetTimer(self.hwnd, TIMER_TOAST, 2200, 0);
        }
    }

    pub(crate) fn position_and_paint_toast(&mut self) {
        if self.toast_text.is_empty() || self.opts.headless_test || self.hidden_in_tray { return; }
        if self.toast_hwnd == 0 {
            let ctx = self as *mut Self;
            self.toast_hwnd = create_popup(
                &REG_TOAST_ONCE, "PipToast",
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                260, 36, self.hwnd, self.hinst, overlay_wnd_proc, ctx,
            );
        }
        if self.toast_hwnd == 0 { return; }
        let dpi = unsafe { GetDpiForWindow(self.hwnd).max(96) };
        let tw = (d2d::measure_text_dip(&self.toast_text, TextStyle::UI_12_5_MED) + 46.0).ceil() as i32;
        let (pw, ph) = (tw.clamp(120, 480), 34);
        let mut wr = RECT::default();
        unsafe { GetWindowRect(self.hwnd, &mut wr); }
        let anchor = POINT { x: (wr.left + wr.right) / 2, y: wr.bottom - ph - 22 };
        let pos = clamp_to_work_area(anchor, pw, ph, POINT { x: anchor.x - pw / 2, y: anchor.y });

        if !self.toast_surf.begin(pw, ph, dpi, true) { return; }
        self.toast_surf.clear(Rgba(0, 0, 0, 0));
        let p = theme::palette();
        let (bg, bdr, fg) = if p.dark {
            (Rgba(246, 26, 26, 32), Rgba(50, 255, 255, 255), Rgba::rgb(244, 244, 245))
        } else {
            (Rgba(246, 24, 24, 27), Rgba(40, 255, 255, 255), Rgba::rgb(255, 255, 255))
        };
        let dot = match self.toast_kind {
            ToastKind::Success => Rgba::rgb(52, 211, 153),
            ToastKind::Warn => Rgba::rgb(251, 191, 36),
            ToastKind::Info => Rgba::rgb(96, 165, 250),
        };
        self.toast_surf.card(1.0, 1.0, pw as f32 - 2.0, ph as f32 - 2.0, 16.0, bg, Some(bdr));
        self.toast_surf.fill_ellipse(18.0, ph as f32 * 0.5, 3.8, 3.8, dot);
        self.toast_surf.draw_text(&self.toast_text, TextStyle::UI_12_5_MED, 30.0, 0.0, (pw - 44) as f32, ph as f32, fg, AlignH::Left, AlignV::Center);
        self.toast_surf.end_to_layered_window(self.toast_hwnd, pos.x, pos.y, 255);
    }

    pub(crate) fn hide_toast(&mut self) {
        unsafe { KillTimer(self.hwnd, TIMER_TOAST); }
        self.toast_text.clear();
        if self.toast_hwnd != 0 { unsafe { ShowWindow(self.toast_hwnd, SW_HIDE); } }
    }

    pub(crate) fn toggle_switch_by_idx(&mut self, i: usize) -> Option<bool> {
        let next = !self.switches[i].checked;
        self.switches[i].checked = next;
        let cur = self.switches[i].thumb_anim;
        self.animator.to(100 + i as u64, cur, if next { 1.0 } else { 0.0 }, Spring::SWITCH);
        let mut prompt_mute = None;
        match i {
            Sw::MUTE | Sw::CLIP => {
                let (m, c) = (self.switches[Sw::MUTE].checked, self.switches[Sw::CLIP].checked);
                let conn = self.active_tab_mut().map(|t| { (t.mute_audio, t.redirect_clipboard) = (m, c); t.connected_state == 1 }).unwrap_or(false);
                if conn { prompt_mute = Some(i == Sw::MUTE); }
            }
            Sw::SMART => if let Some(t) = self.active_tab_mut() { t.smart_sizing = next; if t.rdp_dispatch != 0 { com_rdp::rdp_set_smart_sizing(t.rdp_dispatch, next); } },
            Sw::TOPMOST => { self.topmost_on = !self.opts.headless_test && next; self.apply_topmost(); }
            Sw::ANTIMIN => if let Err(e) = system_state::set_suppress_when_minimized(next) { msg_box(self.hwnd, &e, "PipDesktop", MB_OK | MB_ICONWARNING); },
            Sw::AUTORECONN => if let Some(t) = self.active_tab_mut() { t.auto_reconnect = next; },
            Sw::KEEPAWAKE => self.apply_keep_awake(),
            _ => {}
        }
        unsafe { SetTimer(self.hwnd, TIMER_ANIM, 8, 0); }
        self.position_and_paint_prefs();
        prompt_mute
    }
}

// ============================================================================
// Popup WndProcs (safe GWLP_USERDATA teardown + zero re-entrant aliasing)
// ============================================================================

unsafe extern "system" fn overlay_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_NCCREATE => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*(lp as *const CREATESTRUCTW)).lpCreateParams as isize); 1 }
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_NCDESTROY => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); 0 }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn hit_prefs(st: &AppWindowState, x: i32, y: i32) -> Option<usize> {
    let (ix, iy) = (x - 6, y - 4);
    if point_in_rect(st.prefs_lang_rect, ix, iy) { return Some(1); }
    for i in 0..9 {
        if st.switches[i].visible && point_in_rect(st.switches[i].rect, ix, iy) { return Some(10 + i); }
    }
    if point_in_rect(st.opacity_seg.rect, ix, iy) {
        if let Some(si) = st.opacity_seg.hit_index(ix, iy) { return Some(100 + si); }
    }
    for (ci, &r) in st.prefs_corner_rects.iter().enumerate() {
        if point_in_rect(r, ix, iy) { return Some(20 + ci); }
    }
    if point_in_rect(st.prefs_timer_rect, ix, iy) { return Some(30); }
    if point_in_rect(st.prefs_adv_hdr_rect, ix, iy) { return Some(40); }
    if st.prefs_advanced_open {
        if point_in_rect(st.prefs_diag_rect, ix, iy) { return Some(50); }
        if point_in_rect(st.prefs_actions_rect, ix, iy) { return Some(51); }
    }
    None
}

unsafe extern "system" fn prefs_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_NCCREATE => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*(lp as *const CREATESTRUCTW)).lpCreateParams as isize); 1 }
        WM_ACTIVATE => {
            if (wp & 0xFFFF) == WA_INACTIVE {
                if let Some(st) = state_mut(hwnd) { st.toggle_prefs_popover(false); }
            }
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE => {
            if let Some(st) = state_mut(hwnd) { st.toggle_prefs_popover(false); }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = unpack_point(lp);
            if let Some(st) = state_mut(hwnd) {
                ensure_mouse_leave(hwnd, &mut st.prefs_tracking);
                let hit = hit_prefs(st, x, y);
                set_hand_cursor(hit.is_some());
                if st.prefs_hover != hit { st.prefs_hover = hit; st.position_and_paint_prefs(); }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(st) = state_mut(hwnd) {
                st.prefs_tracking = false;
                if st.prefs_hover.take().is_some() { st.position_and_paint_prefs(); }
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = unpack_point(lp);
            let (mut prompt_mute, mut post_cmd, mut main_h) = (None, None, 0);
            if let Some(st) = state_mut(hwnd) {
                main_h = st.hwnd;
                match hit_prefs(st, x, y) {
                    Some(1) => {
                        let next = if strings::is_english() { "zh" } else { "en" };
                        strings::set_mode_str(next); st.ini.set("app", "Language", next); st.ini.save(false); st.apply_language();
                    }
                    Some(id @ 10..=18) => prompt_mute = st.toggle_switch_by_idx(id - 10),
                    Some(id @ 100..=103) => {
                        let idx = id - 100;
                        st.opacity_stop_idx = idx;
                        st.opacity_seg.selected_index = idx;
                        st.animator.to(90, st.opacity_seg.anim_pos, idx as f32, Spring::TAB);
                        st.opacity_pct = OPACITY_STOPS[idx];
                        st.apply_window_opacity(st.opacity_pct);
                        st.save_config();
                        SetTimer(st.hwnd, TIMER_ANIM, 8, 0);
                        st.position_and_paint_prefs();
                    }
                    Some(id @ 20..=23) => {
                        st.corner_index = id - 20;
                        if st.is_mini_mode { st.snap_window_to_corner(st.corner_index); }
                        st.save_config();
                        st.position_and_paint_prefs();
                    }
                    Some(30) => {
                        if let Some(tab) = st.active_tab_mut() {
                            tab.timer_index = (tab.timer_index + 1) % TIMER_MINUTES.len();
                            let mins = TIMER_MINUTES[tab.timer_index];
                            tab.auto_disconnect_deadline = (tab.connected_state == 1 && mins > 0).then(|| Instant::now() + Duration::from_secs(mins as u64 * 60));
                        }
                        st.position_and_paint_prefs();
                    }
                    Some(40) => { st.prefs_advanced_open = !st.prefs_advanced_open; st.position_and_paint_prefs(); }
                    Some(50) => { st.toggle_prefs_popover(false); post_cmd = Some(CMD_OPEN_DIAGNOSTICS); }
                    Some(51) => { st.toggle_prefs_popover(false); post_cmd = Some(CMD_SHOW_ACTIONS_MENU); }
                    _ => {}
                }
            }
            if let Some(cmd) = post_cmd { PostMessageW(main_h, WM_DEFERRED_CMD, cmd, 0); }
            if let Some(is_mute) = prompt_mute {
                if let Some(st) = state_mut(hwnd) { st.toggle_prefs_popover(false); }
                let msg = if is_mute { t("声音重定向需重启当前桌面才能生效。是否立即重启？", "Audio change requires restarting session. Restart now?") } else { t("剪贴板隔离设置需重启当前桌面才能生效。是否立即重启？", "Clipboard setting requires restarting session. Restart now?") };
                if msg_box(main_h, msg, "PipDesktop", MB_YESNO | MB_ICONQUESTION) == IDYES { PostMessageW(main_h, WM_DEFERRED_CMD, CMD_TRIGGER_RESTART, 0); }
            }
            0
        }
        WM_NCDESTROY => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); 0 }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn hit_mini_hud(x: i32) -> Option<usize> {
    if (50..92).contains(&x) { Some(0) }
    else if (96..136).contains(&x) { Some(1) }
    else if (140..180).contains(&x) { Some(2) }
    else if (184..224).contains(&x) { Some(3) }
    else { None }
}

unsafe extern "system" fn mini_hud_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_NCCREATE => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*(lp as *const CREATESTRUCTW)).lpCreateParams as isize); 1 }
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_MOUSEMOVE => {
            let (x, _) = unpack_point(lp);
            if let Some(st) = state_mut(hwnd) {
                ensure_mouse_leave(hwnd, &mut st.mini_hud_tracking);
                let h = hit_mini_hud(x);
                set_hand_cursor(h.is_some() || x < 46);
                if st.mini_hud_hover != h { st.mini_hud_hover = h; st.position_and_paint_mini_hud(); }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(st) = state_mut(hwnd) {
                st.mini_hud_tracking = false;
                if st.mini_hud_hover.take().is_some() && st.mini_hud_visible { st.position_and_paint_mini_hud(); }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, _) = unpack_point(lp);
            if x < 46 {
                // End &mut AppWindowState borrow BEFORE SendMessageW modal move loop.
                let main_h = state_mut(hwnd).map(|st| st.hwnd).unwrap_or(0);
                if main_h != 0 {
                    ReleaseCapture();
                    SendMessageW(main_h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                }
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, _) = unpack_point(lp);
            let mut overflow_pt = None;
            let mut main_h = 0;
            if let Some(st) = state_mut(hwnd) {
                main_h = st.hwnd;
                match hit_mini_hud(x) {
                    Some(0) => st.toggle_mini_mode(false),
                    Some(1) => st.toggle_input_lock(),
                    Some(2) => { let n = !st.ghost_on; st.apply_ghost_mode(n); }
                    Some(3) => overflow_pt = Some((st.mini_hud_pos.x + 140, st.mini_hud_pos.y + 40)),
                    _ => {}
                }
            }
            if let Some((sx, sy)) = overflow_pt {
                let items = [
                    MenuItem::item(1, t("最小化到托盘", "Minimize to tray"), false),
                    MenuItem::item(2, t("断开当前会话", "Disconnect"), false),
                    MenuItem::separator(),
                    MenuItem::item(3, t("还原完整窗口", "Restore full window"), false),
                ];
                if let Some(pick) = show_popup_menu(main_h, sx, sy, 168, &items) {
                    if let Some(st) = state_mut(main_h) {
                        match pick {
                            1 => st.minimize_to_tray(),
                            2 => { let id = st.active_tab_id; st.disconnect_tab(id, true, true, false); st.reset_tab_to_new_page(id); st.switch_to_tab(id); }
                            3 => st.toggle_mini_mode(false),
                            _ => {}
                        }
                    }
                }
            }
            0
        }
        WM_NCDESTROY => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); 0 }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub(crate) fn hit_tray_pop(x: i32, y: i32) -> Option<usize> {
    let (ix, iy) = (x - 6, y - 6);
    if (206..266).contains(&ix) && (15..41).contains(&iy) { return Some(0); }
    if (58..104).contains(&iy) {
        if (14..136).contains(&ix) { return Some(1); }
        if (144..266).contains(&ix) { return Some(2); }
    }
    if (112..158).contains(&iy) {
        if (14..136).contains(&ix) { return Some(3); }
        if (144..266).contains(&ix) { return Some(4); }
    }
    if (10..270).contains(&ix) {
        if (172..199).contains(&iy) { return Some(5); }
        if (199..225).contains(&iy) { return Some(6); }
        if (225..254).contains(&iy) { return Some(7); }
    }
    None
}

unsafe extern "system" fn tray_pop_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_NCCREATE => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*(lp as *const CREATESTRUCTW)).lpCreateParams as isize); 1 }
        WM_ACTIVATE => {
            if (wp & 0xFFFF) == WA_INACTIVE {
                let reassert = state_mut(hwnd)
                    .is_some_and(|st| GetTickCount64().saturating_sub(st.tray_pop_opened_at) < 220);
                if reassert {
                    SetForegroundWindow(hwnd);
                } else {
                    ShowWindow(hwnd, SW_HIDE);
                }
            }
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE => { ShowWindow(hwnd, SW_HIDE); 0 }
        WM_MOUSEMOVE => {
            let (x, y) = unpack_point(lp);
            if let Some(st) = state_mut(hwnd) {
                ensure_mouse_leave(hwnd, &mut st.tray_pop_tracking);
                let h = hit_tray_pop(x, y);
                set_hand_cursor(h.is_some());
                if st.tray_pop_hover != h { st.tray_pop_hover = h; st.paint_tray_popover(); }
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(st) = state_mut(hwnd) {
                st.tray_pop_tracking = false;
                if st.tray_pop_hover.take().is_some() { st.paint_tray_popover(); }
            }
            0
        }
        WM_LBUTTONDOWN => 0,
        WM_LBUTTONUP => {
            let (x, y) = unpack_point(lp);
            let mut post_cmd = None;
            let mut main_h = 0;
            ShowWindow(hwnd, SW_HIDE);
            if let Some(st) = state_mut(hwnd) {
                st.tray_pop_hover = None;
                main_h = st.hwnd;
                match hit_tray_pop(x, y) {
                    Some(0) => st.restore_from_tray_or_back(),
                    Some(1) => {
                        if st.hidden_in_tray { st.restore_from_tray_or_back(); }
                        let n = !st.is_mini_mode;
                        st.toggle_mini_mode(n);
                    }
                    Some(2) => st.toggle_input_lock(),
                    Some(3) => {
                        if st.hidden_in_tray { st.restore_from_tray_or_back(); }
                        let n = !st.ghost_on;
                        st.apply_ghost_mode(n);
                    }
                    Some(4) => { let n = !theme::is_dark(); st.set_dark_theme(n); }
                    Some(5) => { st.restore_from_tray_or_back(); st.open_new_page_tab(); }
                    Some(6) => {
                        if st.hidden_in_tray { st.restore_from_tray_or_back(); }
                        post_cmd = Some(CMD_TRIGGER_RESTART);
                    }
                    Some(7) => post_cmd = Some(CMD_EXIT_APP),
                    _ => {}
                }
            }
            if let Some(cmd) = post_cmd { PostMessageW(main_h, WM_DEFERRED_CMD, cmd, 0); }
            0
        }
        WM_NCDESTROY => { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); 0 }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

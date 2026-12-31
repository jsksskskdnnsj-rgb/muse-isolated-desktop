use crate::d2d::{self, AlignH, AlignV, D2dSurface, TextStyle};
use crate::strings::t;
use crate::theme::{self, Rgba};
use crate::win32::{HTCAPTION, HTCLIENT, HTCLOSE, HTMAXBUTTON, HTMINBUTTON};

pub const TITLEBAR_H: i32 = 40;

const CAPTION_BTN_W: f32 = 46.0;
const UTIL_BTN_W: f32 = 28.0;
const UTIL_GAP: f32 = 3.0;
const SESSION_W: f32 = 224.0;

#[derive(Clone, Debug)]
pub struct TabEntry {
    pub id: u32,
    pub title: String,
    pub is_new_page: bool,
    pub connected_state: i16,
    pub connecting_requested: bool,
    pub lock_input: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TitlebarAction {
    None,
    BrandMenu,
    SelectTab(u32),
    CloseTab(u32),
    TabContextMenu(u32),
    TabOverflowMenu,
    NewTab,
    NewWindow,
    SessionCompactMenu,
    SessionResMenu,
    SessionLock,
    SessionGhost,
    SessionMini,
    SessionDisconnect,
    HealthMenu,
    ToggleTheme,
    ToggleOptions,
    MinimizeToTray,
    WinMinimize,
    WinMaximize,
    WinClose,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitZone {
    None,
    Brand,
    Tab(usize),
    TabClose(usize),
    AddTab,
    TabOverflow,
    SessionCompact,
    SessionRes,
    SessionLock,
    SessionGhost,
    SessionMini,
    SessionDisc,
    Health,
    Theme,
    Options,
    Tray,
    CapMin,
    CapMax,
    CapClose,
}

#[derive(Clone, Copy)]
struct RectF { x: f32, y: f32, w: f32, h: f32 }

impl RectF {
    const ZERO: Self = Self { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    #[inline]
    fn contains(&self, px: i32, py: i32) -> bool {
        let (fx, fy) = (px as f32, py as f32);
        self.w > 0.0 && fx >= self.x && fx < self.x + self.w && fy >= self.y && fy < self.y + self.h
    }
    #[inline]
    fn cx(&self) -> f32 { self.x + self.w * 0.5 }
    #[inline]
    fn cy(&self) -> f32 { self.y + self.h * 0.5 }
}

#[derive(Clone, Copy)]
struct TabHit { tab_idx: usize, id: u32, bounds: RectF, close: RectF }

#[derive(Clone, Default)]
pub struct TitlebarChromeState {
    pub res_label: &'static str,
    pub session_timer: String,
    pub locked: bool,
    pub ghost: bool,
    pub options_open: bool,
    pub health_dot: Option<Rgba>,
    pub maximized: bool,
    pub dark: bool,
    pub session_dot: Option<Rgba>,
}

pub struct TabStrip {
    tabs: Vec<TabEntry>,
    active_id: u32,
    width: i32,
    show_session: bool,
    hits: Vec<TabHit>,
    brand_rect: RectF,
    add_rect: RectF,
    overflow_rect: RectF,
    sess_compact: RectF,
    sess_group: RectF,
    sess_res: RectF,
    sess_lock: RectF,
    sess_ghost: RectF,
    sess_mini: RectF,
    sess_disc: RectF,
    health_rect: RectF,
    theme_rect: RectF,
    options_rect: RectF,
    tray_rect: RectF,
    cap_min: RectF,
    cap_max: RectF,
    cap_close: RectF,
    hover: HitZone,
    pressed: HitZone,
    max_tab_right: f32,
    strip_rx: f32,
}

impl Default for TabStrip {
    fn default() -> Self { Self::new() }
}

impl TabStrip {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(), active_id: 0, width: 1180, show_session: false,
            hits: Vec::with_capacity(8), brand_rect: RectF::ZERO, add_rect: RectF::ZERO,
            overflow_rect: RectF::ZERO, sess_compact: RectF::ZERO,
            sess_group: RectF::ZERO, sess_res: RectF::ZERO, sess_lock: RectF::ZERO,
            sess_ghost: RectF::ZERO, sess_mini: RectF::ZERO, sess_disc: RectF::ZERO,
            health_rect: RectF::ZERO, theme_rect: RectF::ZERO, options_rect: RectF::ZERO,
            tray_rect: RectF::ZERO, cap_min: RectF::ZERO, cap_max: RectF::ZERO, cap_close: RectF::ZERO,
            hover: HitZone::None, pressed: HitZone::None, max_tab_right: 0.0, strip_rx: 0.0,
        }
    }

    pub fn sync_tabs(&mut self, tabs: Vec<TabEntry>, active_id: u32, width: i32, show_session: bool) {
        self.tabs = tabs;
        self.active_id = active_id;
        self.width = width;
        self.show_session = show_session;
        self.relayout();
    }

    pub fn set_layout(&mut self, width: i32, show_session: bool) {
        if self.width != width || self.show_session != show_session {
            self.width = width;
            self.show_session = show_session;
            self.relayout();
        }
    }

    pub fn options_anchor(&self) -> (i32, i32) {
        ((self.options_rect.x + self.options_rect.w) as i32, TITLEBAR_H)
    }

    pub fn health_anchor(&self) -> (i32, i32) {
        ((self.health_rect.x + self.health_rect.w) as i32, TITLEBAR_H)
    }

    pub fn res_anchor(&self) -> (i32, i32) {
        (self.sess_res.x as i32, (self.sess_res.y + self.sess_res.h + 4.0) as i32)
    }

    pub fn brand_anchor(&self) -> (i32, i32) {
        (self.brand_rect.x as i32, TITLEBAR_H)
    }

    pub fn overflow_anchor(&self) -> (i32, i32) {
        (self.overflow_rect.x as i32, TITLEBAR_H)
    }

    pub fn compact_session_anchor(&self) -> (i32, i32) {
        ((self.sess_compact.x + self.sess_compact.w) as i32, TITLEBAR_H)
    }

    pub fn debug_max_tab_right_and_rx(&self) -> (f32, f32) { (self.max_tab_right, self.strip_rx) }

    pub fn debug_has_overflow_and_compact(&self) -> (bool, bool) {
        (self.overflow_rect.w > 0.0, self.sess_compact.w > 0.0)
    }

    pub fn debug_first_tab_center(&self) -> Option<(u32, i32, i32)> {
        self.hits.first().map(|h| (h.id, h.bounds.cx() as i32, h.bounds.cy() as i32))
    }

    pub fn hovered_zone(&self) -> HitZone { self.hover }

    /// Returns `(tooltip_text, anchor_center_x, anchor_bottom_y)` for delayed D2D tooltips.
    pub fn tooltip_for_zone(&self, hz: HitZone) -> Option<(&'static str, i32, i32)> {
        let (lbl, r) = match hz {
            HitZone::Brand => (t("菜单", "Menu"), self.brand_rect),
            HitZone::TabClose(i) => (t("关闭标签页 · Ctrl+W", "Close Tab · Ctrl+W"), self.hits.get(i)?.close),
            HitZone::AddTab => (t("新建工作页 · Ctrl+T", "New Tab · Ctrl+T"), self.add_rect),
            HitZone::TabOverflow => (t("全部标签页", "All Tabs"), self.overflow_rect),
            HitZone::SessionCompact => (t("会话控制", "Session Controls"), self.sess_compact),
            HitZone::SessionRes => (t("切换分辨率", "Resolution"), self.sess_res),
            HitZone::SessionLock => (t("只读防误触 · Ctrl+Alt+L", "Read-Only · Ctrl+Alt+L"), self.sess_lock),
            HitZone::SessionGhost => (t("幽灵穿透 · Ctrl+Alt+G", "Ghost Mode · Ctrl+Alt+G"), self.sess_ghost),
            HitZone::SessionMini => (t("迷你画中画 · Ctrl+Alt+M", "Mini PiP · Ctrl+Alt+M"), self.sess_mini),
            HitZone::SessionDisc => (t("断开会话", "Disconnect"), self.sess_disc),
            HitZone::Health => (t("环境状态与诊断", "Health & Diagnostics"), self.health_rect),
            HitZone::Theme => (t("切换明暗主题", "Toggle Theme"), self.theme_rect),
            HitZone::Options => (t("偏好设置", "Preferences"), self.options_rect),
            HitZone::Tray => (t("最小化到托盘 · Ctrl+Alt+P", "Tray · Ctrl+Alt+P"), self.tray_rect),
            HitZone::CapMin => (t("最小化", "Minimize"), self.cap_min),
            HitZone::CapMax => (t("最大化 / 还原", "Maximize / Restore"), self.cap_max),
            HitZone::CapClose => (t("关闭", "Close"), self.cap_close),
            _ => return None,
        };
        Some((lbl, r.cx() as i32, TITLEBAR_H + 4))
    }

    fn relayout(&mut self) {
        let w = self.width.max(320) as f32;
        let h = TITLEBAR_H as f32;
        self.brand_rect = RectF { x: 8.0, y: 6.0, w: 28.0, h: 28.0 };

        // Far right: Win11 Caption buttons (46×40 × 3)
        let mut rx = w;
        rx -= CAPTION_BTN_W; self.cap_close = RectF { x: rx, y: 0.0, w: CAPTION_BTN_W, h };
        rx -= CAPTION_BTN_W; self.cap_max = RectF { x: rx, y: 0.0, w: CAPTION_BTN_W, h };
        rx -= CAPTION_BTN_W; self.cap_min = RectF { x: rx, y: 0.0, w: CAPTION_BTN_W, h };

        // Right utility icon group: [Health] [Theme] [Options] [Tray] | captions
        rx -= 10.0;
        rx -= UTIL_BTN_W; self.tray_rect = RectF { x: rx, y: 6.0, w: UTIL_BTN_W, h: 28.0 }; rx -= UTIL_GAP;
        rx -= UTIL_BTN_W; self.options_rect = RectF { x: rx, y: 6.0, w: UTIL_BTN_W, h: 28.0 }; rx -= UTIL_GAP;
        rx -= UTIL_BTN_W; self.theme_rect = RectF { x: rx, y: 6.0, w: UTIL_BTN_W, h: 28.0 }; rx -= UTIL_GAP;
        rx -= UTIL_BTN_W; self.health_rect = RectF { x: rx, y: 6.0, w: UTIL_BTN_W, h: 28.0 };

        // Optional compact session controls (ONLY when active tab is a live/remote desktop!)
        if self.show_session && w >= 720.0 {
            self.sess_compact = RectF::ZERO;
            rx -= 10.0;
            let extra = if w >= 860.0 { 62.0 } else { 0.0 };
            let sw = SESSION_W + extra;
            let sx = rx - sw;
            self.sess_group = RectF { x: sx, y: 6.0, w: sw, h: 28.0 };
            let mut cx = sx + 2.0 + extra;
            self.sess_res = RectF { x: cx, y: 7.0, w: 98.0, h: 26.0 }; cx += 100.0;
            self.sess_lock = RectF { x: cx, y: 7.0, w: 28.0, h: 26.0 }; cx += 30.0;
            self.sess_ghost = RectF { x: cx, y: 7.0, w: 28.0, h: 26.0 }; cx += 30.0;
            self.sess_mini = RectF { x: cx, y: 7.0, w: 28.0, h: 26.0 }; cx += 30.0;
            self.sess_disc = RectF { x: cx, y: 7.0, w: 28.0, h: 26.0 };
            rx = sx;
        } else {
            self.sess_group = RectF::ZERO;
            self.sess_res = RectF::ZERO;
            self.sess_lock = RectF::ZERO;
            self.sess_ghost = RectF::ZERO;
            self.sess_mini = RectF::ZERO;
            self.sess_disc = RectF::ZERO;
            if self.show_session {
                rx -= 8.0;
                rx -= UTIL_BTN_W;
                self.sess_compact = RectF { x: rx, y: 6.0, w: UTIL_BTN_W, h: 28.0 };
            } else {
                self.sess_compact = RectF::ZERO;
            }
        }

        // Tabs on left strictly bounded left of `rx - drag_reserve` (no overlap at 360px or with 8+ tabs)
        let tabs_left = 42.0;
        let drag_reserve = if w < 480.0 { 8.0 } else { 36.0 };
        let add_w = 28.0;
        let ov_w = 24.0;
        let right_limit = (rx - drag_reserve).max(tabs_left);
        self.strip_rx = rx;
        self.hover = HitZone::None;
        self.pressed = HitZone::None;
        self.hits.clear();

        let total = self.tabs.len();
        let min_tab_w = 52.0f32;
        let show_add = right_limit - tabs_left >= add_w + 4.0;
        let avail_no_ov = (right_limit - tabs_left - if show_add { add_w + 6.0 } else { 0.0 }).max(0.0);
        let needs_ov = total > 1 && (
            avail_no_ov < 28.0
            || (total as f32) * (min_tab_w + 4.0) - 4.0 > avail_no_ov
        );
        let show_ov = needs_ov && (right_limit - tabs_left >= ov_w + 2.0);
        let show_add = show_add && (!show_ov || right_limit - tabs_left >= add_w + ov_w + 10.0);
        let reserve_add = if show_add { add_w + 6.0 } else { 0.0 };
        let reserve_ov = if show_ov { ov_w + 4.0 } else { 0.0 };
        let avail_for_tabs = (right_limit - tabs_left - reserve_add - reserve_ov).max(0.0);
        let mut tx = tabs_left;

        if total > 0 && avail_for_tabs >= 28.0 {
            let max_vis = ((avail_for_tabs + 4.0) / (min_tab_w + 4.0)).floor() as usize;
            let vis = if max_vis == 0 { 1 } else { total.min(max_vis) };
            let act_idx = self.tabs.iter().position(|t| t.id == self.active_id).unwrap_or(0);
            let start = if vis >= total { 0 } else {
                let half = vis / 2;
                act_idx.saturating_sub(half).min(total - vis)
            };
            let end = (start + vis).min(total);
            let raw_w = (avail_for_tabs / (vis as f32)) - 4.0;
            let tab_w = if max_vis == 0 { avail_for_tabs } else { raw_w.clamp(min_tab_w, 184.0) };
            for i in start..end {
                let entry = &self.tabs[i];
                let bounds = RectF { x: tx, y: 6.0, w: tab_w, h: 28.0 };
                let close = if tab_w >= 76.0 {
                    RectF { x: tx + tab_w - 25.0, y: 9.0, w: 22.0, h: 22.0 }
                } else {
                    RectF::ZERO
                };
                self.hits.push(TabHit { tab_idx: i, id: entry.id, bounds, close });
                tx += tab_w + 4.0;
            }
        }
        let mut cur_right = (tx - 4.0).max(tabs_left);
        self.add_rect = if show_add {
            let max_ax = right_limit - add_w - if show_ov { ov_w + 3.0 } else { 0.0 };
            let ax = (tx + 1.0).min(max_ax).max(tabs_left);
            cur_right = cur_right.max(ax + add_w);
            RectF { x: ax, y: 6.0, w: add_w, h: 28.0 }
        } else {
            RectF::ZERO
        };
        self.overflow_rect = if show_ov && self.hits.len() < total {
            let ox = if self.add_rect.w > 0.0 {
                (self.add_rect.x + self.add_rect.w + 3.0).min(right_limit - ov_w)
            } else {
                (tx + 1.0).min(right_limit - ov_w)
            }.max(tabs_left);
            cur_right = cur_right.max(ox + ov_w);
            RectF { x: ox, y: 6.0, w: ov_w, h: 28.0 }
        } else {
            RectF::ZERO
        };
        self.max_tab_right = cur_right;
    }

    pub fn hit_zone(&self, x: i32, y: i32) -> HitZone {
        if !(0..TITLEBAR_H).contains(&y) { return HitZone::None; }
        if self.cap_close.contains(x, y) { return HitZone::CapClose; }
        if self.cap_max.contains(x, y) { return HitZone::CapMax; }
        if self.cap_min.contains(x, y) { return HitZone::CapMin; }
        if self.tray_rect.contains(x, y) { return HitZone::Tray; }
        if self.options_rect.contains(x, y) { return HitZone::Options; }
        if self.theme_rect.contains(x, y) { return HitZone::Theme; }
        if self.health_rect.contains(x, y) { return HitZone::Health; }
        if self.sess_res.contains(x, y) { return HitZone::SessionRes; }
        if self.sess_lock.contains(x, y) { return HitZone::SessionLock; }
        if self.sess_ghost.contains(x, y) { return HitZone::SessionGhost; }
        if self.sess_mini.contains(x, y) { return HitZone::SessionMini; }
        if self.sess_disc.contains(x, y) { return HitZone::SessionDisc; }
        if self.sess_group.contains(x, y) { return HitZone::None; }
        if self.sess_compact.contains(x, y) { return HitZone::SessionCompact; }
        if self.brand_rect.contains(x, y) { return HitZone::Brand; }
        if self.overflow_rect.contains(x, y) { return HitZone::TabOverflow; }
        if self.add_rect.contains(x, y) { return HitZone::AddTab; }
        for (i, hit) in self.hits.iter().enumerate() {
            if hit.bounds.contains(x, y) {
                let close_visible = hit.close.w > 0.0 && (hit.id == self.active_id || matches!(self.hover, HitZone::Tab(k) | HitZone::TabClose(k) if k == i));
                if close_visible && hit.close.contains(x, y) { return HitZone::TabClose(i); }
                return HitZone::Tab(i);
            }
        }
        HitZone::None
    }

    /// Maps client `(x, y)` in the 40px titlebar to Windows non-client hit-test code.
    /// Every button (including CapMax) returns HTCLIENT so Windows never draws a legacy NC caption bar.
    pub fn hit_test_nc(&self, x: i32, y: i32) -> isize {
        match self.hit_zone(x, y) {
            HitZone::None => HTCAPTION,
            _ => HTCLIENT,
        }
    }

    pub fn on_mouse_move(&mut self, x: i32, y: i32) -> (bool, bool) {
        let hz = self.hit_zone(x, y);
        let dirty = hz != self.hover;
        self.hover = hz;
        let interactive = !matches!(hz, HitZone::None | HitZone::CapMin | HitZone::CapMax | HitZone::CapClose);
        (dirty, interactive)
    }

    pub fn on_mouse_down(&mut self, x: i32, y: i32) {
        self.pressed = self.hit_zone(x, y);
    }

    pub fn on_mouse_leave(&mut self) -> bool {
        self.pressed = HitZone::None;
        if self.hover == HitZone::None { return false; }
        self.hover = HitZone::None;
        true
    }

    pub fn on_click_up(&mut self, x: i32, y: i32, right_click: bool, middle_click: bool) -> TitlebarAction {
        let down = std::mem::replace(&mut self.pressed, HitZone::None);
        let hz = self.hit_zone(x, y);
        if middle_click {
            return match hz {
                HitZone::Tab(i) | HitZone::TabClose(i) => self.hits.get(i).map_or(TitlebarAction::None, |h| TitlebarAction::CloseTab(h.id)),
                _ => TitlebarAction::None,
            };
        }
        if right_click {
            return match hz {
                HitZone::AddTab => TitlebarAction::NewWindow,
                HitZone::Tab(i) | HitZone::TabClose(i) => self.hits.get(i).map_or(TitlebarAction::None, |h| TitlebarAction::TabContextMenu(h.id)),
                _ => TitlebarAction::None,
            };
        }
        match hz {
            HitZone::Brand => TitlebarAction::BrandMenu,
            HitZone::Tab(i) => self.hits.get(i).map_or(TitlebarAction::None, |h| TitlebarAction::SelectTab(h.id)),
            HitZone::TabClose(i) => {
                if down == HitZone::TabClose(i) {
                    self.hits.get(i).map_or(TitlebarAction::None, |h| TitlebarAction::CloseTab(h.id))
                } else if down == HitZone::Tab(i) {
                    self.hits.get(i).map_or(TitlebarAction::None, |h| TitlebarAction::SelectTab(h.id))
                } else {
                    TitlebarAction::None
                }
            }
            HitZone::AddTab => TitlebarAction::NewTab,
            HitZone::TabOverflow => TitlebarAction::TabOverflowMenu,
            HitZone::SessionCompact => TitlebarAction::SessionCompactMenu,
            HitZone::SessionRes => TitlebarAction::SessionResMenu,
            HitZone::SessionLock => TitlebarAction::SessionLock,
            HitZone::SessionGhost => TitlebarAction::SessionGhost,
            HitZone::SessionMini => TitlebarAction::SessionMini,
            HitZone::SessionDisc => TitlebarAction::SessionDisconnect,
            HitZone::Health => TitlebarAction::HealthMenu,
            HitZone::Theme => TitlebarAction::ToggleTheme,
            HitZone::Options => TitlebarAction::ToggleOptions,
            HitZone::Tray => TitlebarAction::MinimizeToTray,
            HitZone::CapMin => TitlebarAction::WinMinimize,
            HitZone::CapMax => TitlebarAction::WinMaximize,
            HitZone::CapClose => TitlebarAction::WinClose,
            _ => TitlebarAction::None,
        }
    }

    pub fn paint_d2d(&self, d: &mut D2dSurface, st: TitlebarChromeState) {
        let p = theme::palette();
        let w = self.width as f32;
        let h = TITLEBAR_H as f32;

        // Crisp opaque tinted titlebar (eliminates Dark-Mode Mica washout on icons/captions)
        d.fill_rect(0.0, 0.0, w, h, p.tabstrip);
        // Whisper bottom hairline separating integrated chrome from workspace
        d.draw_line(0.0, h - 0.5, w, h - 0.5, p.border, 1.0, false);

        // Brand mark
        if self.hover == HitZone::Brand {
            d.fill_rounded_rect(self.brand_rect.x, self.brand_rect.y, self.brand_rect.w, self.brand_rect.h, 6.0, p.hover_wash());
        }
        d2d::draw_brand_mark(d, self.brand_rect.cx(), self.brand_rect.cy(), 19.0, st.dark);

        // Floating pill tabs (bounded slice only)
        for (i, hit) in self.hits.iter().enumerate() {
            let Some(entry) = self.tabs.get(hit.tab_idx) else { continue };
            let is_act = entry.id == self.active_id;
            let is_hov = matches!(self.hover, HitZone::Tab(k) | HitZone::TabClose(k) if k == i);
            let r = hit.bounds;

            if is_act {
                let fill = if p.dark { Rgba::rgb(28, 28, 34) } else { Rgba::rgb(255, 255, 255) };
                if !p.dark { d.fill_rounded_rect(r.x, r.y + 1.0, r.w, r.h, 7.0, Rgba(16, 9, 9, 11)); }
                d.card(r.x, r.y, r.w, r.h, 7.0, fill, Some(p.border));
            } else if is_hov {
                d.fill_rounded_rect(r.x, r.y, r.w, r.h, 7.0, p.hover_wash());
            }

            let dot_col = if entry.is_new_page {
                if is_act { p.accent } else { p.text_muted }
            } else if entry.connected_state == 1 {
                if entry.lock_input { p.warn } else { p.success }
            } else if entry.connected_state == 2 || entry.connecting_requested {
                p.warn
            } else {
                p.text_muted
            };
            d.fill_ellipse(r.x + 12.0, r.cy(), 3.0, 3.0, dot_col);

            let tcol = if is_act { p.text } else if is_hov { p.text_secondary } else { p.text_muted };
            let show_close = hit.close.w > 0.0 && (is_act || is_hov);
            let txt_w = (r.w - if show_close { 46.0 } else { 26.0 }).max(12.0);
            d.draw_text(&entry.title, if is_act { TextStyle::UI_12_5_MED } else { TextStyle::UI_12_5 }, r.x + 21.0, r.y, txt_w, r.h, tcol, AlignH::Left, AlignV::Center);

            if show_close {
                let chov = self.hover == HitZone::TabClose(i);
                if chov {
                    d.fill_rounded_rect(hit.close.x + 1.0, hit.close.y + 1.0, hit.close.w - 2.0, hit.close.h - 2.0, 5.0, p.hover_wash_strong());
                }
                d2d::draw_icon_close(d, hit.close.cx(), hit.close.cy(), 10.5, if chov { p.text } else { p.text_muted });
            }
        }

        // Single '+' button (hidden only at extreme narrow widths)
        if self.add_rect.w > 0.0 {
            if self.hover == HitZone::AddTab {
                d.fill_rounded_rect(self.add_rect.x, self.add_rect.y, self.add_rect.w, self.add_rect.h, 7.0, p.hover_wash());
            }
            d2d::draw_icon_plus(d, self.add_rect.cx(), self.add_rect.cy(), 14.0, if self.hover == HitZone::AddTab { p.text } else { p.text_muted });
        }

        // Tab overflow picker ('▾') when open tabs exceed strip width
        if self.overflow_rect.w > 0.0 {
            let hov = self.hover == HitZone::TabOverflow;
            if hov {
                d.fill_rounded_rect(self.overflow_rect.x, self.overflow_rect.y, self.overflow_rect.w, self.overflow_rect.h, 7.0, p.hover_wash());
            }
            d2d::draw_icon_chevron(d, self.overflow_rect.cx(), self.overflow_rect.cy(), 10.5, 0, if hov { p.text } else { p.text_muted });
        }

        // Active RDP compact session controls
        if self.sess_compact.w > 0.0 {
            let sc = self.sess_compact;
            let hov = self.hover == HitZone::SessionCompact;
            let bg = if hov { p.hover_wash_strong() } else if p.dark { Rgba(20, 255, 255, 255) } else { Rgba(14, 24, 24, 27) };
            d.card(sc.x, sc.y, sc.w, sc.h, 7.0, bg, Some(p.border));
            if let Some(dc) = st.session_dot { d.fill_ellipse(sc.x + 8.5, sc.cy(), 2.8, 2.8, dc); }
            d2d::draw_icon_chevron(d, sc.x + sc.w - 8.5, sc.cy(), 9.0, 0, if hov { p.text } else { p.text_muted });
        } else if self.sess_group.w > 0.0 {
            let sg = self.sess_group;
            let sg_bg = if p.dark { Rgba(20, 255, 255, 255) } else { Rgba(14, 24, 24, 27) };
            d.card(sg.x, sg.y, sg.w, sg.h, 7.0, sg_bg, Some(p.border));
            if sg.w > SESSION_W + 20.0 && !st.session_timer.is_empty() {
                let tw = sg.w - SESSION_W - 4.0;
                d.draw_text(&st.session_timer, TextStyle::UI_12_TNUM, sg.x + 6.0, sg.y, tw, sg.h, p.text_muted, AlignH::Center, AlignV::Center);
                d.draw_line(sg.x + tw + 4.0, sg.y + 6.0, sg.x + tw + 4.0, sg.y + sg.h - 6.0, p.border, 1.0, false);
            }
            // Res selector
            if self.hover == HitZone::SessionRes {
                d.fill_rounded_rect(self.sess_res.x, self.sess_res.y, self.sess_res.w, self.sess_res.h, 5.0, p.hover_wash_strong());
            }
            if let Some(dc) = st.session_dot { d.fill_ellipse(self.sess_res.x + 9.0, self.sess_res.cy(), 3.0, 3.0, dc); }
            d.draw_text(st.res_label, TextStyle::UI_12_TNUM, self.sess_res.x + 17.0, self.sess_res.y, self.sess_res.w - 31.0, self.sess_res.h, p.text, AlignH::Left, AlignV::Center);
            d2d::draw_icon_chevron(d, self.sess_res.x + self.sess_res.w - 10.0, self.sess_res.cy(), 9.5, 0, p.text_muted);

            // Lock, Ghost, Mini, Disconnect icon toggles
            let items = [
                (self.sess_lock, HitZone::SessionLock, st.locked, p.warn, 0u8),
                (self.sess_ghost, HitZone::SessionGhost, st.ghost, p.purple, 1u8),
                (self.sess_mini, HitZone::SessionMini, false, p.text, 2u8),
                (self.sess_disc, HitZone::SessionDisc, false, p.danger, 3u8),
            ];
            for (rect, hz, active, acol, kind) in items {
                let hov = self.hover == hz;
                if active {
                    d.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 5.0, Rgba(if p.dark { 48 } else { 32 }, acol.1, acol.2, acol.3));
                } else if hov {
                    d.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 5.0, if kind == 3 { p.danger_soft } else { p.hover_wash_strong() });
                }
                let ic = if active { acol } else if kind == 3 && hov { p.danger_text } else if hov { p.text } else { p.text_muted };
                match kind {
                    0 => d2d::draw_icon_lock(d, rect.cx(), rect.cy(), 13.5, ic),
                    1 => d2d::draw_icon_ghost(d, rect.cx(), rect.cy(), 13.5, ic),
                    2 => d2d::draw_icon_pip(d, rect.cx(), rect.cy(), 13.5, ic),
                    _ => d2d::draw_icon_power(d, rect.cx(), rect.cy(), 13.0, ic),
                }
            }
        }

        // Far-right utilities: [Health Dot] [Theme] [Options] [Tray]
        for (rect, hz, active) in [
            (self.health_rect, HitZone::Health, false),
            (self.theme_rect, HitZone::Theme, false),
            (self.options_rect, HitZone::Options, st.options_open),
            (self.tray_rect, HitZone::Tray, false),
        ] {
            if active || self.hover == hz {
                d.fill_rounded_rect(rect.x, rect.y, rect.w, rect.h, 6.0, if active { p.hover_wash_strong() } else { p.hover_wash() });
            }
        }
        let hc = st.health_dot.unwrap_or(p.success);
        d.fill_ellipse(self.health_rect.cx(), self.health_rect.cy(), 5.5, 5.5, Rgba(42, hc.1, hc.2, hc.3));
        d.fill_ellipse(self.health_rect.cx(), self.health_rect.cy(), 3.2, 3.2, hc);
        d2d::draw_icon_theme(d, self.theme_rect.cx(), self.theme_rect.cy(), 14.5, st.dark, if self.hover == HitZone::Theme { p.text } else { p.text_secondary });
        d2d::draw_icon_sliders(d, self.options_rect.cx(), self.options_rect.cy(), 14.5, if st.options_open || self.hover == HitZone::Options { p.text } else { p.text_secondary });
        d2d::draw_icon_tray(d, self.tray_rect.cx(), self.tray_rect.cy(), 14.5, if self.hover == HitZone::Tray { p.text } else { p.text_secondary });

        // Hairline separator before native caption buttons
        let div_x = self.cap_min.x - 4.5;
        d.draw_line(div_x, 11.0, div_x, h - 11.0, p.border, 1.0, false);

        // Win11 Caption buttons (all rendered and handled in client area — zero DefWindowProcW NC painting)
        for (rect, code, kind) in [
            (self.cap_min, HTMINBUTTON, 0u8),
            (self.cap_max, HTMAXBUTTON, 1u8),
            (self.cap_close, HTCLOSE, 2u8),
        ] {
            let hov = match code {
                HTMINBUTTON => self.hover == HitZone::CapMin,
                HTMAXBUTTON => self.hover == HitZone::CapMax,
                HTCLOSE => self.hover == HitZone::CapClose,
                _ => false,
            };
            if hov {
                let bg = if kind == 2 { Rgba::rgb(196, 43, 28) } else { p.hover_wash_strong() };
                d.fill_rect(rect.x, rect.y, rect.w, rect.h, bg);
            }
            let fg = if hov && kind == 2 { Rgba::rgb(255, 255, 255) } else if hov { p.text } else { p.text_secondary };
            match kind {
                0 => d2d::draw_icon_caption_min(d, rect.cx(), rect.cy(), fg),
                1 => d2d::draw_icon_caption_max(d, rect.cx(), rect.cy(), st.maximized, fg),
                _ => d2d::draw_icon_caption_close(d, rect.cx(), rect.cy(), fg),
            }
        }
    }
}

use std::ffi::c_void;
use std::sync::Once;
use std::time::Instant;

use crate::d2d::{self, AlignH, AlignV, D2dSurface, TextStyle};
use crate::theme::{Rgba, lerp, palette};
use crate::win32::*;

/// L1 button tiers: Solid (flat #18181B/#F4F4F5), Tonal (borderless fill), Ghost, Danger.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PillVariant {
    Neutral = 0, // Tonal borderless surface_alt
    Accent = 1,  // Solid flat Graphite (#18181B light / #F4F4F5 dark)
    Danger = 2,  // Flat danger fill
    Ghost = 3,   // Transparent, soft hover wash
}

// ============================================================================
// Apple (zeta, response) Damped Spring Solver — Interruptible & Velocity-Aware
// ============================================================================

#[derive(Clone, Copy, Debug)]
pub struct Spring { pub zeta: f32, pub response: f32 }

impl Spring {
    pub const PRESS: Self = Self { zeta: 1.00, response: 0.14 };
    pub const HOVER: Self = Self { zeta: 1.00, response: 0.18 };
    pub const TAB: Self = Self { zeta: 0.94, response: 0.26 };
    pub const SWITCH: Self = Self { zeta: 0.88, response: 0.22 };
    pub const DRAWER: Self = Self { zeta: 0.92, response: 0.26 };
}

#[derive(Clone, Copy)]
struct Track { key: u64, x: f32, v: f32, to: f32, z: f32, w: f32 }

pub struct UiAnimator {
    tracks: Vec<Track>,
    last: Option<Instant>,
    pub reduced: bool,
}

impl Default for UiAnimator {
    fn default() -> Self { Self::new() }
}

impl UiAnimator {
    pub fn new() -> Self {
        Self { tracks: Vec::with_capacity(20), last: None, reduced: !is_client_animations_enabled() }
    }

    pub fn refresh_a11y(&mut self) {
        self.reduced = !is_client_animations_enabled();
    }

    /// Velocity-preserving spring retarget.
    pub fn to(&mut self, key: u64, cur: f32, to: f32, s: Spring) {
        if !cur.is_finite() || !to.is_finite() { return; }
        let w = std::f32::consts::TAU / s.response.max(0.05);
        if self.tracks.is_empty() { self.last = Some(Instant::now()); }
        if let Some(t) = self.tracks.iter_mut().find(|t| t.key == key) {
            (t.to, t.z, t.w) = (to, s.zeta, w);
            return;
        }
        if (cur - to).abs() >= 1e-4 {
            self.tracks.push(Track { key, x: cur, v: 0.0, to, z: s.zeta, w });
        }
    }

    pub fn is_active(&self) -> bool { !self.tracks.is_empty() }

    pub fn step_each(&mut self, mut on_value: impl FnMut(u64, f32)) -> bool {
        if self.tracks.is_empty() { return false; }
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(1.0 / 60.0, |p| now.duration_since(p).as_secs_f32().clamp(0.001, 0.05));
        let n = (dt / 0.004).ceil().clamp(1.0, 12.0) as u32;
        let h = dt / n as f32;
        let mut i = 0;
        while i < self.tracks.len() {
            let t = &mut self.tracks[i];
            if self.reduced {
                (t.x, t.v) = (t.to, 0.0);
            } else {
                let (k, c) = (t.w * t.w, 2.0 * t.z * t.w);
                for _ in 0..n {
                    t.v += (-k * (t.x - t.to) - c * t.v) * h;
                    t.x += t.v * h;
                }
            }
            if (t.x - t.to).abs() < 1e-3 && t.v.abs() < 1e-2 {
                let (k, v) = (t.key, t.to);
                self.tracks.swap_remove(i);
                on_value(k, v);
            } else {
                on_value(t.key, t.x);
                i += 1;
            }
        }
        if self.tracks.is_empty() { self.last = None; }
        true
    }
}

#[inline]
pub const fn point_in_rect(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[inline]
pub const fn with_alpha(c: Rgba, a: u8) -> Rgba { Rgba(a, c.1, c.2, c.3) }

#[inline]
fn to_f_rect(r: RECT) -> (f32, f32, f32, f32) {
    (r.left as f32, r.top as f32, (r.right - r.left).max(0) as f32, (r.bottom - r.top).max(0) as f32)
}

// ============================================================================
// Controls (Dual D2D + legacy GDI+ paint for dialogs)
// ============================================================================

#[derive(Clone)]
pub struct PillBtn {
    pub id: u32,
    pub rect: RECT,
    pub text: String,
    pub variant: PillVariant,
    pub radius: f32,
    pub hover: f32,
    pub press: f32,
    pub enabled: bool,
    pub visible: bool,
}

impl PillBtn {
    pub fn new(id: u32, text: &str, variant: PillVariant) -> Self {
        Self {
            id, rect: RECT::default(), text: text.to_string(), variant,
            radius: 7.0, hover: 0.0, press: 0.0, enabled: true, visible: true,
        }
    }
    pub fn set_text(&mut self, text: &str) { self.text.clear(); self.text.push_str(text); }

    pub fn paint_d2d(&self, d: &mut D2dSurface, st: TextStyle) {
        if !self.visible { return; }
        let p = palette();
        let (x, y, w, h) = to_f_rect(self.rect);
        if w <= 1.0 || h <= 1.0 { return; }
        let t = self.hover.clamp(0.0, 1.0);
        let scale = 1.0 - 0.03 * self.press.clamp(0.0, 1.0);
        d.set_scale_about(x + w * 0.5, y + h * 0.5, scale);

        let (bg, border, fg) = if !self.enabled {
            (p.disabled_bg, None, p.disabled_text)
        } else {
            match self.variant {
                PillVariant::Accent => (lerp(p.cta_bg(), p.cta_hover(), t), None, p.cta_ink()),
                PillVariant::Danger => (lerp(p.danger, p.danger_hover, t), None, Rgba::rgb(255, 255, 255)),
                PillVariant::Ghost => (with_alpha(p.hover_wash(), (p.hover_wash().0 as f32 * t) as u8), None, lerp(p.text_secondary, p.text, t)),
                PillVariant::Neutral => (lerp(p.surface_alt, p.control_hover, t), Some(p.border), p.text),
            }
        };
        if bg.0 > 0 {
            d.fill_rounded_rect(x, y, w, h, self.radius, bg);
        }
        if let Some(bc) = border {
            d.stroke_rounded_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, (self.radius - 0.5).max(0.0), bc, 1.0, false);
        }
        if !self.text.is_empty() {
            d.draw_text(&self.text, st, x, y, w, h, fg, AlignH::Center, AlignV::Center);
        }
        d.reset_transform();
    }
}

/// Trailing right-aligned pill toggle switch (36×20px, macOS/Linear style).
#[derive(Clone)]
pub struct ToggleSwitch {
    pub rect: RECT,
    pub text: String,
    pub checked: bool,
    pub thumb_anim: f32,
    pub hover: f32,
    pub visible: bool,
}

impl ToggleSwitch {
    pub fn new(text: &str, checked: bool) -> Self {
        Self {
            rect: RECT::default(), text: text.to_string(),
            checked, thumb_anim: if checked { 1.0 } else { 0.0 }, hover: 0.0, visible: true,
        }
    }

    pub fn paint_d2d(&self, d: &mut D2dSurface, st: TextStyle) {
        if !self.visible { return; }
        let p = palette();
        let (x, y, w, h) = to_f_rect(self.rect);
        const TW: f32 = 34.0;
        const TH: f32 = 20.0;
        const TD: f32 = 14.0;
        let t = self.thumb_anim.clamp(0.0, 1.0);

        if self.hover > 0.01 {
            d.fill_rounded_rect(x - 6.0, y, w + 12.0, h, 7.0, with_alpha(p.hover_wash(), (p.hover_wash().0 as f32 * self.hover) as u8));
        }

        // Label LEFT, switch RIGHT
        d.draw_text(&self.text, st, x, y, (w - TW - 10.0).max(20.0), h, p.text, AlignH::Left, AlignV::Center);

        let sx = x + w - TW;
        let sy = y + (h - TH) * 0.5;
        let track_off = if p.dark { Rgba::rgb(46, 46, 54) } else { Rgba::rgb(212, 212, 216) };
        let track_on = if p.dark { Rgba::rgb(244, 244, 245) } else { Rgba::rgb(24, 24, 27) };
        d.fill_rounded_rect(sx, sy, TW, TH, TH * 0.5, lerp(track_off, track_on, t));

        let thumb_x = sx + 3.0 + (TW - TD - 6.0) * t;
        let thumb_y = sy + (TH - TD) * 0.5;
        let thumb_col = if p.dark { lerp(Rgba::rgb(212, 212, 216), Rgba::rgb(9, 9, 11), t) } else { Rgba::rgb(255, 255, 255) };
        if !p.dark { d.fill_ellipse(thumb_x + TD * 0.5, thumb_y + TD * 0.5 + 0.8, TD * 0.5, TD * 0.5, Rgba(28, 0, 0, 0)); }
        d.fill_ellipse(thumb_x + TD * 0.5, thumb_y + TD * 0.5, TD * 0.5, TD * 0.5, thumb_col);
    }
}

/// Connected multi-segment toggle with crisp sliding elevated white thumb.
#[derive(Clone)]
pub struct SegmentedControl {
    pub rect: RECT,
    pub items: Vec<String>,
    pub selected_index: usize,
    pub anim_pos: f32,
    pub hover_idx: Option<usize>,
    pub visible: bool,
}

impl SegmentedControl {
    pub fn new(items: Vec<String>, selected: usize) -> Self {
        let sel = if items.is_empty() { 0 } else { selected.min(items.len() - 1) };
        Self { rect: RECT::default(), items, selected_index: sel, anim_pos: sel as f32, hover_idx: None, visible: true }
    }

    pub fn hit_index(&self, x: i32, y: i32) -> Option<usize> {
        if !self.visible || self.items.is_empty() || !point_in_rect(self.rect, x, y) { return None; }
        let rw = (self.rect.right - self.rect.left).max(1) as f32;
        let idx = (((x - self.rect.left).max(0) as f32 / rw) * self.items.len() as f32) as usize;
        Some(idx.min(self.items.len() - 1))
    }

    pub fn paint_d2d(&self, d: &mut D2dSurface, st: TextStyle) {
        if !self.visible || self.items.is_empty() { return; }
        let p = palette();
        let (x, y, w, h) = to_f_rect(self.rect);
        d.fill_rounded_rect(x, y, w, h, 8.0, p.track);
        let n = self.items.len();
        let pad = 3.0f32;
        let sw = (w - pad * 2.0).max(4.0) / n as f32;
        let th = (h - pad * 2.0).max(8.0);
        let tx = x + pad + self.anim_pos.clamp(0.0, (n - 1) as f32) * sw;
        let ty = y + pad;
        if !p.dark { d.fill_rounded_rect(tx, ty + 1.0, sw, th, 6.0, Rgba(18, 9, 9, 11)); }
        let thumb_bg = if p.dark { p.surface_alt } else { p.surface };
        d.card(tx, ty, sw, th, 6.0, thumb_bg, Some(p.border));
        for (i, label) in self.items.iter().enumerate() {
            let sx = x + pad + i as f32 * sw;
            let sel = i == self.selected_index;
            let hov = self.hover_idx == Some(i) && !sel;
            let col = if sel { p.text } else if hov { p.text_secondary } else { p.text_muted };
            d.draw_text(label, st, sx, y, sw, h, col, AlignH::Center, AlignV::Center);
        }
    }
}

/// Shared scrollbar geometry used by `dialogs.rs`.
pub struct ScrollBarMetrics;

impl ScrollBarMetrics {
    pub fn compute(area: RECT, view_h: i32, max_scroll: i32, scroll_y: i32) -> Option<(RECT, RECT)> {
        if max_scroll <= 0 || view_h <= 16 { return None; }
        let track = rc(area.right - 8, area.top + 2, 6, view_h - 4);
        let track_h = (track.bottom - track.top).max(1);
        let total = (view_h + max_scroll).max(1) as f32;
        let thumb_h = ((track_h as f32) * (view_h as f32 / total)).round().clamp(24.0, track_h as f32) as i32;
        let travel = (track_h - thumb_h).max(1) as f32;
        let ty = track.top + (((scroll_y.clamp(0, max_scroll) as f32) / (max_scroll as f32)) * travel).round() as i32;
        Some((track, rc(track.left, ty, 6, thumb_h)))
    }
    pub fn paint_d2d(d: &D2dSurface, track: RECT, thumb: RECT, track_col: Rgba, dragging: bool) {
        let p = palette();
        let (tx, ty, tw, th) = to_f_rect(track);
        let (bx, by, bw, bh) = to_f_rect(thumb);
        d.fill_rounded_rect(tx, ty, tw, th, 3.0, track_col);
        let tc = if dragging { p.text_muted } else { p.border_strong };
        d.fill_rounded_rect(bx, by, bw, bh, 3.0, tc);
    }
    pub fn drag_to_scroll(track: RECT, thumb: RECT, mouse_y: i32, offset: i32, max_scroll: i32) -> i32 {
        let travel = ((track.bottom - track.top) - (thumb.bottom - thumb.top)).max(1) as f32;
        let frac = ((mouse_y - offset - track.top) as f32 / travel).clamp(0.0, 1.0);
        (frac * max_scroll as f32).round() as i32
    }
}

// ============================================================================
// Layered Direct2D Popup Menu (PipPopupMenu — borderless hover wash, crisp AA)
// ============================================================================

#[derive(Clone, Debug)]
pub struct MenuItem { pub id: usize, pub label: String, pub checked: bool, pub is_separator: bool, pub danger: bool }

impl MenuItem {
    pub fn item(id: usize, label: &str, checked: bool) -> Self {
        Self { id, label: label.to_string(), checked, is_separator: false, danger: false }
    }
    pub fn danger_item(id: usize, label: &str) -> Self {
        Self { id, label: label.to_string(), checked: false, is_separator: false, danger: true }
    }
    pub fn separator() -> Self {
        Self { id: 0, label: String::new(), checked: false, is_separator: true, danger: false }
    }
}

static REG_MENU_ONCE: Once = Once::new();
const MENU_PAD: f32 = 6.0;
const MENU_ITEM_H: f32 = 30.0;
const MENU_SEP_H: f32 = 9.0;

struct MenuState {
    items: Vec<MenuItem>,
    rects: Vec<(f32, f32, f32, f32)>,
    hover_idx: Option<usize>,
    selected_id: Option<usize>,
    done: bool,
    tracking: bool,
    screen_x: i32,
    screen_y: i32,
    w: i32,
    h: i32,
    surf: D2dSurface,
}

impl MenuState {
    fn render(&mut self, hwnd: HWND) {
        let p = palette();
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if !self.surf.begin(self.w, self.h, dpi, true) { return; }
        self.surf.clear(Rgba(0, 0, 0, 0));
        let (fw, fh) = (self.w as f32, self.h as f32);
        let bg = if p.dark { Rgba(242, 24, 24, 28) } else { Rgba(248, 255, 255, 255) };
        let bdr = if p.dark { Rgba(34, 255, 255, 255) } else { Rgba(24, 24, 24, 27) };
        // Inner card inset 4px for crisp shadow edge
        let (ix, iy, iw, ih) = (4.0, 3.0, fw - 8.0, fh - 8.0);
        if !p.dark {
            self.surf.fill_rounded_rect(ix, iy + 2.0, iw, ih, 10.0, Rgba(18, 9, 9, 11));
            self.surf.fill_rounded_rect(ix - 1.5, iy + 3.0, iw + 3.0, ih + 1.5, 11.5, Rgba(10, 9, 9, 11));
        }
        self.surf.card(ix, iy, iw, ih, 10.0, bg, Some(bdr));

        for (i, (item, &(rx, ry, rw, rh))) in self.items.iter().zip(self.rects.iter()).enumerate() {
            if item.is_separator {
                let sy = ry + rh * 0.5;
                self.surf.draw_line(ix + 10.0, sy, ix + iw - 10.0, sy, p.border, 1.0, false);
                continue;
            }
            let is_hov = self.hover_idx == Some(i);
            if is_hov {
                let hcol = if item.danger { p.danger_soft } else { p.hover_wash_strong() };
                self.surf.fill_rounded_rect(rx, ry + 1.0, rw, rh - 2.0, 6.0, hcol);
            }
            if item.checked {
                d2d::draw_icon_check(&self.surf, rx + 13.0, ry + rh * 0.5, 12.0, p.accent);
            }
            let fg = if item.danger { p.danger_text } else if is_hov || item.checked { p.text } else { p.text_secondary };
            let tx = if self.items.iter().any(|it| it.checked) { rx + 26.0 } else { rx + 10.0 };
            self.surf.draw_text(&item.label, TextStyle::UI_13, tx, ry, (rw - (tx - rx) - 10.0).max(20.0), rh, fg, AlignH::Left, AlignV::Center);
        }
        self.surf.end_to_layered_window(hwnd, self.screen_x, self.screen_y, 255);
    }
}

fn find_next_sel(items: &[MenuItem], cur: Option<usize>, dir: i32) -> Option<usize> {
    let n = items.len() as i32;
    if n == 0 { return None; }
    let start = cur.map(|i| i as i32).unwrap_or(if dir > 0 { -1 } else { 0 });
    (1..=n).map(|s| (((start + dir * s) % n + n) % n) as usize).find(|&i| !items[i].is_separator)
}

unsafe extern "system" fn menu_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MenuState;
    match msg {
        WM_NCCREATE => {
            let cs = &*(lp as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            1
        }
        WM_ACTIVATE => {
            if (wp & 0xFFFF) == WA_INACTIVE && !ptr.is_null() { (*ptr).done = true; }
            0
        }
        WM_MOUSEMOVE if !ptr.is_null() => {
            let st = &mut *ptr;
            ensure_mouse_leave(hwnd, &mut st.tracking);
            let (x, y) = unpack_point(lp);
            let (fx, fy) = (x as f32, y as f32);
            let hit = st.items.iter().zip(st.rects.iter()).position(|(it, &(rx, ry, rw, rh))| !it.is_separator && fx >= rx && fx < rx + rw && fy >= ry && fy < ry + rh);
            set_hand_cursor(hit.is_some());
            if st.hover_idx != hit { st.hover_idx = hit; st.render(hwnd); }
            0
        }
        WM_MOUSELEAVE if !ptr.is_null() => {
            let st = &mut *ptr;
            st.tracking = false;
            if st.hover_idx.take().is_some() { st.render(hwnd); }
            0
        }
        WM_LBUTTONDOWN => 0,
        WM_LBUTTONUP if !ptr.is_null() => {
            let st = &mut *ptr;
            let (x, y) = unpack_point(lp);
            let (fx, fy) = (x as f32, y as f32);
            if let Some((it, _)) = st.items.iter().zip(st.rects.iter()).find(|(it, &(rx, ry, rw, rh))| !it.is_separator && fx >= rx && fx < rx + rw && fy >= ry && fy < ry + rh) {
                st.selected_id = Some(it.id);
            }
            st.done = true;
            0
        }
        WM_KEYDOWN if !ptr.is_null() => {
            let st = &mut *ptr;
            match wp {
                VK_ESCAPE => st.done = true,
                VK_UP => { st.hover_idx = find_next_sel(&st.items, st.hover_idx, -1); st.render(hwnd); }
                VK_DOWN => { st.hover_idx = find_next_sel(&st.items, st.hover_idx, 1); st.render(hwnd); }
                VK_RETURN => { if let Some(i) = st.hover_idx { st.selected_id = Some(st.items[i].id); } st.done = true; }
                _ => {}
            }
            0
        }
        WM_NCDESTROY => {
            if !ptr.is_null() {
                (*ptr).surf.release_resources();
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub unsafe fn show_popup_menu(owner_hwnd: HWND, screen_x: i32, screen_y: i32, min_w: i32, items: &[MenuItem]) -> Option<usize> {
    if items.is_empty() { return None; }
    let hinst = GetModuleHandleW(std::ptr::null());
    let cls_name = to_wide("PipLayeredMenu");
    REG_MENU_ONCE.call_once(|| {
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: menu_wnd_proc,
            cbClsExtra: 0, cbWndExtra: 0, hInstance: hinst,
            hIcon: 0, hCursor: LoadCursorW(0, IDC_ARROW as *const u16),
            hbrBackground: 0, lpszMenuName: std::ptr::null(),
            lpszClassName: cls_name.as_ptr(), hIconSm: 0,
        });
    });

    let has_checks = items.iter().any(|it| it.checked);
    let max_tw = items.iter().filter(|it| !it.is_separator).map(|it| d2d::measure_text_dip(&it.label, TextStyle::UI_13)).fold(0.0f32, f32::max);
    let extra = if has_checks { 52.0 } else { 36.0 };
    let menu_w = ((max_tw + extra).ceil() as i32).max(min_w).clamp(150, 440) + 8;

    let mut y = 3.0 + MENU_PAD;
    let mut rects = Vec::with_capacity(items.len());
    for it in items {
        let rh = if it.is_separator { MENU_SEP_H } else { MENU_ITEM_H };
        rects.push((4.0 + MENU_PAD, y, menu_w as f32 - 8.0 - MENU_PAD * 2.0, rh));
        y += rh;
    }
    let menu_h = (y + MENU_PAD + 5.0).ceil() as i32;

    let (mut px, mut py) = (screen_x - 4, screen_y);
    let hmon = MonitorFromPoint(POINT { x: screen_x, y: screen_y }, MONITOR_DEFAULTTONEAREST);
    if hmon != 0 {
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            if px + menu_w > mi.rcWork.right - 4 { px = (mi.rcWork.right - menu_w - 4).max(mi.rcWork.left + 4); }
            if py + menu_h > mi.rcWork.bottom - 4 { py = (screen_y - menu_h).max(mi.rcWork.top + 4); }
            if px < mi.rcWork.left + 4 { px = mi.rcWork.left + 4; }
        }
    }

    let mut st = Box::new(MenuState {
        items: items.to_vec(), rects, hover_idx: None, selected_id: None, done: false,
        tracking: false, screen_x: px, screen_y: py, w: menu_w, h: menu_h, surf: D2dSurface::new(),
    });
    let st_ptr = (&mut *st) as *mut MenuState as *mut c_void;
    let empty = to_wide("");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        cls_name.as_ptr(), empty.as_ptr(), WS_POPUP,
        px, py, menu_w, menu_h, owner_hwnd, 0, hinst, st_ptr,
    );
    if hwnd == 0 { return None; }
    st.render(hwnd);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(hwnd);

    let mut msg = MSG::default();
    while !st.done && IsWindow(hwnd) != 0 {
        let gm = GetMessageW(&mut msg, 0, 0, 0);
        if gm <= 0 {
            if gm == 0 { PostQuitMessage(msg.wParam as i32); }
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    let picked = st.selected_id;
    DestroyWindow(hwnd);
    picked
}

/// Clamps a popup/popover rectangle inside the work area of the monitor containing `anchor`.
pub fn clamp_to_work_area(anchor: POINT, w: i32, h: i32, preferred: POINT) -> POINT {
    let hmon = unsafe { MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST) };
    if hmon == 0 { return preferred; }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(hmon, &mut mi) } == 0 { return preferred; }
    POINT {
        x: preferred.x.clamp(mi.rcWork.left + 8, (mi.rcWork.right - w - 8).max(mi.rcWork.left + 8)),
        y: preferred.y.clamp(mi.rcWork.top + 8, (mi.rcWork.bottom - h - 8).max(mi.rcWork.top + 8)),
    }
}

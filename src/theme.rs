use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::d2d::D2dSurface;
use crate::model::IconBadgeState;
use crate::win32::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self { Self(255, r, g, b) }
    pub const fn colorref(self) -> u32 { (self.1 as u32) | ((self.2 as u32) << 8) | ((self.3 as u32) << 16) }
}

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct ThemePalette {
    pub dark: bool,
    pub canvas: Rgba,
    pub tabstrip: Rgba,
    pub chrome: Rgba,
    pub surface: Rgba,
    pub surface_alt: Rgba,
    pub track: Rgba,
    pub control: Rgba,
    pub control_hover: Rgba,
    pub disabled_bg: Rgba,
    pub disabled_text: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub border_window: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub accent_soft: Rgba,
    pub accent_ring: Rgba,
    pub success: Rgba,
    pub success_text: Rgba,
    pub success_soft: Rgba,
    pub warn: Rgba,
    pub warn_text: Rgba,
    pub warn_soft: Rgba,
    pub purple: Rgba,
    pub purple_text: Rgba,
    pub purple_soft: Rgba,
    pub danger: Rgba,
    pub danger_hover: Rgba,
    pub danger_text: Rgba,
    pub danger_soft: Rgba,
    pub catchlight: Rgba,
}

/// Default luminous theme: L1 Alabaster Neutral.
pub const LIGHT: ThemePalette = ThemePalette {
    dark: false,
    canvas: Rgba::rgb(247, 247, 248),
    tabstrip: Rgba::rgb(239, 239, 241),
    chrome: Rgba::rgb(250, 250, 251),
    surface: Rgba::rgb(255, 255, 255),
    surface_alt: Rgba::rgb(242, 242, 244),
    track: Rgba::rgb(235, 235, 239),
    control: Rgba::rgb(255, 255, 255),
    control_hover: Rgba::rgb(242, 242, 244),
    disabled_bg: Rgba::rgb(239, 239, 242),
    disabled_text: Rgba::rgb(138, 138, 147),
    border: Rgba(21, 24, 24, 27),
    border_strong: Rgba(41, 24, 24, 27),
    border_window: Rgba::rgb(228, 228, 231),
    text: Rgba::rgb(17, 17, 20),
    text_secondary: Rgba::rgb(82, 82, 91),
    text_muted: Rgba::rgb(110, 110, 119),
    accent: Rgba::rgb(37, 99, 235),
    accent_text: Rgba::rgb(29, 78, 216),
    accent_soft: Rgba::rgb(239, 246, 255),
    accent_ring: Rgba::rgb(37, 99, 235),
    success: Rgba::rgb(5, 150, 105),
    success_text: Rgba::rgb(4, 120, 87),
    success_soft: Rgba::rgb(236, 253, 245),
    warn: Rgba::rgb(217, 119, 6),
    warn_text: Rgba::rgb(146, 64, 14),
    warn_soft: Rgba::rgb(254, 243, 199),
    purple: Rgba::rgb(124, 58, 237),
    purple_text: Rgba::rgb(109, 40, 217),
    purple_soft: Rgba::rgb(245, 243, 255),
    danger: Rgba::rgb(220, 38, 38),
    danger_hover: Rgba::rgb(185, 28, 28),
    danger_text: Rgba::rgb(185, 28, 28),
    danger_soft: Rgba::rgb(254, 242, 242),
    catchlight: Rgba(235, 255, 255, 255),
};

/// Companion toggle theme: L1 Linear Carbon.
pub const DARK: ThemePalette = ThemePalette {
    dark: true,
    canvas: Rgba::rgb(13, 13, 16),
    tabstrip: Rgba::rgb(9, 9, 11),
    chrome: Rgba::rgb(17, 17, 20),
    surface: Rgba::rgb(22, 22, 26),
    surface_alt: Rgba::rgb(30, 30, 36),
    track: Rgba::rgb(26, 26, 32),
    control: Rgba::rgb(31, 31, 38),
    control_hover: Rgba::rgb(40, 40, 49),
    disabled_bg: Rgba::rgb(22, 22, 26),
    disabled_text: Rgba::rgb(100, 100, 110),
    border: Rgba(20, 255, 255, 255),
    border_strong: Rgba(41, 255, 255, 255),
    border_window: Rgba::rgb(39, 39, 46),
    text: Rgba::rgb(244, 244, 245),
    text_secondary: Rgba::rgb(161, 161, 170),
    text_muted: Rgba::rgb(142, 142, 152),
    accent: Rgba::rgb(96, 165, 250),
    accent_text: Rgba::rgb(96, 165, 250),
    accent_soft: Rgba(38, 96, 165, 250),
    accent_ring: Rgba::rgb(96, 165, 250),
    success: Rgba::rgb(52, 211, 153),
    success_text: Rgba::rgb(52, 211, 153),
    success_soft: Rgba(34, 52, 211, 153),
    warn: Rgba::rgb(251, 191, 36),
    warn_text: Rgba::rgb(251, 191, 36),
    warn_soft: Rgba(36, 251, 191, 36),
    purple: Rgba::rgb(192, 132, 252),
    purple_text: Rgba::rgb(192, 132, 252),
    purple_soft: Rgba(40, 192, 132, 252),
    danger: Rgba::rgb(248, 113, 113),
    danger_hover: Rgba::rgb(239, 68, 68),
    danger_text: Rgba::rgb(248, 113, 113),
    danger_soft: Rgba(38, 248, 113, 113),
    catchlight: Rgba(24, 255, 255, 255),
};

impl ThemePalette {
    #[inline] pub fn cta_bg(&self) -> Rgba { if self.dark { Rgba::rgb(244, 244, 245) } else { Rgba::rgb(24, 24, 27) } }
    #[inline] pub fn cta_hover(&self) -> Rgba { if self.dark { Rgba::rgb(255, 255, 255) } else { Rgba::rgb(39, 39, 42) } }
    #[inline] pub fn cta_ink(&self) -> Rgba { if self.dark { Rgba::rgb(9, 9, 11) } else { Rgba::rgb(255, 255, 255) } }
    #[inline] pub fn hover_wash(&self) -> Rgba { if self.dark { Rgba(18, 255, 255, 255) } else { Rgba(14, 24, 24, 27) } }
    #[inline] pub fn hover_wash_strong(&self) -> Rgba { if self.dark { Rgba(28, 255, 255, 255) } else { Rgba(22, 24, 24, 27) } }
}

static DARK_MODE: AtomicBool = AtomicBool::new(false);

#[inline] pub fn is_dark() -> bool { DARK_MODE.load(Ordering::Relaxed) }
#[inline] pub fn set_dark(dark: bool) { DARK_MODE.store(dark, Ordering::Relaxed); }
#[inline] pub fn palette() -> &'static ThemePalette { if is_dark() { &DARK } else { &LIGHT } }

#[inline]
pub fn lerp(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba(
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t) as u8,
        (a.3 as f32 + (b.3 as f32 - a.3 as f32) * t) as u8,
    )
}

pub fn apply_backdrop(hwnd: HWND) {
    if hwnd == 0 { return; }
    let build = windows_build_number();
    unsafe {
        let layered = (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED) != 0;
        let dark: i32 = if is_dark() { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const c_void, 4);
        let round: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const c_void, 4);
        let ncrp: i32 = if layered { DWMNCRP_DISABLED } else { DWMNCRP_ENABLED };
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_NCRENDERING_POLICY, &ncrp as *const _ as *const c_void, 4);
        if build >= 22621 {
            // Keep DWM backdrop OFF so GDI child HWNDs (EDIT/IME/ActiveX RDP) never suffer alpha=0 washout.
            let none: i32 = DWMSBT_NONE;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &none as *const _ as *const c_void, 4);
        }
        // Only extend 1px top margin when opaque; under WS_EX_LAYERED clear MARGINS to 0 so DWM/uxtheme never falls back to Win7 Basic chrome.
        let margins = if layered {
            MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 0 }
        } else {
            MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 }
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

pub fn apply_window_chrome(hwnd: HWND, border_color: Rgba) {
    if hwnd == 0 { return; }
    let pal = palette();
    unsafe {
        let dark: i32 = if is_dark() { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as *const c_void, 4);
        let round: i32 = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as *const c_void, 4);
        let cref = border_color.colorref();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &cref as *const _ as *const c_void, 4);
        let cap_cref = pal.canvas.colorref();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &cap_cref as *const _ as *const c_void, 4);
        let txt_cref = pal.text.colorref();
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &txt_cref as *const _ as *const c_void, 4);
    }
}

pub fn make_ui_font_weight_dpi(dip: i32, weight: i32, mono: bool, dpi: u32) -> HFONT {
    let mut lf = LOGFONTW::default();
    let px = -((dip as f32 * dpi.max(96) as f32 / 96.0).round() as i32).max(1);
    lf.lfHeight = px;
    lf.lfWeight = weight;
    lf.lfQuality = 6; // CLEARTYPE_NATURAL_QUALITY
    let name = if mono { "Cascadia Mono" } else { "Segoe UI Variable Text" };
    let units: Vec<u16> = name.encode_utf16().collect();
    let count = units.len().min(31);
    lf.lfFaceName[..count].copy_from_slice(&units[..count]);
    unsafe { CreateFontIndirectW(&lf) }
}

/// Pure Direct2D + Win32 `CreateIconIndirect` app/tray icon generator (zero `gdiplus.dll`!).
pub fn render_app_icon(size: i32, state: IconBadgeState, draw_dot: bool) -> HICON {
    let mut d = D2dSurface::new();
    if !d.begin(size, size, 96, true) { return 0; }
    d.clear(Rgba(0, 0, 0, 0));

    let s = size as f32;
    let pad = s * 0.08;
    let w = s - pad * 2.0;
    let h = s - pad * 2.0;
    let (tile_a, tile_b) = match state {
        IconBadgeState::Locked => (Rgba::rgb(217, 119, 6), Rgba::rgb(180, 83, 9)),
        IconBadgeState::Ghost => (Rgba::rgb(124, 58, 237), Rgba::rgb(91, 33, 182)),
        _ => (Rgba::rgb(24, 24, 27), Rgba::rgb(39, 39, 42)),
    };
    d.fill_rounded_rect_gradient(pad, pad, w, h, s * 0.24, tile_a, tile_b);
    d.stroke_rounded_rect(pad + 0.5, pad + 0.5, w - 1.0, h - 1.0, s * 0.22, Rgba(50, 255, 255, 255), 1.0, false);

    // Outer host wireframe
    let fw = w * 0.62;
    let fh = h * 0.50;
    let fx = pad + (w - fw) * 0.5;
    let fy = pad + (h - fh) * 0.5;
    d.stroke_rounded_rect(fx, fy, fw, fh, s * 0.08, Rgba(210, 255, 255, 255), (s * 0.06).max(1.2), false);

    // Inner Child Portal tile
    let pw = fw * 0.56;
    let ph = fh * 0.54;
    let portal = match state {
        IconBadgeState::Locked | IconBadgeState::Ghost => Rgba(240, 255, 255, 255),
        _ => Rgba::rgb(59, 130, 246),
    };
    d.fill_rounded_rect(fx + fw - pw - s * 0.055, fy + fh - ph - s * 0.055, pw, ph, s * 0.06, portal);

    if draw_dot {
        let dot = match state {
            IconBadgeState::Idle => Rgba::rgb(161, 161, 170),
            IconBadgeState::Connected => Rgba::rgb(16, 185, 129),
            IconBadgeState::Locked => Rgba::rgb(245, 158, 11),
            IconBadgeState::Ghost => Rgba::rgb(168, 85, 247),
        };
        let r = s * 0.13;
        let (cx, cy) = (s - r - 1.5, r + 1.5);
        d.fill_ellipse(cx, cy, r + 1.2, r + 1.2, Rgba::rgb(255, 255, 255));
        d.fill_ellipse(cx, cy, r, r, dot);
    }

    if !d.end_draw_only() {
        d.release_resources();
        return 0;
    }
    let hbm_color = d.detach_dib();
    d.release_resources();
    if hbm_color == 0 { return 0; }

    let stride = (((size + 15) / 16) * 2) as usize;
    let mask = vec![0u8; stride * size.max(1) as usize];
    unsafe {
        let hbm_mask = CreateBitmap(size, size, 1, 1, mask.as_ptr() as *const c_void);
        if hbm_mask == 0 {
            DeleteObject(hbm_color);
            return 0;
        }
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: hbm_mask, hbmColor: hbm_color };
        let hicon = CreateIconIndirect(&info);
        DeleteObject(hbm_mask);
        DeleteObject(hbm_color);
        hicon
    }
}

pub struct IconCache {
    pub window_icon: HICON,
    pub tray_icons: [HICON; 4],
}

impl IconCache {
    pub fn new() -> Self {
        Self {
            window_icon: render_app_icon(32, IconBadgeState::Connected, false),
            tray_icons: [
                render_app_icon(32, IconBadgeState::Idle, true),
                render_app_icon(32, IconBadgeState::Connected, true),
                render_app_icon(32, IconBadgeState::Locked, true),
                render_app_icon(32, IconBadgeState::Ghost, true),
            ],
        }
    }

    pub fn tray(&self, state: IconBadgeState) -> HICON {
        self.tray_icons[state as usize]
    }
}

impl Drop for IconCache {
    fn drop(&mut self) {
        unsafe {
            if self.window_icon != 0 { DestroyIcon(self.window_icon); }
            for ic in self.tray_icons {
                if ic != 0 { DestroyIcon(ic); }
            }
        }
    }
}

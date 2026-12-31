#![allow(non_snake_case, non_camel_case_types, dead_code)]

//! Zero-crate Direct2D 1.1 + DirectWrite rendering engine (R1-A architecture).
//! Renders onto a top-down 32bpp PARGB `CreateDIBSection` via `ID2D1DCRenderTarget`,
//! giving crisp DPI-scaled hairlines, `Segoe UI Variable` + CJK DirectWrite fallback,
//! OpenType `tnum` tabular figures, premultiplied alpha over Win11 Mica Alt,
//! and subpixel `Matrix3x2::Scale` spring animations with zero external Cargo crates.

use std::ffi::c_void;
use std::ptr;

use crate::theme::Rgba;
use crate::win32::*;

const IID_ID2D1_FACTORY: GUID = GUID {
    data1: 0x0615_2247, data2: 0x6F50, data3: 0x465A,
    data4: [0x92, 0x45, 0x11, 0x8B, 0xFD, 0x3B, 0x60, 0x07],
};
const IID_IDWRITE_FACTORY: GUID = GUID {
    data1: 0xB859_EE5A, data2: 0xD838, data3: 0x4B5B,
    data4: [0xA2, 0xE8, 0x1A, 0xDC, 0x7D, 0x93, 0xDB, 0x48],
};

const D2D1_FACTORY_TYPE_SINGLE_THREADED: u32 = 0;
const DWRITE_FACTORY_TYPE_SHARED: u32 = 0;
const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
const D2D1_ALPHA_MODE_PREMULTIPLIED: u32 = 1;
const D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE: u32 = 2;
const D2D1_ANTIALIAS_MODE_PER_PRIMITIVE: u32 = 0;
const D2D1_TEXT_AA_MODE_DEFAULT: u32 = 0;
const D2D1_TEXT_AA_MODE_CLEARTYPE: u32 = 1;
const D2D1_TEXT_AA_MODE_GRAYSCALE: u32 = 2;
const D2D1_FIGURE_BEGIN_FILLED: u32 = 0;
const D2D1_FIGURE_BEGIN_HOLLOW: u32 = 1;
const D2D1_FIGURE_END_OPEN: u32 = 0;
const D2D1_FIGURE_END_CLOSED: u32 = 1;
const D2D1_CAP_STYLE_ROUND: u32 = 2;
const D2D1_LINE_JOIN_ROUND: u32 = 2;
const D2D1_DASH_STYLE_SOLID: u32 = 0;
const D2D1_DASH_STYLE_CUSTOM: u32 = 5;
const D2D1_DRAW_TEXT_OPTIONS_CLIP: u32 = 2;
const D2D1_EXTEND_MODE_CLAMP: u32 = 0;
const D2D1_GAMMA_2_2: u32 = 0;

const DWRITE_FONT_STYLE_NORMAL: u32 = 0;
const DWRITE_FONT_STRETCH_NORMAL: u32 = 5;
const DWRITE_TEXT_ALIGNMENT_LEADING: u32 = 0;
const DWRITE_TEXT_ALIGNMENT_TRAILING: u32 = 1;
const DWRITE_TEXT_ALIGNMENT_CENTER: u32 = 2;
const DWRITE_PARAGRAPH_ALIGNMENT_NEAR: u32 = 0;
const DWRITE_PARAGRAPH_ALIGNMENT_FAR: u32 = 1;
const DWRITE_PARAGRAPH_ALIGNMENT_CENTER: u32 = 2;
const DWRITE_WORD_WRAPPING_WRAP: u32 = 0;
const DWRITE_WORD_WRAPPING_NO_WRAP: u32 = 1;
const DWRITE_TRIMMING_GRANULARITY_CHARACTER: u32 = 1;
const DWRITE_MEASURING_MODE_NATURAL: u32 = 0;
/// OpenType tag `'tnum'` (little-endian `u32`).
const DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES: u32 = u32::from_le_bytes(*b"tnum");

/// Packs `(x, y)` as Windows x64 ABI passes 8-byte `D2D1_POINT_2F` in a single GP register.
#[inline]
fn pack_pt(x: f32, y: f32) -> u64 {
    (x.to_bits() as u64) | ((y.to_bits() as u64) << 32)
}

#[inline]
fn pack_range(start: u32, len: u32) -> u64 {
    (start as u64) | ((len as u64) << 32)
}

#[inline]
fn pack_feature(tag: u32, param: u32) -> u64 {
    (tag as u64) | ((param as u64) << 32)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_COLOR_F { r: f32, g: f32, b: f32, a: f32 }

impl D2D1_COLOR_F {
    #[inline]
    fn from_rgba(c: Rgba) -> Self {
        Self {
            r: c.1 as f32 / 255.0,
            g: c.2 as f32 / 255.0,
            b: c.3 as f32 / 255.0,
            a: c.0 as f32 / 255.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_POINT_2F { x: f32, y: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_RECT_F { left: f32, top: f32, right: f32, bottom: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_ROUNDED_RECT { rect: D2D1_RECT_F, radiusX: f32, radiusY: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_ELLIPSE { point: D2D1_POINT_2F, radiusX: f32, radiusY: f32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_MATRIX_3X2_F { m11: f32, m12: f32, m21: f32, m22: f32, dx: f32, dy: f32 }

impl D2D1_MATRIX_3X2_F {
    const IDENTITY: Self = Self { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, dx: 0.0, dy: 0.0 };
    fn scale_about(cx: f32, cy: f32, s: f32) -> Self {
        Self { m11: s, m12: 0.0, m21: 0.0, m22: s, dx: cx * (1.0 - s), dy: cy * (1.0 - s) }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_BEZIER_SEGMENT { point1: D2D1_POINT_2F, point2: D2D1_POINT_2F, point3: D2D1_POINT_2F }

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_PIXEL_FORMAT { format: u32, alphaMode: u32 }

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_RENDER_TARGET_PROPERTIES {
    rt_type: u32,
    pixel_format: D2D1_PIXEL_FORMAT,
    dpi_x: f32,
    dpi_y: f32,
    usage: u32,
    min_level: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_STROKE_STYLE_PROPERTIES {
    startCap: u32, endCap: u32, dashCap: u32, lineJoin: u32,
    miterLimit: f32, dashStyle: u32, dashOffset: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_GRADIENT_STOP { position: f32, color: D2D1_COLOR_F }

#[repr(C)]
#[derive(Clone, Copy)]
struct D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: D2D1_POINT_2F, endPoint: D2D1_POINT_2F }

#[repr(C)]
#[derive(Clone, Copy)]
struct DWRITE_TRIMMING { granularity: u32, delimiter: u32, delimiterCount: u32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct DWRITE_TEXT_METRICS {
    left: f32, top: f32, width: f32, widthIncludingTrailingWhitespace: f32,
    height: f32, layoutWidth: f32, layoutHeight: f32, maxBidiReorderingDepth: u32, lineCount: u32,
}

// ============================================================================
// Exact verified COM vtables (only HRESULT/void/scalar-returning methods used)
// ============================================================================

#[repr(C)]
struct ID2D1FactoryVtbl {
    base: IUnknownVtbl,                       // 0..2
    _pad3_9: [usize; 7],                      // 3..9
    create_path_geometry: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT, // 10
    create_stroke_style: unsafe extern "system" fn(*mut c_void, *const D2D1_STROKE_STYLE_PROPERTIES, *const f32, u32, *mut *mut c_void) -> HRESULT, // 11
    _pad12_15: [usize; 4],                    // 12..15
    create_dc_render_target: unsafe extern "system" fn(*mut c_void, *const D2D1_RENDER_TARGET_PROPERTIES, *mut *mut c_void) -> HRESULT, // 16
}

#[repr(C)]
struct ID2D1DCRenderTargetVtbl {
    base: IUnknownVtbl,                       // 0..2
    _pad3_7: [usize; 5],                      // 3..7
    create_solid_color_brush: unsafe extern "system" fn(*mut c_void, *const D2D1_COLOR_F, *const c_void, *mut *mut c_void) -> HRESULT, // 8
    create_gradient_stop_collection: unsafe extern "system" fn(*mut c_void, *const D2D1_GRADIENT_STOP, u32, u32, u32, *mut *mut c_void) -> HRESULT, // 9
    create_linear_gradient_brush: unsafe extern "system" fn(*mut c_void, *const D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, *const c_void, *mut c_void, *mut *mut c_void) -> HRESULT, // 10
    _pad11_14: [usize; 4],                    // 11..14
    draw_line: unsafe extern "system" fn(*mut c_void, u64, u64, *mut c_void, f32, *mut c_void), // 15
    draw_rectangle: unsafe extern "system" fn(*mut c_void, *const D2D1_RECT_F, *mut c_void, f32, *mut c_void), // 16
    fill_rectangle: unsafe extern "system" fn(*mut c_void, *const D2D1_RECT_F, *mut c_void), // 17
    draw_rounded_rectangle: unsafe extern "system" fn(*mut c_void, *const D2D1_ROUNDED_RECT, *mut c_void, f32, *mut c_void), // 18
    fill_rounded_rectangle: unsafe extern "system" fn(*mut c_void, *const D2D1_ROUNDED_RECT, *mut c_void), // 19
    draw_ellipse: unsafe extern "system" fn(*mut c_void, *const D2D1_ELLIPSE, *mut c_void, f32, *mut c_void), // 20
    fill_ellipse: unsafe extern "system" fn(*mut c_void, *const D2D1_ELLIPSE, *mut c_void), // 21
    draw_geometry: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, f32, *mut c_void), // 22
    fill_geometry: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void), // 23
    _pad24_26: [usize; 3],                    // 24..26
    draw_text: unsafe extern "system" fn(*mut c_void, *const u16, u32, *mut c_void, *const D2D1_RECT_F, *mut c_void, u32, u32), // 27
    draw_text_layout: unsafe extern "system" fn(*mut c_void, u64, *mut c_void, *mut c_void, u32), // 28
    _pad29: usize,                            // 29
    set_transform: unsafe extern "system" fn(*mut c_void, *const D2D1_MATRIX_3X2_F), // 30
    _pad31: usize,                            // 31
    set_antialias_mode: unsafe extern "system" fn(*mut c_void, u32), // 32
    _pad33: usize,                            // 33
    set_text_antialias_mode: unsafe extern "system" fn(*mut c_void, u32), // 34
    _pad35_44: [usize; 10],                   // 35..44
    push_axis_aligned_clip: unsafe extern "system" fn(*mut c_void, *const D2D1_RECT_F, u32), // 45
    pop_axis_aligned_clip: unsafe extern "system" fn(*mut c_void), // 46
    clear: unsafe extern "system" fn(*mut c_void, *const D2D1_COLOR_F), // 47
    begin_draw: unsafe extern "system" fn(*mut c_void), // 48
    end_draw: unsafe extern "system" fn(*mut c_void, *mut u64, *mut u64) -> HRESULT, // 49
    _pad50: usize,                            // 50
    set_dpi: unsafe extern "system" fn(*mut c_void, f32, f32), // 51
    _pad52_56: [usize; 5],                    // 52..56
    bind_dc: unsafe extern "system" fn(*mut c_void, HDC, *const RECT) -> HRESULT, // 57
}

#[repr(C)]
struct ID2D1SolidColorBrushVtbl {
    base: IUnknownVtbl,                       // 0..2
    _pad3_7: [usize; 5],                      // 3..7
    set_color: unsafe extern "system" fn(*mut c_void, *const D2D1_COLOR_F), // 8
}

#[repr(C)]
struct ID2D1PathGeometryVtbl {
    base: IUnknownVtbl,                       // 0..2
    _pad3_16: [usize; 14],                    // 3..16
    open: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT, // 17
}

#[repr(C)]
struct ID2D1GeometrySinkVtbl {
    base: IUnknownVtbl,                       // 0..2
    set_fill_mode: unsafe extern "system" fn(*mut c_void, u32), // 3
    _set_segment_flags: usize,                // 4
    begin_figure: unsafe extern "system" fn(*mut c_void, u64, u32), // 5
    _add_lines: usize,                        // 6
    _add_beziers: usize,                      // 7
    end_figure: unsafe extern "system" fn(*mut c_void, u32), // 8
    close: unsafe extern "system" fn(*mut c_void) -> HRESULT, // 9
    add_line: unsafe extern "system" fn(*mut c_void, u64), // 10
    add_bezier: unsafe extern "system" fn(*mut c_void, *const D2D1_BEZIER_SEGMENT), // 11
}

#[repr(C)]
struct IDWriteFactoryVtbl {
    base: IUnknownVtbl,                       // 0..2
    _pad3_14: [usize; 12],                    // 3..14
    create_text_format: unsafe extern "system" fn(
        *mut c_void, *const u16, *mut c_void, u32, u32, u32, f32, *const u16, *mut *mut c_void,
    ) -> HRESULT,                             // 15
    create_typography: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT, // 16
    _pad17: usize,                            // 17
    create_text_layout: unsafe extern "system" fn(
        *mut c_void, *const u16, u32, *mut c_void, f32, f32, *mut *mut c_void,
    ) -> HRESULT,                             // 18
    _pad19: usize,                            // 19
    create_ellipsis_trimming_sign: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT, // 20
}

#[repr(C)]
struct IDWriteTextFormatVtbl {
    base: IUnknownVtbl,                       // 0..2
    set_text_alignment: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT, // 3
    set_paragraph_alignment: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT, // 4
    set_word_wrapping: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT, // 5
    _pad6_8: [usize; 3],                      // 6..8
    set_trimming: unsafe extern "system" fn(*mut c_void, *const DWRITE_TRIMMING, *mut c_void) -> HRESULT, // 9
}

#[repr(C)]
struct IDWriteTextLayoutVtbl {
    base: IUnknownVtbl,                       // 0..2
    _pad3_39: [usize; 37],                    // 3..39
    set_typography: unsafe extern "system" fn(*mut c_void, *mut c_void, u64) -> HRESULT, // 40
    _pad41_59: [usize; 19],                   // 41..59
    get_metrics: unsafe extern "system" fn(*mut c_void, *mut DWRITE_TEXT_METRICS) -> HRESULT, // 60
}

#[repr(C)]
struct IDWriteTypographyVtbl {
    base: IUnknownVtbl,                       // 0..2
    add_font_feature: unsafe extern "system" fn(*mut c_void, u64) -> HRESULT, // 3
}

#[inline]
unsafe fn com_release(p: *mut c_void) {
    if !p.is_null() {
        let vt = &*(*(p as *const *const IUnknownVtbl));
        (vt.release)(p);
    }
}

/// Process-wide singleton Direct2D + DirectWrite factories (created lazily on UI thread).
struct Factories {
    d2d: *mut c_void,
    dwrite: *mut c_void,
    stroke_round: *mut c_void,
    stroke_dashed: *mut c_void,
    typography_tnum: *mut c_void,
}

impl Drop for Factories {
    fn drop(&mut self) {
        unsafe {
            com_release(self.typography_tnum);
            com_release(self.stroke_dashed);
            com_release(self.stroke_round);
            com_release(self.dwrite);
            com_release(self.d2d);
        }
    }
}

thread_local! {
    static FACTORIES: std::cell::RefCell<Option<Factories>> = const { std::cell::RefCell::new(None) };
}

fn ensure_factories() -> bool {
    FACTORIES.with(|cell| {
        if cell.borrow().is_some() { return true; }
        unsafe {
            let mut d2d: *mut c_void = ptr::null_mut();
            let hr1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, &IID_ID2D1_FACTORY, ptr::null(), &mut d2d);
            if hr1 < 0 || d2d.is_null() { return false; }

            let mut dwrite: *mut c_void = ptr::null_mut();
            let hr2 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, &IID_IDWRITE_FACTORY, &mut dwrite);
            if hr2 < 0 || dwrite.is_null() {
                com_release(d2d);
                return false;
            }

            let d2d_vt = &*(*(d2d as *const *const ID2D1FactoryVtbl));
            let props_round = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 2.0, dashStyle: D2D1_DASH_STYLE_SOLID, dashOffset: 0.0,
            };
            let mut stroke_round: *mut c_void = ptr::null_mut();
            let _ = (d2d_vt.create_stroke_style)(d2d, &props_round, ptr::null(), 0, &mut stroke_round);

            let dashes = [3.5f32, 3.0f32];
            let props_dash = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 2.0, dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: 0.0,
            };
            let mut stroke_dashed: *mut c_void = ptr::null_mut();
            let _ = (d2d_vt.create_stroke_style)(d2d, &props_dash, dashes.as_ptr(), dashes.len() as u32, &mut stroke_dashed);

            let dw_vt = &*(*(dwrite as *const *const IDWriteFactoryVtbl));
            let mut typography_tnum: *mut c_void = ptr::null_mut();
            if (dw_vt.create_typography)(dwrite, &mut typography_tnum) >= 0 && !typography_tnum.is_null() {
                let tvt = &*(*(typography_tnum as *const *const IDWriteTypographyVtbl));
                let _ = (tvt.add_font_feature)(typography_tnum, pack_feature(DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, 1));
            }

            *cell.borrow_mut() = Some(Factories { d2d, dwrite, stroke_round, stroke_dashed, typography_tnum });
            true
        }
    })
}

pub fn release_factories() {
    FACTORIES.with(|cell| {
        let _ = cell.borrow_mut().take();
    });
}

/// Returns `(d2d_ok, dwrite_ok)` for `--self-test` verification.
pub fn probe_available() -> (bool, bool) {
    let ok = ensure_factories();
    (ok, ok)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    pub size_dip: u16, // integer DIP * 10 (e.g. 130 = 13.0)
    pub weight: u16,   // 400 / 500 / 600 / 700
    pub display: bool, // Segoe UI Variable Display vs Text
    pub mono: bool,
    pub tnum: bool,
}

impl TextStyle {
    pub const fn new(size_dip: f32, weight: u16) -> Self {
        Self { size_dip: (size_dip * 10.0) as u16, weight, display: false, mono: false, tnum: false }
    }
    pub const fn display(size_dip: f32, weight: u16) -> Self {
        Self { size_dip: (size_dip * 10.0) as u16, weight, display: true, mono: false, tnum: false }
    }
    pub const fn tabular(size_dip: f32, weight: u16) -> Self {
        Self { size_dip: (size_dip * 10.0) as u16, weight, display: false, mono: false, tnum: true }
    }
    pub const fn mono(size_dip: f32, weight: u16) -> Self {
        Self { size_dip: (size_dip * 10.0) as u16, weight, display: false, mono: true, tnum: true }
    }
    pub const UI_12: Self = Self::new(12.0, 400);
    pub const UI_12_MED: Self = Self::new(12.0, 500);
    pub const UI_12_TNUM: Self = Self::tabular(12.0, 500);
    pub const UI_12_5: Self = Self::new(12.5, 400);
    pub const UI_12_5_MED: Self = Self::new(12.5, 500);
    pub const UI_13: Self = Self::new(13.0, 400);
    pub const UI_13_MED: Self = Self::new(13.0, 500);
    pub const UI_13_SEMI: Self = Self::new(13.0, 600);
    pub const UI_14_SEMI: Self = Self::new(14.0, 600);
    pub const UI_15_SEMI: Self = Self::new(15.0, 600);
    pub const UI_18_SEMI: Self = Self::display(18.0, 600);
    pub const HERO_26: Self = Self::display(26.0, 600);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlignH { Left, Center, Right }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AlignV { Top, Center, Bottom }

struct CachedFmt { key: (u16, u16, bool, bool, bool), fmt: *mut c_void }

/// Top-down 32bpp PARGB DIB + `ID2D1DCRenderTarget` reusable across frames.
pub struct D2dSurface {
    mem_dc: HDC,
    dib: HGDIOBJ,
    old_bmp: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
    dpi: u32,
    rt: *mut c_void,
    brush: *mut c_void,
    fmts: Vec<CachedFmt>,
    pub active: bool,
}

impl Default for D2dSurface {
    fn default() -> Self { Self::new() }
}

impl Drop for D2dSurface {
    fn drop(&mut self) { self.release_resources(); }
}

impl D2dSurface {
    pub fn new() -> Self {
        Self {
            mem_dc: 0, dib: 0, old_bmp: 0, bits: ptr::null_mut(),
            w: 0, h: 0, dpi: 96, rt: ptr::null_mut(), brush: ptr::null_mut(),
            fmts: Vec::with_capacity(12), active: false,
        }
    }

    pub fn release_resources(&mut self) {
        unsafe {
            for f in self.fmts.drain(..) { com_release(f.fmt); }
            com_release(self.brush);
            com_release(self.rt);
            self.brush = ptr::null_mut();
            self.rt = ptr::null_mut();
            if self.mem_dc != 0 {
                if self.old_bmp != 0 { SelectObject(self.mem_dc, self.old_bmp); self.old_bmp = 0; }
                if self.dib != 0 { DeleteObject(self.dib); self.dib = 0; }
                DeleteDC(self.mem_dc);
                self.mem_dc = 0;
            }
            self.bits = ptr::null_mut();
            self.w = 0;
            self.h = 0;
            self.active = false;
        }
    }

    fn ensure_dib(&mut self, w: i32, h: i32) -> bool {
        if w <= 0 || h <= 0 { return false; }
        if self.mem_dc != 0 && self.dib != 0 && self.w == w && self.h == h { return true; }
        unsafe {
            if self.mem_dc == 0 {
                let scr = GetDC(0);
                self.mem_dc = CreateCompatibleDC(scr);
                ReleaseDC(0, scr);
                if self.mem_dc == 0 { return false; }
            }
            if self.old_bmp != 0 { SelectObject(self.mem_dc, self.old_bmp); self.old_bmp = 0; }
            if self.dib != 0 { DeleteObject(self.dib); self.dib = 0; }
            self.bits = ptr::null_mut();
            self.w = 0;
            self.h = 0;
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down for crisp coordinates & UpdateLayeredWindow
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            };
            let mut bits: *mut c_void = ptr::null_mut();
            self.dib = CreateDIBSection(self.mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
            if self.dib == 0 || bits.is_null() {
                if self.dib != 0 { DeleteObject(self.dib); self.dib = 0; }
                return false;
            }
            let prev = SelectObject(self.mem_dc, self.dib);
            if prev == 0 || prev == -1 {
                DeleteObject(self.dib);
                self.dib = 0;
                return false;
            }
            self.old_bmp = prev;
            self.bits = bits as *mut u8;
            self.w = w;
            self.h = h;
            true
        }
    }

    fn ensure_rt(&mut self) -> bool {
        if !self.rt.is_null() && !self.brush.is_null() { return true; }
        if !ensure_factories() { return false; }
        FACTORIES.with(|cell| {
            let guard = cell.borrow();
            let Some(f) = guard.as_ref() else { return false };
            unsafe {
                if self.rt.is_null() {
                    let props = D2D1_RENDER_TARGET_PROPERTIES {
                        rt_type: 1, // D2D1_RENDER_TARGET_TYPE_SOFTWARE (same crisp D2D/DWrite vectors, zero 50MB GPU driver heap!)
                        pixel_format: D2D1_PIXEL_FORMAT {
                            format: DXGI_FORMAT_B8G8R8A8_UNORM,
                            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                        },
                        dpi_x: 96.0,
                        dpi_y: 96.0,
                        usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
                        min_level: 0,
                    };
                    let fvt = &*(*(f.d2d as *const *const ID2D1FactoryVtbl));
                    let hr = (fvt.create_dc_render_target)(f.d2d, &props, &mut self.rt);
                    if hr < 0 || self.rt.is_null() { self.rt = ptr::null_mut(); return false; }
                }
                if self.brush.is_null() {
                    let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
                    let c = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
                    let hr = (rvt.create_solid_color_brush)(self.rt, &c, ptr::null(), &mut self.brush);
                    if hr < 0 || self.brush.is_null() { self.brush = ptr::null_mut(); return false; }
                }
                true
            }
        })
    }

    /// Starts a Direct2D frame in logical pixel units (already 1:1 with caller `w, h`).
    pub fn begin(&mut self, w: i32, h: i32, dpi: u32, grayscale_text: bool) -> bool {
        if self.active { self.end_draw_only(); }
        if !self.ensure_dib(w, h) || !self.ensure_rt() { return false; }
        self.dpi = dpi.max(96);
        let rc = RECT { left: 0, top: 0, right: w, bottom: h };
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            if (rvt.bind_dc)(self.rt, self.mem_dc, &rc) < 0 { return false; }
            (rvt.set_dpi)(self.rt, 96.0, 96.0);
            (rvt.set_antialias_mode)(self.rt, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            (rvt.set_text_antialias_mode)(self.rt, if grayscale_text { D2D1_TEXT_AA_MODE_GRAYSCALE } else { D2D1_TEXT_AA_MODE_CLEARTYPE });
            (rvt.set_transform)(self.rt, &D2D1_MATRIX_3X2_F::IDENTITY);
            (rvt.begin_draw)(self.rt);
            self.active = true;
            true
        }
    }

    pub fn end_draw_only(&mut self) -> bool {
        if !self.active { return false; }
        self.active = false;
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            let hr = (rvt.end_draw)(self.rt, ptr::null_mut(), ptr::null_mut());
            if hr == 0x8899_000Cu32 as i32 {
                com_release(self.brush); self.brush = ptr::null_mut();
                com_release(self.rt); self.rt = ptr::null_mut();
                return false;
            }
            hr >= 0
        }
    }

    /// Detaches the underlying top-down 32bpp PARGB DIB bitmap for ownership transfer (e.g. `CreateIconIndirect`).
    pub fn detach_dib(&mut self) -> HGDIOBJ {
        if self.active { self.end_draw_only(); }
        if self.mem_dc != 0 && self.old_bmp != 0 {
            unsafe { SelectObject(self.mem_dc, self.old_bmp); }
            self.old_bmp = 0;
        }
        let bmp = self.dib;
        self.dib = 0;
        self.bits = ptr::null_mut();
        self.w = 0;
        self.h = 0;
        bmp
    }

    pub fn end_and_blit(&mut self, dst_hdc: HDC, dst_x: i32, dst_y: i32) {
        if !self.end_draw_only() { return; }
        if dst_hdc != 0 {
            unsafe { BitBlt(dst_hdc, dst_x, dst_y, self.w, self.h, self.mem_dc, 0, 0, SRCCOPY); }
        }
    }

    pub fn end_to_layered_window(&mut self, hwnd: HWND, screen_x: i32, screen_y: i32, global_alpha: u8) {
        if !self.end_draw_only() { return; }
        unsafe {
            let dst = POINT { x: screen_x, y: screen_y };
            let sz = SIZE { cx: self.w, cy: self.h };
            let src = POINT { x: 0, y: 0 };
            let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER, BlendFlags: 0, SourceConstantAlpha: global_alpha, AlphaFormat: AC_SRC_ALPHA };
            UpdateLayeredWindow(hwnd, 0, &dst, &sz, self.mem_dc, &src, 0, &bf, ULW_ALPHA);
        }
    }

    #[inline]
    pub fn raw_dc(&self) -> HDC { if self.dib != 0 && !self.active { self.mem_dc } else { 0 } }
    #[inline]
    pub fn size(&self) -> (i32, i32) { (self.w, self.h) }

    /// Returns true if any pixel in the PARGB DIB has non-zero RGBA (used in self-test).
    pub fn has_rendered_pixels(&self) -> bool {
        if self.bits.is_null() || self.w <= 0 || self.h <= 0 { return false; }
        let len = (self.w as usize) * (self.h as usize) * 4;
        let slice = unsafe { std::slice::from_raw_parts(self.bits, len) };
        slice.iter().step_by(4).any(|&b| b != 0) || slice.iter().skip(3).step_by(4).any(|&a| a != 0)
    }

    #[inline]
    unsafe fn set_color(&self, c: Rgba) {
        let bvt = &*(*(self.brush as *const *const ID2D1SolidColorBrushVtbl));
        let col = D2D1_COLOR_F::from_rgba(c);
        (bvt.set_color)(self.brush, &col);
    }

    pub fn clear(&self, c: Rgba) {
        if !self.active { return; }
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            let col = D2D1_COLOR_F::from_rgba(c);
            (rvt.clear)(self.rt, &col);
        }
    }

    pub fn set_text_aa_grayscale(&self, grayscale: bool) {
        if !self.active { return; }
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.set_text_antialias_mode)(self.rt, if grayscale { D2D1_TEXT_AA_MODE_GRAYSCALE } else { D2D1_TEXT_AA_MODE_CLEARTYPE });
        }
    }

    pub fn set_scale_about(&self, cx: f32, cy: f32, s: f32) {
        if !self.active { return; }
        let m = if (s - 1.0).abs() < 0.0005 { D2D1_MATRIX_3X2_F::IDENTITY } else { D2D1_MATRIX_3X2_F::scale_about(cx, cy, s) };
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.set_transform)(self.rt, &m);
        }
    }

    pub fn reset_transform(&self) {
        if !self.active { return; }
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.set_transform)(self.rt, &D2D1_MATRIX_3X2_F::IDENTITY);
        }
    }

    pub fn push_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        if !self.active { return; }
        let r = D2D1_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.push_axis_aligned_clip)(self.rt, &r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }

    pub fn pop_clip(&self) {
        if !self.active { return; }
        unsafe {
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.pop_axis_aligned_clip)(self.rt);
        }
    }

    pub fn fill_rect(&self, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
        if !self.active || c.0 == 0 || w <= 0.0 || h <= 0.0 { return; }
        let r = D2D1_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            self.set_color(c);
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.fill_rectangle)(self.rt, &r, self.brush);
        }
    }

    pub fn fill_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
        if !self.active || c.0 == 0 || w <= 0.0 || h <= 0.0 { return; }
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT { rect: D2D1_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: rad, radiusY: rad };
        unsafe {
            self.set_color(c);
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.fill_rounded_rectangle)(self.rt, &rr, self.brush);
        }
    }

    pub fn stroke_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba, stroke_w: f32, dashed: bool) {
        if !self.active || c.0 == 0 || w <= 0.0 || h <= 0.0 { return; }
        let rad = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let rr = D2D1_ROUNDED_RECT { rect: D2D1_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: rad, radiusY: rad };
        let style = FACTORIES.with(|cell| {
            let g = cell.borrow();
            g.as_ref().map_or(ptr::null_mut(), |f| if dashed { f.stroke_dashed } else { f.stroke_round })
        });
        unsafe {
            self.set_color(c);
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.draw_rounded_rectangle)(self.rt, &rr, self.brush, stroke_w, style);
        }
    }

    pub fn card(&self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Rgba, border: Option<Rgba>) {
        self.fill_rounded_rect(x, y, w, h, r, fill);
        if let Some(bc) = border {
            self.stroke_rounded_rect(x + 0.5, y + 0.5, w - 1.0, h - 1.0, (r - 0.5).max(0.0), bc, 1.0, false);
        }
    }

    /// Tight architectural 2-layer ambient shadow (no muddy 8-ring blue halo!).
    pub fn draw_card_shadow(&self, x: f32, y: f32, w: f32, h: f32, r: f32, dark: bool) {
        if dark { return; } // Dark relies on luminance stepping + top catchlight
        // Outer soft diffuse layer (0 10px 24px rgba(9,9,11,0.045))
        for (expand, oy, a) in [(10.0f32, 8.0f32, 3u8), (6.0, 5.0, 4), (3.0, 3.0, 6), (1.0, 1.5, 9)] {
            self.fill_rounded_rect(x - expand, y - expand * 0.4 + oy, w + expand * 2.0, h + expand * 1.4, r + expand * 0.7, Rgba(a, 9, 9, 11));
        }
        // Tight contact shadow (0 1px 2px rgba(9,9,11,0.05))
        self.fill_rounded_rect(x, y + 1.0, w, h, r, Rgba(12, 9, 9, 11));
    }

    pub fn fill_rounded_rect_gradient(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c0: Rgba, c1: Rgba) {
        if !self.active || w <= 0.0 || h <= 0.0 { return; }
        unsafe {
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: D2D1_COLOR_F::from_rgba(c0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: D2D1_COLOR_F::from_rgba(c1) },
            ];
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            let mut gsc: *mut c_void = ptr::null_mut();
            if (rvt.create_gradient_stop_collection)(self.rt, stops.as_ptr(), 2, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP, &mut gsc) < 0 || gsc.is_null() {
                return;
            }
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D1_POINT_2F { x, y },
                endPoint: D2D1_POINT_2F { x: x + w, y: y + h },
            };
            let mut lgb: *mut c_void = ptr::null_mut();
            if (rvt.create_linear_gradient_brush)(self.rt, &props, ptr::null(), gsc, &mut lgb) >= 0 && !lgb.is_null() {
                let rr = D2D1_ROUNDED_RECT { rect: D2D1_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, radiusX: r, radiusY: r };
                (rvt.fill_rounded_rectangle)(self.rt, &rr, lgb);
                com_release(lgb);
            }
            com_release(gsc);
        }
    }

    pub fn fill_linear_gradient_v(&self, x: f32, y: f32, w: f32, h: f32, top_c: Rgba, bot_c: Rgba) {
        self.fill_rounded_rect_gradient(x, y, w, h, 0.0, top_c, bot_c);
    }

    pub fn fill_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) {
        if !self.active || c.0 == 0 { return; }
        let e = D2D1_ELLIPSE { point: D2D1_POINT_2F { x: cx, y: cy }, radiusX: rx, radiusY: ry };
        unsafe {
            self.set_color(c);
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.fill_ellipse)(self.rt, &e, self.brush);
        }
    }

    pub fn stroke_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba, stroke_w: f32) {
        if !self.active || c.0 == 0 { return; }
        let e = D2D1_ELLIPSE { point: D2D1_POINT_2F { x: cx, y: cy }, radiusX: rx, radiusY: ry };
        unsafe {
            self.set_color(c);
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.draw_ellipse)(self.rt, &e, self.brush, stroke_w, ptr::null_mut());
        }
    }

    pub fn draw_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, c: Rgba, stroke_w: f32, dashed: bool) {
        if !self.active || c.0 == 0 { return; }
        let style = FACTORIES.with(|cell| {
            let g = cell.borrow();
            g.as_ref().map_or(ptr::null_mut(), |f| if dashed { f.stroke_dashed } else { f.stroke_round })
        });
        unsafe {
            self.set_color(c);
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            (rvt.draw_line)(self.rt, pack_pt(x1, y1), pack_pt(x2, y2), self.brush, stroke_w, style);
        }
    }

    /// Draws an open or closed polyline using a single continuous round-joined `ID2D1PathGeometry`.
    pub fn draw_polyline(&self, pts: &[(f32, f32)], closed: bool, c: Rgba, stroke_w: f32) {
        if !self.active || pts.len() < 2 || c.0 == 0 { return; }
        self.build_and_paint_path(closed, false, Some((c, stroke_w)), |sink, svt| unsafe {
            (svt.begin_figure)(sink, pack_pt(pts[0].0, pts[0].1), D2D1_FIGURE_BEGIN_HOLLOW);
            for p in &pts[1..] { (svt.add_line)(sink, pack_pt(p.0, p.1)); }
            (svt.end_figure)(sink, if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        });
    }

    pub fn fill_polygon(&self, pts: &[(f32, f32)], fill: Rgba, stroke: Option<(Rgba, f32)>) {
        self.fill_and_stroke_polygon(pts, fill, stroke);
    }

    pub fn fill_and_stroke_polygon(&self, pts: &[(f32, f32)], fill: Rgba, stroke: Option<(Rgba, f32)>) {
        if !self.active || pts.len() < 3 { return; }
        FACTORIES.with(|cell| {
            let g = cell.borrow();
            let Some(f) = g.as_ref() else { return };
            unsafe {
                let fvt = &*(*(f.d2d as *const *const ID2D1FactoryVtbl));
                let mut pg: *mut c_void = ptr::null_mut();
                if (fvt.create_path_geometry)(f.d2d, &mut pg) < 0 || pg.is_null() { return; }
                let pvt = &*(*(pg as *const *const ID2D1PathGeometryVtbl));
                let mut sink: *mut c_void = ptr::null_mut();
                if (pvt.open)(pg, &mut sink) >= 0 && !sink.is_null() {
                    let svt = &*(*(sink as *const *const ID2D1GeometrySinkVtbl));
                    (svt.set_fill_mode)(sink, 0);
                    (svt.begin_figure)(sink, pack_pt(pts[0].0, pts[0].1), D2D1_FIGURE_BEGIN_FILLED);
                    for p in &pts[1..] { (svt.add_line)(sink, pack_pt(p.0, p.1)); }
                    (svt.end_figure)(sink, D2D1_FIGURE_END_CLOSED);
                    let _ = (svt.close)(sink);
                    com_release(sink);
                    let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
                    if fill.0 > 0 {
                        self.set_color(fill);
                        (rvt.fill_geometry)(self.rt, pg, self.brush, ptr::null_mut());
                    }
                    if let Some((sc, sw)) = stroke {
                        if sc.0 > 0 {
                            self.set_color(sc);
                            (rvt.draw_geometry)(self.rt, pg, self.brush, sw, f.stroke_round);
                        }
                    }
                }
                com_release(pg);
            }
        });
    }

    fn build_and_paint_path(
        &self, _closed: bool, _filled: bool, stroke: Option<(Rgba, f32)>,
        build: impl FnOnce(*mut c_void, &ID2D1GeometrySinkVtbl),
    ) {
        FACTORIES.with(|cell| {
            let g = cell.borrow();
            let Some(f) = g.as_ref() else { return };
            unsafe {
                let fvt = &*(*(f.d2d as *const *const ID2D1FactoryVtbl));
                let mut pg: *mut c_void = ptr::null_mut();
                if (fvt.create_path_geometry)(f.d2d, &mut pg) < 0 || pg.is_null() { return; }
                let pvt = &*(*(pg as *const *const ID2D1PathGeometryVtbl));
                let mut sink: *mut c_void = ptr::null_mut();
                if (pvt.open)(pg, &mut sink) >= 0 && !sink.is_null() {
                    let svt = &*(*(sink as *const *const ID2D1GeometrySinkVtbl));
                    build(sink, svt);
                    let _ = (svt.close)(sink);
                    com_release(sink);
                    let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
                    if let Some((sc, sw)) = stroke {
                        self.set_color(sc);
                        (rvt.draw_geometry)(self.rt, pg, self.brush, sw, f.stroke_round);
                    }
                }
                com_release(pg);
            }
        });
    }

    /// Draws a smooth cubic Bezier crescent moon (replaces lumpy stitched arcs).
    pub fn draw_crescent_moon(&self, cx: f32, cy: f32, size: f32, c: Rgba, stroke_w: f32) {
        if !self.active || c.0 == 0 { return; }
        let s = size / 24.0;
        let pt = |x: f32, y: f32| D2D1_POINT_2F { x: cx + (x - 12.0) * s, y: cy + (y - 12.0) * s };
        self.build_and_paint_path(true, false, Some((c, stroke_w)), |sink, svt| unsafe {
            (svt.begin_figure)(sink, pack_pt(pt(21.0, 12.8).x, pt(21.0, 12.8).y), D2D1_FIGURE_BEGIN_HOLLOW);
            let b1 = D2D1_BEZIER_SEGMENT { point1: pt(20.5, 17.6), point2: pt(16.4, 21.3), point3: pt(11.6, 21.0) };
            let b2 = D2D1_BEZIER_SEGMENT { point1: pt(6.5, 20.6), point2: pt(2.8, 16.2), point3: pt(3.1, 11.2) };
            let b3 = D2D1_BEZIER_SEGMENT { point1: pt(3.4, 6.9), point2: pt(6.7, 3.4), point3: pt(11.0, 3.0) };
            let b4 = D2D1_BEZIER_SEGMENT { point1: pt(9.0, 5.8), point2: pt(9.3, 9.7), point3: pt(11.8, 12.2) };
            let b5 = D2D1_BEZIER_SEGMENT { point1: pt(14.3, 14.7), point2: pt(18.2, 14.9), point3: pt(21.0, 12.8) };
            for b in [&b1, &b2, &b3, &b4, &b5] { (svt.add_bezier)(sink, b); }
            (svt.end_figure)(sink, D2D1_FIGURE_END_CLOSED);
        });
    }

    fn get_or_create_fmt(&mut self, st: TextStyle) -> *mut c_void {
        let is_en = crate::strings::is_english();
        let key = (st.size_dip, st.weight, st.display, st.mono, is_en);
        if let Some(hit) = self.fmts.iter().find(|f| f.key == key) {
            return hit.fmt;
        }
        if !ensure_factories() { return ptr::null_mut(); }
        let fmt = FACTORIES.with(|cell| {
            let g = cell.borrow();
            let Some(f) = g.as_ref() else { return ptr::null_mut() };
            let family = if st.mono {
                "Cascadia Mono"
            } else if st.display {
                "Segoe UI Variable Display"
            } else {
                "Segoe UI Variable Text"
            };
            let loc = if is_en { "en-US" } else { "zh-CN" };
            with_wide(family, |wf, _| with_wide(loc, |wl, _| unsafe {
                let dvt = &*(*(f.dwrite as *const *const IDWriteFactoryVtbl));
                let mut out: *mut c_void = ptr::null_mut();
                let hr = (dvt.create_text_format)(
                    f.dwrite, wf, ptr::null_mut(), st.weight as u32, DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL, st.size_dip as f32 / 10.0, wl, &mut out,
                );
                if hr < 0 || out.is_null() { return ptr::null_mut(); }
                let tvt = &*(*(out as *const *const IDWriteTextFormatVtbl));
                let _ = (tvt.set_word_wrapping)(out, DWRITE_WORD_WRAPPING_NO_WRAP);
                // Attach ellipsis trimming sign for clean overflow truncation
                let mut sign: *mut c_void = ptr::null_mut();
                if (dvt.create_ellipsis_trimming_sign)(f.dwrite, out, &mut sign) >= 0 && !sign.is_null() {
                    let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                    let _ = (tvt.set_trimming)(out, &trim, sign);
                    com_release(sign);
                }
                out
            }))
        });
        if !fmt.is_null() {
            self.fmts.push(CachedFmt { key, fmt });
        }
        fmt
    }

    pub fn draw_text(&mut self, text: &str, st: TextStyle, x: f32, y: f32, w: f32, h: f32, color: Rgba, ah: AlignH, av: AlignV) {
        if !self.active || text.is_empty() || w <= 0.0 || h <= 0.0 { return; }
        let fmt = self.get_or_create_fmt(st);
        if fmt.is_null() { return; }
        unsafe {
            let tvt = &*(*(fmt as *const *const IDWriteTextFormatVtbl));
            let _ = (tvt.set_text_alignment)(fmt, match ah { AlignH::Left => DWRITE_TEXT_ALIGNMENT_LEADING, AlignH::Center => DWRITE_TEXT_ALIGNMENT_CENTER, AlignH::Right => DWRITE_TEXT_ALIGNMENT_TRAILING });
            let _ = (tvt.set_paragraph_alignment)(fmt, match av { AlignV::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR, AlignV::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER, AlignV::Bottom => DWRITE_PARAGRAPH_ALIGNMENT_FAR });
            let _ = (tvt.set_word_wrapping)(fmt, DWRITE_WORD_WRAPPING_NO_WRAP);
            self.set_color(color);
            let r = D2D1_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            if st.tnum {
                let layout = self.create_layout_internal(text, fmt, w, h, true);
                if !layout.is_null() {
                    (rvt.draw_text_layout)(self.rt, pack_pt(x, y), layout, self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP);
                    com_release(layout);
                    return;
                }
            }
            with_wide(text, |ptr_w, len| {
                (rvt.draw_text)(self.rt, ptr_w, len as u32, fmt, &r, self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            });
        }
    }

    pub fn draw_text_wrap(&mut self, text: &str, st: TextStyle, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        if !self.active || text.is_empty() || w <= 0.0 || h <= 0.0 { return; }
        let fmt = self.get_or_create_fmt(st);
        if fmt.is_null() { return; }
        unsafe {
            let tvt = &*(*(fmt as *const *const IDWriteTextFormatVtbl));
            let _ = (tvt.set_text_alignment)(fmt, DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = (tvt.set_paragraph_alignment)(fmt, DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let _ = (tvt.set_word_wrapping)(fmt, DWRITE_WORD_WRAPPING_WRAP);
            self.set_color(color);
            let r = D2D1_RECT_F { left: x, top: y, right: x + w, bottom: y + h };
            let rvt = &*(*(self.rt as *const *const ID2D1DCRenderTargetVtbl));
            with_wide(text, |ptr_w, len| {
                (rvt.draw_text)(self.rt, ptr_w, len as u32, fmt, &r, self.brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            });
        }
    }

    unsafe fn create_layout_internal(&self, text: &str, fmt: *mut c_void, max_w: f32, max_h: f32, apply_tnum: bool) -> *mut c_void {
        FACTORIES.with(|cell| {
            let g = cell.borrow();
            let Some(f) = g.as_ref() else { return ptr::null_mut() };
            with_wide(text, |pw, len| {
                let dvt = &*(*(f.dwrite as *const *const IDWriteFactoryVtbl));
                let mut layout: *mut c_void = ptr::null_mut();
                if (dvt.create_text_layout)(f.dwrite, pw, len as u32, fmt, max_w.max(1.0), max_h.max(1.0), &mut layout) < 0 || layout.is_null() {
                    return ptr::null_mut();
                }
                if apply_tnum && !f.typography_tnum.is_null() {
                    let lvt = &*(*(layout as *const *const IDWriteTextLayoutVtbl));
                    let _ = (lvt.set_typography)(layout, f.typography_tnum, pack_range(0, len as u32));
                }
                layout
            })
        })
    }

    pub fn measure_text_width(&mut self, text: &str, st: TextStyle) -> f32 {
        if text.is_empty() { return 0.0; }
        let fmt = self.get_or_create_fmt(st);
        if fmt.is_null() { return 0.0; }
        unsafe {
            let layout = self.create_layout_internal(text, fmt, 4096.0, 200.0, st.tnum);
            if layout.is_null() { return 0.0; }
            let lvt = &*(*(layout as *const *const IDWriteTextLayoutVtbl));
            let mut m = DWRITE_TEXT_METRICS::default();
            let hr = (lvt.get_metrics)(layout, &mut m);
            com_release(layout);
            if hr >= 0 { m.widthIncludingTrailingWhitespace.ceil() } else { 0.0 }
        }
    }
}

/// Standalone text width helper (used outside active `begin`/`end` when sizing controls).
pub fn measure_text_dip(text: &str, st: TextStyle) -> f32 {
    if text.is_empty() { return 0.0; }
    let mut s = D2dSurface::new();
    let w = s.measure_text_width(text, st);
    s.release_resources();
    w
}

// ============================================================================
// Lucide-Grade 24×24 Grid Vector Icons (continuous round-cap D2D paths)
// ============================================================================

#[inline]
fn icon_pt(cx: f32, cy: f32, size: f32, gx: f32, gy: f32) -> (f32, f32) {
    let s = size / 24.0;
    (cx + (gx - 12.0) * s, cy + (gy - 12.0) * s)
}

/// Bespoke brand mark ("Isolation Portal"): crisp squircle housing Host frame + Child PiP portal.
pub fn draw_brand_mark(d: &D2dSurface, cx: f32, cy: f32, size: f32, dark: bool) {
    let x = cx - size * 0.5;
    let y = cy - size * 0.5;
    let bg = if dark { Rgba::rgb(244, 244, 245) } else { Rgba::rgb(24, 24, 27) };
    let fg = if dark { Rgba::rgb(24, 24, 27) } else { Rgba::rgb(255, 255, 255) };
    let portal = if dark { Rgba::rgb(37, 99, 235) } else { Rgba::rgb(59, 130, 246) };
    d.fill_rounded_rect(x, y, size, size, size * 0.24, bg);
    let pad = size * 0.20;
    let fw = size - pad * 2.0;
    let fh = fw * 0.80;
    let fy = cy - fh * 0.5;
    d.stroke_rounded_rect(x + pad, fy, fw, fh, size * 0.10, Rgba(185, fg.1, fg.2, fg.3), (size * 0.08).max(1.1), false);
    let pw = fw * 0.56;
    let ph = fh * 0.54;
    d.fill_rounded_rect(x + pad + fw - pw - size * 0.07, fy + fh - ph - size * 0.07, pw, ph, size * 0.07, portal);
    d.fill_rounded_rect(x + pad + fw - pw - size * 0.07 + 1.0, fy + fh - ph - size * 0.07 + 1.0, (pw - 2.0).max(1.0), 1.0, 0.5, Rgba(130, 255, 255, 255));
}

pub fn draw_icon_plus(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.105).max(1.3);
    let p1 = icon_pt(cx, cy, size, 12.0, 5.0);
    let p2 = icon_pt(cx, cy, size, 12.0, 19.0);
    let p3 = icon_pt(cx, cy, size, 5.0, 12.0);
    let p4 = icon_pt(cx, cy, size, 19.0, 12.0);
    d.draw_line(p1.0, p1.1, p2.0, p2.1, c, sw, false);
    d.draw_line(p3.0, p3.1, p4.0, p4.1, c, sw, false);
}

pub fn draw_icon_close(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.11).max(1.25);
    let a = icon_pt(cx, cy, size, 6.0, 6.0);
    let b = icon_pt(cx, cy, size, 18.0, 18.0);
    let e = icon_pt(cx, cy, size, 18.0, 6.0);
    let f = icon_pt(cx, cy, size, 6.0, 18.0);
    d.draw_line(a.0, a.1, b.0, b.1, c, sw, false);
    d.draw_line(e.0, e.1, f.0, f.1, c, sw, false);
}

pub fn draw_icon_chevron(d: &D2dSurface, cx: f32, cy: f32, size: f32, dir: u8, c: Rgba) {
    // dir: 0=down, 1=up, 2=right
    let sw = (size * 0.11).max(1.3);
    let pts = match dir {
        1 => [icon_pt(cx, cy, size, 6.0, 15.0), icon_pt(cx, cy, size, 12.0, 9.0), icon_pt(cx, cy, size, 18.0, 15.0)],
        2 => [icon_pt(cx, cy, size, 9.0, 6.0), icon_pt(cx, cy, size, 15.0, 12.0), icon_pt(cx, cy, size, 9.0, 18.0)],
        _ => [icon_pt(cx, cy, size, 6.0, 9.0), icon_pt(cx, cy, size, 12.0, 15.0), icon_pt(cx, cy, size, 18.0, 9.0)],
    };
    d.draw_polyline(&pts, false, c, sw);
}

pub fn draw_icon_check(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.125).max(1.4);
    let pts = [icon_pt(cx, cy, size, 5.0, 12.5), icon_pt(cx, cy, size, 10.0, 17.5), icon_pt(cx, cy, size, 19.5, 7.0)];
    d.draw_polyline(&pts, false, c, sw);
}

pub fn draw_icon_theme(d: &D2dSurface, cx: f32, cy: f32, size: f32, show_sun: bool, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    if show_sun {
        d.stroke_ellipse(cx, cy, size * 0.18, size * 0.18, c, sw);
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (sa, ca) = a.sin_cos();
            d.draw_line(cx + ca * size * 0.30, cy + sa * size * 0.30, cx + ca * size * 0.42, cy + sa * size * 0.42, c, sw, false);
        }
    } else {
        d.draw_crescent_moon(cx, cy, size, c, sw);
    }
}

pub fn draw_icon_sliders(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.09).max(1.25);
    for (gy, kx) in [(6.5f32, 9.0f32), (12.0, 15.0), (17.5, 10.5)] {
        let l = icon_pt(cx, cy, size, 4.0, gy);
        let r = icon_pt(cx, cy, size, 20.0, gy);
        let k = icon_pt(cx, cy, size, kx, gy);
        let kr = size * 0.085;
        let gap = kr + 1.1;
        if k.0 - gap > l.0 { d.draw_line(l.0, l.1, k.0 - gap, l.1, c, sw, false); }
        if k.0 + gap < r.0 { d.draw_line(k.0 + gap, l.1, r.0, r.1, c, sw, false); }
        d.fill_ellipse(k.0, k.1, kr, kr, c);
    }
}

pub fn draw_icon_tray(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    let base = [
        icon_pt(cx, cy, size, 4.0, 14.0), icon_pt(cx, cy, size, 4.0, 19.0),
        icon_pt(cx, cy, size, 20.0, 19.0), icon_pt(cx, cy, size, 20.0, 14.0),
    ];
    d.draw_polyline(&base, false, c, sw);
    let t = icon_pt(cx, cy, size, 12.0, 4.5);
    let b = icon_pt(cx, cy, size, 12.0, 14.0);
    d.draw_line(t.0, t.1, b.0, b.1, c, sw, false);
    let arrow = [icon_pt(cx, cy, size, 8.0, 10.0), icon_pt(cx, cy, size, 12.0, 14.0), icon_pt(cx, cy, size, 16.0, 10.0)];
    d.draw_polyline(&arrow, false, c, sw);
}

pub fn draw_icon_lock(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    let (bx, by) = icon_pt(cx, cy, size, 5.0, 11.0);
    d.stroke_rounded_rect(bx, by, size * (14.0 / 24.0), size * (10.0 / 24.0), size * 0.08, c, sw, false);
    let s = size / 24.0;
    let pts = [
        icon_pt(cx, cy, size, 8.0, 11.0), icon_pt(cx, cy, size, 8.0, 7.5),
        icon_pt(cx, cy, size, 10.0, 5.0), icon_pt(cx, cy, size, 14.0, 5.0),
        icon_pt(cx, cy, size, 16.0, 7.5), icon_pt(cx, cy, size, 16.0, 11.0),
    ];
    let _ = s;
    d.draw_polyline(&pts, false, c, sw);
}

pub fn draw_icon_ghost(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    let body = [
        icon_pt(cx, cy, size, 5.0, 20.0), icon_pt(cx, cy, size, 5.0, 10.0),
        icon_pt(cx, cy, size, 7.5, 5.0), icon_pt(cx, cy, size, 12.0, 3.5),
        icon_pt(cx, cy, size, 16.5, 5.0), icon_pt(cx, cy, size, 19.0, 10.0),
        icon_pt(cx, cy, size, 19.0, 20.0), icon_pt(cx, cy, size, 15.5, 17.5),
        icon_pt(cx, cy, size, 12.0, 20.0), icon_pt(cx, cy, size, 8.5, 17.5),
    ];
    d.draw_polyline(&body, true, c, sw);
    let e1 = icon_pt(cx, cy, size, 9.5, 11.0);
    let e2 = icon_pt(cx, cy, size, 14.5, 11.0);
    let r = (size * 0.055).max(1.0);
    d.fill_ellipse(e1.0, e1.1, r, r, c);
    d.fill_ellipse(e2.0, e2.1, r, r, c);
}

pub fn draw_icon_pip(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    let (x, y) = icon_pt(cx, cy, size, 3.0, 5.0);
    d.stroke_rounded_rect(x, y, size * (18.0 / 24.0), size * (14.0 / 24.0), size * 0.10, c, sw, false);
    let (ix, iy) = icon_pt(cx, cy, size, 12.0, 11.0);
    d.fill_rounded_rect(ix, iy, size * (7.0 / 24.0), size * (5.5 / 24.0), size * 0.05, c);
}

pub fn draw_icon_restore(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    let a = [icon_pt(cx, cy, size, 15.0, 4.0), icon_pt(cx, cy, size, 20.0, 4.0), icon_pt(cx, cy, size, 20.0, 9.0)];
    let b = [icon_pt(cx, cy, size, 9.0, 20.0), icon_pt(cx, cy, size, 4.0, 20.0), icon_pt(cx, cy, size, 4.0, 15.0)];
    let (p1, p2) = (icon_pt(cx, cy, size, 20.0, 4.0), icon_pt(cx, cy, size, 13.5, 10.5));
    let (p3, p4) = (icon_pt(cx, cy, size, 4.0, 20.0), icon_pt(cx, cy, size, 10.5, 13.5));
    d.draw_polyline(&a, false, c, sw);
    d.draw_polyline(&b, false, c, sw);
    d.draw_line(p1.0, p1.1, p2.0, p2.1, c, sw, false);
    d.draw_line(p3.0, p3.1, p4.0, p4.1, c, sw, false);
}

pub fn draw_icon_power(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    let a = icon_pt(cx, cy, size, 12.0, 3.5);
    let b = icon_pt(cx, cy, size, 12.0, 11.5);
    d.draw_line(a.0, a.1, b.0, b.1, c, sw, false);
    let pts = [
        icon_pt(cx, cy, size, 7.5, 7.0), icon_pt(cx, cy, size, 5.0, 10.5),
        icon_pt(cx, cy, size, 5.0, 15.0), icon_pt(cx, cy, size, 8.0, 19.0),
        icon_pt(cx, cy, size, 12.0, 20.5), icon_pt(cx, cy, size, 16.0, 19.0),
        icon_pt(cx, cy, size, 19.0, 15.0), icon_pt(cx, cy, size, 19.0, 10.5),
        icon_pt(cx, cy, size, 16.5, 7.0),
    ];
    d.draw_polyline(&pts, false, c, sw);
}

pub fn draw_icon_more(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let r = (size * 0.085).max(1.2);
    for dx in [-size * 0.28, 0.0, size * 0.28] {
        d.fill_ellipse(cx + dx, cy, r, r, c);
    }
}

pub fn draw_icon_server(d: &D2dSurface, cx: f32, cy: f32, size: f32, c: Rgba) {
    let sw = (size * 0.095).max(1.3);
    for gy in [4.0f32, 13.0] {
        let (x, y) = icon_pt(cx, cy, size, 3.5, gy);
        d.stroke_rounded_rect(x, y, size * (17.0 / 24.0), size * (7.0 / 24.0), size * 0.08, c, sw, false);
        let dot = icon_pt(cx, cy, size, 7.5, gy + 3.5);
        d.fill_ellipse(dot.0, dot.1, (size * 0.045).max(0.9), (size * 0.045).max(0.9), c);
    }
}

pub fn draw_icon_caption_min(d: &D2dSurface, cx: f32, cy: f32, c: Rgba) {
    d.draw_line(cx - 5.0, cy + 0.5, cx + 5.0, cy + 0.5, c, 1.0, false);
}

pub fn draw_icon_caption_max(d: &D2dSurface, cx: f32, cy: f32, maximized: bool, c: Rgba) {
    if maximized {
        d.stroke_rounded_rect(cx - 3.0, cy - 5.0, 8.0, 8.0, 1.0, c, 1.0, false);
        d.stroke_rounded_rect(cx - 5.0, cy - 3.0, 8.0, 8.0, 1.0, c, 1.0, false);
    } else {
        d.stroke_rounded_rect(cx - 4.5, cy - 4.5, 9.0, 9.0, 1.0, c, 1.0, false);
    }
}

pub fn draw_icon_caption_close(d: &D2dSurface, cx: f32, cy: f32, c: Rgba) {
    d.draw_line(cx - 4.5, cy - 4.5, cx + 4.5, cy + 4.5, c, 1.05, false);
    d.draw_line(cx + 4.5, cy - 4.5, cx - 4.5, cy + 4.5, c, 1.05, false);
}

pub fn draw_icon_grip(d: &D2dSurface, x: f32, y: f32, c: Rgba) {
    for row in 0..3 {
        for col in 0..2 {
            d.fill_ellipse(x + col as f32 * 4.5, y + row as f32 * 4.0, 1.1, 1.1, c);
        }
    }
}

/// Architectural mini cursor arrow pointing up-left.
fn draw_cursor_glyph(d: &D2dSurface, x: f32, y: f32, s: f32, fill: Rgba, outline: Rgba) {
    let pts = [(x, y), (x, y + 11.5 * s), (x + 3.2 * s, y + 8.6 * s), (x + 8.2 * s, y + 8.2 * s)];
    d.fill_and_stroke_polygon(&pts, fill, Some((outline, 1.2)));
}

/// Live aspect-ratio Dual-Cursor Isolation Schematic (replaces 3 dry bullet lines!).
pub fn draw_isolation_schematic(
    d: &mut D2dSurface,
    x: f32, y: f32, w: f32, h: f32,
    aspect: f32, remote: bool, dark: bool,
) {
    let p = crate::theme::palette();
    let well = if dark { Rgba::rgb(14, 14, 18) } else { Rgba::rgb(245, 245, 247) };
    let well_b = if dark { Rgba(22, 255, 255, 255) } else { Rgba(18, 24, 24, 27) };
    d.card(x, y, w, h, 10.0, well, Some(well_b));

    // Subtle architectural dot grid inside schematic stage
    let dot_c = if dark { Rgba(20, 255, 255, 255) } else { Rgba(16, 24, 24, 27) };
    let mut gx = x + 16.0;
    while gx < x + w - 12.0 {
        let mut gy = y + 16.0;
        while gy < y + h - 12.0 {
            d.fill_ellipse(gx, gy, 0.9, 0.9, dot_c);
            gy += 18.0;
        }
        gx += 18.0;
    }

    if !remote {
        // Host Desktop wireframe
        let (hx, hy, hw, hh) = (x + 18.0, y + 16.0, w - 36.0, h - 32.0);
        let host_bg = if dark { Rgba::rgb(24, 24, 29) } else { Rgba::rgb(255, 255, 255) };
        d.card(hx, hy, hw, hh, 8.0, host_bg, Some(well_b));
        // Host top hairline bar & dots
        for i in 0..3 { d.fill_ellipse(hx + 11.0 + i as f32 * 7.0, hy + 9.0, 2.0, 2.0, if dark { Rgba(55, 255, 255, 255) } else { Rgba(45, 24, 24, 27) }); }
        // Host content wireframe bars
        let bar_c = if dark { Rgba(28, 255, 255, 255) } else { Rgba(22, 24, 24, 27) };
        d.fill_rounded_rect(hx + 12.0, hy + 24.0, hw * 0.34, 6.0, 3.0, bar_c);
        d.fill_rounded_rect(hx + 12.0, hy + 36.0, hw * 0.28, 5.0, 2.5, bar_c);
        d.fill_rounded_rect(hx + 12.0, hy + 46.0, hw * 0.22, 5.0, 2.5, bar_c);

        // Aspect-synced Child PiP floating frame
        let max_pw = hw * 0.56;
        let max_ph = hh * 0.72;
        let (pw, ph) = if max_pw / aspect.max(1.2) <= max_ph {
            (max_pw, max_pw / aspect.max(1.2))
        } else {
            (max_ph * aspect.max(1.2), max_ph)
        };
        let (px, py) = (hx + hw - pw - 10.0, hy + hh - ph - 10.0);
        d.draw_card_shadow(px, py, pw, ph, 7.0, dark);
        let pip_bg = if dark { Rgba::rgb(20, 25, 36) } else { Rgba::rgb(255, 255, 255) };
        d.card(px, py, pw, ph, 7.0, pip_bg, Some(Rgba(if dark { 150 } else { 110 }, p.accent.1, p.accent.2, p.accent.3)));
        d.fill_rounded_rect(px + 1.0, py + 1.0, pw - 2.0, 12.0, 5.0, if dark { Rgba(35, 96, 165, 250) } else { Rgba(22, 37, 99, 235) });
        d.fill_ellipse(px + 8.0, py + 7.0, 2.0, 2.0, p.accent);
        d.fill_rounded_rect(px + 10.0, py + 22.0, pw * 0.62, 5.0, 2.5, if dark { Rgba(30, 255, 255, 255) } else { Rgba(20, 37, 99, 235) });
        d.fill_rounded_rect(px + 10.0, py + 32.0, pw * 0.44, 5.0, 2.5, bar_c);

        // Dual independent cursors
        let outline = if dark { Rgba::rgb(13, 13, 16) } else { Rgba::rgb(255, 255, 255) };
        draw_cursor_glyph(d, hx + hw * 0.16, hy + hh * 0.62, 1.15, p.text, outline);
        draw_cursor_glyph(d, px + pw * 0.56, py + ph * 0.44, 1.15, p.success, outline);

        // Micro caption labels inside stage (crisp 12 DIP? Use compact 11.0-free labels >=12)
        d.fill_rounded_rect(hx + hw * 0.16 + 11.0, hy + hh * 0.62 + 8.0, 28.0, 14.0, 4.0, p.text);
        d.draw_text(crate::strings::t("你", "You"), TextStyle::new(10.5, 600), hx + hw * 0.16 + 11.0, hy + hh * 0.62 + 8.0, 28.0, 14.0, p.surface, AlignH::Center, AlignV::Center);
        d.fill_rounded_rect(px + pw * 0.56 + 11.0, py + ph * 0.44 + 8.0, 26.0, 14.0, 4.0, p.success);
        d.draw_text("AI", TextStyle::new(10.5, 600), px + pw * 0.56 + 11.0, py + ph * 0.44 + 8.0, 26.0, 14.0, Rgba::rgb(255, 255, 255), AlignH::Center, AlignV::Center);
    } else {
        // Remote/VM topology: Host <-> dashed RDP tunnel <-> VM rack
        let cy = y + h * 0.5;
        let (lw, lh) = (76.0f32, 54.0f32);
        let lx = x + 22.0;
        let rx = x + w - 22.0 - lw;
        let node_bg = if dark { Rgba::rgb(24, 24, 29) } else { Rgba::rgb(255, 255, 255) };
        d.card(lx, cy - lh * 0.5, lw, lh, 8.0, node_bg, Some(well_b));
        d.draw_text("Host", TextStyle::UI_12_MED, lx, cy - 9.0, lw, 18.0, p.text, AlignH::Center, AlignV::Center);
        d.draw_line(lx + lw + 6.0, cy, rx - 6.0, cy, p.accent, 1.5, true);
        d.fill_ellipse((lx + lw + rx) * 0.5, cy, 3.0, 3.0, p.accent);
        d.card(rx, cy - lh * 0.5, lw, lh, 8.0, node_bg, Some(Rgba(120, p.accent.1, p.accent.2, p.accent.3)));
        draw_icon_server(d, rx + lw * 0.5, cy - 8.0, 16.0, p.accent);
        d.draw_text("VM / RDP", TextStyle::UI_12_MED, rx, cy + 7.0, lw, 16.0, p.text_secondary, AlignH::Center, AlignV::Center);
    }
}

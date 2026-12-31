#![allow(non_snake_case, non_camel_case_types)]

//! Pure Direct2D 1.1 + DirectWrite modal dialogs (zero `gdiplus.dll`!).
//! Uses `L1` Alabaster Neutral / Linear Carbon tokens, DPI-aware edit fonts,
//! crisp tabular numerals (`tnum`), and velocity-aware spring hover/press.

use std::ffi::c_void;
use std::sync::Once;

use crate::d2d::{self, AlignH, AlignV, D2dSurface, TextStyle};
use crate::ini_store::IniStore;
use crate::strings::t;
use crate::theme::{self, Rgba, ThemePalette};
use crate::ui_widgets::{PillBtn, PillVariant, ScrollBarMetrics, Spring, UiAnimator, point_in_rect};
use crate::win32::{
    BeginPaint, CREATESTRUCTW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CallWindowProcW,
    CreateSolidBrush, CreateWindowExW, DefWindowProcW, DeleteObject, DestroyWindow,
    DispatchMessageW, ES_AUTOHSCROLL, ES_MULTILINE, ES_READONLY, EnableWindow, EndPaint,
    GWLP_USERDATA, GWLP_WNDPROC, GetClientRect, GetDpiForWindow, GetMessageW, GetMonitorInfoW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, HBRUSH, HDC, HFONT, HICON, HINSTANCE,
    HWND, IDC_ARROW, InvalidateRect, IsChild, IsWindow, IsWindowEnabled, IsWindowVisible,
    KillTimer, LoadCursorW, MB_ICONINFORMATION, MB_OK, MINMAXINFO, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MSG, MonitorFromPoint, MonitorFromWindow, MoveWindow, OPAQUE,
    PAINTSTRUCT, POINT, PostQuitMessage, RECT, RegisterClassExW, ReleaseCapture, SM_CXSCREEN,
    SM_CYSCREEN, SWP_NOMOVE, SWP_NOZORDER, SW_SHOW, SendMessageW, SetActiveWindow, SetBkColor,
    SetBkMode, SetCapture, SetFocus, SetForegroundWindow, SetTextColor, SetTimer, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, UpdateWindow, VK_DOWN, VK_ESCAPE,
    VK_RETURN, VK_UP, WNDCLASSEXW, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT,
    WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSELEAVE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_SETFONT,
    WM_SETICON, WM_SIZE, WM_TIMER, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_SYSMENU, WS_TABSTOP,
    WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL, copy_text_to_clipboard, current_username,
    ensure_mouse_leave, get_window_text, msg_box, rc, set_hand_cursor, to_wide, unpack_point,
};

const WM_DLG_CONFIRM: u32 = WM_APP + 201;
const ANIM_TIMER_ID: usize = 1;
const WM_CHAR: u32 = 0x0102;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const ES_AUTOVSCROLL: u32 = 0x0040;
const EM_SETSEL: u32 = 0x00B1;
const EN_SETFOCUS: u32 = 0x0100;
const EN_KILLFOCUS: u32 = 0x0200;
const VK_DELETE: usize = 0x2E;
const HEADER_H: i32 = 32;
const ROW_H: i32 = 32;
const DLG_RESIZABLE: u32 = WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN;
const DLG_FIXED: u32 = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;

// ============================================================================
// Shared Resources, ButtonBar & Direct2D Modal Chrome
// ============================================================================

struct OwnedFont(HFONT);
impl OwnedFont {
    fn ui_dpi(size: i32, bold: bool, mono: bool, dpi: u32) -> Self {
        Self(theme::make_ui_font_weight_dpi(size, if bold { 700 } else { 400 }, mono, dpi))
    }
    fn get(&self) -> HFONT { self.0 }
}
impl Drop for OwnedFont {
    fn drop(&mut self) { if self.0 != 0 { unsafe { DeleteObject(self.0); } } }
}

struct CachedBrush { colorref: u32, handle: HBRUSH }
impl CachedBrush {
    const fn new() -> Self { Self { colorref: 0, handle: 0 } }
    fn get(&mut self, col: Rgba) -> HBRUSH {
        let cr = col.colorref();
        if self.handle == 0 || self.colorref != cr {
            unsafe {
                if self.handle != 0 { DeleteObject(self.handle); }
                self.handle = CreateSolidBrush(cr);
            }
            self.colorref = cr;
        }
        self.handle
    }
}
impl Drop for CachedBrush {
    fn drop(&mut self) { if self.handle != 0 { unsafe { DeleteObject(self.handle); } } }
}

struct ButtonBar {
    buttons: Vec<PillBtn>,
    animator: UiAnimator,
    hovered: Option<usize>,
    pressed: Option<usize>,
    tracking: bool,
}

impl ButtonBar {
    fn new(buttons: Vec<PillBtn>) -> Self {
        Self { buttons, animator: UiAnimator::new(), hovered: None, pressed: None, tracking: false }
    }

    fn layout_right(&mut self, right_x: i32, top: i32, h: i32, gap: i32, specs: &[(f32, f32)]) {
        let mut right = right_x;
        for (idx, btn) in self.buttons.iter_mut().enumerate() {
            let (min_w, pad_w) = specs.get(idx).copied().unwrap_or((64.0, 24.0));
            let w = (d2d::measure_text_dip(&btn.text, TextStyle::UI_13_MED) + pad_w).max(min_w).ceil() as i32;
            btn.rect = rc(right - w, top, w, h);
            btn.radius = 7.0;
            right = btn.rect.left - gap;
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.buttons.iter().position(|b| b.visible && b.enabled && point_in_rect(b.rect, x, y))
    }

    fn clear_disabled_state(&mut self) {
        if self.hovered.is_some_and(|i| !self.buttons.get(i).is_some_and(|b| b.visible && b.enabled)) {
            self.hovered = None;
        }
        if let Some(i) = self.pressed {
            if !self.buttons.get(i).is_some_and(|b| b.visible && b.enabled) {
                self.pressed = None;
                if let Some(b) = self.buttons.get_mut(i) { b.press = 0.0; }
            }
        }
    }

    fn set_hover(&mut self, hwnd: HWND, next: Option<usize>) {
        if self.hovered == next { return; }
        if let Some(old) = self.hovered.and_then(|i| self.buttons.get(i).map(|b| (i, b.hover))) {
            self.animator.to(old.0 as u64, old.1, 0.0, Spring::HOVER);
        }
        if let Some(ni) = next.and_then(|i| self.buttons.get(i).map(|b| (i, b.hover))) {
            self.animator.to(ni.0 as u64, ni.1, 1.0, Spring::HOVER);
        }
        self.hovered = next;
        unsafe {
            if self.animator.is_active() { SetTimer(hwnd, ANIM_TIMER_ID, 8, 0); }
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    fn on_mouse_move(&mut self, hwnd: HWND, x: i32, y: i32) -> Option<usize> {
        unsafe { ensure_mouse_leave(hwnd, &mut self.tracking); }
        let hit = self.hit(x, y);
        self.set_hover(hwnd, hit);
        hit
    }

    fn on_mouse_leave(&mut self, hwnd: HWND) {
        self.tracking = false;
        if let Some(pi) = self.pressed.take() {
            if let Some(b) = self.buttons.get(pi) { self.animator.to(100 + pi as u64, b.press, 0.0, Spring::PRESS); }
        }
        self.set_hover(hwnd, None);
    }

    fn on_lbutton_down(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        let Some(i) = self.hit(x, y) else { return false };
        self.pressed = Some(i);
        self.animator.to(100 + i as u64, self.buttons[i].press, 1.0, Spring::PRESS);
        unsafe { SetCapture(hwnd); SetTimer(hwnd, ANIM_TIMER_ID, 8, 0); InvalidateRect(hwnd, std::ptr::null(), 0); }
        true
    }

    fn on_lbutton_up(&mut self, hwnd: HWND, x: i32, y: i32) -> Option<u32> {
        let pi = self.pressed.take()?;
        self.animator.to(100 + pi as u64, self.buttons[pi].press, 0.0, Spring::PRESS);
        unsafe { ReleaseCapture(); SetTimer(hwnd, ANIM_TIMER_ID, 8, 0); InvalidateRect(hwnd, std::ptr::null(), 0); }
        (self.hit(x, y) == Some(pi)).then(|| self.buttons[pi].id)
    }

    fn on_timer(&mut self, hwnd: HWND) {
        let buttons = &mut self.buttons;
        self.animator.step_each(|k, v| {
            if k >= 100 {
                if let Some(b) = buttons.get_mut((k - 100) as usize) { b.press = v; }
            } else if let Some(b) = buttons.get_mut(k as usize) {
                b.hover = v;
            }
        });
        unsafe {
            if !self.animator.is_active() { KillTimer(hwnd, ANIM_TIMER_ID); }
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }

    fn paint_d2d(&self, d: &mut D2dSurface) {
        for btn in self.buttons.iter().rev() { btn.paint_d2d(d, TextStyle::UI_13_MED); }
    }
}

struct DlgChrome { surf: D2dSurface }
impl DlgChrome {
    fn new() -> Self { Self { surf: D2dSurface::new() } }
    fn release(&mut self) { self.surf.release_resources(); }

    unsafe fn paint(&mut self, hwnd: HWND, draw: impl FnOnce(&mut D2dSurface, i32, i32, &ThemePalette)) {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        if hdc == 0 { return; }
        let mut crc = RECT::default();
        GetClientRect(hwnd, &mut crc);
        let (cw, ch) = (crc.right - crc.left, crc.bottom - crc.top);
        let dpi = GetDpiForWindow(hwnd).max(96);
        if cw > 0 && ch > 0 && self.surf.begin(cw, ch, dpi, false) {
            let pal = theme::palette();
            self.surf.clear(pal.canvas);
            draw(&mut self.surf, cw, ch, pal);
            self.surf.end_and_blit(hdc, 0, 0);
        }
        EndPaint(hwnd, &ps);
    }
}

fn client_size(hwnd: HWND, min_w: i32, min_h: i32) -> (i32, i32) {
    let mut crc = RECT::default();
    unsafe { GetClientRect(hwnd, &mut crc); }
    ((crc.right - crc.left).max(min_w), (crc.bottom - crc.top).max(min_h))
}

fn draw_card_d2d(d: &D2dSurface, card: RECT, border: Rgba, pal: &ThemePalette) {
    let (x, y) = (card.left as f32, card.top as f32);
    let (w, h) = ((card.right - card.left) as f32, (card.bottom - card.top) as f32);
    d.draw_card_shadow(x, y, w, h, 12.0, pal.dark);
    d.card(x, y, w, h, 12.0, pal.surface, Some(border));
    if pal.dark { d.draw_line(x + 14.0, y + 0.5, x + w - 14.0, y + 0.5, pal.catchlight, 1.0, false); }
}

fn center_dialog_rect(parent: HWND, w: i32, h: i32) -> RECT {
    unsafe {
        let (mut x, mut y, mon);
        if parent != 0 && IsWindow(parent) != 0 && IsWindowVisible(parent) != 0 {
            let mut prc = RECT::default();
            GetWindowRect(parent, &mut prc);
            x = prc.left + ((prc.right - prc.left) - w) / 2;
            y = prc.top + ((prc.bottom - prc.top) - h) / 2;
            mon = MonitorFromWindow(parent, MONITOR_DEFAULTTONEAREST);
        } else {
            x = (GetSystemMetrics(SM_CXSCREEN).max(w) - w) / 2;
            y = (GetSystemMetrics(SM_CYSCREEN).max(h) - h) / 2;
            mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        }
        if mon != 0 {
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                let wr = mi.rcWork;
                x = x.clamp(wr.left, (wr.right - w).max(wr.left));
                y = y.clamp(wr.top, (wr.bottom - h).max(wr.top));
            }
        }
        rc(x, y, w, h)
    }
}

fn normalize_crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut prev_cr = false;
    for ch in text.chars() {
        if ch == '\n' && !prev_cr { out.push('\r'); }
        out.push(ch);
        prev_cr = ch == '\r';
    }
    out
}

trait DialogImpl: Sized {
    const CLASS_NAME: &'static str;
    const CLASS_STYLE: u32 = CS_HREDRAW | CS_VREDRAW;
    const WND_STYLE: u32 = DLG_RESIZABLE;
    const MIN_SIZE: Option<(i32, i32)> = None;
    const HANDLE_ENTER: bool = false;
    const FORWARD_NAV: bool = false;

    fn reg_once() -> &'static Once;
    unsafe fn create(hwnd: HWND, param: *mut c_void) -> Self;
    fn buttons_mut(&mut self) -> &mut ButtonBar;
    fn chrome_mut(&mut self) -> &mut DlgChrome;
    fn initial_focus(&self, _dlg: HWND) -> HWND { 0 }
    fn layout(&mut self);
    unsafe fn paint(&mut self);
    fn on_close(&mut self);
    fn on_confirm(&mut self) {}
    fn on_button(&mut self, id: u32);
    fn on_ctl_color(&mut self, _hdc: HDC) -> Option<HBRUSH> { None }
    fn on_command(&mut self, _wparam: usize, _lparam: isize) -> bool { false }
    fn on_key_down(&mut self, _vk: usize) -> bool { false }
    fn on_mouse_move(&mut self, hwnd: HWND, x: i32, y: i32) {
        let hit = self.buttons_mut().on_mouse_move(hwnd, x, y);
        unsafe { set_hand_cursor(hit.is_some()); }
    }
    fn on_mouse_leave(&mut self, hwnd: HWND) { self.buttons_mut().on_mouse_leave(hwnd); }
    fn on_lbutton_down(&mut self, hwnd: HWND, x: i32, y: i32) { self.buttons_mut().on_lbutton_down(hwnd, x, y); }
    fn on_lbutton_dblclk(&mut self, _x: i32, _y: i32) {}
    fn on_lbutton_up(&mut self, hwnd: HWND, x: i32, y: i32) {
        if let Some(id) = self.buttons_mut().on_lbutton_up(hwnd, x, y) { self.on_button(id); }
    }
    fn on_mouse_wheel(&mut self, _delta: i32) {}
}

unsafe extern "system" fn dlg_wnd_proc<T: DialogImpl>(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut T;
    match msg {
        WM_NCCREATE => {
            let cs = lparam as *const CREATESTRUCTW;
            if !cs.is_null() && !(*cs).lpCreateParams.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(Box::new(T::create(hwnd, (*cs).lpCreateParams))) as isize);
            }
        }
        WM_NCDESTROY if !ptr.is_null() => {
            (*ptr).chrome_mut().release();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
        }
        WM_CLOSE => { if !ptr.is_null() { (*ptr).on_close(); } return 0; }
        WM_DLG_CONFIRM => { if !ptr.is_null() { (*ptr).on_confirm(); } return 0; }
        WM_GETMINMAXINFO => if let Some((mw, mh)) = T::MIN_SIZE {
            let mmi = lparam as *mut MINMAXINFO;
            if !mmi.is_null() { (*mmi).ptMinTrackSize = POINT { x: mw, y: mh }; return 0; }
        },
        WM_ERASEBKGND => return 1,
        crate::win32::WM_NCUAHDRAWCAPTION | crate::win32::WM_NCUAHDRAWFRAME => return 0,
        WM_PAINT => { if !ptr.is_null() { (*ptr).paint(); } return 0; }
        WM_SIZE => { if !ptr.is_null() { (*ptr).layout(); InvalidateRect(hwnd, std::ptr::null(), 0); } return 0; }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT if !ptr.is_null() => {
            if let Some(br) = (*ptr).on_ctl_color(wparam as HDC) { return br; }
        }
        WM_COMMAND if !ptr.is_null() && (*ptr).on_command(wparam, lparam) => return 0,
        WM_KEYDOWN if !ptr.is_null() && (*ptr).on_key_down(wparam) => return 0,
        WM_MOUSEMOVE => { if !ptr.is_null() { let (x, y) = unpack_point(lparam); (*ptr).on_mouse_move(hwnd, x, y); } return 0; }
        WM_MOUSELEAVE => { if !ptr.is_null() { (*ptr).on_mouse_leave(hwnd); } return 0; }
        WM_LBUTTONDOWN => { if !ptr.is_null() { let (x, y) = unpack_point(lparam); (*ptr).on_lbutton_down(hwnd, x, y); } return 0; }
        WM_LBUTTONDBLCLK => { if !ptr.is_null() { let (x, y) = unpack_point(lparam); (*ptr).on_lbutton_dblclk(x, y); } return 0; }
        WM_LBUTTONUP => { if !ptr.is_null() { let (x, y) = unpack_point(lparam); (*ptr).on_lbutton_up(hwnd, x, y); } return 0; }
        WM_MOUSEWHEEL => {
            if !ptr.is_null() { (*ptr).on_mouse_wheel(((wparam >> 16) as u16) as i16 as i32); }
            return 0;
        }
        WM_TIMER if wparam == ANIM_TIMER_ID && !ptr.is_null() => {
            (*ptr).buttons_mut().on_timer(hwnd);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn open_modal<T: DialogImpl>(
    parent: HWND, hinst: HINSTANCE, icon: HICON, title: &str, w: i32, h: i32,
    min_client_h: i32, param_ptr: *mut c_void, closed: *const bool,
) {
    T::reg_once().call_once(|| unsafe {
        let cls = to_wide(T::CLASS_NAME);
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: T::CLASS_STYLE, lpfnWndProc: dlg_wnd_proc::<T>, cbClsExtra: 0, cbWndExtra: 0,
            hInstance: hinst, hIcon: icon, hCursor: LoadCursorW(0, IDC_ARROW as *const u16),
            hbrBackground: 0, lpszMenuName: std::ptr::null(), lpszClassName: cls.as_ptr(), hIconSm: icon,
        });
    });
    let rect = center_dialog_rect(parent, w, h);
    let (cls, ttl) = (to_wide(T::CLASS_NAME), to_wide(title));
    let dlg = unsafe {
        CreateWindowExW(0, cls.as_ptr(), ttl.as_ptr(), T::WND_STYLE, rect.left, rect.top,
            rect.right - rect.left, rect.bottom - rect.top, parent, 0, hinst, param_ptr)
    };
    if dlg == 0 { return; }
    theme::apply_window_chrome(dlg, theme::palette().border_window);
    unsafe {
        if icon != 0 {
            SendMessageW(dlg, WM_SETICON, 0, icon);
            SendMessageW(dlg, WM_SETICON, 1, icon);
        }
        if min_client_h > 0 {
            let mut crc = RECT::default();
            GetClientRect(dlg, &mut crc);
            if crc.bottom < min_client_h {
                let mut wrc = RECT::default();
                GetWindowRect(dlg, &mut wrc);
                SetWindowPos(dlg, 0, 0, 0, wrc.right - wrc.left, (wrc.bottom - wrc.top) + (min_client_h - crc.bottom), SWP_NOMOVE | SWP_NOZORDER);
            }
        }
        let was_enabled = parent != 0 && IsWindow(parent) != 0 && IsWindowEnabled(parent) != 0;
        if was_enabled { EnableWindow(parent, 0); }
        let ptr = GetWindowLongPtrW(dlg, GWLP_USERDATA) as *const T;
        let focus = if !ptr.is_null() { (*ptr).initial_focus(dlg) } else { 0 };
        ShowWindow(dlg, SW_SHOW);
        UpdateWindow(dlg);
        SetForegroundWindow(dlg);
        if focus != 0 {
            SetFocus(focus);
            if focus != dlg { SendMessageW(focus, EM_SETSEL, 0, -1); }
        } else {
            SetFocus(dlg);
        }
        let mut msg = MSG::default();
        while !std::ptr::read_volatile(closed) && IsWindow(dlg) != 0 {
            let r = GetMessageW(&mut msg, 0, 0, 0);
            if r <= 0 {
                if r == 0 { PostQuitMessage(msg.wParam as i32); }
                break;
            }
            if msg.message == WM_KEYDOWN && (msg.hwnd == dlg || IsChild(dlg, msg.hwnd) != 0) {
                if msg.wParam == VK_ESCAPE { SendMessageW(dlg, WM_CLOSE, 0, 0); continue; }
                if T::HANDLE_ENTER && msg.wParam == VK_RETURN { SendMessageW(dlg, WM_DLG_CONFIRM, 0, 0); continue; }
                if T::FORWARD_NAV && matches!(msg.wParam, VK_UP | VK_DOWN | VK_DELETE) {
                    SendMessageW(dlg, WM_KEYDOWN, msg.wParam, msg.lParam);
                    continue;
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if was_enabled && IsWindow(parent) != 0 { EnableWindow(parent, 1); SetActiveWindow(parent); }
        if IsWindow(dlg) != 0 { DestroyWindow(dlg); }
    }
}

// ============================================================================
// 1. Diagnostics Dialog
// ============================================================================

struct DiagParams { hinst: HINSTANCE, report_provider: fn() -> String, closed: *mut bool }
struct DiagState {
    hwnd: HWND,
    report_provider: fn() -> String,
    closed: *mut bool,
    chrome: DlgChrome,
    _font_mono: OwnedFont,
    surface_brush: CachedBrush,
    edit_hwnd: HWND,
    card_rect: RECT,
    buttons: ButtonBar,
}

impl DiagState {
    fn refresh_report(&self) {
        if self.edit_hwnd != 0 {
            let wide = to_wide(&normalize_crlf(&(self.report_provider)()));
            unsafe { SetWindowTextW(self.edit_hwnd, wide.as_ptr()); }
        }
    }
}

impl DialogImpl for DiagState {
    const CLASS_NAME: &'static str = "PipDiagnosticsDlgD2D";
    const MIN_SIZE: Option<(i32, i32)> = Some((520, 360));
    fn reg_once() -> &'static Once { static ONCE: Once = Once::new(); &ONCE }

    unsafe fn create(hwnd: HWND, param: *mut c_void) -> Self {
        let p = &*(param as *const DiagParams);
        let dpi = GetDpiForWindow(hwnd).max(96);
        let font_mono = OwnedFont::ui_dpi(13, false, true, dpi);
        let (cls, empty) = (to_wide("EDIT"), to_wide(""));
        let style = WS_CHILD | WS_VISIBLE | WS_VSCROLL | ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL;
        let edit_hwnd = CreateWindowExW(0, cls.as_ptr(), empty.as_ptr(), style, 0, 0, 100, 100, hwnd, 1001, p.hinst, std::ptr::null_mut());
        if edit_hwnd != 0 { SendMessageW(edit_hwnd, WM_SETFONT, font_mono.get() as usize, 1); }
        let mut st = Self {
            hwnd, report_provider: p.report_provider, closed: p.closed, chrome: DlgChrome::new(),
            _font_mono: font_mono, surface_brush: CachedBrush::new(), edit_hwnd, card_rect: RECT::default(),
            buttons: ButtonBar::new(vec![
                PillBtn::new(1, t("关闭", "Close"), PillVariant::Neutral),
                PillBtn::new(2, t("复制诊断报告", "Copy Report"), PillVariant::Accent),
                PillBtn::new(3, t("重新检测", "Refresh"), PillVariant::Neutral),
            ]),
        };
        st.refresh_report();
        st.layout();
        st
    }

    fn buttons_mut(&mut self) -> &mut ButtonBar { &mut self.buttons }
    fn chrome_mut(&mut self) -> &mut DlgChrome { &mut self.chrome }

    fn layout(&mut self) {
        let (cw, ch) = client_size(self.hwnd, 100, 100);
        self.card_rect = rc(14, 14, cw - 28, ch - 70);
        if self.edit_hwnd != 0 {
            let c = self.card_rect;
            unsafe { MoveWindow(self.edit_hwnd, c.left + 12, c.top + 12, (c.right - c.left - 24).max(40), (c.bottom - c.top - 24).max(40), 1); }
        }
        self.buttons.layout_right(cw - 14, ch - 44, 30, 8, &[(68.0, 24.0), (104.0, 28.0), (80.0, 24.0)]);
    }

    unsafe fn paint(&mut self) {
        let (card, buttons) = (self.card_rect, &self.buttons);
        self.chrome.paint(self.hwnd, |d, _, _, pal| {
            draw_card_d2d(d, card, pal.border, pal);
            buttons.paint_d2d(d);
        });
    }

    fn on_close(&mut self) { unsafe { *self.closed = true; } }

    fn on_button(&mut self, id: u32) {
        match id {
            1 => self.on_close(),
            2 => if copy_text_to_clipboard(&get_window_text(self.edit_hwnd)) {
                msg_box(self.hwnd, t("诊断报告已复制到剪贴板。", "Diagnostic report copied to clipboard."), "PipDesktop", MB_OK | MB_ICONINFORMATION);
            },
            3 => self.refresh_report(),
            _ => {}
        }
    }

    fn on_ctl_color(&mut self, hdc: HDC) -> Option<HBRUSH> {
        let pal = theme::palette();
        unsafe { SetBkMode(hdc, OPAQUE); SetTextColor(hdc, pal.text.colorref()); SetBkColor(hdc, pal.surface.colorref()); }
        Some(self.surface_brush.get(pal.surface))
    }
}

pub fn show_diagnostics_dialog(parent: HWND, hinst: HINSTANCE, icon: HICON, report_provider: fn() -> String) {
    let mut closed = false;
    let closed_ptr: *mut bool = &mut closed;
    let params = DiagParams { hinst, report_provider, closed: closed_ptr };
    open_modal::<DiagState>(
        parent, hinst, icon, t("环境诊断与排查 - PipDesktop", "Diagnostics - PipDesktop"),
        720, 490, 0, (&params as *const DiagParams) as *mut c_void, closed_ptr,
    );
}

// ============================================================================
// 2. Prompt New Profile Name Dialog
// ============================================================================

struct PromptParams<'a> { hinst: HINSTANCE, default_name: &'a str, closed: *mut bool, result_out: *mut Option<String> }
struct PromptEditSub { prev_proc: usize, owner: HWND }

unsafe extern "system" fn prompt_edit_sub_proc(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PromptEditSub;
    if ptr.is_null() { return DefWindowProcW(hwnd, msg, wparam, lparam); }
    let (prev, owner) = ((*ptr).prev_proc, (*ptr).owner);
    match msg {
        WM_CHAR if wparam == '\r' as usize || wparam == '\n' as usize => return 0,
        WM_KEYDOWN if wparam == VK_RETURN => { SendMessageW(owner, WM_DLG_CONFIRM, 0, 0); return 0; }
        WM_KEYDOWN if wparam == VK_ESCAPE => { SendMessageW(owner, WM_CLOSE, 0, 0); return 0; }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev as isize);
            drop(Box::from_raw(ptr));
        }
        _ => {}
    }
    CallWindowProcW(prev, hwnd, msg, wparam, lparam)
}

struct PromptState {
    hwnd: HWND,
    closed: *mut bool,
    result_out: *mut Option<String>,
    chrome: DlgChrome,
    _font_edit: OwnedFont,
    edit_brush: CachedBrush,
    edit_hwnd: HWND,
    edit_box_rect: RECT,
    edit_focused: bool,
    buttons: ButtonBar,
}

impl PromptState {
    fn submit(&mut self) {
        let cleaned: String = get_window_text(self.edit_hwnd).trim().chars().filter(|&c| c != '[' && c != ']').collect();
        let cleaned = cleaned.trim().to_string();
        unsafe {
            *self.result_out = (!cleaned.is_empty()).then_some(cleaned);
            *self.closed = true;
        }
    }
}

impl DialogImpl for PromptState {
    const CLASS_NAME: &'static str = "PipPromptProfileDlgD2D";
    const WND_STYLE: u32 = DLG_FIXED;
    const HANDLE_ENTER: bool = true;
    fn reg_once() -> &'static Once { static ONCE: Once = Once::new(); &ONCE }

    unsafe fn create(hwnd: HWND, param: *mut c_void) -> Self {
        let p = &*(param as *const PromptParams<'_>);
        let dpi = GetDpiForWindow(hwnd).max(96);
        let font_edit = OwnedFont::ui_dpi(13, false, false, dpi);
        let (cls, txt) = (to_wide("EDIT"), to_wide(p.default_name));
        let edit_hwnd = CreateWindowExW(0, cls.as_ptr(), txt.as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL, 26, 48, 260, 20, hwnd, 1001, p.hinst, std::ptr::null_mut());
        if edit_hwnd != 0 {
            SendMessageW(edit_hwnd, WM_SETFONT, font_edit.get() as usize, 1);
            let prev = GetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC) as usize;
            SetWindowLongPtrW(edit_hwnd, GWLP_USERDATA, Box::into_raw(Box::new(PromptEditSub { prev_proc: prev, owner: hwnd })) as isize);
            SetWindowLongPtrW(edit_hwnd, GWLP_WNDPROC, prompt_edit_sub_proc as *const () as usize as isize);
        }
        let mut st = Self {
            hwnd, closed: p.closed, result_out: p.result_out, chrome: DlgChrome::new(),
            _font_edit: font_edit, edit_brush: CachedBrush::new(),
            edit_hwnd, edit_box_rect: RECT::default(), edit_focused: true,
            buttons: ButtonBar::new(vec![
                PillBtn::new(2, t("取消", "Cancel"), PillVariant::Neutral),
                PillBtn::new(1, t("保存预设", "Save"), PillVariant::Accent),
            ]),
        };
        st.layout();
        st
    }

    fn buttons_mut(&mut self) -> &mut ButtonBar { &mut self.buttons }
    fn chrome_mut(&mut self) -> &mut DlgChrome { &mut self.chrome }
    fn initial_focus(&self, _dlg: HWND) -> HWND { self.edit_hwnd }

    fn layout(&mut self) {
        let (cw, ch) = client_size(self.hwnd, 220, 110);
        let box_w = (cw - 32).max(150);
        self.edit_box_rect = rc(16, 40, box_w, 34);
        if self.edit_hwnd != 0 { unsafe { MoveWindow(self.edit_hwnd, 26, 47, (box_w - 20).max(60), 20, 1); } }
        self.buttons.layout_right(cw - 16, (ch - 44).max(84), 30, 8, &[(64.0, 24.0), (80.0, 26.0)]);
    }

    unsafe fn paint(&mut self) {
        let (brc, focused, buttons) = (self.edit_box_rect, self.edit_focused, &self.buttons);
        self.chrome.paint(self.hwnd, |d, cw, _, pal| {
            d.draw_text(
                t("输入预设名称（如 Tailscale-Office）：", "Profile name (e.g. Tailscale-Office):"),
                TextStyle::UI_13_MED, 16.0, 14.0, (cw - 32) as f32, 22.0, pal.text_secondary, AlignH::Left, AlignV::Center,
            );
            let (ex, ey, ew, eh) = (brc.left as f32, brc.top as f32, (brc.right - brc.left) as f32, (brc.bottom - brc.top) as f32);
            let bg = if pal.dark { pal.surface_alt } else { pal.surface };
            let bc = if focused { pal.accent_ring } else { pal.border_strong };
            d.card(ex, ey, ew, eh, 8.0, bg, Some(bc));
            if focused { d.stroke_rounded_rect(ex - 0.5, ey - 0.5, ew + 1.0, eh + 1.0, 8.5, Rgba(50, pal.accent_ring.1, pal.accent_ring.2, pal.accent_ring.3), 2.0, false); }
            buttons.paint_d2d(d);
        });
    }

    fn on_close(&mut self) { unsafe { *self.result_out = None; *self.closed = true; } }
    fn on_confirm(&mut self) { self.submit(); }
    fn on_button(&mut self, id: u32) { match id { 1 => self.submit(), 2 => self.on_close(), _ => {} } }

    fn on_ctl_color(&mut self, hdc: HDC) -> Option<HBRUSH> {
        let pal = theme::palette();
        let bg = if pal.dark { pal.surface_alt } else { pal.surface };
        unsafe { SetBkMode(hdc, OPAQUE); SetTextColor(hdc, pal.text.colorref()); SetBkColor(hdc, bg.colorref()); }
        Some(self.edit_brush.get(bg))
    }

    fn on_command(&mut self, wparam: usize, lparam: isize) -> bool {
        let code = ((wparam >> 16) & 0xFFFF) as u32;
        if lparam == self.edit_hwnd && (code == EN_SETFOCUS || code == EN_KILLFOCUS) {
            self.edit_focused = code == EN_SETFOCUS;
            unsafe { InvalidateRect(self.hwnd, &self.edit_box_rect, 0); }
            return true;
        }
        false
    }

    fn on_lbutton_down(&mut self, hwnd: HWND, x: i32, y: i32) {
        if point_in_rect(self.edit_box_rect, x, y) && self.edit_hwnd != 0 {
            unsafe { SetFocus(self.edit_hwnd); }
            return;
        }
        self.buttons.on_lbutton_down(hwnd, x, y);
    }
}

pub fn show_prompt_profile_dialog(parent: HWND, hinst: HINSTANCE, default_name: &str) -> Option<String> {
    let (mut closed, mut result) = (false, None);
    let closed_ptr: *mut bool = &mut closed;
    let params = PromptParams { hinst, default_name, closed: closed_ptr, result_out: &mut result };
    open_modal::<PromptState>(
        parent, hinst, 0, t("保存命名预设", "Save Profile"),
        360, 166, 128, (&params as *const PromptParams<'_>) as *mut c_void, closed_ptr,
    );
    result
}

// ============================================================================
// 3. Profile Manager Dialog (Pure Direct2D Owner-Drawn Table)
// ============================================================================

struct ProfilesParams<'a> { ini: *mut IniStore, current_profile: &'a str, closed: *mut bool, result_out: *mut Option<String> }
struct ProfileItemRow { name: String, display_name: String, mode_label: String, host_label: String, user_label: String }

struct ProfilesState {
    hwnd: HWND,
    ini: *mut IniStore,
    current_profile: String,
    closed: *mut bool,
    result_out: *mut Option<String>,
    chrome: DlgChrome,
    card_rect: RECT,
    list_rect: RECT,
    data_rect: RECT,
    items: Vec<ProfileItemRow>,
    selected: Option<usize>,
    hovered_row: Option<usize>,
    scroll_y: i32,
    max_scroll: i32,
    dragging_scroll: bool,
    drag_scroll_offset: i32,
    buttons: ButtonBar,
}

impl ProfilesState {
    fn populate(&mut self, force_reload: bool) {
        let ini = unsafe { &mut *self.ini };
        if force_reload { ini.reload(); } else { ini.reload_if_changed(); }
        let prev = self.selected.and_then(|i| self.items.get(i)).map(|r| r.name.clone());
        self.items.clear();
        let uname = current_username();
        for sec in ini.section_names() {
            if sec.eq_ignore_ascii_case("app") || sec.eq_ignore_ascii_case("selftest") { continue; }
            let mode = ini.get_i32(&sec, "Mode", if sec.eq_ignore_ascii_case("default") { 0 } else { 1 });
            let display_name = if sec.eq_ignore_ascii_case(&self.current_profile) { format!("{} *", sec) } else { sec.clone() };
            self.items.push(ProfileItemRow {
                mode_label: if mode == 1 { t("虚拟机/远程", "VM / Remote") } else { t("本机子桌面", "Child Session") }.to_string(),
                host_label: if mode == 1 { ini.get_str(&sec, "RemoteHost", "") } else { "localhost".to_string() },
                user_label: if mode == 1 { ini.get_str(&sec, "RemoteUser", "") } else { uname.clone() },
                name: sec,
                display_name,
            });
        }
        self.selected = if self.items.is_empty() {
            None
        } else {
            prev.and_then(|pn| self.items.iter().position(|r| r.name.eq_ignore_ascii_case(&pn))).or(Some(0))
        };
        self.update_scroll_bounds();
        self.sync_button_states();
    }

    fn sync_button_states(&mut self) {
        let has_sel = self.selected.is_some();
        self.buttons.buttons[1].enabled = has_sel;
        self.buttons.buttons[2].enabled = has_sel;
        self.buttons.clear_disabled_state();
    }

    fn update_scroll_bounds(&mut self) {
        let view_h = (self.data_rect.bottom - self.data_rect.top).max(0);
        self.max_scroll = ((self.items.len() as i32) * ROW_H - view_h).max(0);
        self.scroll_y = self.scroll_y.clamp(0, self.max_scroll);
    }

    fn scrollbar_rects(&self) -> Option<(RECT, RECT)> {
        ScrollBarMetrics::compute(self.data_rect, (self.data_rect.bottom - self.data_rect.top).max(0), self.max_scroll, self.scroll_y)
    }

    fn col_bounds(&self) -> [i32; 5] {
        let left = self.list_rect.left;
        let right = self.list_rect.right - if self.max_scroll > 0 { 10 } else { 0 };
        let total = (right - left).max(200);
        let c1 = left + ((total * 24) / 100).max(95);
        let c2 = c1 + ((total * 23) / 100).max(95);
        let c3 = c2 + ((total * 31) / 100).max(110);
        [left, c1, c2, c3, right]
    }

    fn hit_test_row(&self, x: i32, y: i32) -> Option<usize> {
        let content_right = self.data_rect.right - if self.max_scroll > 0 { 10 } else { 0 };
        if x < self.data_rect.left || x >= content_right || y < self.data_rect.top || y >= self.data_rect.bottom { return None; }
        let rel = y - self.data_rect.top + self.scroll_y;
        let idx = (rel / ROW_H) as usize;
        (rel >= 0 && idx < self.items.len()).then_some(idx)
    }

    fn ensure_row_visible(&mut self, idx: usize) {
        let view_h = (self.data_rect.bottom - self.data_rect.top).max(ROW_H);
        let (top, bot) = ((idx as i32) * ROW_H, ((idx + 1) as i32) * ROW_H);
        if top < self.scroll_y { self.scroll_y = top; }
        else if bot > self.scroll_y + view_h { self.scroll_y = (bot - view_h).min(self.max_scroll); }
    }

    fn launch_selected(&mut self) {
        if let Some(item) = self.selected.and_then(|i| self.items.get(i)) {
            unsafe { *self.result_out = Some(item.name.clone()); *self.closed = true; }
        }
    }

    fn delete_selected(&mut self) {
        let Some(name) = self.selected.and_then(|i| self.items.get(i)).map(|r| r.name.clone()) else { return };
        if name.eq_ignore_ascii_case("default") || name.eq_ignore_ascii_case(&self.current_profile) {
            msg_box(self.hwnd, t("不能删除 default 或当前正在使用的预设。", "Cannot delete 'default' or active profile."), "PipDesktop", MB_OK | MB_ICONINFORMATION);
            return;
        }
        let ini = unsafe { &mut *self.ini };
        if ini.remove_section(&name) {
            ini.save(false);
            self.populate(false);
            unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0); }
        }
    }
}

impl DialogImpl for ProfilesState {
    const CLASS_NAME: &'static str = "PipProfilesDlgD2D";
    const CLASS_STYLE: u32 = CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS;
    const MIN_SIZE: Option<(i32, i32)> = Some((500, 320));
    const HANDLE_ENTER: bool = true;
    const FORWARD_NAV: bool = true;
    fn reg_once() -> &'static Once { static ONCE: Once = Once::new(); &ONCE }

    unsafe fn create(hwnd: HWND, param: *mut c_void) -> Self {
        let p = &*(param as *const ProfilesParams<'_>);
        let mut st = Self {
            hwnd, ini: p.ini, current_profile: p.current_profile.to_string(),
            closed: p.closed, result_out: p.result_out, chrome: DlgChrome::new(),
            card_rect: RECT::default(), list_rect: RECT::default(), data_rect: RECT::default(),
            items: Vec::new(), selected: None, hovered_row: None, scroll_y: 0, max_scroll: 0,
            dragging_scroll: false, drag_scroll_offset: 0,
            buttons: ButtonBar::new(vec![
                PillBtn::new(1, t("关闭", "Close"), PillVariant::Neutral),
                PillBtn::new(2, t("打开窗口", "Launch"), PillVariant::Accent),
                PillBtn::new(3, t("删除预设", "Delete"), PillVariant::Danger),
                PillBtn::new(4, t("刷新", "Refresh"), PillVariant::Neutral),
            ]),
        };
        st.populate(false);
        st.layout();
        st
    }

    fn buttons_mut(&mut self) -> &mut ButtonBar { &mut self.buttons }
    fn chrome_mut(&mut self) -> &mut DlgChrome { &mut self.chrome }
    fn initial_focus(&self, dlg: HWND) -> HWND { dlg }

    fn layout(&mut self) {
        let (cw, ch) = client_size(self.hwnd, 200, 160);
        self.card_rect = rc(14, 14, cw - 28, ch - 70);
        self.list_rect = rc(self.card_rect.left + 6, self.card_rect.top + 6, (self.card_rect.right - self.card_rect.left - 12).max(40), (self.card_rect.bottom - self.card_rect.top - 12).max(40));
        self.data_rect = rc(self.list_rect.left, self.list_rect.top + HEADER_H, self.list_rect.right - self.list_rect.left, (self.list_rect.bottom - self.list_rect.top - HEADER_H).max(0));
        self.update_scroll_bounds();
        self.buttons.layout_right(cw - 14, ch - 44, 30, 8, &[(64.0, 24.0), (88.0, 26.0), (80.0, 24.0), (64.0, 24.0)]);
    }

    unsafe fn paint(&mut self) {
        let (card, list, data, cols, sb) = (self.card_rect, self.list_rect, self.data_rect, self.col_bounds(), self.scrollbar_rects());
        let (items, selected, hovered_row, scroll_y, dragging, buttons) =
            (&self.items, self.selected, self.hovered_row, self.scroll_y, self.dragging_scroll, &self.buttons);

        self.chrome.paint(self.hwnd, |d, _, _, pal| {
            draw_card_d2d(d, card, pal.border, pal);
            d.fill_rounded_rect(list.left as f32, list.top as f32, (list.right - list.left) as f32, HEADER_H as f32, 7.0, pal.surface_alt);
            d.draw_line(list.left as f32, (list.top + HEADER_H) as f32 - 0.5, list.right as f32, (list.top + HEADER_H) as f32 - 0.5, pal.border, 1.0, false);
            for (ci, title) in [t("预设名", "Profile"), t("模式", "Mode"), t("目标地址", "Host"), t("用户名", "User")].iter().enumerate() {
                d.draw_text(title, TextStyle::UI_12_5_MED, (cols[ci] + 10) as f32, list.top as f32, (cols[ci + 1] - cols[ci] - 16) as f32, HEADER_H as f32, pal.text_muted, AlignH::Left, AlignV::Center);
            }
            let (dw, dh) = (data.right - data.left, data.bottom - data.top);
            if dw > 0 && dh > 0 {
                d.push_clip(data.left as f32, data.top as f32, dw as f32, dh as f32);
                if items.is_empty() {
                    d.draw_text(t("暂无预设", "No profiles"), TextStyle::UI_13, data.left as f32, data.top as f32, dw as f32, dh as f32, pal.text_muted, AlignH::Center, AlignV::Center);
                }
                let row_w = (cols[4] - cols[0] - 2) as f32;
                let sel_fill = if pal.dark { theme::lerp(pal.surface, pal.accent, 0.22) } else { pal.accent_soft };
                for (i, item) in items.iter().enumerate() {
                    let ry = data.top + (i as i32) * ROW_H - scroll_y;
                    if ry + ROW_H < data.top || ry > data.bottom { continue; }
                    let (is_sel, is_hov) = (selected == Some(i), hovered_row == Some(i));
                    if is_sel {
                        d.card((cols[0] + 1) as f32, (ry + 2) as f32, row_w, (ROW_H - 4) as f32, 7.0, sel_fill, Some(pal.accent));
                    } else if is_hov {
                        d.fill_rounded_rect((cols[0] + 1) as f32, (ry + 2) as f32, row_w, (ROW_H - 4) as f32, 7.0, pal.hover_wash());
                    } else {
                        d.draw_line((cols[0] + 8) as f32, (ry + ROW_H) as f32 - 0.5, (cols[4] - 8) as f32, (ry + ROW_H) as f32 - 0.5, pal.border, 1.0, false);
                    }
                    let cells = [item.display_name.as_str(), item.mode_label.as_str(), item.host_label.as_str(), item.user_label.as_str()];
                    for (ci, txt) in cells.iter().enumerate() {
                        let st = if ci == 0 && is_sel { TextStyle::UI_13_SEMI } else if ci == 2 { TextStyle::UI_12_TNUM } else { TextStyle::UI_13 };
                        let fg = if ci == 0 || is_sel { pal.text } else { pal.text_secondary };
                        d.draw_text(txt, st, (cols[ci] + 10) as f32, ry as f32, (cols[ci + 1] - cols[ci] - 16) as f32, ROW_H as f32, fg, AlignH::Left, AlignV::Center);
                    }
                }
                d.pop_clip();
            }
            if let Some((track, thumb)) = sb { ScrollBarMetrics::paint_d2d(d, track, thumb, pal.track, dragging); }
            buttons.paint_d2d(d);
        });
    }

    fn on_close(&mut self) { unsafe { *self.result_out = None; *self.closed = true; } }
    fn on_confirm(&mut self) { self.launch_selected(); }
    fn on_button(&mut self, id: u32) {
        match id {
            1 => self.on_close(),
            2 => self.launch_selected(),
            3 => self.delete_selected(),
            4 => { self.populate(true); unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0); } }
            _ => {}
        }
    }

    fn on_key_down(&mut self, vk: usize) -> bool {
        match vk {
            VK_UP | VK_DOWN if !self.items.is_empty() => {
                let next = if vk == VK_UP {
                    self.selected.map_or(0, |i| i.saturating_sub(1))
                } else {
                    self.selected.map_or(0, |i| (i + 1).min(self.items.len() - 1))
                };
                self.selected = Some(next);
                self.ensure_row_visible(next);
                self.sync_button_states();
                unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0); }
                true
            }
            VK_DELETE => { self.delete_selected(); true }
            _ => false,
        }
    }

    fn on_mouse_move(&mut self, hwnd: HWND, x: i32, y: i32) {
        if self.dragging_scroll {
            unsafe { ensure_mouse_leave(hwnd, &mut self.buttons.tracking); }
            if let Some((track, thumb)) = self.scrollbar_rects() {
                self.scroll_y = ScrollBarMetrics::drag_to_scroll(track, thumb, y, self.drag_scroll_offset, self.max_scroll);
                unsafe { InvalidateRect(hwnd, &self.data_rect, 0); }
            }
            return;
        }
        let hb = self.buttons.on_mouse_move(hwnd, x, y);
        let hr = if hb.is_none() { self.hit_test_row(x, y) } else { None };
        if self.hovered_row != hr {
            self.hovered_row = hr;
            unsafe { InvalidateRect(hwnd, &self.data_rect, 0); }
        }
        unsafe { set_hand_cursor(hb.is_some() || hr.is_some()); }
    }

    fn on_mouse_leave(&mut self, hwnd: HWND) {
        self.buttons.on_mouse_leave(hwnd);
        if self.hovered_row.take().is_some() { unsafe { InvalidateRect(hwnd, &self.data_rect, 0); } }
    }

    fn on_lbutton_down(&mut self, hwnd: HWND, x: i32, y: i32) {
        if let Some((track, thumb)) = self.scrollbar_rects() {
            if point_in_rect(thumb, x, y) {
                self.dragging_scroll = true;
                self.drag_scroll_offset = y - thumb.top;
                unsafe { SetCapture(hwnd); InvalidateRect(hwnd, &self.data_rect, 0); }
                return;
            } else if point_in_rect(track, x, y) {
                let page = ((self.data_rect.bottom - self.data_rect.top) / 2).max(ROW_H);
                self.scroll_y = if y < thumb.top { (self.scroll_y - page).max(0) } else { (self.scroll_y + page).min(self.max_scroll) };
                unsafe { InvalidateRect(hwnd, &self.data_rect, 0); }
                return;
            }
        }
        if self.buttons.on_lbutton_down(hwnd, x, y) { return; }
        if let Some(row) = self.hit_test_row(x, y) {
            self.selected = Some(row);
            self.sync_button_states();
            unsafe { SetFocus(hwnd); InvalidateRect(hwnd, std::ptr::null(), 0); }
        }
    }

    fn on_lbutton_dblclk(&mut self, x: i32, y: i32) {
        if let Some(row) = self.hit_test_row(x, y) {
            self.selected = Some(row);
            self.sync_button_states();
            self.launch_selected();
        }
    }

    fn on_lbutton_up(&mut self, hwnd: HWND, x: i32, y: i32) {
        if self.dragging_scroll {
            self.dragging_scroll = false;
            unsafe { ReleaseCapture(); InvalidateRect(hwnd, &self.data_rect, 0); }
            return;
        }
        if let Some(id) = self.buttons.on_lbutton_up(hwnd, x, y) { self.on_button(id); }
    }

    fn on_mouse_wheel(&mut self, delta: i32) {
        if self.max_scroll > 0 {
            let next = (self.scroll_y - delta * 36 / 120).clamp(0, self.max_scroll);
            if next != self.scroll_y { self.scroll_y = next; unsafe { InvalidateRect(self.hwnd, &self.data_rect, 0); } }
        }
    }
}

pub fn show_profiles_dialog(parent: HWND, hinst: HINSTANCE, icon: HICON, ini: &mut IniStore, current_profile: &str) -> Option<String> {
    let (mut closed, mut result) = (false, None);
    let closed_ptr: *mut bool = &mut closed;
    let params = ProfilesParams { ini, current_profile, closed: closed_ptr, result_out: &mut result };
    open_modal::<ProfilesState>(
        parent, hinst, icon, t("多开预设管理器 - PipDesktop", "Profile Manager - PipDesktop"),
        660, 430, 0, (&params as *const ProfilesParams<'_>) as *mut c_void, closed_ptr,
    );
    result
}

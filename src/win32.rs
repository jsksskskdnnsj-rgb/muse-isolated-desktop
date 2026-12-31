#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

pub type HWND = isize;
pub type HDC = isize;
pub type HINSTANCE = isize;
pub type HICON = isize;
pub type HCURSOR = isize;
pub type HBRUSH = isize;
pub type HFONT = isize;
pub type HGDIOBJ = isize;
pub type HMENU = isize;
pub type HMONITOR = isize;
pub type HMODULE = isize;
pub type HKEY = isize;
pub type SC_HANDLE = isize;
pub type HANDLE = isize;
pub type HRGN = isize;
pub type HRESULT = i32;
pub type BSTR = *mut u16;
pub type WndProc = unsafe extern "system" fn(HWND, u32, usize, isize) -> isize;

pub const CS_HREDRAW: u32 = 0x0002;
pub const CS_VREDRAW: u32 = 0x0001;
pub const CS_DBLCLKS: u32 = 0x0008;

pub const CW_USEDEFAULT: i32 = 0x80000000u32 as i32;

pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF0000;
pub const WS_POPUP: u32 = 0x80000000;
pub const WS_CHILD: u32 = 0x40000000;
pub const WS_VISIBLE: u32 = 0x10000000;
pub const WS_CLIPSIBLINGS: u32 = 0x04000000;
pub const WS_CLIPCHILDREN: u32 = 0x02000000;
pub const WS_CAPTION: u32 = 0x00C00000;
pub const WS_THICKFRAME: u32 = 0x00040000;
pub const WS_MINIMIZEBOX: u32 = 0x00020000;
pub const WS_MAXIMIZEBOX: u32 = 0x00010000;
pub const WS_SYSMENU: u32 = 0x00080000;
pub const WS_TABSTOP: u32 = 0x00010000;
pub const WS_BORDER: u32 = 0x00800000;
pub const WS_VSCROLL: u32 = 0x00200000;

pub const ES_AUTOHSCROLL: u32 = 0x0080;
pub const ES_MULTILINE: u32 = 0x0004;
pub const ES_READONLY: u32 = 0x0800;

pub const WS_EX_LAYERED: u32 = 0x00080000;
pub const WS_EX_TRANSPARENT: u32 = 0x00000020;
pub const WS_EX_TOPMOST: u32 = 0x00000008;
pub const WS_EX_APPWINDOW: u32 = 0x00040000;
pub const WS_EX_TOOLWINDOW: u32 = 0x00000080;
pub const WS_EX_NOACTIVATE: u32 = 0x08000000;

pub const LWA_ALPHA: u32 = 0x00000002;
pub const ULW_ALPHA: u32 = 0x00000002;
pub const AC_SRC_OVER: u8 = 0x00;
pub const AC_SRC_ALPHA: u8 = 0x01;

pub const GWLP_WNDPROC: i32 = -4;
pub const GWL_STYLE: i32 = -16;
pub const GWL_EXSTYLE: i32 = -20;
pub const GWLP_USERDATA: i32 = -21;

pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SWP_HIDEWINDOW: u32 = 0x0080;

pub const HWND_TOP: HWND = 0;
pub const HWND_BOTTOM: HWND = 1;
pub const HWND_MESSAGE: HWND = -3isize;
pub const HWND_TOPMOST: HWND = -1;
pub const HWND_NOTOPMOST: HWND = -2;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNORMAL: i32 = 1;
pub const SW_MAXIMIZE: i32 = 3;
pub const SW_SHOW: i32 = 5;
pub const SW_MINIMIZE: i32 = 6;
pub const SW_RESTORE: i32 = 9;
pub const SW_SHOWNOACTIVATE: i32 = 4;

pub const SIZE_MINIMIZED: usize = 1;

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const WM_SETFOCUS: u32 = 0x0007;
pub const WM_KILLFOCUS: u32 = 0x0008;
pub const WM_SETREDRAW: u32 = 0x000B;
pub const WM_SETTEXT: u32 = 0x000C;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SHOWWINDOW: u32 = 0x0018;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_SETFONT: u32 = 0x0030;
pub const WM_WINDOWPOSCHANGED: u32 = 0x0047;
pub const WM_SETICON: u32 = 0x0080;
pub const WM_NCCREATE: u32 = 0x0081;
pub const WM_NCDESTROY: u32 = 0x0082;
pub const WM_NCCALCSIZE: u32 = 0x0083;
pub const WM_NCHITTEST: u32 = 0x0084;
pub const WM_NCACTIVATE: u32 = 0x0086;
pub const WM_NCMOUSEMOVE: u32 = 0x00A0;
pub const WM_NCLBUTTONDOWN: u32 = 0x00A1;
pub const WM_NCLBUTTONUP: u32 = 0x00A2;
pub const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
pub const WM_NCRBUTTONDOWN: u32 = 0x00A4;
pub const WM_NCRBUTTONUP: u32 = 0x00A5;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_STYLECHANGING: u32 = 0x007C;
pub const WM_STYLECHANGED: u32 = 0x007D;
pub const WM_SYNCPAINT: u32 = 0x0088;
pub const WM_NCPAINT: u32 = 0x0085;
pub const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
pub const WM_NCUAHDRAWFRAME: u32 = 0x00AF;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_SYSCOMMAND: u32 = 0x0112;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_NCMOUSELEAVE: u32 = 0x02A2;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_THEMECHANGED: u32 = 0x031A;
pub const WM_DWMCOMPOSITIONCHANGED: u32 = 0x031E;
pub const WM_HOTKEY: u32 = 0x0312;
pub const WM_APP: u32 = 0x8000;
pub const WM_TRAYICON: u32 = WM_APP + 10;

pub const EM_SETCUEBANNER: u32 = 0x1501;
pub const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
pub const MA_NOACTIVATE: isize = 3;

pub const SC_MINIMIZE: usize = 0xF020;
pub const SC_MAXIMIZE: usize = 0xF030;
pub const SC_CLOSE: usize = 0xF060;
pub const SC_MOUSEMENU: usize = 0xF090;
pub const SC_KEYMENU: usize = 0xF100;
pub const SC_RESTORE: usize = 0xF120;

pub const HTCLIENT: isize = 1;
pub const HTCAPTION: isize = 2;
pub const HTMINBUTTON: isize = 8;
pub const HTMAXBUTTON: isize = 9;
pub const HTLEFT: isize = 10;
pub const HTRIGHT: isize = 11;
pub const HTTOP: isize = 12;
pub const HTTOPLEFT: isize = 13;
pub const HTTOPRIGHT: isize = 14;
pub const HTBOTTOM: isize = 15;
pub const HTBOTTOMLEFT: isize = 16;
pub const HTBOTTOMRIGHT: isize = 17;
pub const HTCLOSE: isize = 20;
pub const TME_LEAVE: u32 = 0x00000002;
pub const TME_NONCLIENT: u32 = 0x00000010;
pub const OPAQUE: i32 = 2;
pub const VK_TAB: usize = 0x09;
pub const VK_SHIFT: i32 = 0x10;
pub const VK_CONTROL: i32 = 0x11;
pub const VK_MENU: i32 = 0x12;
pub const VK_ESCAPE: usize = 0x1B;
pub const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
pub const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0008;
pub const VK_RETURN: usize = 0x0D;
pub const VK_UP: usize = 0x26;
pub const VK_DOWN: usize = 0x28;
pub const WA_INACTIVE: usize = 0;
pub const VK_P: u32 = 0x50;
pub const VK_M: u32 = 0x4D;
pub const VK_L: u32 = 0x4C;
pub const VK_G: u32 = 0x47;
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_NOREPEAT: u32 = 0x4000;

pub const IDC_ARROW: usize = 32512;
pub const IDC_IBEAM: usize = 32513;
pub const IDC_HAND: usize = 32649;

pub const MB_OK: u32 = 0x00000000;
pub const MB_YESNO: u32 = 0x00000004;
pub const MB_ICONERROR: u32 = 0x00000010;
pub const MB_ICONQUESTION: u32 = 0x00000020;
pub const MB_ICONWARNING: u32 = 0x00000030;
pub const MB_ICONINFORMATION: u32 = 0x00000040;
pub const IDYES: i32 = 6;

pub const DT_LEFT: u32 = 0x00000000;
pub const DT_CENTER: u32 = 0x00000001;
pub const DT_RIGHT: u32 = 0x00000002;
pub const DT_VCENTER: u32 = 0x00000004;
pub const DT_WORDBREAK: u32 = 0x00000010;
pub const DT_SINGLELINE: u32 = 0x00000020;
pub const DT_NOPREFIX: u32 = 0x00000800;
pub const DT_END_ELLIPSIS: u32 = 0x00008000;
pub const DT_CALCRECT: u32 = 0x00000400;

pub const TRANSPARENT: i32 = 1;
pub const SRCCOPY: u32 = 0x00CC0020;
pub const PW_RENDERFULLCONTENT: u32 = 0x00000002;
pub const BI_RGB: u32 = 0;
pub const DIB_RGB_COLORS: u32 = 0;

pub const DWMWA_NCRENDERING_POLICY: u32 = 2;
pub const DWMNCRP_DISABLED: i32 = 1;
pub const DWMNCRP_ENABLED: i32 = 2;
pub const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
pub const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
pub const DWMWA_BORDER_COLOR: u32 = 34;
pub const DWMWA_CAPTION_COLOR: u32 = 35;
pub const DWMWA_TEXT_COLOR: u32 = 36;
pub const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
pub const DWMWCP_ROUND: i32 = 2;
pub const DWMSBT_NONE: i32 = 1;

pub const WTS_CONNECT_STATE: u32 = 8;

pub const ES_CONTINUOUS: u32 = 0x80000000;
pub const ES_SYSTEM_REQUIRED: u32 = 0x00000001;

pub const HKEY_CURRENT_USER: HKEY = 0x80000001u32 as isize;
pub const HKEY_LOCAL_MACHINE: HKEY = 0x80000002u32 as isize;
pub const KEY_READ: u32 = 0x20019;
pub const KEY_WRITE: u32 = 0x20006;
pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;

pub const SC_MANAGER_CONNECT: u32 = 0x0001;
pub const SERVICE_QUERY_STATUS: u32 = 0x0004;
pub const SERVICE_START: u32 = 0x0010;
pub const SERVICE_STOPPED: u32 = 1;
pub const SERVICE_START_PENDING: u32 = 2;
pub const SERVICE_STOP_PENDING: u32 = 3;
pub const SERVICE_RUNNING: u32 = 4;

pub const TOKEN_QUERY: u32 = 0x0008;
pub const TOKEN_ELEVATION: u32 = 20;

pub const NIM_ADD: u32 = 0x00000000;
pub const NIM_MODIFY: u32 = 0x00000001;
pub const NIM_DELETE: u32 = 0x00000002;
pub const NIF_MESSAGE: u32 = 0x00000001;
pub const NIF_ICON: u32 = 0x00000002;
pub const NIF_TIP: u32 = 0x00000004;
pub const NIF_INFO: u32 = 0x0000_0010;
pub const NIIF_INFO: u32 = 0x0000_0001;

pub const TPM_LEFTALIGN: u32 = 0x0000;
pub const TPM_RETURNCMD: u32 = 0x0100;
pub const TPM_NONOTIFY: u32 = 0x0080;
pub const MF_STRING: u32 = 0x0000;
pub const MF_SEPARATOR: u32 = 0x0800;
pub const MF_CHECKED: u32 = 0x0008;
pub const MF_GRAYED: u32 = 0x0001;

pub const CF_UNICODETEXT: u32 = 13;
pub const GMEM_MOVEABLE: u32 = 0x0002;

pub const MONITOR_DEFAULTTONEAREST: u32 = 0x00000002;
pub const SM_CXSCREEN: i32 = 0;
pub const SM_CYSCREEN: i32 = 1;
pub const SM_CXFRAME: i32 = 32;
pub const SM_CYFRAME: i32 = 33;
pub const SM_CXPADDEDBORDER: i32 = 92;

pub const COINIT_APARTMENTTHREADED: u32 = 0x2;
pub const CLSCTX_INPROC_SERVER: u32 = 0x1;
pub const CLSCTX_ALL: u32 = 0x17;
pub const DISPATCH_METHOD: u16 = 0x1;
pub const DISPATCH_PROPERTYGET: u16 = 0x2;
pub const DISPATCH_PROPERTYPUT: u16 = 0x4;
pub const DISPID_PROPERTYPUT: i32 = -3;

pub const VT_EMPTY: u16 = 0;
pub const VT_I4: u16 = 3;
pub const VT_UI4: u16 = 19;
pub const VT_BSTR: u16 = 8;
pub const VT_DISPATCH: u16 = 9;
pub const VT_BOOL: u16 = 11;
pub const VT_I2: u16 = 2;

pub const DI_NORMAL: u32 = 0x0003;

#[repr(C)]
pub struct CREATESTRUCTW {
    pub lpCreateParams: *mut c_void,
    pub hInstance: HINSTANCE,
    pub hMenu: HMENU,
    pub hwndParent: HWND,
    pub cy: i32,
    pub cx: i32,
    pub y: i32,
    pub x: i32,
    pub style: i32,
    pub lpszName: *const u16,
    pub lpszClass: *const u16,
    pub dwExStyle: u32,
}

#[repr(C)]
#[allow(dead_code)]
pub struct IUnknownVtbl {
    pub query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    pub add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    pub release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT { pub x: i32, pub y: i32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SIZE { pub cx: i32, pub cy: i32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MARGINS { pub cxLeftWidth: i32, pub cxRightWidth: i32, pub cyTopHeight: i32, pub cyBottomHeight: i32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BLENDFUNCTION { pub BlendOp: u8, pub BlendFlags: u8, pub SourceConstantAlpha: u8, pub AlphaFormat: u8 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NCCALCSIZE_PARAMS { pub rgrc: [RECT; 3], pub lppos: *mut c_void }

#[repr(C)]
#[derive(Clone, Copy)]
pub struct OSVERSIONINFOW {
    pub dwOSVersionInfoSize: u32,
    pub dwMajorVersion: u32,
    pub dwMinorVersion: u32,
    pub dwBuildNumber: u32,
    pub dwPlatformId: u32,
    pub szCSDVersion: [u16; 128],
}

#[inline]
pub const fn rc(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: WndProc,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HICON,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MSG { pub hwnd: HWND, pub message: u32, pub wParam: usize, pub lParam: isize, pub time: u32, pub pt: POINT }

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PAINTSTRUCT { pub hdc: HDC, pub fErase: i32, pub rcPaint: RECT, pub fRestore: i32, pub fIncUpdate: i32, pub rgbReserved: [u8; 32] }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TRACKMOUSEEVENT { pub cbSize: u32, pub dwFlags: u32, pub hwndTrack: HWND, pub dwHoverTime: u32 }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MINMAXINFO { pub ptReserved: POINT, pub ptMaxSize: POINT, pub ptMaxPosition: POINT, pub ptMinTrackSize: POINT, pub ptMaxTrackSize: POINT }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MONITORINFO { pub cbSize: u32, pub rcMonitor: RECT, pub rcWork: RECT, pub dwFlags: u32 }

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GUID { pub data1: u32, pub data2: u16, pub data3: u16, pub data4: [u8; 8] }

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct VARIANT { pub vt: u16, pub wReserved1: u16, pub wReserved2: u16, pub wReserved3: u16, pub data1: u64, pub data2: u64 }

#[repr(C)]
pub struct DISPPARAMS { pub rgvarg: *mut VARIANT, pub rgdispidNamedArgs: *mut i32, pub cArgs: u32, pub cNamedArgs: u32 }

#[repr(C)]
pub struct EXCEPINFO {
    pub wCode: u16,
    pub wReserved: u16,
    pub bstrSource: BSTR,
    pub bstrDescription: BSTR,
    pub bstrHelpFile: BSTR,
    pub dwHelpContext: u32,
    pub pvReserved: *mut c_void,
    pub pfnDeferredFillIn: *mut c_void,
    pub scode: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HICON,
    pub szTip: [u16; 128],
    pub dwState: u32,
    pub dwStateMask: u32,
    pub szInfo: [u16; 256],
    pub uTimeoutOrVersion: u32,
    pub szInfoTitle: [u16; 64],
    pub dwInfoFlags: u32,
    pub guidItem: GUID,
    pub hBalloonIcon: HICON,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LOGFONTW {
    pub lfHeight: i32,
    pub lfWidth: i32,
    pub lfEscapement: i32,
    pub lfOrientation: i32,
    pub lfWeight: i32,
    pub lfItalic: u8,
    pub lfUnderline: u8,
    pub lfStrikeOut: u8,
    pub lfCharSet: u8,
    pub lfOutPrecision: u8,
    pub lfClipPrecision: u8,
    pub lfQuality: u8,
    pub lfPitchAndFamily: u8,
    pub lfFaceName: [u16; 32],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct BITMAPINFO { pub bmiHeader: BITMAPINFOHEADER, pub bmiColors: [u32; 1] }

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SERVICE_STATUS_PROCESS {
    pub dwServiceType: u32,
    pub dwCurrentState: u32,
    pub dwControlsAccepted: u32,
    pub dwWin32ExitCode: u32,
    pub dwServiceSpecificExitCode: u32,
    pub dwCheckPoint: u32,
    pub dwWaitHint: u32,
    pub dwProcessId: u32,
    pub dwServiceFlags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SHELLEXECUTEINFOW {
    pub cbSize: u32,
    pub fMask: u32,
    pub hwnd: HWND,
    pub lpVerb: *const u16,
    pub lpFile: *const u16,
    pub lpParameters: *const u16,
    pub lpDirectory: *const u16,
    pub nShow: i32,
    pub hInstApp: HINSTANCE,
    pub lpIDList: *mut c_void,
    pub lpClass: *const u16,
    pub hkeyClass: HKEY,
    pub dwHotKey: u32,
    pub hMonitorOrIcon: HANDLE,
    pub hProcess: HANDLE,
}

#[repr(C)]
pub struct STYLESTRUCT { pub styleOld: u32, pub styleNew: u32 }

#[repr(C)]
pub struct ICONINFO { pub fIcon: i32, pub xHotspot: u32, pub yHotspot: u32, pub hbmMask: HGDIOBJ, pub hbmColor: HGDIOBJ }

extern "system" {
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HMODULE;
    pub fn FindResourceW(hModule: HMODULE, lpName: *const u16, lpType: *const u16) -> HANDLE;
    pub fn LoadLibraryW(lpLibFileName: *const u16) -> HMODULE;
    pub fn FreeLibrary(hLibModule: HMODULE) -> i32;
    pub fn GetProcAddress(hModule: HMODULE, lpProcName: *const u8) -> *const c_void;
    pub fn CreateMutexW(lpMutexAttributes: *mut c_void, bInitialOwner: i32, lpName: *const u16) -> HANDLE;
    pub fn ReleaseMutex(hMutex: HANDLE) -> i32;
    pub fn GetLastError() -> u32;
    pub fn SetLastError(dwErrCode: u32);
    pub fn GetTickCount64() -> u64;
    pub fn Sleep(dwMilliseconds: u32);
    pub fn CloseHandle(hObject: HANDLE) -> i32;
    pub fn WaitForSingleObject(hHandle: HANDLE, dwMilliseconds: u32) -> u32;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn OpenProcessToken(ProcessHandle: HANDLE, DesiredAccess: u32, TokenHandle: *mut HANDLE) -> i32;
    pub fn GetTokenInformation(TokenHandle: HANDLE, TokenInformationClass: u32, TokenInformation: *mut c_void, TokenInformationLength: u32, ReturnLength: *mut u32) -> i32;
    pub fn SetThreadExecutionState(esFlags: u32) -> u32;
    pub fn GetUserDefaultUILanguage() -> u16;
    pub fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> HANDLE;
    pub fn GlobalLock(hMem: HANDLE) -> *mut c_void;
    pub fn GlobalUnlock(hMem: HANDLE) -> i32;
    pub fn GlobalFree(hMem: HANDLE) -> HANDLE;
    pub fn MoveFileExW(lpExistingFileName: *const u16, lpNewFileName: *const u16, dwFlags: u32) -> i32;
    pub fn GetKeyState(nVirtKey: i32) -> i16;

    pub fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        dwExStyle: u32, lpClassName: *const u16, lpWindowName: *const u16, dwStyle: u32,
        X: i32, Y: i32, nWidth: i32, nHeight: i32, hWndParent: HWND, hMenu: HMENU,
        hInstance: HINSTANCE, lpParam: *mut c_void,
    ) -> HWND;
    pub fn DestroyWindow(hWnd: HWND) -> i32;
    pub fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> i32;
    pub fn UpdateWindow(hWnd: HWND) -> i32;
    pub fn InvalidateRect(hWnd: HWND, lpRect: *const RECT, bErase: i32) -> i32;
    pub fn RedrawWindow(hWnd: HWND, lprcUpdate: *const RECT, hrgnUpdate: HRGN, flags: u32) -> i32;
    pub fn DefWindowProcW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    pub fn PeekMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32, wRemoveMsg: u32) -> i32;
    pub fn TranslateMessage(lpMsg: *const MSG) -> i32;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn PostMessageW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> i32;
    pub fn SendMessageW(hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn SetTimer(hWnd: HWND, nIDEvent: usize, uElapse: u32, lpTimerFunc: usize) -> usize;
    pub fn KillTimer(hWnd: HWND, uIDEvent: usize) -> i32;
    pub fn GetClientRect(hWnd: HWND, lpRect: *mut RECT) -> i32;
    pub fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> i32;
    pub fn SetWindowPos(hWnd: HWND, hWndInsertAfter: HWND, X: i32, Y: i32, cx: i32, cy: i32, uFlags: u32) -> i32;
    pub fn SetParent(hWndChild: HWND, hWndNewParent: HWND) -> HWND;
    pub fn MoveWindow(hWnd: HWND, X: i32, Y: i32, nWidth: i32, nHeight: i32, bRepaint: i32) -> i32;
    pub fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
    pub fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    pub fn SetLayeredWindowAttributes(hwnd: HWND, crKey: u32, bAlpha: u8, dwFlags: u32) -> i32;
    pub fn IsWindowVisible(hWnd: HWND) -> i32;
    pub fn IsWindow(hWnd: HWND) -> i32;
    pub fn IsIconic(hWnd: HWND) -> i32;
    pub fn IsZoomed(hWnd: HWND) -> i32;
    pub fn EnableWindow(hWnd: HWND, bEnable: i32) -> i32;
    pub fn IsWindowEnabled(hWnd: HWND) -> i32;
    pub fn SystemParametersInfoW(uiAction: u32, uiParam: u32, pvParam: *mut c_void, fWinIni: u32) -> i32;
    pub fn UpdateLayeredWindow(
        hWnd: HWND, hdcDst: HDC, pptDst: *const POINT, psize: *const SIZE,
        hdcSrc: HDC, pptSrc: *const POINT, crKey: u32, pblend: *const BLENDFUNCTION, dwFlags: u32,
    ) -> i32;
    pub fn SetForegroundWindow(hWnd: HWND) -> i32;
    pub fn GetParent(hWnd: HWND) -> HWND;
    pub fn GetForegroundWindow() -> HWND;
    pub fn SetFocus(hWnd: HWND) -> HWND;
    pub fn SetActiveWindow(hWnd: HWND) -> HWND;
    pub fn SetCapture(hWnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> i32;
    pub fn IsChild(hWndParent: HWND, hWnd: HWND) -> i32;
    pub fn CallWindowProcW(lpPrevWndFunc: usize, hWnd: HWND, Msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn EnumChildWindows(hWndParent: HWND, lpEnumFunc: unsafe extern "system" fn(HWND, isize) -> i32, lParam: isize) -> i32;
    pub fn SetWindowRgn(hWnd: HWND, hRgn: HRGN, bRedraw: i32) -> i32;
    pub fn CreateRoundRectRgn(x1: i32, y1: i32, x2: i32, y2: i32, w: i32, h: i32) -> HRGN;
    pub fn DrawIconEx(hdc: HDC, xLeft: i32, yTop: i32, hIcon: HICON, cxWidth: i32, cyWidth: i32, istepIfAniCur: u32, hbrFlickerFreeDraw: HBRUSH, diFlags: u32) -> i32;
    pub fn SaveDC(hdc: HDC) -> i32;
    pub fn RestoreDC(hdc: HDC, nSavedDC: i32) -> i32;
    pub fn IntersectClipRect(hdc: HDC, left: i32, top: i32, right: i32, bottom: i32) -> i32;
    pub fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> i32;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> i32;
    pub fn ScreenToClient(hWnd: HWND, lpPoint: *mut POINT) -> i32;
    pub fn ClientToScreen(hWnd: HWND, lpPoint: *mut POINT) -> i32;
    pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    pub fn SetCursor(hCursor: HCURSOR) -> HCURSOR;
    pub fn DestroyIcon(hIcon: HICON) -> i32;
    pub fn CreateIconIndirect(piconinfo: *const ICONINFO) -> HICON;
    pub fn MessageBoxW(hWnd: HWND, lpText: *const u16, lpCaption: *const u16, uType: u32) -> i32;
    pub fn RegisterHotKey(hWnd: HWND, id: i32, fsModifiers: u32, vk: u32) -> i32;
    pub fn UnregisterHotKey(hWnd: HWND, id: i32) -> i32;
    pub fn RegisterWindowMessageW(lpString: *const u16) -> u32;
    pub fn MonitorFromWindow(hwnd: HWND, dwFlags: u32) -> HMONITOR;
    pub fn MonitorFromPoint(pt: POINT, dwFlags: u32) -> HMONITOR;
    pub fn GetMonitorInfoW(hMonitor: HMONITOR, lpmi: *mut MONITORINFO) -> i32;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn SetProcessDPIAware() -> i32;
    pub fn SetWindowTextW(hWnd: HWND, lpString: *const u16) -> i32;
    pub fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: i32) -> i32;
    pub fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: i32) -> i32;
    pub fn GetWindowTextLengthW(hWnd: HWND) -> i32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn DestroyMenu(hMenu: HMENU) -> i32;
    pub fn AppendMenuW(hMenu: HMENU, uFlags: u32, uIDNewItem: usize, lpNewItem: *const u16) -> i32;
    pub fn TrackPopupMenuEx(hmenu: HMENU, fuFlags: u32, x: i32, y: i32, hwnd: HWND, lptpm: *mut c_void) -> i32;
    pub fn OpenClipboard(hWndNewOwner: HWND) -> i32;
    pub fn CloseClipboard() -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(uFormat: u32, hMem: HANDLE) -> HANDLE;
    pub fn PrintWindow(hwnd: HWND, hdcBlt: HDC, nFlags: u32) -> i32;

    pub fn BeginPaint(hWnd: HWND, lpPaint: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(hWnd: HWND, lpPaint: *const PAINTSTRUCT) -> i32;
    pub fn GetDC(hWnd: HWND) -> HDC;
    pub fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn DeleteDC(hdc: HDC) -> i32;
    pub fn CreateCompatibleBitmap(hdc: HDC, cx: i32, cy: i32) -> HGDIOBJ;
    pub fn CreateBitmap(nWidth: i32, nHeight: i32, nPlanes: u32, nBitCount: u32, lpBits: *const c_void) -> HGDIOBJ;
    pub fn CreateDIBSection(hdc: HDC, lpbmi: *const BITMAPINFO, usage: u32, ppvBits: *mut *mut c_void, hSection: HANDLE, offset: u32) -> HGDIOBJ;
    pub fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteObject(ho: HGDIOBJ) -> i32;
    pub fn BitBlt(hdc: HDC, x: i32, y: i32, cx: i32, cy: i32, hdcSrc: HDC, x1: i32, y1: i32, rop: u32) -> i32;
    pub fn AlphaBlend(hdcDest: HDC, xoriginDest: i32, yoriginDest: i32, wDest: i32, hDest: i32, hdcSrc: HDC, xoriginSrc: i32, yoriginSrc: i32, wSrc: i32, hSrc: i32, ftn: BLENDFUNCTION) -> i32;
    pub fn CreateSolidBrush(color: u32) -> HBRUSH;
    pub fn FillRect(hDC: HDC, lprc: *const RECT, hbr: HBRUSH) -> i32;
    pub fn CreateFontIndirectW(lplf: *const LOGFONTW) -> HFONT;
    pub fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    pub fn SetBkColor(hdc: HDC, color: u32) -> u32;
    pub fn SetTextColor(hdc: HDC, color: u32) -> u32;
    pub fn DrawTextW(hdc: HDC, lpchText: *const u16, cchText: i32, lprc: *mut RECT, format: u32) -> i32;

    pub fn RegOpenKeyExW(hKey: HKEY, lpSubKey: *const u16, ulOptions: u32, samDesired: u32, phkResult: *mut HKEY) -> i32;
    pub fn RegCreateKeyExW(hKey: HKEY, lpSubKey: *const u16, Reserved: u32, lpClass: *mut u16, dwOptions: u32, samDesired: u32, lpSecurityAttributes: *mut c_void, phkResult: *mut HKEY, lpdwDisposition: *mut u32) -> i32;
    pub fn RegQueryValueExW(hKey: HKEY, lpValueName: *const u16, lpReserved: *mut u32, lpType: *mut u32, lpData: *mut u8, lpcbData: *mut u32) -> i32;
    pub fn RegSetValueExW(hKey: HKEY, lpValueName: *const u16, Reserved: u32, dwType: u32, lpData: *const u8, cbData: u32) -> i32;
    pub fn RegDeleteValueW(hKey: HKEY, lpValueName: *const u16) -> i32;
    pub fn RegCloseKey(hKey: HKEY) -> i32;

    pub fn OpenSCManagerW(lpMachineName: *const u16, lpDatabaseName: *const u16, dwDesiredAccess: u32) -> SC_HANDLE;
    pub fn OpenServiceW(hSCManager: SC_HANDLE, lpServiceName: *const u16, dwDesiredAccess: u32) -> SC_HANDLE;
    pub fn QueryServiceStatusEx(hService: SC_HANDLE, InfoLevel: i32, lpBuffer: *mut u8, cbBufSize: u32, pcbBytesNeeded: *mut u32) -> i32;
    pub fn StartServiceW(hService: SC_HANDLE, dwNumServiceArgs: u32, lpServiceArgVectors: *const *const u16) -> i32;
    pub fn CloseServiceHandle(hSCObject: SC_HANDLE) -> i32;

    pub fn Shell_NotifyIconW(dwMessage: u32, lpData: *const NOTIFYICONDATAW) -> i32;
    pub fn ShellExecuteExW(pExecInfo: *mut SHELLEXECUTEINFOW) -> i32;

    pub fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> HRESULT;
    pub fn CoUninitialize();
    pub fn CoCreateInstance(rclsid: *const GUID, pUnkOuter: *mut c_void, dwClsContext: u32, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT;
    pub fn CLSIDFromString(lpsz: *const u16, pclsid: *mut GUID) -> HRESULT;
    pub fn SysAllocStringLen(strIn: *const u16, ui: u32) -> BSTR;
    pub fn SysFreeString(bstrString: BSTR);
    pub fn VariantClear(pvarg: *mut VARIANT) -> HRESULT;
}

unsafe fn load_proc(dll: &str, name_nul: &[u8]) -> usize {
    let mut hm = with_wide(dll, |w, _| GetModuleHandleW(w));
    if hm == 0 {
        hm = with_wide(dll, |w, _| LoadLibraryW(w));
    }
    if hm == 0 { return 0; }
    GetProcAddress(hm, name_nul.as_ptr()) as usize
}

macro_rules! dyn_api {
    ($dll:expr; $($fn_name:ident($($arg:ident : $aty:ty),*) -> $ret:ty => $fallback:expr;)+) => {
        $(pub unsafe fn $fn_name($($arg: $aty),*) -> $ret {
            static PTR: AtomicUsize = AtomicUsize::new(0);
            let mut addr = PTR.load(Ordering::Acquire);
            if addr == 0 {
                addr = load_proc($dll, concat!(stringify!($fn_name), "\0").as_bytes());
                if addr != 0 { PTR.store(addr, Ordering::Release); }
            }
            if addr == 0 { return $fallback; }
            let f: unsafe extern "system" fn($($aty),*) -> $ret = std::mem::transmute(addr);
            f($($arg),*)
        })+
    };
}

dyn_api!("user32.dll";
    GetDpiForWindow(hwnd: HWND) -> u32 => 96;
);
dyn_api!("dwmapi.dll";
    DwmSetWindowAttribute(hwnd: HWND, dwAttribute: u32, pvAttribute: *const c_void, cbAttribute: u32) -> HRESULT => -1;
    DwmExtendFrameIntoClientArea(hwnd: HWND, pMarInset: *const MARGINS) -> HRESULT => -1;
);
dyn_api!("uxtheme.dll";
    SetWindowTheme(hwnd: HWND, pszSubAppName: *const u16, pszSubIdList: *const u16) -> HRESULT => -1;
);

/// Permanently detaches `uxtheme.dll` Aero Basic non-client painting from a frameless HWND.
pub fn disable_window_theme(hwnd: HWND) {
    if hwnd == 0 { return; }
    thread_local! { static IN_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
    IN_CALL.with(|flag| {
        if flag.replace(true) { return; }
        static EMPTY: [u16; 1] = [0];
        unsafe { let _ = SetWindowTheme(hwnd, EMPTY.as_ptr(), EMPTY.as_ptr()); }
        flag.set(false);
    });
}
dyn_api!("ntdll.dll";
    RtlGetVersion(lpVersionInformation: *mut OSVERSIONINFOW) -> i32 => -1;
);
dyn_api!("d2d1.dll";
    D2D1CreateFactory(factoryType: u32, riid: *const GUID, pFactoryOptions: *const c_void, ppIFactory: *mut *mut c_void) -> HRESULT => -1;
);
dyn_api!("dwrite.dll";
    DWriteCreateFactory(factoryType: u32, iid: *const GUID, factory: *mut *mut c_void) -> HRESULT => -1;
);
dyn_api!("wtsapi32.dll";
    WTSEnableChildSessions(bEnable: i32) -> i32 => 0;
    WTSIsChildSessionsEnabled(pbEnabled: *mut i32) -> i32 => 0;
    WTSGetChildSessionId(pSessionId: *mut u32) -> i32 => 0;
    WTSLogoffSession(hServer: HANDLE, SessionId: u32, bWait: i32) -> i32 => 0;
    WTSQuerySessionInformationW(hServer: HANDLE, SessionId: u32, WTSInfoClass: u32, ppBuffer: *mut *mut c_void, pBytesReturned: *mut u32) -> i32 => 0;
    WTSFreeMemory(pMemory: *mut c_void) -> () => ();
);

pub fn to_wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// Stack-first UTF-16 null-terminated encoding: avoids heap allocation for strings < 127 UTF-16 units.
#[inline]
pub fn with_wide<R>(s: &str, f: impl FnOnce(*const u16, usize) -> R) -> R {
    let mut stack = [0u16; 128];
    let mut len = 0usize;
    let mut overflow = false;
    for unit in s.encode_utf16() {
        if len >= 127 {
            overflow = true;
            break;
        }
        stack[len] = unit;
        len += 1;
    }
    if !overflow {
        stack[len] = 0;
        f(stack.as_ptr(), len)
    } else {
        let mut heap: Vec<u16> = s.encode_utf16().collect();
        let hlen = heap.len();
        heap.push(0);
        f(heap.as_ptr(), hlen)
    }
}

/// Copies UTF-16 code units from `s` into `dst`, truncating safely with a trailing NUL.
pub fn write_wide_fixed<const N: usize>(dst: &mut [u16; N], s: &str) {
    if N == 0 { return; }
    let mut i = 0usize;
    for u in s.encode_utf16() {
        if i + 1 >= N { break; }
        dst[i] = u;
        i += 1;
    }
    dst[i] = 0;
}

#[inline]
pub fn unpack_point(lp: isize) -> (i32, i32) {
    ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32)
}

pub fn get_window_text(hwnd: HWND) -> String {
    if hwnd == 0 {
        return String::new();
    }
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

pub fn get_window_text_trimmed(hwnd: HWND) -> String {
    let s = get_window_text(hwnd);
    let trimmed = s.trim();
    if trimmed.len() == s.len() { s } else { trimmed.to_string() }
}

pub unsafe fn ensure_mouse_leave(hwnd: HWND, tracking: &mut bool) {
    if !*tracking {
        let mut tme = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        if TrackMouseEvent(&mut tme) != 0 {
            *tracking = true;
        }
    }
}

/// Sets arrow or hand cursor using cached system HCURSOR handles (avoids per-mousemove LoadCursorW).
pub unsafe fn set_hand_cursor(hand: bool) {
    static ARROW: AtomicIsize = AtomicIsize::new(0);
    static HAND: AtomicIsize = AtomicIsize::new(0);
    let slot = if hand { &HAND } else { &ARROW };
    let mut cur = slot.load(Ordering::Relaxed);
    if cur == 0 {
        cur = LoadCursorW(0, (if hand { IDC_HAND } else { IDC_ARROW }) as *const u16);
        if cur != 0 {
            slot.store(cur, Ordering::Relaxed);
        }
    }
    if cur != 0 {
        SetCursor(cur);
    }
}

pub unsafe fn from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

pub fn bstr_from_str(s: &str) -> BSTR {
    let units: Vec<u16> = s.encode_utf16().collect();
    unsafe { SysAllocStringLen(units.as_ptr(), units.len() as u32) }
}

pub fn set_dpi_awareness_per_monitor_v2() {
    unsafe {
        let addr = load_proc("user32.dll", b"SetProcessDpiAwarenessContext\0");
        if addr != 0 {
            let f: extern "system" fn(isize) -> i32 = std::mem::transmute(addr);
            if f(-4) != 0 { return; }
        }
        SetProcessDPIAware();
    }
}

pub fn copy_text_to_clipboard(text: &str) -> bool {
    with_wide(text, |wide_ptr, len| unsafe {
        if OpenClipboard(0) == 0 { return false; }
        EmptyClipboard();
        let count = len + 1;
        let hmem = GlobalAlloc(GMEM_MOVEABLE, count * 2);
        if hmem != 0 {
            let dst = GlobalLock(hmem) as *mut u16;
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(wide_ptr, dst, count);
                GlobalUnlock(hmem);
                if SetClipboardData(CF_UNICODETEXT, hmem) != 0 {
                    CloseClipboard();
                    return true;
                }
            }
            GlobalFree(hmem);
        }
        CloseClipboard();
        false
    })
}

pub fn current_username() -> String { std::env::var("USERNAME").unwrap_or_else(|_| String::from("User")) }
pub fn current_domain() -> String { std::env::var("USERDOMAIN").unwrap_or_else(|_| String::from(".")) }

pub fn current_exe_dir() -> std::path::PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| std::path::PathBuf::from("."))
}

pub fn msg_box(hwnd: HWND, text: &str, caption: &str, flags: u32) -> i32 {
    with_wide(text, |t, _| with_wide(caption, |c, _| unsafe { MessageBoxW(hwnd, t, c, flags) }))
}

pub fn set_edit_cue_banner(hwnd: HWND, text: &str) {
    if hwnd == 0 { return; }
    with_wide(text, |ptr, _| unsafe {
        SendMessageW(hwnd, EM_SETCUEBANNER, 1, ptr as isize);
    });
}

pub fn is_client_animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut enabled as *mut i32 as *mut c_void, 0) };
    ok == 0 || enabled != 0
}

pub fn windows_build_number() -> u32 {
    let mut info: OSVERSIONINFOW = unsafe { std::mem::zeroed() };
    info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
    if unsafe { RtlGetVersion(&mut info) } == 0 { info.dwBuildNumber } else { 0 }
}

pub fn monitor_info_from_window(hwnd: HWND) -> Option<MONITORINFO> {
    let hm = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if hm == 0 { return None; }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    (unsafe { GetMonitorInfoW(hm, &mut mi) } != 0).then_some(mi)
}

pub fn monitor_info_from_point(pt: POINT) -> Option<MONITORINFO> {
    let hm = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    if hm == 0 { return None; }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    (unsafe { GetMonitorInfoW(hm, &mut mi) } != 0).then_some(mi)
}

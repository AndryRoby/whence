// Win32 pre kartu Stiahnutých: okná, GDI, DWM, DPI, sledovanie priečinka a priečinok Stiahnuté.
// Deklarácie bez cudzích crates. Rozloženie štruktúr pre x64.
#![allow(non_snake_case, non_camel_case_types, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type HANDLE = isize;
pub type HWND = isize;
pub type HDC = isize;
pub type HBITMAP = isize;
pub type HGDIOBJ = isize;
pub type HFONT = isize;
pub type HMENU = isize;
pub type HMONITOR = isize;
pub type HINSTANCE = isize;
pub type BOOL = i32;
pub type WPARAM = usize;
pub type LPARAM = isize;
pub type LRESULT = isize;
pub type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: isize,
    pub hCursor: isize,
    pub hbrBackground: isize,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: isize,
}

#[repr(C)]
#[derive(Default)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: WPARAM,
    pub lParam: LPARAM,
    pub time: u32,
    pub pt: POINT,
    pub lPrivate: u32,
}

#[repr(C)]
pub struct PAINTSTRUCT {
    pub hdc: HDC,
    pub fErase: BOOL,
    pub rcPaint: RECT,
    pub fRestore: BOOL,
    pub fIncUpdate: BOOL,
    pub rgbReserved: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub cbSize: u32,
    pub dwFlags: u32,
    pub hwndTrack: HWND,
    pub dwHoverTime: u32,
}

#[repr(C)]
#[derive(Default)]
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
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [u32; 1],
}

#[repr(C)]
pub struct OVERLAPPED {
    pub Internal: usize,
    pub InternalHigh: usize,
    pub Offset: u32,
    pub OffsetHigh: u32,
    pub hEvent: HANDLE,
}

#[repr(C)]
pub struct GUID {
    pub d1: u32,
    pub d2: u16,
    pub d3: u16,
    pub d4: [u8; 8],
}

/// FOLDERID_Downloads {374DE290-123F-4565-9164-39C4925E467B}
pub const FOLDERID_DOWNLOADS: GUID = GUID { d1: 0x374D_E290, d2: 0x123F, d3: 0x4565, d4: [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B] };

pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_EX_TOPMOST: u32 = 0x8;
pub const WS_EX_TOOLWINDOW: u32 = 0x80;
pub const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
pub const HWND_MESSAGE: HWND = -3;
pub const HWND_TOPMOST: HWND = -1;
pub const SW_SHOWNOACTIVATE: i32 = 4;
pub const SWP_NOACTIVATE: u32 = 0x10;
pub const SWP_NOZORDER: u32 = 0x4;
pub const SWP_SHOWWINDOW: u32 = 0x40;
pub const CS_HREDRAW: u32 = 0x2;
pub const CS_VREDRAW: u32 = 0x1;
pub const GWLP_USERDATA: i32 = -21;
pub const IDC_ARROW: usize = 32512;

pub const WM_CREATE: u32 = 0x0001;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_MOUSEACTIVATE: u32 = 0x0021;
pub const WM_DISPLAYCHANGE: u32 = 0x007E;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_APP: u32 = 0x8000;
pub const MA_NOACTIVATE: LRESULT = 3;
pub const TME_LEAVE: u32 = 0x2;

pub const SPI_GETWORKAREA: u32 = 0x0030;
pub const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
pub const MDT_EFFECTIVE_DPI: u32 = 0;

pub const DIB_RGB_COLORS: u32 = 0;
pub const BI_RGB: u32 = 0;
pub const SRCCOPY: u32 = 0x00CC_0020;
pub const TRANSPARENT: i32 = 1;
pub const DEFAULT_CHARSET: u32 = 1;
pub const OUT_TT_PRECIS: u32 = 4;
pub const CLIP_DEFAULT_PRECIS: u32 = 0;
pub const CLEARTYPE_QUALITY: u32 = 5;
pub const ANTIALIASED_QUALITY: u32 = 4;
pub const DEFAULT_PITCH: u32 = 0;
pub const DT_LEFT: u32 = 0x0;
pub const DT_CENTER: u32 = 0x1;
pub const DT_VCENTER: u32 = 0x4;
pub const DT_WORDBREAK: u32 = 0x10;
pub const DT_SINGLELINE: u32 = 0x20;
pub const DT_CALCRECT: u32 = 0x400;
pub const DT_NOPREFIX: u32 = 0x800;
pub const DT_EDITCONTROL: u32 = 0x2000;
pub const DT_PATH_ELLIPSIS: u32 = 0x4000;
pub const DT_END_ELLIPSIS: u32 = 0x8000;

pub const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
pub const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
pub const DWMWA_BORDER_COLOR: u32 = 34;
pub const DWMWCP_ROUND: u32 = 2;

pub const MF_STRING: u32 = 0;
pub const TPM_RETURNCMD: u32 = 0x100;
pub const TPM_RIGHTBUTTON: u32 = 0x2;
pub const MB_OK: u32 = 0;
pub const MB_ICONINFORMATION: u32 = 0x40;

pub const GENERIC_READ: u32 = 0x8000_0000;
pub const FILE_LIST_DIRECTORY: u32 = 0x1;
pub const FILE_SHARE_READ: u32 = 0x1;
pub const FILE_SHARE_WRITE: u32 = 0x2;
pub const FILE_SHARE_DELETE: u32 = 0x4;
pub const OPEN_EXISTING: u32 = 3;
pub const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
pub const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
pub const INVALID_HANDLE_VALUE: HANDLE = -1;
pub const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 0x1;
pub const FILE_NOTIFY_CHANGE_SIZE: u32 = 0x8;
pub const FILE_NOTIFY_CHANGE_LAST_WRITE: u32 = 0x10;
pub const FILE_ACTION_ADDED: u32 = 1;
pub const FILE_ACTION_REMOVED: u32 = 2;
pub const FILE_ACTION_MODIFIED: u32 = 3;
pub const FILE_ACTION_RENAMED_OLD_NAME: u32 = 4;
pub const FILE_ACTION_RENAMED_NEW_NAME: u32 = 5;
pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_TIMEOUT: u32 = 258;
const KF_FLAG_DONT_VERIFY: u32 = 0x4000;
pub const SMTO_ABORTIFHUNG: u32 = 2;
pub const INFINITE: u32 = 0xFFFF_FFFF;
pub const ERROR_ALREADY_EXISTS: u32 = 183;
pub const ERROR_IO_PENDING: u32 = 997;
pub const ERROR_NOTIFY_ENUM_DIR: u32 = 1022;

pub const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
pub const RRF_RT_REG_DWORD: u32 = 0x10;

#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(c: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex: u32, cls: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: HWND, menu: HMENU, inst: HINSTANCE, param: *mut c_void) -> HWND;
    pub fn DefWindowProcW(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn DestroyWindow(h: HWND) -> BOOL;
    pub fn ShowWindow(h: HWND, c: i32) -> BOOL;
    pub fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, w: i32, hh: i32, f: u32) -> BOOL;
    pub fn GetMessageW(m: *mut MSG, h: HWND, a: u32, b: u32) -> BOOL;
    pub fn TranslateMessage(m: *const MSG) -> BOOL;
    pub fn DispatchMessageW(m: *const MSG) -> LRESULT;
    pub fn PostMessageW(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> BOOL;
    pub fn PostQuitMessage(c: i32);
    pub fn BeginPaint(h: HWND, p: *mut PAINTSTRUCT) -> HDC;
    pub fn EndPaint(h: HWND, p: *const PAINTSTRUCT) -> BOOL;
    pub fn InvalidateRect(h: HWND, r: *const RECT, e: BOOL) -> BOOL;
    pub fn GetClientRect(h: HWND, r: *mut RECT) -> BOOL;
    pub fn SetTimer(h: HWND, id: usize, ms: u32, f: *const c_void) -> usize;
    pub fn KillTimer(h: HWND, id: usize) -> BOOL;
    pub fn TrackMouseEvent(t: *mut TRACKMOUSEEVENT) -> BOOL;
    pub fn SystemParametersInfoW(a: u32, b: u32, c: *mut c_void, d: u32) -> BOOL;
    pub fn MonitorFromPoint(p: POINT, f: u32) -> HMONITOR;
    pub fn GetMonitorInfoW(m: HMONITOR, i: *mut MONITORINFO) -> BOOL;
    pub fn LoadCursorW(i: HINSTANCE, c: usize) -> isize;
    pub fn SetWindowLongPtrW(h: HWND, i: i32, v: isize) -> isize;
    pub fn GetWindowLongPtrW(h: HWND, i: i32) -> isize;
    pub fn GetDC(h: HWND) -> HDC;
    pub fn ReleaseDC(h: HWND, dc: HDC) -> i32;
    pub fn DrawTextW(dc: HDC, t: *const u16, n: i32, r: *mut RECT, f: u32) -> i32;
    pub fn MessageBoxW(h: HWND, t: *const u16, c: *const u16, f: u32) -> i32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(m: HMENU, f: u32, id: usize, t: *const u16) -> BOOL;
    pub fn TrackPopupMenu(m: HMENU, f: u32, x: i32, y: i32, r: i32, h: HWND, rc: *const RECT) -> BOOL;
    pub fn DestroyMenu(m: HMENU) -> BOOL;
    pub fn SetForegroundWindow(h: HWND) -> BOOL;
    pub fn ClientToScreen(h: HWND, p: *mut POINT) -> BOOL;
    pub fn IsWindow(h: HWND) -> BOOL;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(dc: HDC) -> HDC;
    pub fn CreateDIBSection(dc: HDC, bi: *const BITMAPINFO, u: u32, bity: *mut *mut c_void, s: isize, o: u32) -> HBITMAP;
    pub fn SelectObject(dc: HDC, o: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteDC(dc: HDC) -> BOOL;
    pub fn DeleteObject(o: HGDIOBJ) -> BOOL;
    pub fn SetBkMode(dc: HDC, m: i32) -> i32;
    pub fn SetTextColor(dc: HDC, c: u32) -> u32;
    pub fn CreateFontW(h: i32, w: i32, esc: i32, ori: i32, vaha: i32, it: u32, pod: u32, pre: u32, cs: u32, op: u32, cp: u32, q: u32, pf: u32, meno: *const u16) -> HFONT;
    pub fn GdiFlush() -> BOOL;
    pub fn BitBlt(d: HDC, x: i32, y: i32, w: i32, h: i32, s: HDC, sx: i32, sy: i32, rop: u32) -> BOOL;
    pub fn GetTextExtentPoint32W(dc: HDC, t: *const u16, n: i32, s: *mut SIZE) -> BOOL;
    pub fn GetTextFaceW(dc: HDC, n: i32, meno: *mut u16) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(h: HWND, attr: u32, v: *const c_void, n: u32) -> i32;
    pub fn DwmExtendFrameIntoClientArea(h: HWND, okraje: *const MARGINS) -> i32;
}

/// Okraje pre DwmExtendFrameIntoClientArea (-1 = celé okno).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct MARGINS {
    pub cxLeftWidth: i32,
    pub cxRightWidth: i32,
    pub cyTopHeight: i32,
    pub cyBottomHeight: i32,
}

/// DWMWA_SYSTEMBACKDROP_TYPE: 1 žiadne, 2 Mica (DWMSBT_MAINWINDOW).
pub const DWMSBT_NONE: u32 = 1;
/// Predvolená farba pre DWMWA_CAPTION_COLOR a DWMWA_BORDER_COLOR.
pub const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
pub const DWMSBT_MAINWINDOW: u32 = 2;

#[link(name = "shcore")]
extern "system" {
    pub fn GetDpiForMonitor(m: HMONITOR, t: u32, x: *mut u32, y: *mut u32) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    pub fn SHGetKnownFolderPath(id: *const GUID, f: u32, t: HANDLE, out: *mut *mut u16) -> i32;
}

#[link(name = "ole32")]
extern "system" {
    pub fn CoTaskMemFree(p: *mut c_void);
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegGetValueW(k: isize, sub: *const u16, val: *const u16, f: u32, typ: *mut u32, data: *mut c_void, n: *mut u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(n: *const u16) -> HINSTANCE;
    pub fn CreateMutexW(a: *const c_void, vlastni: BOOL, meno: *const u16) -> HANDLE;
    pub fn GetLastError() -> u32;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn CreateFileW(n: *const u16, a: u32, s: u32, sa: *const c_void, d: u32, f: u32, t: HANDLE) -> HANDLE;
    pub fn ReadDirectoryChangesW(h: HANDLE, buf: *mut c_void, n: u32, strom: BOOL, filter: u32, vrat: *mut u32, ov: *mut OVERLAPPED, f: *const c_void) -> BOOL;
    pub fn CreateEventW(a: *const c_void, manual: BOOL, init: BOOL, n: *const u16) -> HANDLE;
    pub fn SetEvent(h: HANDLE) -> BOOL;
    pub fn WaitForMultipleObjects(n: u32, h: *const HANDLE, vsetky: BOOL, ms: u32) -> u32;
    pub fn GetOverlappedResult(h: HANDLE, ov: *mut OVERLAPPED, n: *mut u32, cakaj: BOOL) -> BOOL;
    pub fn CancelIoEx(h: HANDLE, ov: *mut OVERLAPPED) -> BOOL;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn SetProcessWorkingSetSize(p: HANDLE, min: usize, max: usize) -> BOOL;
}

// --- Okno rozboru a nastavení -------------------------------------------------------------------

pub const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
pub const WS_VSCROLL: u32 = 0x0020_0000;
pub const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
pub const SW_SHOW: i32 = 5;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_SETICON: u32 = 0x0080;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_RETURN: usize = 0x0D;
pub const VK_TAB: usize = 0x09;
pub const VK_SHIFT: i32 = 0x10;
pub const VK_SPACE: usize = 0x20;
pub const WM_ACTIVATE: u32 = 0x0006;
pub const SW_RESTORE: i32 = 9;
pub const ICON_SMALL: usize = 0;
pub const ICON_BIG: usize = 1;
pub const IDC_HAND: usize = 32649;
pub const CF_UNICODETEXT: u32 = 13;
pub const GMEM_MOVEABLE: u32 = 0x0002;
pub const DWMWA_CAPTION_COLOR: u32 = 35;
pub const DWMWA_TEXT_COLOR: u32 = 36;
pub const KEY_READ: u32 = 0x2_0019;
pub const KEY_WRITE: u32 = 0x2_0006;
pub const REG_SZ: u32 = 1;
pub const RRF_RT_REG_SZ: u32 = 0x2;
pub const ERROR_FILE_NOT_FOUND: i32 = 2;
pub const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct MINMAXINFO {
    pub ptReserved: POINT,
    pub ptMaxSize: POINT,
    pub ptMaxPosition: POINT,
    pub ptMinTrackSize: POINT,
    pub ptMaxTrackSize: POINT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FILETIME {
    pub lo: u32,
    pub hi: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SYSTEMTIME {
    pub rok: u16,
    pub mesiac: u16,
    pub den_tyzdna: u16,
    pub den: u16,
    pub hodina: u16,
    pub minuta: u16,
    pub sekunda: u16,
    pub ms: u16,
}

#[link(name = "user32")]
extern "system" {
    pub fn FindWindowW(cls: *const u16, name: *const u16) -> HWND;
    pub fn GetDpiForWindow(h: HWND) -> u32;
    pub fn AdjustWindowRectExForDpi(r: *mut RECT, styl: u32, menu: BOOL, ex: u32, dpi: u32) -> BOOL;
    pub fn OpenClipboard(h: HWND) -> BOOL;
    pub fn EmptyClipboard() -> BOOL;
    pub fn SetClipboardData(f: u32, h: HANDLE) -> HANDLE;
    pub fn CloseClipboard() -> BOOL;
    pub fn SendMessageW(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT;
    pub fn CreateIconFromResourceEx(b: *const u8, n: u32, ikona: BOOL, ver: u32, cx: i32, cy: i32, f: u32) -> isize;
    pub fn GetWindowRect(h: HWND, r: *mut RECT) -> BOOL;
    pub fn MonitorFromWindow(h: HWND, f: u32) -> HMONITOR;
    pub fn SetCursor(c: isize) -> isize;
    pub fn ScreenToClient(h: HWND, p: *mut POINT) -> BOOL;
    pub fn GetCursorPos(p: *mut POINT) -> BOOL;
    pub fn GetKeyState(k: i32) -> i16;
    pub fn IsIconic(h: HWND) -> BOOL;
    pub fn IsZoomed(h: HWND) -> BOOL;
    pub fn SendMessageTimeoutW(h: HWND, m: u32, w: WPARAM, l: LPARAM, volby: u32, ms: u32, vysledok: *mut usize) -> LRESULT;
}

/// OPENFILENAMEW (commdlg.h).
#[repr(C)]
struct VyberSuboru {
    velkost: u32,
    okno: HWND,
    inst: HINSTANCE,
    filter: *const u16,
    vlastny_filter: *mut u16,
    max_vlastny: u32,
    index_filtra: u32,
    subor: *mut u16,
    max_subor: u32,
    titul_suboru: *mut u16,
    max_titul: u32,
    priecinok: *const u16,
    titul: *const u16,
    volby: u32,
    pozicia_mena: u16,
    pozicia_pripony: u16,
    pripona: *const u16,
    data: LPARAM,
    hak: *const c_void,
    sablona: *const u16,
    rezerva: *mut c_void,
    rezerva2: u32,
    volby_ex: u32,
}

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(o: *mut VyberSuboru) -> BOOL;
}

/// Systémový dialóg na výber jedného existujúceho súboru; začína v Stiahnutých. None: zrušené.
pub fn vyber_subor(h: HWND, titul: &str) -> Option<String> {
    let mut buf = vec![0u16; 32 * 1024];
    let titul = ws(titul);
    let priecinok = priecinok_stiahnute().map(|p| ws(&p.display().to_string()));
    // OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OFN_NOCHANGEDIR, OFN_HIDEREADONLY, OFN_DONTADDTORECENT
    const VOLBY: u32 = 0x8_0000 | 0x1000 | 0x800 | 0x8 | 0x4 | 0x200_0000;
    let mut o = VyberSuboru {
        velkost: std::mem::size_of::<VyberSuboru>() as u32,
        okno: h,
        inst: 0,
        filter: std::ptr::null(),
        vlastny_filter: std::ptr::null_mut(),
        max_vlastny: 0,
        index_filtra: 0,
        subor: buf.as_mut_ptr(),
        max_subor: buf.len() as u32,
        titul_suboru: std::ptr::null_mut(),
        max_titul: 0,
        priecinok: priecinok.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
        titul: titul.as_ptr(),
        volby: VOLBY,
        pozicia_mena: 0,
        pozicia_pripony: 0,
        pripona: std::ptr::null(),
        data: 0,
        hak: std::ptr::null(),
        sablona: std::ptr::null(),
        rezerva: std::ptr::null_mut(),
        rezerva2: 0,
        volby_ex: 0,
    };
    if unsafe { GetOpenFileNameW(&mut o) } == 0 {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GlobalAlloc(f: u32, n: usize) -> HANDLE;
    pub fn GlobalLock(h: HANDLE) -> *mut c_void;
    pub fn GlobalUnlock(h: HANDLE) -> BOOL;
    pub fn GlobalFree(h: HANDLE) -> HANDLE;
    pub fn GetUserDefaultUILanguage() -> u16;
    pub fn FileTimeToSystemTime(f: *const FILETIME, s: *mut SYSTEMTIME) -> BOOL;
    pub fn SystemTimeToTzSpecificLocalTime(tz: *const c_void, u: *const SYSTEMTIME, l: *mut SYSTEMTIME) -> BOOL;
}

#[link(name = "advapi32")]
extern "system" {
    pub fn RegCreateKeyExW(k: isize, sub: *const u16, r: u32, cls: *const u16, o: u32, sam: u32, sa: *const c_void, out: *mut isize, disp: *mut u32) -> i32;
    pub fn RegSetValueExW(k: isize, meno: *const u16, r: u32, typ: u32, data: *const u8, n: u32) -> i32;
    pub fn RegDeleteTreeW(k: isize, sub: *const u16) -> i32;
    pub fn RegOpenKeyExW(k: isize, sub: *const u16, o: u32, sam: u32, out: *mut isize) -> i32;
    pub fn RegCloseKey(k: isize) -> i32;
}

/// Text do schránky ako CF_UNICODETEXT. Vráti false, keď schránka nie je dostupná.
pub fn do_schranky(h: HWND, text: &str) -> bool {
    let t: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if OpenClipboard(h) == 0 {
            return false;
        }
        EmptyClipboard();
        let g = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2);
        let mut ok = false;
        if g != 0 {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
                GlobalUnlock(g);
                // po úspechu patrí pamäť schránke, inak ju treba uvoľniť
                ok = SetClipboardData(CF_UNICODETEXT, g) != 0;
            }
            if !ok {
                GlobalFree(g);
            }
        }
        CloseClipboard();
        ok
    }
}

/// Miestny čas z času súboru („13. 12. 2026 o 10:41“ potrebuje deň, mesiac, rok, hodinu a minútu).
pub fn miestny_cas(t: std::time::SystemTime) -> Option<SYSTEMTIME> {
    // FILETIME = stovky ns od 1. 1. 1601
    let d = t.duration_since(std::time::UNIX_EPOCH).ok()?;
    let ft = d.as_secs() * 10_000_000 + (d.subsec_nanos() / 100) as u64 + 116_444_736_000_000_000;
    let f = FILETIME { lo: ft as u32, hi: (ft >> 32) as u32 };
    let mut u = SYSTEMTIME::default();
    let mut l = SYSTEMTIME::default();
    unsafe {
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut l) == 0 {
            return None;
        }
    }
    Some(l)
}

/// Text ako nulou ukončený UTF-16.
pub fn ws(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn loword(l: isize) -> i32 {
    (l & 0xFFFF) as u16 as i16 as i32
}

pub fn hiword(l: isize) -> i32 {
    ((l >> 16) & 0xFFFF) as u16 as i16 as i32
}

/// Svetlá téma appiek podľa Windows (HKCU\...\Personalize\AppsUseLightTheme); chýbajúca hodnota = svetlá.
pub fn svetla_tema() -> bool {
    let mut v: u32 = 1;
    let mut n: u32 = 4;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            ws(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            ws("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut v as *mut u32 as *mut c_void,
            &mut n,
        )
    };
    r != 0 || v != 0
}

/// Priečinok Stiahnuté (FOLDERID_Downloads, aj keď ho používateľ presunul).
/// KF_FLAG_DONT_VERIFY: cestu vráti aj vtedy, keď priečinok práve nie je (odpojený disk).
pub fn priecinok_stiahnute() -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut p: *mut u16 = std::ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_DOWNLOADS, KF_FLAG_DONT_VERIFY, 0, &mut p) };
    if hr < 0 || p.is_null() {
        if !p.is_null() {
            unsafe { CoTaskMemFree(p as *mut c_void) };
        }
        return None;
    }
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    let s = std::ffi::OsString::from_wide(unsafe { std::slice::from_raw_parts(p, n) });
    unsafe { CoTaskMemFree(p as *mut c_void) };
    Some(std::path::PathBuf::from(s))
}

/// Pracovná plocha hlavného monitora (bez lišty) a jeho DPI.
pub fn pracovna_plocha() -> (RECT, u32) {
    unsafe {
        let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut prac = RECT::default();
        if m == 0 || GetMonitorInfoW(m, &mut mi) == 0 {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut prac as *mut RECT as *mut c_void, 0);
        } else {
            prac = mi.rcWork;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        if m == 0 || GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
            dx = 96;
        }
        (prac, dx.clamp(48, 960))
    }
}

/// Uvoľní pracovnú množinu procesu (v pokoji sa stránky vrátia systému, pri ďalšej karte sa načítajú znova).
pub fn uvolni_pamat() {
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn velkosti_struktur_x64() {
        assert_eq!(std::mem::size_of::<WNDCLASSEXW>(), 80);
        assert_eq!(std::mem::size_of::<MSG>(), 48);
        assert_eq!(std::mem::size_of::<PAINTSTRUCT>(), 72);
        assert_eq!(std::mem::size_of::<MONITORINFO>(), 40);
        assert_eq!(std::mem::size_of::<TRACKMOUSEEVENT>(), 24);
        assert_eq!(std::mem::size_of::<OVERLAPPED>(), 32);
        assert_eq!(std::mem::size_of::<BITMAPINFOHEADER>(), 40);
        assert_eq!(std::mem::size_of::<MINMAXINFO>(), 40);
        assert_eq!(std::mem::size_of::<SYSTEMTIME>(), 16);
        assert_eq!(std::mem::size_of::<FILETIME>(), 8);
    }

    #[test]
    fn miestny_cas_z_casu_suboru() {
        // 14. 12. 2026 12:00 UTC: v strednej Európe 13:00, inde aspoň ten istý alebo susedný deň
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_797_249_600);
        let c = miestny_cas(t).unwrap();
        assert_eq!((c.rok, c.mesiac), (2026, 12));
        assert!((13..=15).contains(&c.den), "{c:?}");
    }

    #[test]
    fn slova_z_lparam() {
        let l: isize = ((-5i32 as u16 as isize) << 16) | 300;
        assert_eq!(loword(l), 300);
        assert_eq!(hiword(l), -5);
    }
}

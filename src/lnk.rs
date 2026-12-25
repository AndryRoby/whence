// Odkaz .lnk cez COM (IShellLinkW a IPersistFile) bez crates.
// Odkaz do Po spustení robí len po_spusteni.rs.
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

#[repr(C)]
struct GUID {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

const CLSID_SHELL_LINK: GUID = GUID { d1: 0x0002_1401, d2: 0, d3: 0, d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const IID_ISHELL_LINK_W: GUID = GUID { d1: 0x0002_14F9, d2: 0, d3: 0, d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const IID_IPERSIST_FILE: GUID = GUID { d1: 0x0000_010B, d2: 0, d3: 0, d4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] };
const COINIT_APARTMENTTHREADED: u32 = 0x2;
const CLSCTX_INPROC_SERVER: u32 = 0x1;

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(r: *mut c_void, f: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(clsid: *const GUID, outer: *mut c_void, ctx: u32, iid: *const GUID, out: *mut *mut c_void) -> i32;
}

fn w(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

unsafe fn metoda(obj: *mut c_void, i: usize) -> *const c_void {
    let vt = *(obj as *const *const *const c_void);
    *vt.add(i)
}

unsafe fn uvolni(obj: *mut c_void) {
    if !obj.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(metoda(obj, 2));
        f(obj);
    }
}

/// Vytvorí odkaz `lnk` na `ciel` s argumentmi (napríklad --background, prázdne: bez argumentov); pracovný priečinok je priečinok cieľa,
/// ikona zo súboru .ico alebo z exe.
pub fn vytvor_s(lnk: &Path, ciel: &Path, argumenty: &str, ikona: Option<&Path>, popis: &str) -> Result<(), String> {
    unsafe {
        let init = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
        let vysl = (|| {
            let mut sl: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELL_LINK_W, &mut sl);
            if hr < 0 || sl.is_null() {
                return Err(format!("CoCreateInstance(ShellLink) 0x{hr:08X}"));
            }
            let nastav = |i: usize, t: &[u16]| -> i32 {
                let f: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 = std::mem::transmute(metoda(sl, i));
                f(sl, t.as_ptr())
            };
            // IShellLinkW: SetDescription 7, SetWorkingDirectory 9, SetPath 20
            let mut hr = nastav(20, &w(ciel.as_os_str()));
            if let Some(d) = ciel.parent() {
                hr = hr.min(nastav(9, &w(d.as_os_str())));
            }
            hr = hr.min(nastav(7, &crate::w32::ws(popis)));
            // SetArguments 11, SetIconLocation 17
            if !argumenty.is_empty() {
                hr = hr.min(nastav(11, &crate::w32::ws(argumenty)));
            }
            if let Some(ik) = ikona {
                let f: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 = std::mem::transmute(metoda(sl, 17));
                hr = hr.min(f(sl, w(ik.as_os_str()).as_ptr(), 0));
            }
            if hr < 0 {
                uvolni(sl);
                return Err(format!("IShellLinkW 0x{hr:08X}"));
            }
            let mut pf: *mut c_void = std::ptr::null_mut();
            let qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 = std::mem::transmute(metoda(sl, 0));
            let hr = qi(sl, &IID_IPERSIST_FILE, &mut pf);
            if hr < 0 || pf.is_null() {
                uvolni(sl);
                return Err(format!("IPersistFile 0x{hr:08X}"));
            }
            let save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 = std::mem::transmute(metoda(pf, 6));
            let hr = save(pf, w(lnk.as_os_str()).as_ptr(), 1);
            uvolni(pf);
            uvolni(sl);
            if hr < 0 {
                return Err(format!("IPersistFile::Save 0x{hr:08X}"));
            }
            Ok(())
        })();
        if init >= 0 {
            CoUninitialize();
        }
        vysl
    }
}

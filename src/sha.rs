// SHA-256 cez bcrypt.dll (CNG): BCryptOpenAlgorithmProvider, BCryptCreateHash, BCryptHashData po 1 MB, BCryptFinishHash.
// Súbor sa otvára CreateFileW so zdieľaním čítania, zápisu aj mazania, aby nezablokoval prehliadač.
// Súbor sa len číta, nikdy nespúšťa.
#![allow(non_snake_case)]

use std::ffi::c_void;
use std::io::{self, Read};
use std::os::windows::io::FromRawHandle;
use std::path::Path;

type NTSTATUS = i32;

const KUS: usize = 1024 * 1024;

const GENERIC_READ: u32 = 0x8000_0000;
const FILE_SHARE_READ: u32 = 0x1;
const FILE_SHARE_WRITE: u32 = 0x2;
const FILE_SHARE_DELETE: u32 = 0x4;
const OPEN_EXISTING: u32 = 3;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x0800_0000;
const INVALID_HANDLE_VALUE: isize = -1;

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(ph: *mut *mut c_void, alg: *const u16, implementacia: *const u16, flags: u32) -> NTSTATUS;
    fn BCryptCloseAlgorithmProvider(h: *mut c_void, flags: u32) -> NTSTATUS;
    fn BCryptCreateHash(
        alg: *mut c_void,
        ph: *mut *mut c_void,
        objekt: *mut u8,
        cb_objekt: u32,
        tajomstvo: *const u8,
        cb_tajomstvo: u32,
        flags: u32,
    ) -> NTSTATUS;
    fn BCryptHashData(h: *mut c_void, data: *const u8, cb: u32, flags: u32) -> NTSTATUS;
    fn BCryptFinishHash(h: *mut c_void, vystup: *mut u8, cb: u32, flags: u32) -> NTSTATUS;
    fn BCryptDestroyHash(h: *mut c_void) -> NTSTATUS;
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(meno: *const u16, pristup: u32, zdielanie: u32, sa: *const c_void, dispozicia: u32, priznaky: u32, sablona: isize) -> isize;
}

fn chyba(kde: &str, st: NTSTATUS) -> io::Error {
    // vnútorná správa (veta_chyby ju neukazuje, používateľ dostane vetu podľa druhu chyby)
    io::Error::other(format!("{kde} returned 0x{:08X}", st as u32))
}

/// Priebežný SHA-256 nad CNG; uvoľní sa v Drop.
pub struct Sha256 {
    alg: *mut c_void,
    hash: *mut c_void,
}

impl Sha256 {
    pub fn novy() -> io::Result<Self> {
        let meno: Vec<u16> = "SHA256\0".encode_utf16().collect();
        let mut s = Sha256 { alg: std::ptr::null_mut(), hash: std::ptr::null_mut() };
        let st = unsafe { BCryptOpenAlgorithmProvider(&mut s.alg, meno.as_ptr(), std::ptr::null(), 0) };
        if st < 0 {
            s.alg = std::ptr::null_mut();
            return Err(chyba("BCryptOpenAlgorithmProvider", st));
        }
        // objekt hashu alokuje CNG sám (pbHashObject NULL, Windows 7 a novšie)
        let st = unsafe { BCryptCreateHash(s.alg, &mut s.hash, std::ptr::null_mut(), 0, std::ptr::null(), 0, 0) };
        if st < 0 {
            s.hash = std::ptr::null_mut();
            return Err(chyba("BCryptCreateHash", st));
        }
        Ok(s)
    }

    pub fn pridaj(&mut self, data: &[u8]) -> io::Result<()> {
        for kus in data.chunks(KUS) {
            let st = unsafe { BCryptHashData(self.hash, kus.as_ptr(), kus.len() as u32, 0) };
            if st < 0 {
                return Err(chyba("BCryptHashData", st));
            }
        }
        Ok(())
    }

    pub fn dokonci(self) -> io::Result<[u8; 32]> {
        let mut o = [0u8; 32];
        let st = unsafe { BCryptFinishHash(self.hash, o.as_mut_ptr(), 32, 0) };
        if st < 0 {
            return Err(chyba("BCryptFinishHash", st));
        }
        Ok(o)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        unsafe {
            if !self.hash.is_null() {
                BCryptDestroyHash(self.hash);
            }
            if !self.alg.is_null() {
                BCryptCloseAlgorithmProvider(self.alg, 0);
            }
        }
    }
}

/// SHA-256 bajtov v pamäti.
pub fn sha256_bajtov(data: &[u8]) -> io::Result<[u8; 32]> {
    let mut h = Sha256::novy()?;
    h.pridaj(data)?;
    h.dokonci()
}

/// Otvorí súbor len na čítanie so zdieľaním čítania, zápisu aj mazania.
pub fn otvor_zdielane(cesta: &Path) -> io::Result<std::fs::File> {
    let w = crate::ffi::siroka_cesta(cesta);
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_SEQUENTIAL_SCAN,
            0,
        )
    };
    if h == INVALID_HANDLE_VALUE || h == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { std::fs::File::from_raw_handle(h as *mut c_void) })
}

const FILE_TYPE_DISK: u32 = 1;

#[link(name = "kernel32")]
extern "system" {
    fn GetFileType(h: isize) -> u32;
}

/// Cesta k zariadeniu alebo rúre (CON, NUL, \\.\pipe\…, \\?\GLOBALROOT\…), nie k súboru na disku.
/// Rozhoduje len podľa textu cesty, nič neotvára (otvorenie pomenovanej rúry by sa pripojilo k jej serveru).
/// Dovolené sú len predpony \\.\X:\, \\?\X:\ a \\?\UNC\ (a obyčajné cesty bez nich).
pub fn je_zariadenie(cesta: &Path) -> bool {
    let s = cesta.as_os_str().to_string_lossy().replace('/', "\\");
    let zvysok = match s.strip_prefix(r"\\.\").or_else(|| s.strip_prefix(r"\\?\")) {
        Some(z) => z,
        None => {
            // meno zariadenia DOS bez cesty (std::path::absolute ho zvyčajne prevedie na \\.\NUL)
            let meno = cesta.file_name().map(|m| m.to_string_lossy().to_ascii_uppercase()).unwrap_or_default();
            let zaklad = meno.split('.').next().unwrap_or("").trim_end();
            let zariadenie = matches!(zaklad, "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$")
                || ((zaklad.starts_with("COM") || zaklad.starts_with("LPT")) && zaklad.len() == 4 && zaklad.as_bytes()[3].is_ascii_digit());
            return zariadenie && meno.split('.').count() == 1;
        }
    };
    let b = zvysok.as_bytes();
    let disk = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let unc = zvysok.len() >= 4 && zvysok[..4].eq_ignore_ascii_case(r"UNC\");
    !(disk || unc)
}

/// SHA-256 súboru a počet prečítaných bajtov; číta po 1 MB.
/// Zariadenie, rúru alebo priečinok odmietne chybou InvalidInput (čítanie z CON alebo z rúry by mohlo visieť).
pub fn sha256_suboru(cesta: &Path) -> io::Result<([u8; 32], u64)> {
    if je_zariadenie(cesta) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path is a device or a pipe, not a file"));
    }
    let mut f = otvor_zdielane(cesta)?;
    {
        use std::os::windows::io::AsRawHandle;
        if unsafe { GetFileType(f.as_raw_handle() as isize) } != FILE_TYPE_DISK {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "path is not a file on disk"));
        }
    }
    if !f.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path is not a regular file"));
    }
    let mut h = Sha256::novy()?;
    let mut buf = vec![0u8; KUS];
    let mut spolu = 0u64;
    loop {
        // naplní celý 1 MB kus, aby BCryptHashData dostal po 1 MB aj pri krátkych čítaniach
        let mut n = 0;
        while n < KUS {
            match f.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        if n == 0 {
            break;
        }
        h.pridaj(&buf[..n])?;
        spolu += n as u64;
        if n < KUS {
            break;
        }
    }
    Ok((h.dokonci()?, spolu))
}

/// Malé hex znaky (tvar digestu GitHubu bez predpony sha256:).
pub fn hex(h: &[u8; 32]) -> String {
    h.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zname_vektory() {
        assert_eq!(hex(&sha256_bajtov(b"").unwrap()), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256_bajtov(b"abc").unwrap()), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            hex(&sha256_bajtov(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq").unwrap()),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn milion_a_po_kusoch() {
        // NIST: milión znakov „a“; po častiach rovnaký výsledok ako naraz
        let data = vec![b'a'; 1_000_000];
        let cely = hex(&sha256_bajtov(&data).unwrap());
        assert_eq!(cely, "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
        let mut h = Sha256::novy().unwrap();
        for kus in data.chunks(333_333) {
            h.pridaj(kus).unwrap();
        }
        assert_eq!(hex(&h.dokonci().unwrap()), cely);
    }

    #[test]
    fn subor_cez_hranicu_1_mb() {
        let d = crate::testovaci_priecinok("sha");
        for velkost in [0usize, 1, KUS - 1, KUS, KUS + 1, 2 * KUS + 12345] {
            let data: Vec<u8> = (0..velkost).map(|i| (i * 31 % 251) as u8).collect();
            let p = d.join(format!("data-{velkost}.bin"));
            std::fs::write(&p, &data).unwrap();
            let (h, n) = sha256_suboru(&p).unwrap();
            assert_eq!(n, velkost as u64);
            assert_eq!(h, sha256_bajtov(&data).unwrap(), "veľkosť {velkost}");
        }
        let (h, _) = sha256_suboru(&d.join("data-0.bin")).unwrap();
        assert_eq!(hex(&h), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn subor_otvoreny_na_zapis_inym_procesom() {
        // Prehliadač drží súbor otvorený na zápis so zdieľaním čítania; hash ho nesmie zablokovať ani zlyhať.
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        let d = crate::testovaci_priecinok("sha-zdielanie");
        let p = d.join("stahuje-sa.bin");
        let mut zapis = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).open(&p).unwrap();
        zapis.write_all(b"abc").unwrap();
        zapis.flush().unwrap();
        let (h, n) = sha256_suboru(&p).unwrap();
        assert_eq!(n, 3);
        assert_eq!(hex(&h), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // počas čítania sa dá súbor premenovať aj zmazať (FILE_SHARE_DELETE)
        let citanie = otvor_zdielane(&p).unwrap();
        let p2 = d.join("premenovany.bin");
        drop(zapis);
        std::fs::rename(&p, &p2).expect("premenovanie počas otvoreného čítania");
        drop(citanie);
    }

    #[test]
    fn chybajuci_subor_a_priecinok() {
        let d = crate::testovaci_priecinok("sha-chyba");
        let e = sha256_suboru(&d.join("neexistuje.exe")).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert!(sha256_suboru(&d).is_err(), "priečinok nie je súbor");
    }

    #[test]
    fn zariadenia_a_rury_nie_su_subor() {
        for c in ["CON", "NUL", "nul", "COM1", "LPT9", "CONIN$", r"\\.\NUL", r"\\.\CON", r"\\.\pipe\whence-test", r"\\?\pipe\x", r"\\?\GLOBALROOT\Device\Null", "//./pipe/x"] {
            assert!(je_zariadenie(Path::new(c)), "{c}");
            // odmietne sa bez otvorenia (CON by čakal na vstup z konzoly)
            assert_eq!(sha256_suboru(Path::new(c)).unwrap_err().kind(), io::ErrorKind::InvalidInput, "{c}");
        }
        for c in [r"C:\Temp\whence-test\a.exe", r"\\?\C:\Temp\a.exe", r"\\.\C:\Temp\a.exe", r"\\?\UNC\server\share\a.exe", r"\\server\share\a.exe", "console.exe", "nul.txt", "com10", "CONFIG"] {
            assert!(!je_zariadenie(Path::new(c)), "{c}");
        }
    }
}

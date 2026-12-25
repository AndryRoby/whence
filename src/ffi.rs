// Win32 cez FFI bez cudzích crates: konzola rodiča.
#![allow(non_snake_case)]

pub type HANDLE = isize;
pub type BOOL = i32;

pub const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;

#[link(name = "kernel32")]
extern "system" {
    pub fn GetStdHandle(n: u32) -> HANDLE;
    pub fn AttachConsole(pid: u32) -> BOOL;
    pub fn GetConsoleMode(h: HANDLE, rezim: *mut u32) -> BOOL;
    pub fn SetConsoleMode(h: HANDLE, rezim: u32) -> BOOL;
    fn SetHandleInformation(h: HANDLE, maska: u32, priznaky: u32) -> BOOL;
}

const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

/// Zapne farby (sekvencie VT) len vtedy, keď stdout je konzola; pri rúre alebo súbore GetConsoleMode zlyhá a
/// výstup ostane bez farby. Premenná NO_COLOR farby vypne vždy.
pub fn farebna_konzola() -> bool {
    if std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()) {
        return false;
    }
    let h = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    if h == 0 || h == -1 {
        return false;
    }
    let mut rezim = 0u32;
    if unsafe { GetConsoleMode(h, &mut rezim) } == 0 {
        return false;
    }
    rezim & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0 || unsafe { SetConsoleMode(h, rezim | ENABLE_VIRTUAL_TERMINAL_PROCESSING) } != 0
}

/// Prvý riadok viet (verdikt) vo farbe stavu: 0 zelený tučný, 1 červený tučný, inak sivý.
pub fn farebny_verdikt(riadok: &str, kod: i32) -> String {
    let farba = match kod {
        0 => "1;32",
        1 => "1;31",
        _ => "90",
    };
    format!("\u{1b}[{farba}m{riadok}\u{1b}[0m")
}

/// Pripojí výpis k príkazovému riadku, z ktorého sa okenná appka spustila.
/// Výstup presmerovaný do rúry (napríklad z Bash alebo Pythonu) ostane v UTF-8; konzolu rodiča len keď výstup nie je.
pub fn konzola_rodica() {
    if unsafe { GetStdHandle(STD_OUTPUT_HANDLE) } == 0 {
        unsafe { AttachConsole(u32::MAX) };
    }
}

/// Spustí ďalší proces tohto whence.exe s rovnakým jazykom. Nový proces nezdedí rúry volajúceho, inak by skript,
/// ktorý číta výstup, čakal aj na kartu na pozadí.
pub fn spusti_seba(argumenty: &[&str]) -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    for n in [(-10i32) as u32, (-11i32) as u32, (-12i32) as u32] {
        unsafe { SetHandleInformation(GetStdHandle(n), 1, 0) };
    }
    Command::new(std::env::current_exe()?)
        .args(argumenty)
        .args(["--lang", if crate::jazyk::en() { "en" } else { "sk" }])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

/// Text ako nulou ukončený UTF-16 reťazec pre Win32.
pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// %LOCALAPPDATA%\Whence (cache dotazov a videní vydavatelia); pri chýbajúcej premennej priečinok vedľa dočasného.
pub fn lokalny_priecinok() -> std::path::PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(a) if !a.is_empty() => std::path::PathBuf::from(a).join("Whence"),
        _ => std::env::temp_dir().join("Whence"),
    }
}

/// Milisekundy od 1. 1. 1970 (čas dotazu do cache, poradie zápisov).
pub fn teraz_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Jedinečné meno dočasného súboru vedľa cieľa: <meno>.<pid>.<poradie>.<nanosekundy>.tmp.
/// Dva súbežné procesy (karta a príkaz) ani dve vlákna tak nikdy nepíšu do toho istého dočasného súboru.
pub fn meno_tmp(cesta: &std::path::Path) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static PORADIE: AtomicU64 = AtomicU64::new(0);
    let n = PORADIE.fetch_add(1, Ordering::Relaxed);
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let mut tmp = cesta.as_os_str().to_owned();
    tmp.push(format!(".{}.{n}.{ns}.tmp", std::process::id()));
    std::path::PathBuf::from(tmp)
}

/// Atomický zápis: jedinečný dočasný súbor vedľa a premenovanie; priečinok vytvorí.
/// Pri chybe sa dočasný súbor zmaže a cieľ ostane nezmenený.
pub fn zapis_atomicky(cesta: &std::path::Path, obsah: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(p) = cesta.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tmp = meno_tmp(cesta);
    let vysledok = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(obsah)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, cesta)
    })();
    if vysledok.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    vysledok
}

/// Zámok medzi procesmi: súbor <cesta>.lock vytvorený s create_new, v ňom jedinečný token (pid, poradie, čas).
/// Drop zmaže zámok len vtedy, keď v ňom je ešte vlastný token, nikdy cudzí zámok.
/// Zámok starší ako 10 s sa berie ako opustený (proces spadol). Neodstráni sa zmazaním, ale premenovaním na
/// jedinečné meno: premenovať ho vie len jeden proces, preto dvaja nikdy nedržia zámok naraz.
pub struct Zamok {
    cesta: std::path::PathBuf,
    token: String,
}

impl Drop for Zamok {
    fn drop(&mut self) {
        if std::fs::read(&self.cesta).ok().as_deref() == Some(self.token.as_bytes()) {
            let _ = std::fs::remove_file(&self.cesta);
        }
    }
}

/// Jedinečný token zámku: <pid>.<poradie>.<nanosekundy>.
fn novy_token() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static PORADIE: AtomicU64 = AtomicU64::new(0);
    let n = PORADIE.fetch_add(1, Ordering::Relaxed);
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{}.{n}.{ns}", std::process::id())
}

/// Obsah zámku, keď je starší ako 10 s (opustený); inak None.
fn opusteny(z: &std::path::Path) -> Option<Vec<u8>> {
    let stary = std::fs::metadata(z)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|d| d > std::time::Duration::from_secs(10));
    if stary {
        std::fs::read(z).ok()
    } else {
        None
    }
}

/// Získa zámok k súboru `cesta`, čaká najviac `cakaj`. None: zámok sa nepodarilo získať, nič sa nezapíše.
pub fn zamkni(cesta: &std::path::Path, cakaj: std::time::Duration) -> Option<Zamok> {
    use std::io::Write;
    let mut z = cesta.as_os_str().to_owned();
    z.push(".lock");
    let z = std::path::PathBuf::from(z);
    if let Some(p) = z.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let token = novy_token();
    let zaciatok = std::time::Instant::now();
    loop {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&z) {
            Ok(mut f) => {
                if f.write_all(token.as_bytes()).and_then(|_| f.flush()).is_err() {
                    drop(f);
                    let _ = std::fs::remove_file(&z);
                    return None;
                }
                return Some(Zamok { cesta: z, token });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists || e.kind() == std::io::ErrorKind::PermissionDenied => {
                if let Some(obsah) = opusteny(&z) {
                    let mut bokom = z.as_os_str().to_owned();
                    bokom.push(format!(".{token}.stale"));
                    let bokom = std::path::PathBuf::from(bokom);
                    if std::fs::rename(&z, &bokom).is_ok() {
                        // Medzi kontrolou a premenovaním mohol iný proces opustený zámok sám nahradiť čerstvým.
                        // Keď je obsah iný, vráti sa späť (hard_link cieľ nikdy neprepíše).
                        if std::fs::read(&bokom).ok().as_deref() != Some(obsah.as_slice()) {
                            let _ = std::fs::hard_link(&bokom, &z);
                        }
                        let _ = std::fs::remove_file(&bokom);
                        continue;
                    }
                }
            }
            Err(_) => return None,
        }
        if zaciatok.elapsed() >= cakaj {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn farebny_verdikt_podla_kodu() {
        assert_eq!(farebny_verdikt("Nesedí s vydaním, nespúšťaj.", 1), "\u{1b}[1;31mNesedí s vydaním, nespúšťaj.\u{1b}[0m");
        assert_eq!(farebny_verdikt("Originál vydania.", 0), "\u{1b}[1;32mOriginál vydania.\u{1b}[0m");
        assert_eq!(farebny_verdikt("Nedá sa porovnať.", 2), "\u{1b}[90mNedá sa porovnať.\u{1b}[0m");
    }

    #[test]
    fn tmp_je_jedinecny() {
        let c = std::path::Path::new(r"C:\Temp\whence-test\jednotkove\x.json");
        let a = meno_tmp(c);
        let b = meno_tmp(c);
        assert_ne!(a, b, "dva zápisy nesmú zdieľať dočasný súbor");
        assert!(a.to_string_lossy().contains(&format!(".{}.", std::process::id())));
    }

    #[test]
    fn subezny_atomicky_zapis() {
        // 8 vlákien zapisuje ten istý súbor; každý zápis musí byť celý (nikdy zmes dvoch) a dočasné súbory nesmú ostať
        let p = crate::testovaci_priecinok("ffi-subeh");
        let ciel = p.join("ciel.json");
        let vlakna: Vec<_> = (0..8u8)
            .map(|i| {
                let ciel = ciel.clone();
                std::thread::spawn(move || {
                    let obsah = vec![b'a' + i; 200_000];
                    for _ in 0..20 {
                        let _ = zapis_atomicky(&ciel, &obsah);
                    }
                })
            })
            .collect();
        for v in vlakna {
            v.join().unwrap();
        }
        let b = std::fs::read(&ciel).unwrap();
        assert_eq!(b.len(), 200_000);
        assert!(b.iter().all(|&x| x == b[0]), "obsah je zmes dvoch zápisov");
        let zvysky = std::fs::read_dir(&p).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".tmp")).count();
        assert_eq!(zvysky, 0);
    }

    #[test]
    fn zamok_vylucuje() {
        let p = crate::testovaci_priecinok("ffi-zamok");
        let c = p.join("v.json");
        let z = zamkni(&c, std::time::Duration::from_millis(50)).expect("prvý zámok");
        assert!(zamkni(&c, std::time::Duration::from_millis(50)).is_none(), "druhý zámok počas prvého");
        drop(z);
        assert!(zamkni(&c, std::time::Duration::from_millis(50)).is_some(), "po uvoľnení");
    }

    #[test]
    fn zamok_drop_nezmaze_cudzi() {
        let p = crate::testovaci_priecinok("ffi-zamok-cudzi");
        let c = p.join("v.json");
        let z = zamkni(&c, std::time::Duration::from_millis(50)).expect("zámok");
        let subor = p.join("v.json.lock");
        // iný proces medzitým zámok prevzal (vlastný token)
        std::fs::write(&subor, b"999.0.1").unwrap();
        drop(z);
        assert_eq!(std::fs::read(&subor).unwrap(), b"999.0.1", "drop zmazal cudzí zámok");
    }

    #[test]
    fn opusteny_zamok_sa_prevezme_premenovanim() {
        let p = crate::testovaci_priecinok("ffi-zamok-opusteny");
        let c = p.join("v.json");
        let subor = p.join("v.json.lock");
        let f = std::fs::File::create(&subor).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60)).unwrap();
        drop(f);
        // čerstvý zámok (pod 10 s) sa neprevezme
        let cerstvy = p.join("w.json");
        std::fs::write(p.join("w.json.lock"), b"1.0.0").unwrap();
        assert!(zamkni(&cerstvy, std::time::Duration::from_millis(30)).is_none());
        let z = zamkni(&c, std::time::Duration::from_millis(200)).expect("opustený zámok sa prevezme");
        assert!(subor.is_file());
        assert_ne!(std::fs::read(&subor).unwrap(), b"", "nový zámok nesie token");
        let zvysky = std::fs::read_dir(&p).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().ends_with(".stale")).count();
        assert_eq!(zvysky, 0, "premenovaný opustený zámok sa zmaže");
        drop(z);
        assert!(!subor.exists(), "vlastný zámok sa pri drop zmaže");
    }
}

/// Číta súbor len do stropu bajtov; väčší, chýbajúci alebo priečinok = None.
pub fn citaj_so_stropom(cesta: &std::path::Path, strop: u64) -> Option<Vec<u8>> {
    match std::fs::metadata(cesta) {
        Ok(m) if m.is_file() && m.len() <= strop => std::fs::read(cesta).ok(),
        _ => None,
    }
}

/// Cesta ako nulou ukončený UTF-16 reťazec; dlhé absolútne cesty dostanú predponu \\?\.
pub fn siroka_cesta(p: &std::path::Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut v: Vec<u16> = p.as_os_str().encode_wide().collect();
    let s = p.as_os_str().to_string_lossy();
    if v.len() >= 248 && p.is_absolute() && !s.starts_with(r"\\") {
        let mut s2: Vec<u16> = r"\\?\".encode_utf16().collect();
        s2.extend(v.iter().map(|&c| if c == b'/' as u16 { b'\\' as u16 } else { c }));
        v = s2;
    }
    v.push(0);
    v
}

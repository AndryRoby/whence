// Sledovanie priečinka Stiahnuté: ReadDirectoryChangesW len nad najvyššou úrovňou, sledované typy
// z nastavení, dočasné .part, .crdownload a .tmp ignoruje a čaká, kým sa veľkosť a čas zápisu 2 s nemenia.
// Stiahnuté len číta: nič nepresúva, nepremenúva, nemaže ani netriedi. Súbory sa len zmerajú (metadata);
// obsah číta až rozbor (hash so zdieľaním).
// Logika čakania (Cakaren) je oddelená od Win32, aby sa dala testovať bez priečinka a bez času.
use crate::typy::{self, Posudok};
use crate::w32::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Veľkosť a čas zápisu sa musia nemeniť aspoň takto dlho.
pub const USTALENE_MS: u64 = 2_000;
/// Súbor s nulovou veľkosťou (Firefox si ním drží meno, kým sťahuje do .part) sa prestane sledovať po 30 min.
pub const NAJDLHSIE_CAKANIE_MS: u64 = 30 * 60 * 1000;
/// Ako často sa merajú čakajúce súbory.
pub const KROK_MS: u32 = 500;
/// Ako často sa bez udalostí overí, či priečinok ešte je a či sa Stiahnuté nepresunuli inam.
pub const KONTROLA_MS: u32 = 30_000;
/// Ako často sa skúša nedostupný priečinok.
pub const OPAKOVANIE: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
struct Cakajuci {
    /// Meno tak, ako ho zapísal prehliadač (veľkosť písmen pre kartu).
    meno: String,
    /// Posledná nameraná (veľkosť, čas zápisu).
    posledne: Option<(u64, u64)>,
    /// Kedy sa naposledy zmenilo (ms).
    zmena_ms: u64,
    od_ms: u64,
}

/// Čakáreň súborov: udalosti priečinka sem pridávajú mená, `tik` vráti tie, ktoré sú ustálené.
#[derive(Debug, Default)]
pub struct Cakaren {
    typy: Vec<String>,
    cakajuce: HashMap<String, Cakajuci>,
    /// Už rozobraté: meno malými písmenami a (veľkosť, čas zápisu); rovnaký stav sa druhýkrát nerozoberá.
    hotove: HashMap<String, (u64, u64)>,
}

/// Meno z udalosti priečinka bez prúdu („a.exe:Zone.Identifier“ je „a.exe“) a len najvyššia úroveň.
pub fn meno_z_udalosti(m: &str) -> Option<String> {
    let m = m.split(':').next().unwrap_or(m);
    if m.is_empty() || m.contains(['\\', '/']) {
        return None;
    }
    Some(m.to_string())
}

impl Cakaren {
    pub fn nova<S: AsRef<str>>(typy: &[S]) -> Cakaren {
        Cakaren { typy: typy.iter().map(|t| t.as_ref().to_string()).collect(), ..Default::default() }
    }

    /// Udalosť priečinka (pridaný, zmenený alebo premenovaný na toto meno).
    pub fn udalost(&mut self, meno: &str, teraz: u64) {
        let Some(m) = meno_z_udalosti(meno) else { return };
        if typy::posud(&m, &self.typy) != Posudok::Sledovat {
            return;
        }
        let k = m.to_lowercase();
        let z = self.cakajuce.entry(k).or_insert(Cakajuci { meno: m.clone(), posledne: None, zmena_ms: teraz, od_ms: teraz });
        z.zmena_ms = teraz;
        z.meno = m;
    }

    /// Súbor zmazaný alebo premenovaný preč.
    pub fn odobral(&mut self, meno: &str) {
        if let Some(m) = meno_z_udalosti(meno) {
            if !meno.contains(':') {
                self.cakajuce.remove(&m.to_lowercase());
                self.hotove.remove(&m.to_lowercase());
            }
        }
    }

    pub fn ma_cakajuce(&self) -> bool {
        !self.cakajuce.is_empty()
    }

    /// Zmeria čakajúce súbory a vráti mená (tak, ako ich zapísal prehliadač) tých, ktoré sú ustálené aspoň 2 s.
    /// `zmeraj(meno)` vráti (veľkosť, čas zápisu) alebo None, keď súbor nie je; `docasny_vedla(meno)` povie,
    /// či vedľa ešte leží „<meno>.part“ (Firefox ešte sťahuje).
    pub fn tik(&mut self, teraz: u64, zmeraj: &dyn Fn(&str) -> Option<(u64, u64)>, docasny_vedla: &dyn Fn(&str) -> bool) -> Vec<String> {
        let mut hotove = Vec::new();
        let mut zmazat = Vec::new();
        for (k, z) in self.cakajuce.iter_mut() {
            let Some(s) = zmeraj(k) else {
                zmazat.push(k.clone());
                continue;
            };
            if teraz.saturating_sub(z.od_ms) > NAJDLHSIE_CAKANIE_MS {
                zmazat.push(k.clone());
                continue;
            }
            if z.posledne != Some(s) || docasny_vedla(k) {
                z.posledne = Some(s);
                z.zmena_ms = teraz;
                continue;
            }
            if s.0 == 0 || teraz.saturating_sub(z.zmena_ms) < USTALENE_MS {
                continue;
            }
            zmazat.push(k.clone());
            if self.hotove.get(k) != Some(&s) {
                if self.hotove.len() > 1000 {
                    self.hotove.clear();
                }
                self.hotove.insert(k.clone(), s);
                hotove.push(z.meno.clone());
            }
        }
        for k in zmazat {
            self.cakajuce.remove(&k);
        }
        hotove.sort();
        hotove
    }
}

/// (veľkosť, čas zápisu v ms) súboru, len obyčajný súbor (nie priečinok).
pub fn zmeraj(cesta: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(cesta).ok()?;
    if !m.is_file() {
        return None;
    }
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    Some((m.len(), t))
}

fn teraz() -> u64 {
    use std::sync::OnceLock;
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

/// Sleduje priečinok natrvalo. Keď sa nedá otvoriť alebo zmizne (odpojený disk, zmazaný priečinok), skúša to znova
/// každých OPAKOVANIE; keď sa Stiahnuté presunú inam, prejde na nové miesto. `priecinok` povie, kde sú práve teraz,
/// `stav(true)` príde, keď sledovanie beží, `stav(false)`, keď sa priečinok nedá sledovať.
pub fn sleduj_stale<S: AsRef<str>>(priecinok: &dyn Fn() -> Option<PathBuf>, typy: &[S], posli: &dyn Fn(PathBuf), stav: &dyn Fn(bool)) -> ! {
    let mut cakaren = Cakaren::nova(typy);
    let mut znova = false;
    loop {
        let vysledok = match priecinok() {
            Some(p) => {
                let plati = || p.is_dir() && priecinok().as_ref() == Some(&p);
                sleduj(&p, &mut cakaren, znova, posli, &|| stav(true), &plati)
            }
            None => Err(String::new()),
        };
        // po výpadku sa prezrú aj súbory, ktoré pribudli, kým sa nesledovalo
        znova = true;
        if vysledok.is_err() {
            stav(false);
            std::thread::sleep(OPAKOVANIE);
        }
    }
}

/// Sleduje jeden priečinok v tomto vlákne, kým sa dá čítať. Ustálený súbor pošle ako celú cestu.
/// Bez čakajúcich súborov vlákno spí v jadre a raz za KONTROLA_MS overí cez `plati`, či je priečinok ešte ten pravý.
/// Ok: priečinok už nie je ten pravý; Err: nedá sa otvoriť alebo čítať. `znova`: pred čakaním prezrie súbory
/// zmenené za poslednú minútu.
fn sleduj(priecinok: &Path, cakaren: &mut Cakaren, znova: bool, posli: &dyn Fn(PathBuf), zacal: &dyn Fn(), plati: &dyn Fn() -> bool) -> Result<(), String> {
    let w: Vec<u16> = crate::ffi::siroka_cesta(priecinok);
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            0,
        )
    };
    if h == INVALID_HANDLE_VALUE || h == 0 {
        return Err(tr!("Priečinok {} sa nedá sledovať (chyba Windows {}).", "Folder {} cannot be watched (Windows error {}).", priecinok.display(), unsafe { GetLastError() }));
    }
    let udalost = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    let mut buf = vec![0u32; 16 * 1024]; // 64 KB, zarovnané na 4 B
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
    let mut prve = true;
    let mut kontrola = teraz();
    let vysledok = 'sledovanie: loop {
        let mut ov = OVERLAPPED { Internal: 0, InternalHigh: 0, Offset: 0, OffsetHigh: 0, hEvent: udalost };
        let ok = unsafe {
            ReadDirectoryChangesW(h, buf.as_mut_ptr() as *mut _, (buf.len() * 4) as u32, 0, filter, std::ptr::null_mut(), &mut ov, std::ptr::null())
        };
        if ok == 0 {
            break Err(tr!("ReadDirectoryChangesW zlyhalo (chyba Windows {}).", "ReadDirectoryChangesW failed (Windows error {}).", unsafe { GetLastError() }));
        }
        if std::mem::take(&mut prve) {
            zacal();
            if znova {
                prezri_nedavne(cakaren, priecinok, teraz());
            }
        }
        // čakanie na udalosť; pri čakajúcich súboroch každých 500 ms meranie
        loop {
            let cas = if cakaren.ma_cakajuce() { KROK_MS } else { KONTROLA_MS };
            let r = unsafe { WaitForMultipleObjects(1, &udalost, 0, cas) };
            if r == WAIT_OBJECT_0 {
                break;
            }
            let koniec = if r != WAIT_TIMEOUT {
                Some(Err(tr!("Čakanie na zmeny v Stiahnutých zlyhalo.", "Waiting for changes in Downloads failed.").into()))
            } else if teraz().saturating_sub(kontrola) >= KONTROLA_MS as u64 {
                kontrola = teraz();
                (!plati()).then_some(Ok(()))
            } else {
                None
            };
            if let Some(k) = koniec {
                // systém môže do vyrovnávacej pamäte písať, kým sa zrušené čítanie nedokončí
                let mut n = 0;
                unsafe {
                    CancelIoEx(h, &mut ov);
                    GetOverlappedResult(h, &mut ov, &mut n, 1);
                }
                break 'sledovanie k;
            }
            tik(cakaren, priecinok, posli);
        }
        let mut n: u32 = 0;
        let ok = unsafe { GetOverlappedResult(h, &mut ov, &mut n, 0) };
        unsafe { windows_reset(udalost) };
        if ok == 0 {
            let e = unsafe { GetLastError() };
            if e != ERROR_NOTIFY_ENUM_DIR {
                break Err(tr!("Čítanie zmien v Stiahnutých zlyhalo (chyba Windows {e}).", "Reading changes in Downloads failed (Windows error {e}).",));
            }
        }
        let t = teraz();
        if n == 0 {
            // pretečenie vyrovnávacej pamäte: zmeny sa stratili, prezrú sa súbory zmenené za poslednú minútu
            prezri_nedavne(cakaren, priecinok, t);
        } else {
            let bajty = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize) };
            for (akcia, meno) in rozober_zaznamy(bajty) {
                match akcia {
                    FILE_ACTION_ADDED | FILE_ACTION_MODIFIED | FILE_ACTION_RENAMED_NEW_NAME => cakaren.udalost(&meno, t),
                    FILE_ACTION_REMOVED | FILE_ACTION_RENAMED_OLD_NAME => cakaren.odobral(&meno),
                    _ => {}
                }
            }
        }
        tik(cakaren, priecinok, posli);
    };
    unsafe {
        CloseHandle(udalost);
        CloseHandle(h);
    }
    vysledok
}

/// Manuálne nastavená udalosť sa pred ďalším čítaním vráti do stavu bez signálu.
unsafe fn windows_reset(h: HANDLE) {
    #[link(name = "kernel32")]
    extern "system" {
        fn ResetEvent(h: HANDLE) -> BOOL;
    }
    ResetEvent(h);
}

fn tik(c: &mut Cakaren, priecinok: &Path, posli: &dyn Fn(PathBuf)) {
    let zmeraj_m = |m: &str| zmeraj(&priecinok.join(m));
    let part = |m: &str| priecinok.join(format!("{m}.part")).exists();
    for m in c.tik(teraz(), &zmeraj_m, &part) {
        posli(priecinok.join(m));
    }
}

/// Po pretečení: súbory zmenené za poslednú minútu sa pridajú do čakárne (len najvyššia úroveň, len mená).
fn prezri_nedavne(c: &mut Cakaren, priecinok: &Path, t: u64) {
    let Ok(rd) = std::fs::read_dir(priecinok) else { return };
    let teraz_sys = std::time::SystemTime::now();
    for e in rd.flatten().take(5000) {
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        let cerstvy = m.modified().ok().and_then(|z| teraz_sys.duration_since(z).ok()).is_some_and(|d| d.as_secs() < 60);
        if cerstvy {
            c.udalost(&e.file_name().to_string_lossy(), t);
        }
    }
}

/// Záznamy FILE_NOTIFY_INFORMATION z vyrovnávacej pamäte: (akcia, meno). Poškodený záznam ukončí čítanie.
pub fn rozober_zaznamy(b: &[u8]) -> Vec<(u32, String)> {
    let mut o = Vec::new();
    let mut i = 0usize;
    let u32_z = |i: usize| -> Option<u32> { b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) };
    loop {
        let (Some(dalsi), Some(akcia), Some(dlzka)) = (u32_z(i), u32_z(i + 4), u32_z(i + 8)) else { break };
        let zac = i + 12;
        let Some(mb) = b.get(zac..zac + dlzka as usize) else { break };
        let w: Vec<u16> = mb.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        o.push((akcia, String::from_utf16_lossy(&w)));
        if dalsi == 0 {
            break;
        }
        i += dalsi as usize;
        if o.len() > 10_000 {
            break;
        }
    }
    o
}

#[cfg(test)]
mod testy {
    use super::*;
    use std::cell::RefCell;

    fn typy() -> Vec<String> {
        typy::PREDVOLENE.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn mena_z_udalosti() {
        assert_eq!(meno_z_udalosti("a.exe:Zone.Identifier").as_deref(), Some("a.exe"));
        assert_eq!(meno_z_udalosti("pod\\a.exe"), None, "len najvyššia úroveň");
        assert_eq!(meno_z_udalosti(""), None);
    }

    #[test]
    fn filter_typov_a_docasnych() {
        let mut c = Cakaren::nova(&typy());
        for m in ["a.exe.part", "x.crdownload", "y.tmp", "foto.png", "readme", "Unconfirmed 123.crdownload"] {
            c.udalost(m, 0);
        }
        assert!(!c.ma_cakajuce(), "dočasné a nesledované súbory sa nečakajú");
        c.udalost("Setup.EXE", 0);
        c.udalost("archiv.7z", 0);
        assert!(c.ma_cakajuce());
        // vlastné typy z nastavení: len .msi
        let mut c = Cakaren::nova(&[".msi"]);
        c.udalost("a.exe", 0);
        assert!(!c.ma_cakajuce());
        c.udalost("a.msi", 0);
        assert!(c.ma_cakajuce());
    }

    /// Simulovaný priečinok: meno -> (veľkosť, čas zápisu).
    struct Disk(RefCell<HashMap<String, (u64, u64)>>);

    impl Disk {
        fn nastav(&self, m: &str, s: Option<(u64, u64)>) {
            match s {
                Some(s) => self.0.borrow_mut().insert(m.to_string(), s),
                None => self.0.borrow_mut().remove(m),
            };
        }
    }

    #[test]
    fn caka_na_ustalenu_velkost_2_s() {
        let d = Disk(RefCell::new(HashMap::new()));
        let mut c = Cakaren::nova(&typy());
        let zm = |m: &str| d.0.borrow().get(m).copied();
        let nie = |_: &str| false;
        d.nastav("a.exe", Some((100, 1)));
        c.udalost("a.exe", 0);
        assert!(c.tik(0, &zm, &nie).is_empty(), "prvé meranie");
        // veľkosť rastie: čaká
        d.nastav("a.exe", Some((200, 2)));
        assert!(c.tik(500, &zm, &nie).is_empty());
        assert!(c.tik(2_000, &zm, &nie).is_empty(), "od poslednej zmeny (500) ešte neuplynuli 2 s");
        assert_eq!(c.tik(2_500, &zm, &nie), vec!["a.exe".to_string()]);
        assert!(!c.ma_cakajuce());
        // ten istý stav sa druhýkrát nerozoberá (napríklad udalosť po čítaní prúdu)
        c.udalost("a.exe", 3_000);
        assert!(c.tik(3_000, &zm, &nie).is_empty());
        assert!(c.tik(6_000, &zm, &nie).is_empty());
        // zmenený súbor (nové stiahnutie s rovnakým menom) sa rozoberie znova
        d.nastav("a.exe", Some((300, 9)));
        c.udalost("a.exe", 7_000);
        c.tik(7_000, &zm, &nie);
        assert_eq!(c.tik(9_000, &zm, &nie), vec!["a.exe".to_string()]);
    }

    #[test]
    fn nulova_velkost_part_vedla_a_zmazany() {
        let d = Disk(RefCell::new(HashMap::new()));
        let mut c = Cakaren::nova(&typy());
        let zm = |m: &str| d.0.borrow().get(m).copied();
        let part = RefCell::new(true);
        let p = |_: &str| *part.borrow();
        // Firefox: najprv prázdny súbor s konečným menom a vedľa .part
        d.nastav("b.msi", Some((0, 1)));
        c.udalost("b.msi", 0);
        for t in [0, 2_500, 5_000] {
            assert!(c.tik(t, &zm, &p).is_empty(), "čaká, kým leží .part a veľkosť je 0");
        }
        // .part sa premenuje na konečné meno
        *part.borrow_mut() = false;
        d.nastav("b.msi", Some((5_000, 2)));
        c.udalost("b.msi", 5_100);
        assert!(c.tik(5_100, &zm, &p).is_empty());
        assert_eq!(c.tik(7_200, &zm, &p), vec!["b.msi".to_string()]);
        // zmazaný súbor sa prestane čakať
        c.udalost("c.zip", 8_000);
        assert!(c.tik(8_000, &zm, &p).is_empty());
        assert!(!c.ma_cakajuce(), "c.zip nie je na disku");
        // prázdny súbor bez .part sa nerozoberá a po 30 min sa zahodí
        d.nastav("d.exe", Some((0, 1)));
        c.udalost("d.exe", 10_000);
        assert!(c.tik(20_000, &zm, &p).is_empty());
        assert!(c.ma_cakajuce());
        assert!(c.tik(10_000 + NAJDLHSIE_CAKANIE_MS + 1, &zm, &p).is_empty());
        assert!(!c.ma_cakajuce());
    }

    #[test]
    fn dva_rychle_subory_po_sebe() {
        let d = Disk(RefCell::new(HashMap::new()));
        let mut c = Cakaren::nova(&typy());
        let zm = |m: &str| d.0.borrow().get(m).copied();
        let nie = |_: &str| false;
        d.nastav("x.exe", Some((10, 1)));
        d.nastav("y.zip", Some((20, 1)));
        c.udalost("x.exe", 0);
        c.udalost("y.zip", 100);
        c.tik(100, &zm, &nie);
        assert_eq!(c.tik(2_200, &zm, &nie), vec!["x.exe".to_string(), "y.zip".to_string()]);
    }

    #[test]
    fn zaznamy_file_notify_information() {
        let mut b = Vec::new();
        let meno1: Vec<u8> = "a.exe".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        let meno2: Vec<u8> = "Súbor (1).exe:Zone.Identifier".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        let dlzka1 = (12 + meno1.len() + 3) / 4 * 4;
        b.extend_from_slice(&(dlzka1 as u32).to_le_bytes());
        b.extend_from_slice(&FILE_ACTION_ADDED.to_le_bytes());
        b.extend_from_slice(&(meno1.len() as u32).to_le_bytes());
        b.extend_from_slice(&meno1);
        b.resize(dlzka1, 0);
        b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&FILE_ACTION_MODIFIED.to_le_bytes());
        b.extend_from_slice(&(meno2.len() as u32).to_le_bytes());
        b.extend_from_slice(&meno2);
        let z = rozober_zaznamy(&b);
        assert_eq!(z, vec![(FILE_ACTION_ADDED, "a.exe".to_string()), (FILE_ACTION_MODIFIED, "Súbor (1).exe:Zone.Identifier".to_string())]);
        // orezaný záznam nič nerozbije
        assert_eq!(rozober_zaznamy(&b[..20]).len(), 0);
        assert!(rozober_zaznamy(&[]).is_empty());
    }

    /// Priečinok, ktorý chýba, zmizne a vráti sa: sledovanie to povie a samo začne znova, aj so súborom, ktorý
    /// pribudol, kým sa nesledovalo.
    #[test]
    fn nedostupny_priecinok_sa_skusa_znova() {
        let d = crate::testovaci_priecinok("stiahnute-vypadok").join("downloads");
        let (tx, rx) = std::sync::mpsc::channel::<Result<PathBuf, bool>>();
        let (d2, tx2) = (d.clone(), tx.clone());
        std::thread::spawn(move || {
            sleduj_stale(
                &|| Some(d2.clone()),
                &typy(),
                &|p| {
                    let _ = tx.send(Ok(p));
                },
                &|s| {
                    let _ = tx2.send(Err(s));
                },
            )
        });
        let dalsie = |s: u64| rx.recv_timeout(std::time::Duration::from_secs(s)).expect("správa včas");
        assert_eq!(dalsie(3), Err(false), "priečinok ešte nie je");
        std::fs::create_dir(&d).unwrap();
        std::fs::write(d.join("prvy.exe"), b"MZ testovaci obsah").unwrap();
        let mut s = dalsie(20);
        while s == Err(false) {
            s = dalsie(20);
        }
        assert_eq!(s, Err(true), "po vytvorení priečinka sleduje");
        assert_eq!(dalsie(20), Ok(d.join("prvy.exe")), "súbor z výpadku sa nestratil");
        std::fs::remove_dir_all(&d).unwrap();
        assert_eq!(dalsie(40), Err(false), "zmazaný priečinok");
    }

    /// Keď priečinok už nie je ten pravý (Stiahnuté sa presunuli), sledovanie prejde na nový.
    #[test]
    fn presunute_stiahnute() {
        let z = crate::testovaci_priecinok("stiahnute-presun");
        let (a, b) = (z.join("a"), z.join("b"));
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let mut c = Cakaren::nova(&typy());
        // súbor v čakárni skráti čakanie na 500 ms; „plati“ sa volá najskôr po KONTROLA_MS
        assert_eq!(sleduj(&z.join("nie-je"), &mut c, false, &|_| {}, &|| panic!("nezačalo"), &|| true).is_err(), true);
        let kde = std::sync::Arc::new(std::sync::Mutex::new(a.clone()));
        let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
        let k2 = kde.clone();
        std::thread::spawn(move || {
            sleduj_stale(
                &|| Some(k2.lock().unwrap().clone()),
                &typy(),
                &|p| {
                    let _ = tx.send(p);
                },
                &|_| {},
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(500));
        *kde.lock().unwrap() = b.clone();
        std::thread::sleep(std::time::Duration::from_millis(KONTROLA_MS as u64 + 2_000));
        std::fs::write(b.join("novy.exe"), b"MZ testovaci obsah").unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(15)).expect("súbor z nového miesta"), b.join("novy.exe"));
    }

    #[test]
    fn zive_sledovanie_testovacieho_priecinka() {
        // skutočný ReadDirectoryChangesW nad testovacím priečinkom na D: (nie nad Stiahnutými)
        let d = crate::testovaci_priecinok("stiahnute-zive");
        let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
        let d2 = d.clone();
        std::thread::spawn(move || {
            sleduj_stale(
                &|| Some(d2.clone()),
                &typy(),
                &|p| {
                    let _ = tx.send(p);
                },
                &|_| {},
            )
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        std::fs::write(d.join("obrazok.png"), b"nie").unwrap();
        std::fs::write(d.join("napoly.exe.part"), b"nie").unwrap();
        std::fs::write(d.join("hotovy.exe"), b"MZ testovaci obsah").unwrap();
        let p = rx.recv_timeout(std::time::Duration::from_secs(8)).expect("hotovy.exe do 8 s");
        assert_eq!(p.file_name().unwrap().to_string_lossy(), "hotovy.exe");
        assert!(rx.recv_timeout(std::time::Duration::from_millis(3_000)).is_err(), "nič ďalšie (png a .part sa nesledujú)");
    }
}

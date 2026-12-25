// Spustenie s Windows (start_with_windows, predvolene false): jediný vlastný odkaz Whence.lnk v priečinku Po spustení,
// ktorý spúšťa whence.exe --background. Vytvorí ho len človek: tlačidlom v uvítacom okne, prepínačom v nastaveniach
// alebo hodnotou true v settings.json. Pri false sa zmaže len tento jeden odkaz a len vtedy, keď ukazuje na nejaký
// whence.exe; iné súbory v Po spustení Whence nikdy nemení. Príkazový režim sa Po spustení nedotkne.
// Odkaz a pole start_with_windows sa menia spolu pod zámkom nastavení; keď sa jedno nepodarí, vráti sa aj druhé.
// Priečinok: premenná WHENCE_STARTUP_DIR (testy), inak %APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup.
use crate::nastavenia::Nastavenia;
use std::path::{Path, PathBuf};

pub const MENO_ODKAZU: &str = "Whence.lnk";
pub fn popis() -> &'static str {
    tr!(
        "Whence: karta pre Stiahnuté, pôvod, podpis a zhoda s vydaním na GitHube",
        "Whence: Downloads card, origin, signature and GitHub release match"
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StavOdkazu {
    Nie,
    NaTentoExe,
    NaInyWhence,
    /// Súbor s rovnakým menom, ktorý nie je odkaz na whence.exe (Whence ho nemení).
    Cudzi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Akcia {
    Nic,
    Vytvor,
    Zmaz,
}

pub fn rozhodni(chce: bool, stav: StavOdkazu) -> Akcia {
    match (chce, stav) {
        (true, StavOdkazu::Nie) | (true, StavOdkazu::NaInyWhence) => Akcia::Vytvor,
        (false, StavOdkazu::NaTentoExe) | (false, StavOdkazu::NaInyWhence) => Akcia::Zmaz,
        _ => Akcia::Nic,
    }
}

/// Priečinok Po spustení (WHENCE_STARTUP_DIR má prednosť).
pub fn priecinok() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("WHENCE_STARTUP_DIR").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let a = std::env::var_os("APPDATA").map(PathBuf::from)?;
    Some(a.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup"))
}

fn male(b: &[u8]) -> Vec<u8> {
    b.iter().map(|c| c.to_ascii_lowercase()).collect()
}

fn obsahuje(kde: &[u8], co: &[u8]) -> bool {
    !co.is_empty() && kde.windows(co.len()).any(|w| w == co)
}

fn utf16(t: &str) -> Vec<u8> {
    t.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
}

/// Stav odkazu podľa jeho bajtov: cesta exe (ANSI aj UTF-16, bez ohľadu na veľkosť písmen), potom „whence.exe“.
pub fn stav_z_bajtov(b: &[u8], exe: &Path) -> StavOdkazu {
    let b = male(b);
    let cesta = exe.to_string_lossy().to_lowercase();
    if obsahuje(&b, cesta.as_bytes()) || obsahuje(&b, &utf16(&cesta)) {
        return StavOdkazu::NaTentoExe;
    }
    if obsahuje(&b, b"whence.exe") || obsahuje(&b, &utf16("whence.exe")) {
        return StavOdkazu::NaInyWhence;
    }
    StavOdkazu::Cudzi
}

pub fn stav_odkazu(lnk: &Path, exe: &Path) -> StavOdkazu {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(lnk) else {
        return if lnk.exists() { StavOdkazu::Cudzi } else { StavOdkazu::Nie };
    };
    let mut b = Vec::new();
    if f.take(64 * 1024).read_to_end(&mut b).is_err() {
        return StavOdkazu::Cudzi;
    }
    stav_z_bajtov(&b, exe)
}

/// Zosúladí odkaz v `priecinok` s poľom `chce`. Vráti vetu o tom, čo spravil (None = nič netreba). Cudzí súbor
/// s rovnakým menom nemení; keď má odkaz vzniknúť, je to chyba.
pub fn zosulad(chce: bool, priecinok: &Path, exe: &Path) -> Result<Option<String>, String> {
    let lnk = priecinok.join(MENO_ODKAZU);
    let stav = stav_odkazu(&lnk, exe);
    match rozhodni(chce, stav) {
        Akcia::Nic if chce && stav == StavOdkazu::Cudzi => {
            Err(tr!("{} je cudzí súbor, Whence ho nemení", "{} is not a Whence shortcut, Whence does not change it", lnk.display()))
        }
        Akcia::Nic => Ok(None),
        Akcia::Vytvor => {
            if !priecinok.is_dir() {
                return Err(tr!("priečinok Po spustení {} nie je", "the Startup folder {} does not exist", priecinok.display()));
            }
            crate::lnk::vytvor_s(&lnk, exe, "--background", None, popis())?;
            Ok(Some(tr!("odkaz {} vytvorený", "shortcut {} created", lnk.display())))
        }
        Akcia::Zmaz => {
            std::fs::remove_file(&lnk).map_err(|e| tr!("odkaz {} sa nezmazal: {}", "shortcut {} was not deleted: {}", lnk.display(), e))?;
            Ok(Some(tr!("odkaz {} zmazaný", "shortcut {} deleted", lnk.display())))
        }
    }
}

/// Je v Po spustení odkaz Whence (na toto alebo iné whence.exe)?
pub fn je_zapnuty(priecinok: &Path, exe: &Path) -> bool {
    matches!(stav_odkazu(&priecinok.join(MENO_ODKAZU), exe), StavOdkazu::NaTentoExe | StavOdkazu::NaInyWhence)
}

/// Vráti odkaz do stavu pred zmenou (None: odkaz nebol). Keď sa nič nezmenilo, nič nezapíše.
fn vrat(lnk: &Path, povodny: Option<&[u8]>) -> std::io::Result<()> {
    if std::fs::read(lnk).ok().as_deref() == povodny {
        return Ok(());
    }
    match povodny {
        Some(b) => crate::ffi::zapis_atomicky(lnk, b),
        None => std::fs::remove_file(lnk),
    }
}

/// Zapne alebo vypne spúšťanie s Windows: odkaz v `po` aj pole start_with_windows v settings.json, alebo ani jedno.
/// Pri chybe zápisu sa odkaz vráti presne do pôvodného stavu.
pub fn nastav(chce: bool, po: &Path, exe: &Path, priecinok: &Path, zaloha: &Nastavenia) -> Result<Nastavenia, String> {
    let neulozene = |e: std::io::Error| tr!("Nastavenia sa nepodarilo uložiť: {}", "Settings could not be saved: {}", e);
    // pod zámkom, aby práve štartujúca karta nezosúladila odkaz podľa nastavenia spred kliknutia
    let _zamok = Nastavenia::zamkni(priecinok).map_err(neulozene)?;
    let lnk = po.join(MENO_ODKAZU);
    let povodny = std::fs::read(&lnk).ok();
    let vysledok = zosulad(chce, po, exe)
        .and_then(|_| Nastavenia::zmen_pod_zamkom(priecinok, zaloha, |n| n.spustat_s_windows = chce).map_err(neulozene));
    vysledok.map_err(|e| match vrat(&lnk, povodny.as_deref()) {
        Ok(()) => e,
        Err(v) => tr!("{} Odkaz {} sa nepodarilo vrátiť: {}", "{} The shortcut {} could not be put back: {}", e, lnk.display(), v),
    })
}

/// Pri štarte karty: odkaz podľa settings.json. Keď súbor chýba, je poškodený alebo pole v ňom nie je, odkaz ostane
/// tak, ako je, aby poškodený súbor nezrušil spúšťanie, ktoré si človek zapol.
pub fn podla_nastaveni(po: &Path, exe: &Path, priecinok: &Path) -> Result<Option<String>, String> {
    if Nastavenia::start_zo_suboru(priecinok).is_none() {
        return Ok(None);
    }
    let _zamok = Nastavenia::zamkni(priecinok);
    match Nastavenia::start_zo_suboru(priecinok) {
        Some(chce) => zosulad(chce, po, exe),
        None => Ok(None),
    }
}

/// Zablokuje zápis settings.json v testovacom priečinku (súbor len na čítanie sa nedá nahradiť premenovaním).
#[cfg(test)]
pub(crate) fn len_na_citanie(priecinok: &Path, ano: bool) {
    let f = priecinok.join(crate::nastavenia::MENO_SUBORU);
    let mut p = std::fs::metadata(&f).unwrap().permissions();
    p.set_readonly(ano);
    std::fs::set_permissions(&f, p).unwrap();
}

#[cfg(test)]
mod testy {
    use super::*;

    /// Zlyhaný zápis nastavení vráti odkaz bajt po bajte: nový zmizne, zmazaný a prepísaný sa obnovia.
    #[test]
    fn zlyhany_zapis_vrati_odkaz() {
        let d = crate::testovaci_priecinok("po-spusteni-vratenie");
        let (po, exe) = (d.join("startup"), d.join("whence.exe"));
        std::fs::create_dir_all(&po).unwrap();
        std::fs::write(&exe, b"").unwrap();
        let lnk = po.join(MENO_ODKAZU);
        let n = Nastavenia::default();
        n.uloz(&d).unwrap();
        len_na_citanie(&d, true);
        assert!(nastav(true, &po, &exe, &d, &n).is_err());
        assert!(!lnk.exists(), "nový odkaz neostal");
        len_na_citanie(&d, false);
        assert!(nastav(true, &po, &exe, &d, &n).unwrap().spustat_s_windows);
        let odkaz = std::fs::read(&lnk).unwrap();
        len_na_citanie(&d, true);
        assert!(nastav(false, &po, &exe, &d, &n).is_err());
        assert_eq!(std::fs::read(&lnk).unwrap(), odkaz, "zmazaný odkaz sa vrátil");
        // odkaz na iné whence.exe: prepísanie sa pri chybe vráti tiež
        let ine = d.join("stare").join("whence.exe");
        std::fs::create_dir_all(ine.parent().unwrap()).unwrap();
        std::fs::write(&ine, b"").unwrap();
        crate::lnk::vytvor_s(&lnk, &ine, "--background", None, popis()).unwrap();
        let odkaz = std::fs::read(&lnk).unwrap();
        assert!(nastav(true, &po, &exe, &d, &n).is_err());
        assert_eq!(std::fs::read(&lnk).unwrap(), odkaz);
        len_na_citanie(&d, false);
        assert!(!d.join("settings.json.lock").exists());
    }

    /// Orezaný súbor, chýbajúci súbor a súbor bez poľa nechajú zapnutý odkaz; jasné false ho zmaže.
    #[test]
    fn poskodene_nastavenia_nechaju_odkaz() {
        let d = crate::testovaci_priecinok("po-spusteni-poskodene");
        let (po, exe) = (d.join("startup"), d.join("whence.exe"));
        std::fs::create_dir_all(&po).unwrap();
        std::fs::write(&exe, b"").unwrap();
        zosulad(true, &po, &exe).unwrap();
        let subor = d.join(crate::nastavenia::MENO_SUBORU);
        assert_eq!(podla_nastaveni(&po, &exe, &d), Ok(None), "súbor chýba");
        for t in ["{\"watch_downloads\": true, \"start_wi", "", "{\"types\": [\".exe\"]}"] {
            std::fs::write(&subor, t).unwrap();
            assert_eq!(podla_nastaveni(&po, &exe, &d), Ok(None), "{t}");
            assert!(je_zapnuty(&po, &exe), "{t}");
        }
        std::fs::write(&subor, "{\"start_with_windows\": false}").unwrap();
        assert!(podla_nastaveni(&po, &exe, &d).unwrap().is_some());
        assert!(!je_zapnuty(&po, &exe));
    }

    #[test]
    fn rozhodnutie() {
        use Akcia::*;
        use StavOdkazu::*;
        assert_eq!(rozhodni(true, Nie), Vytvor);
        assert_eq!(rozhodni(false, Nie), Nic);
        assert_eq!(rozhodni(true, NaTentoExe), Nic);
        assert_eq!(rozhodni(true, NaInyWhence), Vytvor);
        assert_eq!(rozhodni(false, NaTentoExe), Zmaz);
        assert_eq!(rozhodni(false, NaInyWhence), Zmaz);
        assert_eq!(rozhodni(true, Cudzi), Nic);
        assert_eq!(rozhodni(false, Cudzi), Nic);
    }

    #[test]
    fn stav_z_bajtov_ansi_aj_utf16() {
        let exe = Path::new(r"C:\Users\you\AppData\Local\Programs\Whence\whence.exe");
        assert_eq!(stav_z_bajtov(br"x C:\USERS\you\appdata\Local\Programs\Whence\WHENCE.EXE y", exe), StavOdkazu::NaTentoExe);
        assert_eq!(stav_z_bajtov(&utf16(r"C:\Users\you\AppData\Local\Programs\Whence\whence.exe"), exe), StavOdkazu::NaTentoExe);
        assert_eq!(stav_z_bajtov(br"C:\build\release\whence.exe", exe), StavOdkazu::NaInyWhence);
        assert_eq!(stav_z_bajtov(br"C:\Windows\notepad.exe", exe), StavOdkazu::Cudzi);
    }

    /// Celý cyklus nad testovacím priečinkom v %TEMP% (nie skutočný Po spustení).
    #[test]
    fn zosuladenie_v_testovacom_priecinku() {
        let d = crate::testovaci_priecinok("po-spusteni");
        let exe = PathBuf::from(r"C:\Windows\System32\notepad.exe");
        let iny = d.join("Iny.lnk");
        std::fs::write(&iny, b"cudzi").unwrap();
        assert_eq!(zosulad(false, &d, &exe).unwrap(), None);
        let v = zosulad(true, &d, &exe).unwrap().unwrap();
        assert!(v.contains("vytvorený"), "{v}");
        assert_eq!(stav_odkazu(&d.join(MENO_ODKAZU), &exe), StavOdkazu::NaTentoExe);
        assert_eq!(zosulad(true, &d, &exe).unwrap(), None, "druhé zosúladenie nič nemení");
        // odkaz na whence.exe: pri false sa zmaže, iné súbory ostanú
        let odk = d.join("whence.exe");
        std::fs::write(&odk, b"").unwrap();
        std::fs::remove_file(d.join(MENO_ODKAZU)).unwrap();
        zosulad(true, &d, &odk).unwrap();
        assert_eq!(stav_odkazu(&d.join(MENO_ODKAZU), &odk), StavOdkazu::NaTentoExe);
        assert!(obsahuje(&std::fs::read(d.join(MENO_ODKAZU)).unwrap(), &utf16("--background")), "odkaz spúšťa kartu bez okna");
        assert!(zosulad(false, &d, &odk).unwrap().unwrap().contains("zmazaný"));
        assert!(!d.join(MENO_ODKAZU).exists());
        // cudzí súbor s rovnakým menom ostane pri false aj true
        std::fs::write(d.join(MENO_ODKAZU), b"cudzi").unwrap();
        assert_eq!(zosulad(false, &d, &odk).unwrap(), None);
        assert!(zosulad(true, &d, &odk).unwrap_err().contains("cudzí súbor"));
        assert_eq!(std::fs::read(d.join(MENO_ODKAZU)).unwrap(), b"cudzi");
        assert!(iny.exists());
    }
}

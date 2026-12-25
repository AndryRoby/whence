// Karta na pozadí (whence.exe --background): sleduje Stiahnuté a po dobehnutí sledovaného súboru ukáže kartu vpravo dole
// nad lištou. Vlákna: sledovanie priečinka (stiahnute::sleduj, spí v jadre), rozbor (jedno
// vlákno, súbory po jednom v poradí, rovnaké jadro ako príkazový režim) a okná v hlavnom vlákne. UI nikdy nečaká
// na hash ani na sieť. Bez ikony v lište; jediný proces naraz (mutex). Stiahnuté len číta.
// Pri štarte zosúladí odkaz v Po spustení s poľom start_with_windows. Keď sa Stiahnuté nedajú sledovať, skúša to znova
// a po PRIECINOK_PO_MS to povie sivou kartou.
use crate::adresa::Volby;
use crate::karta::{self, Karta, Oznam, Rad, Zmiznutie};
use crate::kresba::Platno;
use crate::vzhlad::{self, Ciel, Pisma, Rozlozenie, Tema};
use crate::w32::*;
use crate::{analyza, ffi, nastavenia, po_spusteni, stiahnute};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc};

const WM_VYSLEDOK: u32 = WM_APP + 1;
/// Správa z okna nastavení: settings.json sa zmenil.
const WM_NASTAVENIA: u32 = WM_APP + 2;
/// Otázka okna nastavení, či karta naozaj stráži; odpoveď je STAV_SLEDOVANIA.
const WM_STRAZI: u32 = WM_APP + 3;
/// Vlákno sledovania: priečinok sa začal alebo prestal dať sledovať.
const WM_PRIECINOK: u32 = WM_APP + 4;
const CASOVAC_ZMIZNUTIA: usize = 1;
const CASOVAC_PRIECINKA: usize = 2;
/// Kratší výpadok priečinka (disk sa po prihlásení ešte pripája) sa kartou nehlási.
const PRIECINOK_PO_MS: u32 = 20_000;
/// 0 ešte sa nevie, 1 Stiahnuté sa sledujú, 2 nedajú sa sledovať.
static STAV_SLEDOVANIA: AtomicU32 = AtomicU32::new(0);
const TRIEDA_SPRAVY: &str = "ARLing.Whence.Message";
const TRIEDA_KARTY: &str = "ARLing.Whence.Card";
const MENO_MUTEXU: &str = "Local\\ARLing.Whence.Card";
/// Ako dlho nový proces čaká, kým skončí predošlá karta (vypnutie a zapnutie sledovania hneď po sebe).
const CAKANIE_NA_PREDOSLU: std::time::Duration = std::time::Duration::from_secs(2);

struct Odpoved {
    poradie: u64,
    karta: Karta,
}

struct OknoKarty {
    hwnd: HWND,
    karta: Karta,
    /// Časovač beží od prvého zobrazenia (karta v rade ešte nemizne).
    zmiznutie: Option<Zmiznutie>,
    nad: Option<Ciel>,
    mys_nad: bool,
    rozlozenie: Rozlozenie,
}

struct Stav {
    prijem: mpsc::Receiver<Odpoved>,
    /// Index 0 je najnovšia karta (dole pri lište).
    karty: Vec<OknoKarty>,
    rad: Rad,
    tema: Tema,
    dpi: u32,
    /// Sledované typy pri štarte (zmena typov reštartuje sledovanie novým procesom).
    typy: Vec<String>,
    /// Kontrola odvolania pre vlákno rozboru (mení ju okno nastavení).
    odvolanie: Arc<AtomicBool>,
    mutex: HANDLE,
}

thread_local! {
    static STAV: RefCell<Option<Stav>> = const { RefCell::new(None) };
}

fn teraz() -> u64 {
    ffi::teraz_ms()
}

fn mierka(dpi: u32) -> f32 {
    dpi as f32 / 96.0
}

/// Prípona mena mutexu a okna z WHENCE_MUTEX (len testy), aby testy nehovorili so skutočnou kartou ani navzájom.
pub fn pripona() -> String {
    std::env::var("WHENCE_MUTEX").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect()
}

/// Skryté okno bežiacej karty, 0 keď karta nebeží.
pub fn najdi_kartu() -> HWND {
    unsafe { FindWindowW(ws(TRIEDA_SPRAVY).as_ptr(), ws(&format!("Whence{}", pripona())).as_ptr()) }
}

/// Čo práve robí karta na pozadí (pre okno nastavení).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strazenie {
    /// Karta ešte štartuje alebo neodpovedala.
    Nezistene,
    Strazi,
    /// Karta beží, ale priečinok Stiahnuté sa nedá sledovať.
    BezPriecinka,
    /// Karta nebeží.
    Nebezi,
}

pub fn zisti_strazenie() -> Strazenie {
    strazenie_okna(najdi_kartu())
}

/// Opýta sa skrytého okna karty, čaká najviac 200 ms.
pub fn strazenie_okna(h: HWND) -> Strazenie {
    if h == 0 {
        return Strazenie::Nebezi;
    }
    let mut o = 0usize;
    match unsafe { SendMessageTimeoutW(h, WM_STRAZI, 0, 0, SMTO_ABORTIFHUNG, 200, &mut o) } {
        0 => Strazenie::Nezistene,
        _ => match o {
            1 => Strazenie::Strazi,
            2 => Strazenie::BezPriecinka,
            _ => Strazenie::Nezistene,
        },
    }
}

/// Sledovaný priečinok: WHENCE_DOWNLOADS_DIR (testy), inak Stiahnuté podľa Windows.
pub fn sledovany_priecinok() -> Option<std::path::PathBuf> {
    std::env::var_os("WHENCE_DOWNLOADS_DIR").filter(|p| !p.is_empty()).map(std::path::PathBuf::from).or_else(priecinok_stiahnute)
}

/// Sledovaný priečinok ako text pre človeka.
pub fn meno_priecinka() -> String {
    sledovany_priecinok().map(|p| p.display().to_string()).unwrap_or_else(|| tr!("Stiahnuté", "Downloads").into())
}

/// Povie bežiacej karte, že sa nastavenia zmenili (ak karta nebeží, nič sa nestane).
pub fn oznam_karte() {
    let h = najdi_kartu();
    if h != 0 {
        unsafe { PostMessageW(h, WM_NASTAVENIA, 0, 0) };
    }
}

/// Spustí kartu na pozadí v samostatnom procese; keď už beží, nový proces hneď skončí.
pub fn spusti_na_pozadi() -> Result<(), String> {
    ffi::spusti_seba(&["--background"]).map_err(|e| tr!("Kartu na pozadí sa nepodarilo spustiť: {}", "The background card could not be started: {}", e))
}

/// Mutex jediného procesu; None, keď karta beží aj po CAKANIE_NA_PREDOSLU.
fn ziskaj_mutex() -> Option<HANDLE> {
    let meno = ws(&format!("{MENO_MUTEXU}{}", pripona()));
    let zaciatok = std::time::Instant::now();
    loop {
        let m = unsafe { CreateMutexW(std::ptr::null(), 0, meno.as_ptr()) };
        if m == 0 {
            return None;
        }
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return Some(m);
        }
        unsafe { CloseHandle(m) };
        if zaciatok.elapsed() >= CAKANIE_NA_PREDOSLU {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Beží ako karta na pozadí; vráti kód procesu (0 iný proces už beží alebo sledovanie je vypnuté, 3 chyba).
pub fn spusti() -> i32 {
    let Some(mutex) = ziskaj_mutex() else { return 0 };
    let priecinok = nastavenia::priecinok();
    if let (Some(po), Ok(exe)) = (po_spusteni::priecinok(), std::env::current_exe()) {
        let _ = po_spusteni::podla_nastaveni(&po, &exe, &priecinok);
    }
    let nast = nastavenia::Nastavenia::nacitaj(&priecinok);
    if !nast.sledovat_stiahnute {
        return 0;
    }

    let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let kurzor = unsafe { LoadCursorW(0, IDC_ARROW) };
    for (meno, proc_) in [(TRIEDA_SPRAVY, proc_spravy as WNDPROC), (TRIEDA_KARTY, proc_karty as WNDPROC)] {
        let m = ws(meno);
        let c = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(proc_),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: 0,
            hCursor: kurzor,
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: m.as_ptr(),
            hIconSm: 0,
        };
        unsafe { RegisterClassExW(&c) };
    }
    // skryté okno najvyššej úrovne (nie len na správy), aby dostalo WM_SETTINGCHANGE a WM_DISPLAYCHANGE
    let sprava = unsafe {
        CreateWindowExW(WS_EX_TOOLWINDOW, ws(TRIEDA_SPRAVY).as_ptr(), ws(&format!("Whence{}", pripona())).as_ptr(), WS_POPUP, 0, 0, 0, 0, 0, 0, inst, std::ptr::null_mut())
    };
    if sprava == 0 {
        return 3;
    }
    let (tx_ziadost, rx_ziadost) = mpsc::channel::<std::path::PathBuf>();
    let (tx_odp, rx_odp) = mpsc::channel::<Odpoved>();
    let (plocha_dpi, svetla) = (pracovna_plocha().1, svetla_tema());
    let odvolanie = Arc::new(AtomicBool::new(nast.odvolanie));
    STAV.with(|s| {
        *s.borrow_mut() = Some(Stav {
            prijem: rx_odp,
            karty: Vec::new(),
            rad: Rad::default(),
            tema: Tema::nova(!svetla),
            dpi: plocha_dpi,
            typy: nast.typy.clone(),
            odvolanie: odvolanie.clone(),
            mutex,
        })
    });

    let typy = nast.typy.clone();
    let sledovanie = std::thread::Builder::new().name("sledovanie".into()).stack_size(256 * 1024).spawn(move || {
        let posli = |p| {
            let _ = tx_ziadost.send(p);
        };
        let stav = |strazi: bool| {
            let novy = if strazi { 1 } else { 2 };
            if STAV_SLEDOVANIA.swap(novy, Ordering::Relaxed) != novy {
                unsafe { PostMessageW(sprava, WM_PRIECINOK, 0, 0) };
            }
        };
        stiahnute::sleduj_stale(&sledovany_priecinok, &typy, &posli, &stav)
    });
    let en = crate::jazyk::en();
    let rozbor = std::thread::Builder::new().name("rozbor".into()).stack_size(1024 * 1024).spawn(move || {
        crate::jazyk::nastav(en);
        let mut poradie = 0u64;
        for p in rx_ziadost {
            poradie += 1;
            let odv = odvolanie.load(Ordering::Relaxed);
            let Some(karta) = karta_suboru(&p, odv) else { continue };
            if tx_odp.send(Odpoved { poradie, karta }).is_err() {
                break;
            }
            unsafe { PostMessageW(sprava, WM_VYSLEDOK, 0, 0) };
        }
    });
    // bez týchto vlákien by proces bežal a nestrážil nič
    if sledovanie.is_err() || rozbor.is_err() {
        return 3;
    }

    uvolni_pamat();
    let mut m = MSG::default();
    unsafe {
        while GetMessageW(&mut m, 0, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    0
}

/// Karta pre dostiahnutý súbor. Súbor, ktorý sa nedá prečítať (drží ho iný program), sa skúsi ešte raz po 2 s a potom
/// to povie sivá karta; súbor, ktorý už nie je na disku, kartu nemá.
fn karta_suboru(p: &std::path::Path, odvolanie: bool) -> Option<Karta> {
    let cesta = p.to_string_lossy();
    let mut chyba = String::new();
    for pokus in 0..2 {
        if pokus > 0 {
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        match analyza::rozober(&cesta, &Volby::default(), odvolanie, None) {
            Ok(r) => return Some(karta::z_rozboru(&r)),
            Err(_) if !p.is_file() => return None,
            Err(e) => chyba = e.veta,
        }
    }
    Some(karta::oznam_suboru(&cesta, &chyba))
}

/// Prijme odpovede rozboru: novú kartu pridá dole, kartu tej istej cesty nahradí, staršiu odpoveď zahodí.
fn prijmi_odpovede() {
    let mut nove: Vec<Odpoved> = Vec::new();
    STAV.with(|s| {
        if let Ok(mut st) = s.try_borrow_mut() {
            if let Some(st) = st.as_mut() {
                while let Ok(o) = st.prijem.try_recv() {
                    nove.push(o);
                }
            }
        }
    });
    for o in nove {
        let mut vytvor = false;
        STAV.with(|s| {
            let mut b = s.borrow_mut();
            let Some(st) = b.as_mut() else { return };
            if !st.rad.prijmi(&o.karta.cesta, o.poradie) {
                return;
            }
            if let Some(k) = st.karty.iter_mut().find(|k| k.karta.cesta.eq_ignore_ascii_case(&o.karta.cesta)) {
                k.karta = o.karta.clone();
                k.zmiznutie = None;
            } else {
                vytvor = true;
            }
        });
        if vytvor {
            pridaj_kartu(o.karta);
        }
    }
    aktualizuj();
}

/// Vytvorí okno novej karty a zaradí ju dole pri lište (polohu a zobrazenie rieši `aktualizuj`).
fn pridaj_kartu(karta: Karta) {
    let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let styl = WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    let h = unsafe { CreateWindowExW(styl, ws(TRIEDA_KARTY).as_ptr(), ws("Whence").as_ptr(), WS_POPUP, 0, 0, 0, 0, 0, 0, inst, std::ptr::null_mut()) };
    if h == 0 {
        return;
    }
    STAV.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.karty.insert(0, OknoKarty { hwnd: h, karta, zmiznutie: None, nad: None, mys_nad: false, rozlozenie: Rozlozenie::default() });
        }
    });
}

/// Okno karty o nedostupnom priečinku, keď je otvorené.
fn karta_priecinka() -> Option<HWND> {
    STAV.with(|s| s.borrow().as_ref()?.karty.iter().find(|k| k.karta.cesta == karta::KLUC_PRIECINKA).map(|k| k.hwnd))
}

/// Priečinok sa stratil alebo vrátil: pri strate sa po PRIECINOK_PO_MS ukáže karta, po návrate sa zavrie sama.
fn zmena_priecinka(h: HWND) {
    if STAV_SLEDOVANIA.load(Ordering::Relaxed) == 2 {
        unsafe { SetTimer(h, CASOVAC_PRIECINKA, PRIECINOK_PO_MS, std::ptr::null()) };
        return;
    }
    unsafe { KillTimer(h, CASOVAC_PRIECINKA) };
    if let Some(k) = karta_priecinka() {
        zatvor(Some(k));
    }
}

/// Plán pre jedno okno karty (vykoná sa mimo požičania stavu, lebo SetWindowPos posiela správy synchrónne).
struct Plan {
    hwnd: HWND,
    poloha: Option<(i32, i32, i32, i32)>,
    casovac: Option<u64>,
}

/// Rozloží karty podľa pracovnej plochy, DPI a témy, ukáže ich a spustí časovače.
fn aktualizuj() {
    let (plocha, dpi) = pracovna_plocha();
    let tmava = !svetla_tema();
    let mut plany: Vec<Plan> = Vec::new();
    let mut tema = Tema::nova(tmava);
    STAV.with(|s| {
        let mut b = s.borrow_mut();
        let Some(st) = b.as_mut() else { return };
        st.dpi = dpi;
        st.tema = Tema::nova(tmava);
        tema = st.tema;
        let sc = mierka(dpi);
        let Some(meraj) = Platno::new(1, 1) else { return };
        let pis = Pisma::nove(sc);
        for k in st.karty.iter_mut() {
            k.rozlozenie = vzhlad::rozloz(&meraj, &k.karta, &pis, sc);
        }
        let vysky: Vec<i32> = st.karty.iter().map(|k| k.rozlozenie.h).collect();
        let polohy = karta::polohy((plocha.left, plocha.top, plocha.right, plocha.bottom), dpi, &vysky);
        let t = teraz();
        for (k, p) in st.karty.iter_mut().zip(polohy) {
            let poloha = p.map(|(x, y)| (x, y, k.rozlozenie.w, k.rozlozenie.h));
            if poloha.is_some() && k.zmiznutie.is_none() {
                k.zmiznutie = Some(Zmiznutie::pre_kartu(&k.karta, t));
            }
            let casovac = if poloha.is_some() { k.zmiznutie.as_ref().and_then(|z| z.zostava(t)) } else { None };
            plany.push(Plan { hwnd: k.hwnd, poloha, casovac });
        }
    });
    for p in plany {
        unsafe {
            match p.poloha {
                Some((x, y, w, h)) => {
                    nastav_ram(p.hwnd, &tema);
                    SetWindowPos(p.hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    InvalidateRect(p.hwnd, std::ptr::null(), 0);
                }
                None => {
                    ShowWindow(p.hwnd, 0);
                }
            }
            KillTimer(p.hwnd, CASOVAC_ZMIZNUTIA);
            if let Some(ms) = p.casovac {
                SetTimer(p.hwnd, CASOVAC_ZMIZNUTIA, ms.clamp(50, 60_000) as u32, std::ptr::null());
            }
        }
    }
}

/// Zaoblené rohy, tmavý rám a farba okraja.
fn nastav_ram(h: HWND, t: &Tema) {
    let tmava: BOOL = t.tmava as BOOL;
    let roh = DWMWCP_ROUND;
    let farba = crate::kresba::cref(t.okraj_okna);
    unsafe {
        DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &tmava as *const BOOL as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &roh as *const u32 as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &farba as *const u32 as *const _, 4);
    }
}

/// Zavrie jednu kartu (alebo všetky); ostatné sa posunú nadol. Bez kariet sa uvoľní pamäť.
fn zatvor(hwnd: Option<HWND>) {
    let mut zrus: Vec<HWND> = Vec::new();
    let mut prazdne = false;
    STAV.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.karty.retain(|k| {
                let ide = hwnd.is_none_or(|h| h == k.hwnd);
                if ide {
                    zrus.push(k.hwnd);
                }
                !ide
            });
            prazdne = st.karty.is_empty();
        }
    });
    for h in zrus {
        unsafe { DestroyWindow(h) };
    }
    aktualizuj();
    if prazdne {
        uvolni_pamat();
    }
}

unsafe extern "system" fn proc_spravy(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_VYSLEDOK => {
            prijmi_odpovede();
            0
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED => {
            aktualizuj();
            DefWindowProcW(h, m, w, l)
        }
        WM_NASTAVENIA => {
            prevezmi_nastavenia();
            0
        }
        WM_STRAZI => STAV_SLEDOVANIA.load(Ordering::Relaxed) as LRESULT,
        WM_PRIECINOK => {
            zmena_priecinka(h);
            0
        }
        WM_TIMER if w == CASOVAC_PRIECINKA => {
            KillTimer(h, CASOVAC_PRIECINKA);
            if STAV_SLEDOVANIA.load(Ordering::Relaxed) == 2 && karta_priecinka().is_none() {
                pridaj_kartu(karta::oznam_priecinka(&meno_priecinka()));
                aktualizuj();
            }
            0
        }
        // whence.exe --quit zavrie kartu cez WM_CLOSE
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// Čo urobiť po zmene nastavení v okne nastavení.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zmena {
    /// Len odvolanie alebo spúšťanie s Windows (odkaz rieši okno nastavení): stačí bežiaci proces.
    Prevziat,
    /// Sledovanie vypnuté: karta skončí.
    Skoncit,
    /// Iné typy: sledovanie sa spustí znova novým procesom.
    Restart,
}

pub fn posud_zmenu(stare_typy: &[String], nove: &nastavenia::Nastavenia) -> Zmena {
    if !nove.sledovat_stiahnute {
        Zmena::Skoncit
    } else if stare_typy != nove.typy.as_slice() {
        Zmena::Restart
    } else {
        Zmena::Prevziat
    }
}

/// Prevezme nastavenia zapísané oknom nastavení (správa WM_NASTAVENIA).
fn prevezmi_nastavenia() {
    // poškodený súbor nič nemení, karta stráži ďalej podľa posledných platných nastavení
    let Some(nast) = nastavenia::Nastavenia::nacitaj_platne(&nastavenia::priecinok()) else { return };
    let Some((zmena, mutex)) = STAV.with(|s| {
        let b = s.borrow();
        let st = b.as_ref()?;
        st.odvolanie.store(nast.odvolanie, Ordering::Relaxed);
        Some((posud_zmenu(&st.typy, &nast), st.mutex))
    }) else {
        return;
    };
    match zmena {
        Zmena::Prevziat => {}
        Zmena::Skoncit => unsafe { PostQuitMessage(0) },
        Zmena::Restart => {
            // nový proces čaká na mutex; keď sa nedá spustiť, táto karta stráži ďalej
            if spusti_na_pozadi().is_ok() {
                unsafe {
                    CloseHandle(mutex);
                    PostQuitMessage(0);
                }
            }
        }
    }
}

/// Podrobnosti: okno rozboru v samostatnom procese (whence.exe --analyze <súbor>), aby karta ostala ľahká.
fn ukaz_podrobnosti(k: &Karta) {
    if k.oznam == Some(Oznam::Priecinok) {
        let _ = ffi::spusti_seba(&["--settings"]);
        return;
    }
    let odv = STAV.with(|s| s.borrow().as_ref().map(|st| st.odvolanie.load(Ordering::Relaxed))).unwrap_or(false);
    let mut a = vec!["--analyze", k.cesta.as_str()];
    if odv {
        a.push("--revocation");
    }
    let _ = ffi::spusti_seba(&a);
}

fn karta_okna<R>(h: HWND, f: impl FnOnce(&mut OknoKarty, &Stav) -> R) -> Option<R> {
    STAV.with(|s| {
        let mut b = s.try_borrow_mut().ok()?;
        let st = b.as_mut()?;
        let i = st.karty.iter().position(|k| k.hwnd == h)?;
        let mut k = st.karty.remove(i);
        let r = f(&mut k, st);
        st.karty.insert(i, k);
        Some(r)
    })
}

unsafe extern "system" fn proc_karty(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => MA_NOACTIVATE,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            karta_okna(h, |k, st| {
                let sc = mierka(st.dpi);
                let r = &k.rozlozenie;
                if let Some(p) = Platno::new(r.w, r.h) {
                    let pis = Pisma::nove(sc);
                    vzhlad::kresli(&p, &k.karta, &st.tema, &pis, r, sc, k.nad);
                    BitBlt(dc, 0, 0, r.w, r.h, p.dc, 0, 0, SRCCOPY);
                }
            });
            EndPaint(h, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = (loword(l), hiword(l));
            let zmena = karta_okna(h, |k, _| {
                let mut prekresli = false;
                if !k.mys_nad {
                    k.mys_nad = true;
                    if let Some(z) = k.zmiznutie.as_mut() {
                        z.mys_vosla(teraz());
                    }
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                }
                let nad = k.rozlozenie.ciel(x, y);
                if nad != k.nad {
                    k.nad = nad;
                    prekresli = true;
                }
                prekresli
            });
            KillTimer(h, CASOVAC_ZMIZNUTIA);
            if zmena == Some(true) {
                InvalidateRect(h, std::ptr::null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            let ms = karta_okna(h, |k, _| {
                k.mys_nad = false;
                k.nad = None;
                let t = teraz();
                k.zmiznutie.as_mut().and_then(|z| {
                    z.mys_odisla(t);
                    z.zostava(t)
                })
            });
            InvalidateRect(h, std::ptr::null(), 0);
            if let Some(Some(ms)) = ms {
                SetTimer(h, CASOVAC_ZMIZNUTIA, ms.clamp(50, 60_000) as u32, std::ptr::null());
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = (loword(l), hiword(l));
            let co = karta_okna(h, |k, _| (k.rozlozenie.ciel(x, y), k.karta.clone(), k.rozlozenie.viac));
            match co {
                Some((Some(Ciel::Krizik | Ciel::Zavriet), _, _)) => zatvor(Some(h)),
                Some((Some(Ciel::Podrobnosti), k, _)) => ukaz_podrobnosti(&k),
                Some((Some(Ciel::Viac), k, o)) => {
                    let menu = CreatePopupMenu();
                    let prva = if k.oznam == Some(Oznam::Priecinok) { tr!("Nastavenia", "Settings") } else { tr!("Podrobnosti", "Details") };
                    AppendMenuW(menu, MF_STRING, 1, ws(prva).as_ptr());
                    AppendMenuW(menu, MF_STRING, 2, ws(tr!("Zavrieť všetky karty", "Close all cards")).as_ptr());
                    let mut bod = POINT { x: o.x, y: o.y + o.h };
                    ClientToScreen(h, &mut bod);
                    SetForegroundWindow(h);
                    let volba = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, bod.x, bod.y, 0, h, std::ptr::null());
                    DestroyMenu(menu);
                    match volba {
                        1 => ukaz_podrobnosti(&k),
                        2 => zatvor(None),
                        _ => {}
                    }
                }
                _ => {}
            }
            0
        }
        WM_TIMER if w == CASOVAC_ZMIZNUTIA => {
            KillTimer(h, CASOVAC_ZMIZNUTIA);
            let t = teraz();
            let stav = karta_okna(h, |k, _| k.zmiznutie.as_ref().map(|z| (z.vyprsala(t), z.zostava(t))));
            match stav {
                Some(Some((true, _))) => zatvor(Some(h)),
                Some(Some((false, Some(ms)))) => {
                    SetTimer(h, CASOVAC_ZMIZNUTIA, ms.clamp(50, 60_000) as u32, std::ptr::null());
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            zatvor(Some(h));
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

// --- Voľba --snapshot -------------------------------------------------------------------------------------

/// `--snapshot <scena> <cesta.png> [--theme light|dark] [--scale 1|1.25|1.5|2]`: vykreslí kartu s ukážkovými
/// vymyslenými údajmi do PNG bez zobrazenia na obrazovke. Vráti vetu pre výpis.
pub fn snimka_z_argumentov(a: &[String]) -> Result<String, String> {
    let pouzitie = tr!(
        "Použitie: whence --snapshot card-green|card-red|card-grey|card-grey-signature|card-no-folder|analysis-green|analysis-red|analysis-grey|analysis-grey-signature|analysis-progress|settings|settings-revocation|welcome <cesta.png> [--theme light|dark] [--scale 1|1.25|1.5|2]",
        "Usage: whence --snapshot card-green|card-red|card-grey|card-grey-signature|card-no-folder|analysis-green|analysis-red|analysis-grey|analysis-grey-signature|analysis-progress|settings|settings-revocation|welcome <file.png> [--theme light|dark] [--scale 1|1.25|1.5|2]"
    );
    let (Some(scena), Some(cesta)) = (a.first(), a.get(1)) else { return Err(pouzitie.into()) };
    let mut tmava = !svetla_tema();
    let mut s = 1.0f32;
    let mut i = 2;
    while i < a.len() {
        match (a[i].as_str(), a.get(i + 1).map(String::as_str)) {
            ("--theme", Some("light")) => tmava = false,
            ("--theme", Some("dark")) => tmava = true,
            ("--scale", Some(m)) => {
                s = m.replace(',', ".").parse::<f32>().ok().filter(|m| (0.5..=4.0).contains(m)).ok_or_else(|| tr!("Mierka {} nie je číslo od 0,5 do 4.", "Scale {} is not a number from 0.5 to 4.", m))?;
            }
            _ => return Err(pouzitie.into()),
        }
        i += 2;
    }
    let obraz = if scena.starts_with("analysis-") {
        let o = crate::okno_rozboru::ukazka(scena).ok_or_else(|| tr!("Scénu {} Whence nepozná. {}", "Whence does not know the scene {}. {}", scena, pouzitie))?;
        crate::okno::obraz(&o, tmava, s)
    } else if scena == "settings" || scena == "settings-revocation" {
        let n = nastavenia::Nastavenia { odvolanie: scena == "settings-revocation", ..Default::default() };
        let o = crate::okno_nastaveni::OknoNastaveni::ukazka(n, None);
        crate::okno::obraz(&o, tmava, s)
    } else if scena == "welcome" {
        crate::okno::obraz(&crate::okno_uvitanie::OknoUvitanie::ukazka(), tmava, s)
    } else if scena == "card-no-folder" {
        vzhlad::obraz_karty(&karta::oznam_priecinka(r"E:\Downloads"), tmava, s)
    } else {
        let r = karta::ukazka(scena).ok_or_else(|| tr!("Scénu {} Whence nepozná. {}", "Whence does not know the scene {}. {}", scena, pouzitie))?;
        let k = karta::z_rozboru(&r);
        vzhlad::obraz_karty(&k, tmava, s)
    };
    let (px, w, h) = obraz.ok_or(tr!("Plátno sa nepodarilo vytvoriť.", "Could not create the canvas."))?;
    let png = crate::kresba::png(&px, w, h);
    std::fs::write(cesta, png).map_err(|e| tr!("Snímku {} sa nepodarilo zapísať: {}", "Could not write the snapshot {}: {}", cesta, e))?;
    let tema = if tmava { tr!("tmavá téma", "dark theme") } else { tr!("svetlá téma", "light theme") };
    Ok(tr!("Snímka {} ({}, mierka {}) uložená do {}, {} × {} px.", "Snapshot {} ({}, scale {}) saved to {}, {} × {} px.", scena, tema, s, cesta, w, h))
}

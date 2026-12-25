// Spoločné okno uvítania, rozboru a nastavení v štýle Nastavení Windows 11. Štandardný titulok Windows (DWM kreslí rám, tmavý titulok cez DWMWA_USE_IMMERSIVE_DARK_MODE). Pozadie je Mica
// (DWMWA_SYSTEMBACKDROP_TYPE 2 a rám rozšírený do klientskej oblasti, plochy vo farbe mica idú priehľadné); keď ho
// DWM neprijme, plná farba mica a titulok mica_titul cez DWMWA_CAPTION_COLOR. Snímky --snapshot sú vždy s plnou
// farbou. Obsah sa kreslí GDI do pamäťovej bitmapy (kresba.rs) pri skutočnom DPI okna, posúva sa kolieskom, päta
// ostáva dole. Tab a Shift+Tab prechádzajú tlačidlá, medzerník a Enter stlačia to s rámikom.
//
// Okno je jedno na proces, správanie dodá Appka.
use crate::karta::Stav;
use crate::kresba::{mix, Obd, Pismo, Platno};
use crate::vzhlad::{self, Tema};
use crate::w32::*;
use std::cell::RefCell;

pub const TRIEDA_OKNA: &str = "ARLing.Whence.Okno";
pub const CASOVAC_ANIMACIE: usize = 7;

/// Štýl kúska textu v riadku.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Styl {
    Text,
    Text2,
    Mono,
    Tucny,
    Ok,
    Zle,
    /// Znak písma Segoe Fluent Icons vo farbe stavu.
    Znak(Stav),
    /// Plný kruh stavu 16 px ako na karte (text kúska sa nekreslí).
    Kruh(Stav),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Kus {
    pub text: String,
    pub styl: Styl,
}

pub fn kus(text: impl Into<String>, styl: Styl) -> Kus {
    Kus { text: text.into(), styl }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ovladac {
    Ziadny,
    /// Malé tlačidlo vpravo v riadku (id, text, znak Segoe Fluent Icons).
    Tlacidlo { id: u32, text: String, ikona: Option<&'static str> },
    /// Prepínač Windows 11 so slovom Zapnuté alebo Vypnuté.
    Prepinac { id: u32, zapnute: bool },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Riadok {
    pub kluc: String,
    pub hodnota: Vec<Kus>,
    pub ovladac: Ovladac,
    /// Čipy pod hodnotou (id, text, vybraný), napríklad sledované typy.
    pub cipy: Vec<(u32, String, bool)>,
}

pub fn riadok(kluc: impl Into<String>, hodnota: Vec<Kus>) -> Riadok {
    Riadok { kluc: kluc.into(), hodnota, ovladac: Ovladac::Ziadny, cipy: Vec::new() }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prvok {
    /// Ikona súboru, meno a poznámka pod ním.
    Subor { meno: String, pozn: String },
    /// Ikona appky, nadpis a poznámka (okno nastavení).
    Appka { meno: String, pozn: String },
    /// Veľká pečať stavu.
    Pecat { stav: Stav, titul: String, veta: String },
    /// Priebeh rozboru (sivá pečať s pohyblivým pásikom, faza 0 až 1).
    Priebeh { titul: String, veta: String, faza: f32 },
    Skupina(String),
    Blok(Vec<Riadok>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TlacidloPaty {
    pub id: u32,
    pub text: String,
    pub ikona: Option<&'static str>,
    pub akcent: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pata {
    pub napoveda: String,
    pub tlacidla: Vec<TlacidloPaty>,
}

pub enum Akcia {
    Nic,
    Prekresli,
    /// Prekreslí a odroluje na začiatok obsahu, kde je hlásenie o chybe.
    PrekresliZhora,
    Zavri,
    /// Otvorí systémový výber súboru a vybraný súbor ukáže v novom okne rozboru.
    VyberSubor,
}

/// Správanie jedného okna.
pub trait Appka {
    fn titul(&self) -> String;
    /// Šírka okna v logických px pri 100 %.
    fn sirka(&self) -> i32;
    fn obsah(&self) -> Vec<Prvok>;
    fn pata(&self) -> Pata;
    fn klik(&mut self, id: u32, h: HWND) -> Akcia;
    /// Okno vzniklo (appka si zapamätá HWND a môže spustiť vlákno).
    fn start(&mut self, _h: HWND) {}
    /// Správa WM_APP + n z vlákna; vráti true, keď sa má prekresliť.
    fn sprava(&mut self, _m: u32, _w: WPARAM, _l: LPARAM) -> bool {
        false
    }
    /// Tlačidlo, ktoré stlačí Enter, keď nie je vybrané žiadne klávesou Tab.
    fn enter(&self) -> Option<u32> {
        self.pata().tlacidla.iter().find(|t| t.akcent).map(|t| t.id)
    }
    /// Okno sa stalo aktívnym; vráti true, keď sa má prekresliť.
    fn aktivne(&mut self) -> bool {
        false
    }
    /// Tik animácie (každých 33 ms, kým vracia true).
    fn tik(&mut self) -> bool {
        false
    }
    /// Má bežať animácia?
    fn animuje(&self) -> bool {
        false
    }
}

// --- Farby a písma okna -----------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub struct Farby {
    pub t: Tema,
    pub mica: u32,
    pub mica_titul: u32,
    pub karta: u32,
    pub karta_okraj: (u32, f32),
    pub text: u32,
    pub text2: u32,
    pub text3: u32,
    pub akcent: u32,
    pub na_akcente: u32,
}

impl Farby {
    pub fn nove(tmava: bool) -> Farby {
        let t = Tema::nova(tmava);
        if tmava {
            let mica = 0x202020;
            Farby {
                t,
                mica,
                mica_titul: 0x1C1C1C,
                karta: mix(mica, 0xFFFFFF, 0.0512),
                karta_okraj: (0x000000, 0.10),
                text: 0xFFFFFF,
                text2: mix(mica, 0xFFFFFF, 0.786),
                text3: mix(mica, 0xFFFFFF, 0.544),
                akcent: 0x4CC2FF,
                na_akcente: 0x000000,
            }
        } else {
            let mica = 0xF3F3F3;
            Farby {
                t,
                mica,
                mica_titul: 0xEEEEEE,
                karta: mix(mica, 0xFFFFFF, 0.70),
                karta_okraj: (0x000000, 0.0578),
                text: mix(mica, 0x000000, 0.894),
                text2: mix(mica, 0x000000, 0.6063),
                text3: mix(mica, 0x000000, 0.4458),
                akcent: 0x005FB8,
                na_akcente: 0xFFFFFF,
            }
        }
    }
}

pub struct Pisma {
    pub nadpis: Pismo,
    pub pecat_titul: Pismo,
    pub pecat_veta: Pismo,
    pub skupina: Pismo,
    pub riadok: Pismo,
    pub tucny: Pismo,
    pub mono: Pismo,
    pub maly: Pismo,
    pub tlac: Pismo,
    pub ikony14: Pismo,
    pub ikony12: Pismo,
    pub ikony10: Pismo,
    pub s: f32,
}

/// Cascadia Mono je vo Windows 11 len s Terminálom; bez nej Consolas.
fn mono_pismo() -> &'static str {
    let windir = std::env::var_os("WINDIR").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let lokal = crate::ffi::lokalny_priecinok().parent().map(|p| p.join(r"Microsoft\Windows\Fonts\CascadiaMono.ttf"));
    if windir.join(r"Fonts\CascadiaMono.ttf").exists() || lokal.is_some_and(|p| p.exists()) {
        "Cascadia Mono"
    } else {
        "Consolas"
    }
}

impl Pisma {
    pub fn nove(s: f32) -> Pisma {
        let v = |px: f32| (px * s).round() as i32;
        let t = "Segoe UI Variable Text";
        let q = CLEARTYPE_QUALITY;
        Pisma {
            nadpis: Pismo::s_menom("Segoe UI Variable Display", v(20.0), 600, q),
            pecat_titul: Pismo::s_menom(t, v(16.0), 600, q),
            pecat_veta: Pismo::s_menom(t, v(13.0), 400, q),
            skupina: Pismo::s_menom(t, v(14.0), 600, q),
            riadok: Pismo::s_menom(t, v(13.0), 400, q),
            tucny: Pismo::s_menom(t, v(13.0), 600, q),
            mono: Pismo::s_menom(mono_pismo(), v(12.0), 400, q),
            maly: Pismo::s_menom(t, v(12.0), 400, q),
            tlac: Pismo::s_menom(t, v(14.0), 400, q),
            ikony14: Pismo::s_menom("Segoe Fluent Icons", v(14.0), 400, ANTIALIASED_QUALITY),
            ikony12: Pismo::s_menom("Segoe Fluent Icons", v(12.0), 400, ANTIALIASED_QUALITY),
            ikony10: Pismo::s_menom("Segoe Fluent Icons", v(10.0), 400, ANTIALIASED_QUALITY),
            s,
        }
    }

    fn pre(&self, s: Styl) -> &Pismo {
        match s {
            Styl::Mono => &self.mono,
            Styl::Tucny | Styl::Ok | Styl::Zle => &self.tucny,
            Styl::Znak(_) | Styl::Kruh(_) => &self.ikony12,
            _ => &self.riadok,
        }
    }
}

fn v(px: f32, s: f32) -> i32 {
    (px * s).round() as i32
}

fn farba_stylu(f: &Farby, s: Styl) -> u32 {
    match s {
        Styl::Text | Styl::Mono | Styl::Tucny => f.text,
        Styl::Text2 | Styl::Kruh(_) => f.text2,
        Styl::Ok | Styl::Znak(Stav::Zelena) => f.t.ok,
        Styl::Zle | Styl::Znak(Stav::Cervena) => f.t.zle,
        Styl::Znak(Stav::Siva) => f.text2,
    }
}

// --- Zalomenie textu s rôznymi štýlmi ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Kusok {
    pub x: i32,
    pub riadok: usize,
    pub text: String,
    pub styl: Styl,
    pub w: i32,
}

/// Zalomí kúsky na šírku `w`: po slovách (medzera ostáva na konci slova), slovo dlhšie ako riadok po znakoch.
/// Vráti umiestnené kúsky a počet riadkov.
pub fn zalom(p: &Platno, pis: &Pisma, kusy: &[Kus], w: i32) -> (Vec<Kusok>, usize) {
    let mut o: Vec<Kusok> = Vec::new();
    let (mut x, mut r) = (0i32, 0usize);
    let mut medzera_za = 0i32;
    for k in kusy {
        let pismo = pis.pre(k.styl);
        let slova: Vec<&str> = if matches!(k.styl, Styl::Znak(_) | Styl::Kruh(_)) { vec![k.text.as_str()] } else { k.text.split_inclusive(' ').collect() };
        for slovo in slova {
            let sw = if matches!(k.styl, Styl::Kruh(_)) { v(16.0, pis.s) } else { p.sirka(pismo, slovo) };
            let bez = slovo.trim_end_matches(' ');
            let sw_bez = p.sirka(pismo, bez);
            if x > 0 && x + sw_bez > w {
                r += 1;
                x = 0;
            }
            if sw_bez > w {
                // príliš dlhé slovo (SHA-256): po znakoch
                let mut kus = String::new();
                for c in slovo.chars() {
                    let mut skuska = kus.clone();
                    skuska.push(c);
                    if x + p.sirka(pismo, &skuska) > w && !kus.is_empty() {
                        let kw = p.sirka(pismo, &kus);
                        o.push(Kusok { x, riadok: r, text: std::mem::take(&mut kus), styl: k.styl, w: kw });
                        r += 1;
                        x = 0;
                    }
                    kus.push(c);
                }
                if !kus.is_empty() {
                    let kw = p.sirka(pismo, &kus);
                    o.push(Kusok { x, riadok: r, text: kus, styl: k.styl, w: kw });
                    x += kw;
                }
                medzera_za = 0;
                continue;
            }
            if x == 0 && slovo.trim().is_empty() {
                continue;
            }
            o.push(Kusok { x, riadok: r, text: slovo.to_string(), styl: k.styl, w: sw });
            x += sw;
            medzera_za = sw - sw_bez;
        }
        // znak stavu má za sebou medzeru 6 px
        if matches!(k.styl, Styl::Znak(_) | Styl::Kruh(_)) {
            x += v(6.0, pis.s);
        }
    }
    let _ = medzera_za;
    let riadkov = if o.is_empty() { 0 } else { r + 1 };
    (o, riadkov)
}

// --- Rozloženie a kreslenie obsahu ------------------------------------------------------------------------------

/// Miesto, na ktoré sa dá kliknúť (v súradniciach obsahu).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ciel {
    pub o: Obd,
    pub id: u32,
}

/// Šírka malého tlačidla v riadku.
fn sirka_maleho(p: &Platno, pis: &Pisma, text: &str, ikona: bool, s: f32) -> i32 {
    v(10.0, s) * 2 + p.sirka(&pis.maly, text) + if ikona { v(14.0, s) + v(8.0, s) } else { 0 }
}

fn sirka_prepinaca(p: &Platno, pis: &Pisma, s: f32) -> i32 {
    let a = p.sirka(&pis.riadok, crate::tr!("Zapnuté", "On"));
    let b = p.sirka(&pis.riadok, crate::tr!("Vypnuté", "Off"));
    a.max(b) + v(12.0, s) + v(40.0, s)
}

/// Tlačidlo Fluent (aj akcentové) s voliteľným znakom.
#[allow(clippy::too_many_arguments)]
pub fn tlacidlo(p: &Platno, f: &Farby, o: Obd, text: &str, ikona: Option<&str>, pismo: &Pismo, pis_ik: &Pismo, akcent: bool, nad: bool, s: f32) {
    let pol = 4.0 * s;
    let hr = v(1.0, s).max(1);
    let t = &f.t;
    if akcent {
        let c = if nad { mix(f.akcent, f.mica, 0.10) } else { f.akcent };
        p.tvar(o, pol, mix(c, 0x000000, 0.40), 1.0);
        p.tvar(Obd { x: o.x, y: o.y, w: o.w, h: o.h - hr }, pol, c, 1.0);
    } else {
        // pozadie pod tlačidlom (karta skupiny alebo päta) a z neho nepriehľadné farby
        let pozadie = p.pixel(o.x + o.w / 2, o.y + o.h / 2);
        let (pod, okraj, spodok) = vzhlad::farby_tlacidla(t, pozadie);
        p.tvar(o, pol, spodok, 1.0);
        p.tvar(Obd { x: o.x, y: o.y, w: o.w, h: o.h - hr }, pol, okraj, 1.0);
        let vnutro = Obd { x: o.x + hr, y: o.y + hr, w: o.w - 2 * hr, h: o.h - 2 * hr };
        p.tvar(vnutro, (pol - hr as f32).max(0.0), pod, 1.0);
        if nad {
            p.tvar(vnutro, (pol - hr as f32).max(0.0), f.text, if t.tmava { 0.045 } else { 0.03 });
        }
    }
    let farba = if akcent { f.na_akcente } else { f.text };
    let tw = p.sirka(pismo, text);
    let iw = if ikona.is_some() { p.sirka(pis_ik, ikona.unwrap_or("")) + v(8.0, s) } else { 0 };
    let x0 = o.x + (o.w - tw - iw) / 2;
    if let Some(ik) = ikona {
        p.text(pis_ik, farba, ik, Obd { x: x0, y: o.y, w: iw, h: o.h }, DT_VCENTER | DT_SINGLELINE);
    }
    p.text(pismo, farba, text, Obd { x: x0 + iw, y: o.y - v(1.0, s), w: tw + v(2.0, s), h: o.h }, DT_VCENTER | DT_SINGLELINE);
}

/// Prepínač Windows 11 (40 × 20) so slovom vľavo.
fn prepinac(p: &Platno, f: &Farby, pis: &Pisma, o: Obd, zapnute: bool, nad: bool, s: f32) {
    let slovo = if zapnute { crate::tr!("Zapnuté", "On") } else { crate::tr!("Vypnuté", "Off") };
    let sw = v(40.0, s);
    let sh = v(20.0, s);
    let sx = o.x + o.w - sw;
    let sy = o.y + (o.h - sh) / 2;
    p.text(&pis.riadok, f.text, slovo, Obd { x: o.x, y: o.y, w: sx - v(12.0, s) - o.x, h: o.h }, DT_VCENTER | DT_SINGLELINE);
    let pol = sh as f32 / 2.0;
    let ob = Obd { x: sx, y: sy, w: sw, h: sh };
    let gulka = if nad { 14.0 } else { 12.0 } * s / 2.0;
    if zapnute {
        let c = if nad { mix(f.akcent, f.mica, 0.10) } else { f.akcent };
        p.tvar(ob, pol, c, 1.0);
        p.kruh(sx as f32 + sw as f32 - 10.0 * s, sy as f32 + sh as f32 / 2.0, gulka, f.na_akcente);
    } else {
        p.tvar(ob, pol, f.text, if f.t.tmava { 0.0419 } else { 0.0241 });
        p.tvar_obrys(ob, pol, v(1.0, s).max(1) as f32, f.text2, 1.0);
        p.kruh(sx as f32 + 10.0 * s, sy as f32 + sh as f32 / 2.0, gulka, f.text2);
    }
}

/// Ikona súboru 40 × 40.
fn ikona_suboru(p: &Platno, f: &Farby, x: f32, y: f32, s: f32) {
    let b = |px: f32, py: f32| (x + px * s, y + py * s);
    let hr = 1.2 * s;
    p.ciara(&[b(9.0, 3.0), b(24.0, 3.0), b(33.0, 12.0), b(33.0, 35.0), b(31.0, 37.0), b(9.0, 37.0), b(7.0, 35.0), b(7.0, 5.0), b(9.0, 3.0)], hr, f.text3);
    p.ciara(&[b(24.0, 3.0), b(24.0, 10.0), b(26.0, 12.0), b(33.0, 12.0)], hr, f.text3);
    let a = 1.6 * s;
    p.ciara(&[b(13.5, 19.0), b(26.5, 19.0), b(28.0, 20.5), b(28.0, 28.5), b(26.5, 30.0), b(13.5, 30.0), b(12.0, 28.5), b(12.0, 20.5), b(13.5, 19.0)], a, f.akcent);
    p.ciara(&[b(12.0, 22.5), b(28.0, 22.5)], a, f.akcent);
}

/// Vnútorné rozmery riadku: výška, kúsky hodnoty, výška hodnoty aj s čipmi, šírka ovládača, čipy (relatívne).
struct MeranieRiadku {
    h: i32,
    kusky: Vec<Kusok>,
    hv: i32,
    ow: i32,
    cipy: Vec<Obd>,
}

fn meraj_riadok(p: &Platno, pis: &Pisma, r: &Riadok, sirka_bloku: i32, s: f32) -> MeranieRiadku {
    let pad = v(16.0, s);
    let kw = v(150.0, s);
    let ow = match &r.ovladac {
        Ovladac::Ziadny => 0,
        Ovladac::Tlacidlo { text, ikona, .. } => sirka_maleho(p, pis, text, ikona.is_some(), s),
        Ovladac::Prepinac { .. } => sirka_prepinaca(p, pis, s),
    };
    let hw = sirka_bloku - 2 * pad - kw - pad - if ow > 0 { ow + pad } else { 0 };
    let (kusky, riadkov) = zalom(p, pis, &r.hodnota, hw.max(v(40.0, s)));
    let lh = v(18.0, s);
    let mut hv = riadkov as i32 * lh;
    // čipy pod hodnotou
    let mut cipy = Vec::new();
    if !r.cipy.is_empty() {
        let ch = v(24.0, s);
        let medz = v(6.0, s);
        let (mut cx, mut cy) = (0, if hv > 0 { hv + v(8.0, s) } else { 0 });
        for (_, t, _) in &r.cipy {
            // miesto na fajku 12 px a medzeru 6 px majú všetky čipy, aby sa po kliknutí nič neposunulo;
            // okraj 9 px, aby sa 11 predvolených typov aj pri 125 % zmestilo do dvoch radov (6 a 5)
            let w = p.sirka(&pis.maly, t) + v(9.0, s) * 2 + v(12.0, s) + v(6.0, s);
            if cx > 0 && cx + w > hw {
                cx = 0;
                cy += ch + medz;
            }
            cipy.push(Obd { x: cx, y: cy, w, h: ch });
            cx += w + medz;
        }
        hv = cy + ch;
    }
    let hk = p.vyska_textu(&pis.riadok, &r.kluc, kw, DT_WORDBREAK | DT_EDITCONTROL | DT_LEFT);
    let ho = match &r.ovladac {
        Ovladac::Ziadny => 0,
        Ovladac::Tlacidlo { .. } => v(28.0, s),
        Ovladac::Prepinac { .. } => v(20.0, s),
    };
    let h = (v(8.0, s) * 2 + hv.max(hk).max(ho)).max(v(40.0, s));
    MeranieRiadku { h, kusky, hv, ow, cipy }
}

/// Kontext kreslenia: plátno na meranie a voliteľné plátno na kreslenie.
pub struct Kresba<'a> {
    pub meraj: &'a Platno,
    pub kresli: Option<&'a Platno>,
    pub f: &'a Farby,
    pub pis: &'a Pisma,
    pub s: f32,
    pub nad: Option<u32>,
    /// Prvok vybraný klávesou Tab.
    pub fokus: Option<u32>,
}

/// Rámik okolo prvku vybraného klávesou Tab (2 px, 2 px od okraja).
fn ram_fokusu(c: &Platno, f: &Farby, ciele: &[Ciel], fokus: Option<u32>, s: f32) {
    if let Some(t) = ciele.iter().find(|t| Some(t.id) == fokus) {
        let o = v(4.0, s);
        c.tvar_obrys(Obd { x: t.o.x - o, y: t.o.y - o, w: t.o.w + 2 * o, h: t.o.h + 2 * o }, 7.0 * s, v(2.0, s).max(2) as f32, f.text, 1.0);
    }
}

/// Rozloží (a pri `kresli` nakreslí) obsah do šírky `w` od y = 0. Vráti výšku a ciele klikov.
pub fn obsah(k: &Kresba, prvky: &[Prvok], w: i32) -> (i32, Vec<Ciel>) {
    let s = k.s;
    let p = k.meraj;
    let f = k.f;
    let pis = k.pis;
    let x0 = v(28.0, s);
    let sirka = w - 2 * x0;
    let mut y = v(8.0, s);
    let mut ciele = Vec::new();
    let mut predosly_blok = false;
    for prvok in prvky {
        match prvok {
            Prvok::Subor { meno, pozn } | Prvok::Appka { meno, pozn } => {
                y += v(6.0, s);
                let tx = x0 + v(40.0, s) + v(14.0, s);
                let tw = x0 + sirka - tx;
                let h1 = v(28.0, s);
                let h2 = p.vyska_textu(&pis.maly, pozn, tw, DT_WORDBREAK | DT_EDITCONTROL).max(v(16.0, s));
                let h = (h1 + h2).max(v(40.0, s));
                if let Some(c) = k.kresli {
                    let iy = (y + (h - v(40.0, s)) / 2) as f32;
                    if matches!(prvok, Prvok::Appka { .. }) {
                        vzhlad::ikona_appky(c, x0 as f32, iy, v(40.0, s) as f32);
                    } else {
                        ikona_suboru(c, f, x0 as f32, iy, s);
                    }
                    c.text(&pis.nadpis, f.text, meno, Obd { x: tx, y, w: tw, h: h1 }, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    c.text(&pis.maly, f.text2, pozn, Obd { x: tx, y: y + h1, w: tw, h: h2 }, DT_WORDBREAK | DT_EDITCONTROL);
                }
                y += h + v(18.0, s);
                predosly_blok = false;
            }
            Prvok::Pecat { .. } | Prvok::Priebeh { .. } => {
                let (stav, titul, veta, faza) = match prvok {
                    Prvok::Pecat { stav, titul, veta } => (*stav, titul, veta, None),
                    Prvok::Priebeh { titul, veta, faza } => (Stav::Siva, titul, veta, Some(*faza)),
                    _ => continue,
                };
                let (px_, py_) = (v(16.0, s), v(14.0, s));
                let tx = x0 + v(1.0, s) + px_ + v(22.0, s) + v(12.0, s);
                let tw = x0 + sirka - v(1.0, s) - px_ - tx;
                let h1 = v(22.0, s);
                let h2 = p.vyska_textu(&pis.pecat_veta, veta, tw, DT_WORDBREAK | DT_EDITCONTROL);
                let hp = if faza.is_some() { v(4.0, s) + v(12.0, s) } else { 0 };
                let h = v(1.0, s) * 2 + py_ * 2 + h1 + v(3.0, s) + h2 + hp;
                if let Some(c) = k.kresli {
                    let o = Obd { x: x0, y, w: sirka, h };
                    let (poz, kr) = match stav {
                        Stav::Zelena => (f.t.ok_pozadie, 1.0),
                        Stav::Cervena => (f.t.zle_pozadie, 1.0),
                        Stav::Siva => f.t.siva_pozadie,
                    };
                    c.tvar(o, 6.0 * s, poz, kr);
                    c.tvar_obrys(o, 6.0 * s, v(1.0, s).max(1) as f32, f.t.ciara.0, f.t.ciara.1);
                    let zy = y + v(1.0, s) + py_;
                    vzhlad::znak_stavu(c, &f.t, stav, (x0 + v(1.0, s) + px_) as f32, zy as f32, 1.1 * s);
                    c.text(&pis.pecat_titul, f.text, titul, Obd { x: tx, y: zy, w: tw, h: h1 }, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    c.text(&pis.pecat_veta, f.text, veta, Obd { x: tx, y: zy + h1 + v(3.0, s), w: tw, h: h2 }, DT_WORDBREAK | DT_EDITCONTROL);
                    if let Some(fz) = faza {
                        // neurčitý priebeh: pásik tretiny šírky sa posúva zľava doprava
                        let by = zy + h1 + v(3.0, s) + h2 + v(12.0, s);
                        let draha = Obd { x: tx, y: by, w: tw, h: v(3.0, s).max(2) };
                        c.tvar(draha, 1.5 * s, f.text, 0.12);
                        let pw = tw / 3;
                        let px = tx + ((tw + pw) as f32 * fz) as i32 - pw;
                        let l = px.max(tx);
                        let r = (px + pw).min(tx + tw);
                        if r > l {
                            c.tvar(Obd { x: l, y: by, w: r - l, h: draha.h }, 1.5 * s, f.akcent, 1.0);
                        }
                    }
                }
                y += h;
                predosly_blok = false;
            }
            Prvok::Skupina(t) => {
                y += v(18.0, s);
                if let Some(c) = k.kresli {
                    c.text(&pis.skupina, f.text, t, Obd { x: x0, y, w: sirka, h: v(20.0, s) }, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
                y += v(20.0, s) + v(6.0, s);
                predosly_blok = false;
            }
            Prvok::Blok(riadky) => {
                if predosly_blok {
                    y += v(8.0, s);
                }
                let merania: Vec<MeranieRiadku> = riadky.iter().map(|r| meraj_riadok(p, pis, r, sirka, s)).collect();
                let hr = v(1.0, s).max(1);
                let h: i32 = merania.iter().map(|m| m.h).sum::<i32>() + hr * (merania.len().saturating_sub(1) as i32) + 2 * hr;
                let o = Obd { x: x0, y, w: sirka, h };
                if let Some(c) = k.kresli {
                    c.tvar(o, 6.0 * s, f.karta, 1.0);
                    c.tvar_obrys(o, 6.0 * s, hr as f32, f.karta_okraj.0, f.karta_okraj.1);
                }
                let mut ry = y + hr;
                let pad = v(16.0, s);
                let kw = v(150.0, s);
                let lh = v(18.0, s);
                for (i, (r, m)) in riadky.iter().zip(merania.iter()).enumerate() {
                    if i > 0 {
                        if let Some(c) = k.kresli {
                            c.tvar(Obd { x: x0 + hr, y: ry, w: sirka - 2 * hr, h: hr }, 0.0, f.t.ciara.0, f.t.ciara.1);
                        }
                        ry += hr;
                    }
                    let kx = x0 + pad;
                    let hx = kx + kw + pad;
                    let vy = ry + (m.h - m.hv) / 2;
                    if let Some(c) = k.kresli {
                        let hk = p.vyska_textu(&pis.riadok, &r.kluc, kw, DT_WORDBREAK | DT_EDITCONTROL | DT_LEFT);
                        c.text(&pis.riadok, f.text2, &r.kluc, Obd { x: kx, y: ry + (m.h - hk) / 2, w: kw, h: hk }, DT_WORDBREAK | DT_EDITCONTROL | DT_LEFT);
                        for ks in &m.kusky {
                            if let Styl::Kruh(stav) = ks.styl {
                                vzhlad::znak_stavu(c, &f.t, stav, (hx + ks.x) as f32, (vy + ks.riadok as i32 * lh) as f32 + s, 0.8 * s);
                                continue;
                            }
                            let pismo = pis.pre(ks.styl);
                            c.text(pismo, farba_stylu(f, ks.styl), &ks.text, Obd { x: hx + ks.x, y: vy + ks.riadok as i32 * lh, w: ks.w + v(2.0, s), h: lh }, DT_VCENTER | DT_SINGLELINE);
                        }
                    }
                    for (ci, (id, t, vybrany)) in r.cipy.iter().enumerate() {
                        let co = m.cipy[ci];
                        let o = Obd { x: hx + co.x, y: vy + co.y, w: co.w, h: co.h };
                        if let Some(c) = k.kresli {
                            let nad = k.nad == Some(*id);
                            // ako ToggleButton vo WinUI: zaoblenie 4 px; zapnutý s jemnou výplňou akcentu (alfa 0,15),
                            // textom v akcente a fajkou 12 px, vypnutý ako bežné tlačidlo
                            if *vybrany {
                                let pozadie = c.pixel(o.x + o.w / 2, o.y + o.h / 2);
                                c.tvar(o, 4.0 * s, mix(pozadie, f.akcent, if nad { 0.22 } else { 0.15 }), 1.0);
                                c.tvar_obrys(o, 4.0 * s, hr as f32, mix(pozadie, f.akcent, 0.35), 1.0);
                                let tw = c.sirka(&pis.maly, t);
                                let (iw, medz) = (v(12.0, s), v(6.0, s));
                                let ix = o.x + (o.w - iw - medz - tw) / 2;
                                c.text(&pis.ikony12, f.akcent, "\u{E73E}", Obd { x: ix, y: o.y, w: iw + v(2.0, s), h: o.h }, DT_VCENTER | DT_SINGLELINE);
                                c.text(&pis.maly, f.akcent, t, Obd { x: ix + iw + medz, y: o.y - v(1.0, s), w: tw + v(2.0, s), h: o.h }, DT_VCENTER | DT_SINGLELINE);
                            } else {
                                tlacidlo(c, f, o, t, None, &pis.maly, &pis.ikony12, false, nad, s);
                            }
                        }
                        ciele.push(Ciel { o, id: *id });
                    }
                    let ox = x0 + sirka - pad - m.ow;
                    match &r.ovladac {
                        Ovladac::Ziadny => {}
                        Ovladac::Tlacidlo { id, text, ikona } => {
                            let o = Obd { x: ox, y: ry + (m.h - v(28.0, s)) / 2, w: m.ow, h: v(28.0, s) };
                            if let Some(c) = k.kresli {
                                tlacidlo(c, f, o, text, *ikona, &pis.maly, &pis.ikony14, false, k.nad == Some(*id), s);
                            }
                            ciele.push(Ciel { o, id: *id });
                        }
                        Ovladac::Prepinac { id, zapnute } => {
                            let o = Obd { x: ox, y: ry + (m.h - v(20.0, s)) / 2, w: m.ow, h: v(20.0, s) };
                            if let Some(c) = k.kresli {
                                prepinac(c, f, pis, o, *zapnute, k.nad == Some(*id), s);
                            }
                            ciele.push(Ciel { o, id: *id });
                        }
                    }
                    ry += m.h;
                }
                y += h;
                predosly_blok = true;
            }
        }
    }
    if let Some(c) = k.kresli {
        ram_fokusu(c, f, &ciele, k.fokus, s);
    }
    (y + v(20.0, s), ciele)
}

/// Výška päty.
pub fn vyska_paty(p: &Platno, pis: &Pisma, pata: &Pata, w: i32, s: f32) -> i32 {
    let (_, hn) = rozloz_patu(p, pis, pata, w, s);
    v(1.0, s).max(1) + v(16.0, s) * 2 + hn.max(v(32.0, s))
}

/// Tlačidlá päty sprava a šírka nápovedy.
fn rozloz_patu(p: &Platno, pis: &Pisma, pata: &Pata, w: i32, s: f32) -> (Vec<Obd>, i32) {
    let x0 = v(28.0, s);
    let mut x = w - x0;
    let mut o = Vec::new();
    for t in pata.tlacidla.iter().rev() {
        let tw = v(12.0, s) * 2 + p.sirka(&pis.tlac, &t.text) + if t.ikona.is_some() { v(14.0, s) + v(8.0, s) } else { 0 } + v(2.0, s);
        // aj akcentové tlačidlo má šírku textu a 12 px po bokoch
        x -= tw;
        o.push(Obd { x, y: 0, w: tw, h: v(32.0, s) });
        x -= v(8.0, s);
    }
    o.reverse();
    let nw = (x - v(8.0, s) - x0).max(v(60.0, s));
    let hn = p.vyska_textu(&pis.maly, &pata.napoveda, nw, DT_WORDBREAK | DT_EDITCONTROL);
    (o, hn)
}

/// Nakreslí pätu od y; vráti ciele v súradniciach plátna.
#[allow(clippy::too_many_arguments)]
pub fn kresli_patu(c: &Platno, f: &Farby, pis: &Pisma, pata: &Pata, y: i32, w: i32, s: f32, nad: Option<u32>, fokus: Option<u32>) -> Vec<Ciel> {
    let h = vyska_paty(c, pis, pata, w, s);
    c.vypln(Obd { x: 0, y, w, h }, f.mica_titul);
    let hr = v(1.0, s).max(1);
    c.tvar(Obd { x: 0, y, w, h: hr }, 0.0, f.t.ciara.0, f.t.ciara.1);
    let (tl, hn) = rozloz_patu(c, pis, pata, w, s);
    let x0 = v(28.0, s);
    let vnutro = h - hr - v(16.0, s) * 2;
    let ny = y + hr + v(16.0, s) + (vnutro - hn) / 2;
    let nw = tl.first().map(|o| o.x - v(8.0, s) - x0).unwrap_or(w - 2 * x0);
    c.text(&pis.maly, f.text2, &pata.napoveda, Obd { x: x0, y: ny, w: nw, h: hn }, DT_WORDBREAK | DT_EDITCONTROL);
    let mut ciele = Vec::new();
    for (t, o) in pata.tlacidla.iter().zip(tl) {
        let o = Obd { y: y + hr + v(16.0, s) + (vnutro - o.h) / 2, ..o };
        tlacidlo(c, f, o, &t.text, t.ikona, &pis.tlac, &pis.ikony14, t.akcent, nad == Some(t.id), s);
        ciele.push(Ciel { o, id: t.id });
    }
    ram_fokusu(c, f, &ciele, fokus, s);
    ciele
}

/// Titulok ako ho kreslí Windows 11 (len pre --snapshot, skutočné okno má titulok od DWM).
fn kresli_titulok(c: &Platno, f: &Farby, pis: &Pisma, titul: &str, w: i32, s: f32) -> i32 {
    let h = v(40.0, s);
    c.vypln(Obd { x: 0, y: 0, w, h }, f.mica_titul);
    vzhlad::ikona_appky(c, v(14.0, s) as f32, (h - v(16.0, s)) as f32 / 2.0, v(16.0, s) as f32);
    let tx = v(14.0, s) + v(16.0, s) + v(10.0, s);
    let titulok = Pismo::s_menom("Segoe UI Variable Text", v(12.0, s), 400, CLEARTYPE_QUALITY);
    c.text(&titulok, f.text, titul, Obd { x: tx, y: 0, w: w - tx - v(46.0, s) * 3, h }, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    for (i, g) in ["\u{E921}", "\u{E922}", "\u{E8BB}"].iter().enumerate() {
        let o = Obd { x: w - v(46.0, s) * (3 - i as i32), y: 0, w: v(46.0, s), h };
        c.text(&pis.ikony10, f.text, g, o, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    h
}

/// Celé okno (titulok, obsah bez posunu, päta) ako pixely 0xAARRGGBB so zaoblenými rohmi; pre --snapshot.
pub fn obraz(app: &dyn Appka, tmava: bool, s: f32) -> Option<(Vec<u32>, i32, i32)> {
    let f = Farby::nove(tmava);
    let pis = Pisma::nove(s);
    let meraj = Platno::new(1, 1)?;
    let w = v(app.sirka() as f32, s);
    let prvky = app.obsah();
    let pata = app.pata();
    let k = Kresba { meraj: &meraj, kresli: None, f: &f, pis: &pis, s, nad: None, fokus: None };
    let (ho, _) = obsah(&k, &prvky, w);
    let hp = vyska_paty(&meraj, &pis, &pata, w, s);
    let ht = v(40.0, s);
    let h = ht + ho + hp;
    let c = Platno::new(w, h)?;
    c.vypln(Obd { x: 0, y: 0, w, h }, f.mica);
    kresli_titulok(&c, &f, &pis, &app.titul(), w, s);
    let obs = Platno::new(w, ho)?;
    obs.vypln(Obd { x: 0, y: 0, w, h: ho }, f.mica);
    let k = Kresba { meraj: &meraj, kresli: Some(&obs), f: &f, pis: &pis, s, nad: None, fokus: None };
    obsah(&k, &prvky, w);
    unsafe { BitBlt(c.dc, 0, ht, w, ho, obs.dc, 0, 0, SRCCOPY) };
    kresli_patu(&c, &f, &pis, &pata, ht + ho, w, s, None, None);
    let o = Obd { x: 0, y: 0, w, h };
    c.tvar_obrys(o, 8.0 * s, v(1.0, s).max(1) as f32, f.t.okraj_okna, 1.0);
    let px = c.pixely();
    let mut out = Vec::with_capacity(px.len());
    for y in 0..h {
        for x in 0..w {
            let a = crate::kresba::pokrytie(x as f32 + 0.5, y as f32 + 0.5, 0.0, 0.0, w as f32, h as f32, 8.0 * s);
            out.push((((a * 255.0).round() as u32) << 24) | (px[(y * w + x) as usize] & 0xFF_FFFF));
        }
    }
    Some((out, w, h))
}

// --- Skutočné okno ----------------------------------------------------------------------------------------------

struct StavOkna {
    hwnd: HWND,
    app: Box<dyn Appka>,
    dpi: u32,
    tmava: bool,
    posun: i32,
    nad: Option<u32>,
    fokus: Option<u32>,
    /// Výška obsahu a päty pri poslednom meraní; okno rastie, len keď narastie obsah.
    potrebna: i32,
    /// Výška viditeľnej časti obsahu nad pätou.
    viditelne: i32,
    /// Vykreslený obsah (plátno celej výšky) a jeho ciele; None = treba prekresliť.
    obsah: Option<(Platno, Vec<Ciel>, i32)>,
    pata_ciele: Vec<Ciel>,
    animacia: bool,
    /// DWM kreslí pod oknom Mica: plochy vo farbe --mica idú do okna priehľadné.
    mica: bool,
}

thread_local! {
    static STAV: RefCell<Option<StavOkna>> = const { RefCell::new(None) };
}

fn s_stavom<R>(f: impl FnOnce(&mut StavOkna) -> R) -> Option<R> {
    STAV.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

/// Ikona appky ako HICON (PNG v pamäti cez CreateIconFromResourceEx).
pub fn hicon(velkost: i32) -> isize {
    let px = vzhlad::obraz_ikony(velkost);
    let png = crate::kresba::png(&px, velkost, velkost);
    unsafe { CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x0003_0000, velkost, velkost, 0) }
}

/// Tmavý režim titulku, zaoblené rohy a pozadie Mica (DWMWA_SYSTEMBACKDROP_TYPE 2, Windows 11 22H2 a novší).
/// Vráti true, keď DWM Mica prijal: vtedy sa rám rozšíri do celej klientskej oblasti a plochy vo farbe --mica sa
/// kreslia priehľadne. Keď ho neprijme (starší Windows), ostane plná farba --mica a farba titulku --mica-titul.
fn nastav_ram(h: HWND, f: &Farby, mica: bool) -> bool {
    let tmava: BOOL = f.t.tmava as BOOL;
    let roh = DWMWCP_ROUND;
    unsafe {
        DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &tmava as *const BOOL as *const _, 4);
        DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &roh as *const u32 as *const _, 4);
        let typ = if mica { DWMSBT_MAINWINDOW } else { DWMSBT_NONE };
        let prijal = mica && DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE, &typ as *const u32 as *const _, 4) == 0;
        let okraje = if prijal { MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 } } else { MARGINS::default() };
        let rozsiril = prijal && DwmExtendFrameIntoClientArea(h, &okraje) == 0;
        if prijal && !rozsiril {
            DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE, &DWMSBT_NONE as *const u32 as *const _, 4);
        }
        // pri Mica kreslí titulok DWM (predvolená farba), inak plná farba --mica-titul
        let titul = if rozsiril { DWMWA_COLOR_DEFAULT } else { crate::kresba::cref(f.mica_titul) };
        DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &titul as *const u32 as *const _, 4);
        rozsiril
    }
}

/// Mica sa dá vypnúť premennou WHENCE_NO_MICA (skúška plnej farby na Windows 11).
fn chce_mica() -> bool {
    std::env::var_os("WHENCE_NO_MICA").is_none()
}

/// Ukáže už otvorené okno Whence s týmto titulkom. Vráti false, keď také nie je.
pub fn ukaz_otvorene(titul: &str) -> bool {
    unsafe {
        let h = FindWindowW(ws(TRIEDA_OKNA).as_ptr(), ws(titul).as_ptr());
        if h == 0 {
            return false;
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
        true
    }
}

/// Otvorí okno a beží, kým sa nezavrie. Vráti kód procesu.
pub fn spusti(app: Box<dyn Appka>) -> i32 {
    let inst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let m = ws(TRIEDA_OKNA);
    let (ik_velka, ik_mala) = (hicon(32), hicon(16));
    let c = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(proc_okna),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: ik_velka,
        hCursor: unsafe { LoadCursorW(0, IDC_ARROW) },
        hbrBackground: 0,
        lpszMenuName: std::ptr::null(),
        lpszClassName: m.as_ptr(),
        hIconSm: ik_mala,
    };
    unsafe { RegisterClassExW(&c) };
    let titul = app.titul();
    let sirka = app.sirka();
    let tmava = !svetla_tema();
    STAV.with(|s| {
        *s.borrow_mut() = Some(StavOkna { hwnd: 0, app, dpi: 96, tmava, posun: 0, nad: None, fokus: None, potrebna: 0, viditelne: 0, obsah: None, pata_ciele: Vec::new(), animacia: false, mica: false })
    });
    let h = unsafe {
        CreateWindowExW(0, m.as_ptr(), ws(&titul).as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 400, 300, 0, 0, inst, std::ptr::null_mut())
    };
    if h == 0 {
        return 3;
    }
    let dpi = unsafe { GetDpiForWindow(h) }.clamp(48, 960);
    let f = Farby::nove(tmava);
    let mica = nastav_ram(h, &f, chce_mica());
    let _ = s_stavom(|st| st.mica = mica);
    // veľkosť podľa obsahu, najviac pracovná plocha monitora
    let s = dpi as f32 / 96.0;
    let w = v(sirka as f32, s);
    let vyska_obsahu = s_stavom(|st| {
        st.hwnd = h;
        st.dpi = dpi;
        let meraj = Platno::new(1, 1)?;
        let pis = Pisma::nove(s);
        let k = Kresba { meraj: &meraj, kresli: None, f: &f, pis: &pis, s, nad: None, fokus: None };
        let (ho, _) = obsah(&k, &st.app.obsah(), w);
        st.potrebna = ho + vyska_paty(&meraj, &pis, &st.app.pata(), w, s);
        Some(st.potrebna)
    })
    .flatten()
    .unwrap_or(v(600.0, s));
    let mut r = RECT { left: 0, top: 0, right: w, bottom: vyska_obsahu.max(v(480.0, s)) };
    unsafe { AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi) };
    let (mut ww, mut wh) = (r.right - r.left, r.bottom - r.top);
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mon = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY) };
    if unsafe { GetMonitorInfoW(mon, &mut mi) } != 0 {
        let pr = mi.rcWork;
        ww = ww.min(pr.right - pr.left);
        wh = wh.min(pr.bottom - pr.top - v(24.0, s));
        let x = pr.left + (pr.right - pr.left - ww) / 2;
        let y = pr.top + ((pr.bottom - pr.top - wh) / 2).max(0);
        unsafe { SetWindowPos(h, 0, x, y, ww, wh, SWP_NOZORDER) };
    } else {
        unsafe { SetWindowPos(h, 0, 0, 0, ww, wh, SWP_NOZORDER | SWP_NOMOVE) };
    }
    let _ = s_stavom(|st| st.app.start(h));
    if std::env::var_os("WHENCE_NO_WINDOW").is_some() {
        // testy: celý beh okna bez toho, aby sa ukázalo na ploche
        unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
    } else {
        unsafe {
            ShowWindow(h, SW_SHOW);
            SetForegroundWindow(h);
        }
    }
    zosulad_animaciu();
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    0
}

/// Spustí alebo zastaví časovač animácie podľa appky.
fn zosulad_animaciu() {
    let _ = s_stavom(|st| {
        let chce = st.app.animuje();
        if chce && !st.animacia {
            unsafe { SetTimer(st.hwnd, CASOVAC_ANIMACIE, 33, std::ptr::null()) };
        } else if !chce && st.animacia {
            unsafe { KillTimer(st.hwnd, CASOVAC_ANIMACIE) };
        }
        st.animacia = chce;
    });
}

fn prekresli() {
    let _ = s_stavom(|st| {
        st.obsah = None;
        unsafe { InvalidateRect(st.hwnd, std::ptr::null(), 0) };
    });
}

/// Po dobehnutí rozboru, chybe alebo inej zmene obsah narastie: okno sa zväčší nadol (najviac po pracovnú plochu
/// monitora, inak sa posunie vyššie); keď sa ani tak nezmestí, obsah sa posúva kolieskom. Okno, ktoré si človek sám
/// zmenšil, nerastie, kým nenarastie obsah.
fn prisposob_vysku(h: HWND) {
    if unsafe { IsZoomed(h) } != 0 {
        return;
    }
    let Some((dpi, predtym, potrebna)) = s_stavom(|st| {
        let s = st.dpi as f32 / 96.0;
        let meraj = Platno::new(1, 1)?;
        let f = Farby::nove(st.tmava);
        let pis = Pisma::nove(s);
        let (w, _) = klient(h);
        let k = Kresba { meraj: &meraj, kresli: None, f: &f, pis: &pis, s, nad: None, fokus: None };
        let (ho, _) = obsah(&k, &st.app.obsah(), w);
        let potrebna = ho + vyska_paty(&meraj, &pis, &st.app.pata(), w, s);
        Some((st.dpi, std::mem::replace(&mut st.potrebna, potrebna), potrebna))
    })
    .flatten() else {
        return;
    };
    let (_, ch) = klient(h);
    if !ma_rast(predtym, potrebna, ch) {
        return;
    }
    let mut okno = RECT::default();
    unsafe { GetWindowRect(h, &mut okno) };
    let mut r = RECT { left: 0, top: 0, right: 100, bottom: potrebna };
    unsafe { AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi) };
    let mut nova = r.bottom - r.top;
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut y = okno.top;
    if unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut mi) } != 0 {
        let pr = mi.rcWork;
        nova = nova.min(pr.bottom - pr.top);
        if y + nova > pr.bottom {
            y = (pr.bottom - nova).max(pr.top);
        }
    }
    unsafe { SetWindowPos(h, 0, okno.left, y, okno.right - okno.left, nova, SWP_NOZORDER | SWP_NOACTIVATE) };
}

fn ma_rast(predtym: i32, potrebna: i32, vyska_okna: i32) -> bool {
    potrebna > predtym && potrebna > vyska_okna
}

fn klient(h: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r) };
    (r.right - r.left, r.bottom - r.top)
}

/// Nakreslí okno do DC (obsah sa kreslí znova len po zmene).
fn maluj(h: HWND, dc: HDC) {
    let _ = s_stavom(|st| {
        let (w, hh) = klient(h);
        if w <= 0 || hh <= 0 {
            return;
        }
        let s = st.dpi as f32 / 96.0;
        let f = Farby::nove(st.tmava);
        let pis = Pisma::nove(s);
        let Some(meraj) = Platno::new(1, 1) else { return };
        if st.obsah.as_ref().is_none_or(|o| o.0.w != w) {
            let prvky = st.app.obsah();
            let k = Kresba { meraj: &meraj, kresli: None, f: &f, pis: &pis, s, nad: st.nad, fokus: st.fokus };
            let (ho, _) = obsah(&k, &prvky, w);
            let Some(obs) = Platno::new(w, ho) else { return };
            obs.vypln(Obd { x: 0, y: 0, w, h: ho }, f.mica);
            let k = Kresba { meraj: &meraj, kresli: Some(&obs), f: &f, pis: &pis, s, nad: st.nad, fokus: st.fokus };
            let (_, ciele) = obsah(&k, &prvky, w);
            st.obsah = Some((obs, ciele, ho));
        }
        let pata = st.app.pata();
        let hp = vyska_paty(&meraj, &pis, &pata, w, s);
        let viditelne = (hh - hp).max(0);
        st.viditelne = viditelne;
        let ho = st.obsah.as_ref().map(|o| o.2).unwrap_or(0);
        st.posun = st.posun.clamp(0, (ho - viditelne).max(0));
        let Some(c) = Platno::new(w, hh) else { return };
        c.vypln(Obd { x: 0, y: 0, w, h: hh }, f.mica);
        if let Some((obs, _, _)) = &st.obsah {
            unsafe { BitBlt(c.dc, 0, 0, w, viditelne.min(ho - st.posun), obs.dc, 0, st.posun, SRCCOPY) };
        }
        // posuvník: tenký pásik vpravo, keď sa obsah nezmestí
        if ho > viditelne && viditelne > 0 {
            let vy = (viditelne as i64 * viditelne as i64 / ho as i64) as i32;
            let y = (st.posun as i64 * viditelne as i64 / ho as i64) as i32;
            c.tvar(Obd { x: w - v(6.0, s), y: y + v(2.0, s), w: v(3.0, s).max(2), h: (vy - v(4.0, s)).max(v(16.0, s)) }, 1.5 * s, f.text2, 0.55);
        }
        st.pata_ciele = kresli_patu(&c, &f, &pis, &pata, hh - hp, w, s, st.nad, st.fokus);
        if st.mica {
            // pozadie okna (presne --mica) priehľadné, aby bolo vidieť Mica od DWM; všetko ostatné nepriehľadné
            c.priehladne_pozadie(f.mica);
        }
        unsafe { BitBlt(dc, 0, 0, w, hh, c.dc, 0, 0, SRCCOPY) };
    });
}

/// Cieľ pod bodom klientskej oblasti.
fn ciel_na(x: i32, y: i32) -> Option<u32> {
    s_stavom(|st| {
        if let Some(c) = st.pata_ciele.iter().find(|c| c.o.obsahuje(x, y)) {
            return Some(c.id);
        }
        let hranica = st.pata_ciele.first().map(|c| c.o.y).unwrap_or(i32::MAX);
        if y >= hranica - 16 {
            return None;
        }
        st.obsah.as_ref().and_then(|o| o.1.iter().find(|c| c.o.obsahuje(x, y + st.posun)).map(|c| c.id))
    })
    .flatten()
}

fn klikni(id: u32) {
    let h = s_stavom(|st| st.hwnd).unwrap_or(0);
    // appka sa volá mimo požičania stavu nebolo by bezpečné, lebo môže otvoriť dialóg so správami; preto ju
    // vyberieme zo stavu, zavoláme a vrátime
    let app = STAV.with(|s| s.borrow_mut().as_mut().map(|st| std::mem::replace(&mut st.app, Box::new(Prazdna))));
    let Some(mut app) = app else { return };
    let a = app.klik(id, h);
    STAV.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.app = app;
        }
    });
    match a {
        Akcia::Nic => {}
        Akcia::Prekresli => {
            prekresli();
            prisposob_vysku(h);
        }
        Akcia::PrekresliZhora => {
            let _ = s_stavom(|st| st.posun = 0);
            prekresli();
            prisposob_vysku(h);
        }
        Akcia::Zavri => unsafe {
            DestroyWindow(h);
        },
        // až po vrátení appky do stavu, aby sa okno pod dialógom kreslilo celé
        Akcia::VyberSubor => {
            if let Some(s) = vyber_subor(h, crate::tr!("Vyber súbor na overenie", "Choose a file to check")) {
                let _ = crate::ffi::spusti_seba(&["--analyze", &s]);
            }
        }
    }
    zosulad_animaciu();
}

/// Tab a Shift+Tab: ďalší alebo predchádzajúci prvok (obsah zhora nadol, potom päta); vybraný prvok odkryje.
fn posun_fokus(spat: bool) {
    let _ = s_stavom(|st| {
        let v_obsahu: &[Ciel] = st.obsah.as_ref().map(|o| o.1.as_slice()).unwrap_or(&[]);
        let vsetky: Vec<u32> = v_obsahu.iter().chain(&st.pata_ciele).map(|c| c.id).collect();
        st.fokus = dalsi_fokus(&vsetky, st.fokus, spat);
        if let Some(c) = v_obsahu.iter().find(|c| Some(c.id) == st.fokus) {
            let okraj = (12.0 * st.dpi as f32 / 96.0) as i32;
            st.posun = st.posun.min(c.o.y - okraj).max(c.o.y + c.o.h + okraj - st.viditelne).max(0);
        }
    });
    prekresli();
}

fn dalsi_fokus(vsetky: &[u32], teraz: Option<u32>, spat: bool) -> Option<u32> {
    let n = vsetky.len();
    if n == 0 {
        return None;
    }
    let i = match (vsetky.iter().position(|x| Some(*x) == teraz), spat) {
        (Some(i), false) => (i + 1) % n,
        (Some(i), true) => (i + n - 1) % n,
        (None, false) => 0,
        (None, true) => n - 1,
    };
    Some(vsetky[i])
}

struct Prazdna;
impl Appka for Prazdna {
    fn titul(&self) -> String {
        String::new()
    }
    fn sirka(&self) -> i32 {
        700
    }
    fn obsah(&self) -> Vec<Prvok> {
        Vec::new()
    }
    fn pata(&self) -> Pata {
        Pata::default()
    }
    fn klik(&mut self, _: u32, _: HWND) -> Akcia {
        Akcia::Nic
    }
}

unsafe extern "system" fn proc_okna(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            maluj(h, dc);
            EndPaint(h, &ps);
            0
        }
        WM_SIZE => {
            InvalidateRect(h, std::ptr::null(), 0);
            0
        }
        WM_MOUSEWHEEL => {
            let delta = hiword(w as isize);
            let _ = s_stavom(|st| {
                let s = st.dpi as f32 / 96.0;
                st.posun -= (delta as f32 / 120.0 * 48.0 * s) as i32;
                st.posun = st.posun.max(0);
            });
            InvalidateRect(h, std::ptr::null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let ciel = ciel_na(loword(l), hiword(l));
            let zmena = s_stavom(|st| {
                if st.nad != ciel {
                    st.nad = ciel;
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                    true
                } else {
                    false
                }
            });
            if zmena == Some(true) {
                prekresli();
            }
            0
        }
        WM_MOUSELEAVE => {
            if s_stavom(|st| st.nad.take().is_some()) == Some(true) {
                prekresli();
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(id) = ciel_na(loword(l), hiword(l)) {
                let _ = s_stavom(|st| st.fokus = None);
                klikni(id);
            }
            0
        }
        WM_KEYDOWN => {
            if w == VK_ESCAPE {
                DestroyWindow(h);
            } else if w == VK_TAB {
                posun_fokus(GetKeyState(VK_SHIFT) < 0);
            } else if w == VK_RETURN || w == VK_SPACE {
                let id = s_stavom(|st| st.fokus.or_else(|| if w == VK_RETURN { st.app.enter() } else { None })).flatten();
                if let Some(id) = id {
                    klikni(id);
                }
            }
            0
        }
        WM_TIMER if w == CASOVAC_ANIMACIE => {
            if s_stavom(|st| st.app.tik()) == Some(true) {
                prekresli();
            }
            zosulad_animaciu();
            0
        }
        WM_TIMER => {
            if s_stavom(|st| st.app.sprava(WM_TIMER, w, l)) == Some(true) {
                prekresli();
                prisposob_vysku(h);
            }
            0
        }
        WM_DPICHANGED => {
            let dpi = (hiword(w as isize) as u32).clamp(48, 960);
            let r = &*(l as *const RECT);
            let _ = s_stavom(|st| {
                st.dpi = dpi;
                st.obsah = None;
            });
            SetWindowPos(h, 0, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            prekresli();
            0
        }
        WM_SETTINGCHANGE => {
            let tmava = !svetla_tema();
            let chce = s_stavom(|st| {
                st.tmava = tmava;
                st.obsah = None;
                st.mica
            })
            .unwrap_or(false);
            let mica = nastav_ram(h, &Farby::nove(tmava), chce);
            let _ = s_stavom(|st| st.mica = mica);
            prekresli();
            DefWindowProcW(h, m, w, l)
        }
        WM_ACTIVATE => {
            if loword(w as isize) != 0 && s_stavom(|st| st.app.aktivne()) == Some(true) {
                prekresli();
                prisposob_vysku(h);
            }
            DefWindowProcW(h, m, w, l)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ if m >= WM_APP => {
            if s_stavom(|st| st.app.sprava(m, w, l)) == Some(true) {
                prekresli();
                prisposob_vysku(h);
            }
            zosulad_animaciu();
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zalomenie_po_slovach_a_dlhy_sha() {
        let p = Platno::new(1, 1).unwrap();
        let pis = Pisma::nove(1.0);
        let kusy = vec![kus("neoverené ", Styl::Text), kus("(kontrola ide na server certifikačnej autority)", Styl::Text2)];
        let (k, r) = zalom(&p, &pis, &kusy, 300);
        assert_eq!(r, 2, "{k:?}");
        assert!(k.iter().all(|x| x.x + x.w <= 300 + p.sirka(&pis.riadok, " ")));
        let sha = "567865a7772d17f9522809dbf3239319be04c153928c23d690823755a0cb4ada";
        let (k, r) = zalom(&p, &pis, &[kus(sha, Styl::Mono)], 330);
        assert_eq!(r, 2, "SHA-256 sa zalomí na dva riadky");
        assert_eq!(k.iter().map(|x| x.text.as_str()).collect::<String>(), sha);
        let (k, r) = zalom(&p, &pis, &[], 330);
        assert!(k.is_empty() && r == 0);
    }

    #[test]
    fn cipy_typov_v_dvoch_radoch_pri_kazdej_mierke() {
        // pri 125 % ostal .pptm sám v treťom rade
        let p = Platno::new(1, 1).unwrap();
        let typy = [".exe", ".msi", ".msix", ".zip", ".7z", ".bat", ".cmd", ".ps1", ".docm", ".xlsm", ".pptm"];
        for s in [1.0f32, 1.25, 1.5, 2.0] {
            let pis = Pisma::nove(s);
            let mut r = riadok("Sledované typy", vec![kus("Karta sa ukáže len pri týchto príponách. Kliknutím typ zapneš alebo vypneš.", Styl::Text2)]);
            r.cipy = typy.iter().enumerate().map(|(i, t)| (i as u32, t.to_string(), true)).collect();
            let sirka = v(640.0, s) - 2 * v(28.0, s);
            let m = meraj_riadok(&p, &pis, &r, sirka, s);
            let mut rady: Vec<i32> = m.cipy.iter().map(|c| c.y).collect();
            rady.dedup();
            let v_rade: Vec<usize> = rady.iter().map(|y| m.cipy.iter().filter(|c| c.y == *y).count()).collect();
            assert_eq!(v_rade, vec![6, 5], "mierka {s}");
        }
    }

    #[test]
    fn okno_rastie_len_s_obsahom() {
        assert!(ma_rast(700, 780, 700), "pribudla chyba a nezmestí sa");
        assert!(!ma_rast(700, 780, 800), "zmestí sa");
        assert!(!ma_rast(700, 700, 400), "človek si okno zmenšil a obsah nenarástol");
        assert!(!ma_rast(780, 700, 400), "chyba zmizla");
    }

    #[test]
    fn tab_ide_dookola() {
        let v = [5, 7, 9];
        assert_eq!(dalsi_fokus(&v, None, false), Some(5));
        assert_eq!(dalsi_fokus(&v, None, true), Some(9));
        assert_eq!(dalsi_fokus(&v, Some(9), false), Some(5));
        assert_eq!(dalsi_fokus(&v, Some(5), true), Some(9));
        assert_eq!(dalsi_fokus(&v, Some(5), false), Some(7));
        assert_eq!(dalsi_fokus(&v, Some(1), false), Some(5), "prvok medzitým zmizol");
        assert_eq!(dalsi_fokus(&[], Some(5), false), None);
    }

    #[test]
    fn farby_okna() {
        let s = Farby::nove(false);
        assert_eq!((s.mica, s.mica_titul, s.akcent), (0xF3F3F3, 0xEEEEEE, 0x005FB8));
        let t = Farby::nove(true);
        assert_eq!((t.mica, t.mica_titul, t.akcent), (0x202020, 0x1C1C1C, 0x4CC2FF));
    }
}

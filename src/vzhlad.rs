// Vzhľad karty: rozmery v logických
// px pri 100 %, násobené mierkou DPI. Farby stavov sú farby InfoBaru WinUI 3 (Success, Critical a neutrálna),
// znak je plný kruh s fajkou, krížikom alebo pomlčkou. Pozadie je farba flyoutu Windows 11 bez akrylu
// (akryl sa nepoužíva), zaoblené rohy, okraj a tieň kreslí DWM.
use crate::karta::{Karta, Oznam, Stav, SIRKA};
use crate::kresba::{mix, Obd, Pismo, Platno};
use crate::w32::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tema {
    pub tmava: bool,
    pub pozadie: u32,
    pub text: u32,
    pub text2: u32,
    /// Čiary a obrysy: farba a krytie .
    pub ciara: (u32, f32),
    pub ok: u32,
    pub ok_pozadie: u32,
    pub zle: u32,
    pub zle_pozadie: u32,
    pub siva: u32,
    pub siva_pozadie: (u32, f32),
    /// Farba pomlčky v sivom znaku (--mica).
    pub mica: u32,
    pub tlac: (u32, f32),
    pub tlac_okraj: (u32, f32),
    pub tlac_spodok: (u32, f32),
    /// Okraj okna (DWMWA_BORDER_COLOR) ako farba 0xRRGGBB.
    pub okraj_okna: u32,
}

impl Tema {
    pub fn nova(tmava: bool) -> Tema {
        if tmava {
            let poz = 0x2C2C2C;
            Tema {
                tmava,
                pozadie: poz,
                text: 0xFFFFFF,
                text2: mix(poz, 0xFFFFFF, 0.786),
                ciara: (0xFFFFFF, 0.0837),
                ok: 0x6CCB5F,
                ok_pozadie: 0x393D1B,
                zle: 0xFF99A4,
                zle_pozadie: 0x442726,
                siva: 0x9E9E9E,
                siva_pozadie: (0xFFFFFF, 0.0605),
                mica: 0x202020,
                tlac: (0xFFFFFF, 0.0605),
                tlac_okraj: (0xFFFFFF, 0.093),
                tlac_spodok: (0xFFFFFF, 0.0698),
                okraj_okna: mix(poz, 0xFFFFFF, 0.10),
            }
        } else {
            let poz = 0xF9F9F9;
            Tema {
                tmava,
                pozadie: poz,
                text: mix(poz, 0x000000, 0.894),
                text2: mix(poz, 0x000000, 0.6063),
                ciara: (0x000000, 0.0803),
                ok: 0x0F7B0F,
                ok_pozadie: 0xDFF6DD,
                zle: 0xC42B1C,
                zle_pozadie: 0xFDE7E9,
                siva: 0x616161,
                siva_pozadie: (0x000000, 0.0373),
                mica: 0xF3F3F3,
                tlac: (0xFFFFFF, 0.70),
                tlac_okraj: (0x000000, 0.0578),
                tlac_spodok: (0x000000, 0.1622),
                okraj_okna: mix(poz, 0x000000, 0.08),
            }
        }
    }
}

/// Miesta, na ktoré sa dá kliknúť.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ciel {
    Viac,
    Krizik,
    Podrobnosti,
    Zavriet,
}

pub struct Pisma {
    pub maly: Pismo,
    /// Povinná veta pod čiarou: 13 px s riadkom 18 px.
    pub veta: Pismo,
    pub titul: Pismo,
    pub tlac: Pismo,
    pub ikony: Pismo,
}

impl Pisma {
    pub fn nove(s: f32) -> Pisma {
        let v = |px: f32| (px * s).round() as i32;
        Pisma {
            maly: Pismo::s_menom("Segoe UI Variable Text", v(12.0), 400, CLEARTYPE_QUALITY),
            veta: Pismo::s_menom("Segoe UI Variable Text", v(13.0), 400, CLEARTYPE_QUALITY),
            titul: Pismo::s_menom("Segoe UI Variable Text", v(14.0), 600, CLEARTYPE_QUALITY),
            tlac: Pismo::s_menom("Segoe UI Variable Text", v(14.0), 400, CLEARTYPE_QUALITY),
            ikony: Pismo::s_menom("Segoe Fluent Icons", v(10.0), 400, ANTIALIASED_QUALITY),
        }
    }
}

/// Rozloženie karty v px (pre danú mierku).
#[derive(Debug, Clone, Default)]
pub struct Rozlozenie {
    pub w: i32,
    pub h: i32,
    pub viac: Obd,
    pub krizik: Obd,
    pub pecat: Obd,
    /// (y, výška) riadkov Súbor, Vydanie, Podpis.
    pub riadky: [(i32, i32); 3],
    /// Meno a veľkosť na jednom riadku?
    pub velkost_vedla: bool,
    pub ciara_y: i32,
    pub veta: Obd,
    pub podrobnosti: Obd,
    pub zavriet: Obd,
}

impl Rozlozenie {
    pub fn ciel(&self, x: i32, y: i32) -> Option<Ciel> {
        [(self.viac, Ciel::Viac), (self.krizik, Ciel::Krizik), (self.podrobnosti, Ciel::Podrobnosti), (self.zavriet, Ciel::Zavriet)]
            .into_iter()
            .find(|(o, _)| o.obsahuje(x, y))
            .map(|(_, c)| c)
    }
}

fn v(px: f32, s: f32) -> i32 {
    (px * s).round() as i32
}

const ZALOM: u32 = DT_WORDBREAK | DT_EDITCONTROL | DT_LEFT;

/// Výška riadku povinnej vety v logických px (line-height 18px).
const RIADOK_VETY: f32 = 18.0;

/// Zalomí vetu po slovách na šírku `w` (DrawTextW nedovolí nastaviť výšku riadku, preto sa kreslí po riadkoch).
/// Slovo dlhšie ako riadok ostane na vlastnom riadku.
pub fn riadky_vety(p: &Platno, pismo: &Pismo, text: &str, w: i32) -> Vec<String> {
    let mut riadky: Vec<String> = Vec::new();
    for odsek in text.split('\n') {
        let mut aktualny = String::new();
        for slovo in odsek.split(' ').filter(|s| !s.is_empty()) {
            let skuska = if aktualny.is_empty() { slovo.to_string() } else { format!("{aktualny} {slovo}") };
            if !aktualny.is_empty() && p.sirka(pismo, &skuska) > w {
                riadky.push(std::mem::replace(&mut aktualny, slovo.to_string()));
            } else {
                aktualny = skuska;
            }
        }
        if !aktualny.is_empty() {
            riadky.push(aktualny);
        }
    }
    riadky
}

/// Rozloží kartu (meria text na plátne `p`, ktoré môže byť aj 1 × 1).
pub fn rozloz(p: &Platno, k: &Karta, pis: &Pisma, s: f32) -> Rozlozenie {
    let w = v(SIRKA as f32, s);
    let x0 = v(14.0, s);
    let vnutro = w - 2 * x0;
    let mut r = Rozlozenie { w, ..Default::default() };
    let tl = v(28.0, s);
    r.krizik = Obd { x: w - v(6.0, s) - tl, y: v(6.0, s), w: tl, h: tl };
    r.viac = Obd { x: r.krizik.x - v(8.0, s) - tl, y: v(6.0, s), w: tl, h: tl };
    // pečať: okraj 1, odsadenie 12, titul 20, medzera 2, podtitul 16
    let ph = v(1.0, s) * 2 + v(12.0, s) * 2 + v(20.0, s) + v(2.0, s) + v(16.0, s);
    r.pecat = Obd { x: x0, y: v(40.0, s), w: vnutro, h: ph };
    // riadky
    let hw = vnutro - v(4.0, s) - v(62.0, s);
    let riadok = v(16.0, s);
    let mut y = r.pecat.y + ph + v(12.0, s);
    let sirka_mena = p.sirka(&pis.maly, &k.subor);
    let sirka_velk = p.sirka(&pis.maly, &k.velkost);
    r.velkost_vedla = sirka_mena + v(4.0, s) + sirka_velk <= hw;
    let h_subor = if r.velkost_vedla {
        riadok
    } else {
        p.vyska_textu(&pis.maly, &k.subor, hw, ZALOM).max(riadok) + riadok
    };
    let h_vyd = p.vyska_textu(&pis.maly, &k.vydanie, hw, ZALOM).max(riadok);
    let h_pod = p.vyska_textu(&pis.maly, &k.podpis, hw, ZALOM).max(riadok)
        + k.podpis2.as_deref().map(|t| p.vyska_textu(&pis.maly, t, hw, ZALOM).max(riadok)).unwrap_or(0);
    let medzera = v(6.0, s);
    for (i, h) in [h_subor, h_vyd, h_pod].into_iter().enumerate() {
        r.riadky[i] = (y, h);
        y += h + medzera;
    }
    y -= medzera;
    if k.oznam.is_some() {
        // oznam nemá riadky ani čiaru, veta ide hneď pod pečať
        r.riadky = Default::default();
        y = r.pecat.y + ph - v(4.0, s) - v(1.0, s);
    }
    // veta pod čiarou: čiara hneď pod riadkami (4 px), veta 13 px s riadkom 18 px
    r.ciara_y = y + v(4.0, s);
    let vx = x0 + v(2.0, s);
    let vw = vnutro - v(4.0, s);
    let vh = riadky_vety(p, &pis.veta, &k.veta, vw).len().max(1) as i32 * v(RIADOK_VETY, s);
    r.veta = Obd { x: vx, y: r.ciara_y + v(1.0, s) + v(12.0, s), w: vw, h: vh };
    // tlačidlá
    let ty = r.veta.y + vh + v(14.0, s);
    let tw = (vnutro - v(8.0, s)) / 2;
    r.podrobnosti = Obd { x: x0, y: ty, w: tw, h: v(32.0, s) };
    r.zavriet = Obd { x: x0 + vnutro - tw, y: ty, w: tw, h: v(32.0, s) };
    r.h = ty + v(32.0, s) + v(14.0, s);
    r
}

/// Ikona appky 16 px (dlaždica Fluent s dokumentom, pôvodným bodom a cestou).
pub fn ikona_appky(p: &Platno, x: f32, y: f32, velkost: f32) {
    let m = velkost / 32.0;
    let b = |px: f32, py: f32| (x + px * m, y + py * m);
    // dlaždica s prechodom #2B88D8 do #0F548C (uhlopriečne): kreslí sa po riadkoch
    let (l, t) = b(1.0, 1.0);
    let strana = 30.0 * m;
    let n = strana.ceil() as i32 + 1;
    for i in 0..n {
        let k = i as f32 / n as f32;
        let c = mix(0x2B88D8, 0x0F548C, k);
        let pas = Obd { x: l.floor() as i32, y: (t + i as f32).floor() as i32, w: (strana + 2.0) as i32, h: 1 };
        p.kresli_sdf(pas, c, 1.0, |px, py| {
            let (cx, cy) = (l + strana / 2.0, t + strana / 2.0);
            let pol = 7.0 * m;
            let qx = (px - cx).abs() - (strana / 2.0 - pol);
            let qy = (py - cy).abs() - (strana / 2.0 - pol);
            (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - pol
        });
    }
    // dokument
    let (dx, dy) = b(12.5, 8.5);
    p.tvar_f(dx, dy, 12.5 * m, 16.0 * m, 1.5 * m, 0xFFFFFF, 1.0);
    // cesta od pôvodného bodu k dokumentu
    let krivka: Vec<(f32, f32)> = (0..=8)
        .map(|i| {
            let t = i as f32 / 8.0;
            // kubická Bézierova krivka M6.6 13.5 c0 6 2.4 8.4 5.6 8.4
            let (p0, p1, p2, p3) = ((6.6, 13.5), (6.6, 19.5), (9.0, 21.9), (12.2, 21.9));
            let u = 1.0 - t;
            let xx = u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
            let yy = u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
            b(xx, yy)
        })
        .collect();
    p.ciara(&krivka, 1.8 * m, 0xBFE3FF);
    // pôvodný bod (krúžok)
    let (cx, cy) = b(6.6, 11.4);
    let (r_von, hr) = (2.4 * m, 0.9 * m);
    p.kresli_sdf(Obd { x: (cx - 5.0 * m - 2.0) as i32, y: (cy - 5.0 * m - 2.0) as i32, w: (10.0 * m + 5.0) as i32, h: (10.0 * m + 5.0) as i32 }, 0xFFFFFF, 1.0, |px, py| {
        (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r_von).abs() - hr
    });
    // fajka v dokumente
    p.ciara(&[b(15.6, 18.2), b(17.5, 20.1), b(21.1, 16.3)], 1.8 * m, 0x0F6CBD);
}

/// Ikona appky ako pixely 0xAARRGGBB (alfa z kreslenia na čiernom a bielom pozadí); pre ikonu okna a whence.ico.
pub fn obraz_ikony(velkost: i32) -> Vec<u32> {
    let (Some(c), Some(b)) = (Platno::new(velkost, velkost), Platno::new(velkost, velkost)) else { return vec![0; (velkost * velkost) as usize] };
    c.vypln(Obd { x: 0, y: 0, w: velkost, h: velkost }, 0x000000);
    b.vypln(Obd { x: 0, y: 0, w: velkost, h: velkost }, 0xFFFFFF);
    // dlaždica 32 má okraj 1; pri malých veľkostiach sa kreslí cez celé plátno
    ikona_appky(&c, 0.0, 0.0, velkost as f32);
    ikona_appky(&b, 0.0, 0.0, velkost as f32);
    let (pc, pb) = (c.pixely(), b.pixely());
    pc.iter()
        .zip(pb)
        .map(|(&k, &w)| {
            let kan = |x: u32, s: u32| ((x >> s) & 0xFF) as f32;
            // alfa = 1 - (biela - čierna) / 255, farba = čierna / alfa
            let a = 1.0 - ((kan(w, 16) - kan(k, 16)) + (kan(w, 8) - kan(k, 8)) + (kan(w, 0) - kan(k, 0))) / (3.0 * 255.0);
            let a = a.clamp(0.0, 1.0);
            if a <= 0.0 {
                return 0;
            }
            let f = |s: u32| ((kan(k, s) / a).round().min(255.0) as u32) << s;
            (((a * 255.0).round() as u32) << 24) | f(16) | f(8) | f(0)
        })
        .collect()
}

/// Znak stavu pre okno rozboru (veľká pečať 22 px pri mierke 1,1).
pub fn znak_stavu(p: &Platno, t: &Tema, stav: Stav, x: f32, y: f32, s: f32) {
    znak(p, t, stav, x, y, s)
}

/// Znak stavu: plný kruh 20 px a v ňom fajka, krížik alebo pomlčka (viewBox 0 0 20 20).
fn znak(p: &Platno, t: &Tema, stav: Stav, x: f32, y: f32, s: f32) {
    let m = s;
    let (farba, glyf) = match stav {
        Stav::Zelena => (t.ok, t.ok_pozadie),
        Stav::Cervena => (t.zle, t.zle_pozadie),
        Stav::Siva => (t.siva, t.mica),
    };
    p.kruh(x + 10.0 * m, y + 10.0 * m, 10.0 * m, farba);
    let b = |px: f32, py: f32| (x + px * m, y + py * m);
    let hr = 1.9 * m;
    match stav {
        Stav::Zelena => p.ciara(&[b(6.0, 10.3), b(8.6, 12.9), b(14.2, 7.2)], hr, glyf),
        Stav::Cervena => {
            p.ciara(&[b(7.0, 7.0), b(13.0, 13.0)], hr, glyf);
            p.ciara(&[b(13.0, 7.0), b(7.0, 13.0)], hr, glyf);
        }
        Stav::Siva => p.ciara(&[b(6.5, 10.0), b(13.5, 10.0)], hr, glyf),
    }
}

/// Nepriehľadné farby tlačidla Fluent na pozadí `pozadie`: (výplň, obrys, spodný okraj).
/// výplň --tlac na pozadí, obrys --tlac-okraj a spodok --tlac-spodok na výplni.
pub fn farby_tlacidla(t: &Tema, pozadie: u32) -> (u32, u32, u32) {
    let pod = mix(pozadie, t.tlac.0, t.tlac.1);
    (pod, mix(pod, t.tlac_okraj.0, t.tlac_okraj.1), mix(pod, t.tlac_spodok.0, t.tlac_spodok.1))
}

/// Tlačidlo Fluent: výplň, obrys a tmavší spodný okraj, text v strede.
fn tlacidlo(p: &Platno, t: &Tema, o: Obd, text: &str, pis: &Pismo, s: f32, nad: bool) {
    let pol = 4.0 * s;
    let hr = v(1.0, s).max(1) as f32;
    // Farby vopred zmiešané ako v CSS (obrys leží nad výplňou tlačidla) a kreslené nepriehľadne: spodný okraj ako
    // celý tvar, nad ním obrys bez spodného riadku, potom výplň. Priesvitné vrstvy by sa skladali do tmavého obrysu.
    let (pod, okraj, spodok) = farby_tlacidla(t, t.pozadie);
    p.tvar(o, pol, spodok, 1.0);
    let horna = Obd { x: o.x, y: o.y, w: o.w, h: o.h - hr as i32 };
    p.tvar(horna, pol, okraj, 1.0);
    let vnutro = Obd { x: o.x + hr as i32, y: o.y + hr as i32, w: o.w - 2 * hr as i32, h: o.h - 2 * hr as i32 };
    p.tvar(vnutro, (pol - hr).max(0.0), pod, 1.0);
    if nad {
        p.tvar(vnutro, (pol - hr).max(0.0), t.text, if t.tmava { 0.045 } else { 0.03 });
    }
    p.text(pis, t.text, text, Obd { x: o.x, y: o.y - v(1.0, s), w: o.w, h: o.h }, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
}

/// Nakreslí celú kartu na plátno veľkosti rozloženia. `nad` = miesto pod myšou.
pub fn kresli(p: &Platno, k: &Karta, t: &Tema, pis: &Pisma, r: &Rozlozenie, s: f32, nad: Option<Ciel>) {
    p.vypln(Obd { x: 0, y: 0, w: r.w, h: r.h }, t.pozadie);
    // hlavička: ikona, „Whence, Stiahnuté“, ... a X
    let x0 = v(14.0, s);
    ikona_appky(p, x0 as f32, (v(20.0, s) - v(8.0, s)) as f32, v(16.0, s) as f32);
    let tx = x0 + v(16.0, s) + v(8.0, s);
    p.text(&pis.maly, t.text2, tr!("Whence, Stiahnuté", "Whence, Downloads"),Obd { x: tx, y: 0, w: r.viac.x - tx, h: v(40.0, s) }, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    for (o, glyf, c) in [(r.viac, "\u{E712}", Ciel::Viac), (r.krizik, "\u{E8BB}", Ciel::Krizik)] {
        if nad == Some(c) {
            p.tvar(o, 4.0 * s, t.text, if t.tmava { 0.06 } else { 0.04 });
        }
        p.text(&pis.ikony, t.text2, glyf, o, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }
    // pečať
    let pc = r.pecat;
    let (pozadie, krytie) = match k.stav {
        Stav::Zelena => (t.ok_pozadie, 1.0),
        Stav::Cervena => (t.zle_pozadie, 1.0),
        Stav::Siva => t.siva_pozadie,
    };
    p.tvar(pc, 6.0 * s, pozadie, krytie);
    p.tvar_obrys(pc, 6.0 * s, v(1.0, s).max(1) as f32, t.ciara.0, t.ciara.1);
    let ox = pc.x + v(1.0, s) + v(12.0, s);
    let oy = pc.y + v(1.0, s) + v(12.0, s);
    znak(p, t, k.stav, ox as f32, (oy + v(2.0, s)) as f32, s);
    let px_ = ox + v(20.0, s) + v(12.0, s);
    let pw = pc.x + pc.w - v(13.0, s) - px_;
    p.text(&pis.titul, t.text, &k.titul, Obd { x: px_, y: oy, w: pw, h: v(20.0, s) }, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    p.text(&pis.maly, t.text2, &k.pod, Obd { x: px_, y: oy + v(22.0, s), w: pw, h: v(16.0, s) }, DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    // riadky Súbor, Vydanie, Podpis
    let kx = x0 + v(2.0, s);
    let hx = kx + v(62.0, s);
    let hw = r.w - x0 - v(2.0, s) - hx;
    let riadok = v(16.0, s);
    if k.oznam.is_none() {
        for (i, kluc) in [tr!("Súbor", "File"), tr!("Vydanie", "Release"), tr!("Podpis", "Signature")].into_iter().enumerate() {
            let (y, h) = r.riadky[i];
            p.text(&pis.maly, t.text2, kluc, Obd { x: kx, y, w: v(62.0, s), h: riadok }, DT_SINGLELINE);
            match i {
                0 => {
                    if r.velkost_vedla {
                        p.text(&pis.maly, t.text, &k.subor, Obd { x: hx, y, w: hw, h: riadok }, DT_SINGLELINE);
                        let sx = hx + p.sirka(&pis.maly, &k.subor) + v(4.0, s);
                        p.text(&pis.maly, t.text2, &k.velkost, Obd { x: sx, y, w: hx + hw - sx, h: riadok }, DT_SINGLELINE);
                    } else {
                        p.text(&pis.maly, t.text, &k.subor, Obd { x: hx, y, w: hw, h: h - riadok }, ZALOM);
                        p.text(&pis.maly, t.text2, &k.velkost, Obd { x: hx, y: y + h - riadok, w: hw, h: riadok }, DT_SINGLELINE);
                    }
                }
                1 => p.text(&pis.maly, t.text, &k.vydanie, Obd { x: hx, y, w: hw, h }, ZALOM),
                _ => {
                    let h1 = p.vyska_textu(&pis.maly, &k.podpis, hw, ZALOM).max(riadok);
                    p.text(&pis.maly, t.text, &k.podpis, Obd { x: hx, y, w: hw, h: h1 }, ZALOM);
                    if let Some(d) = &k.podpis2 {
                        p.text(&pis.maly, t.text2, d, Obd { x: hx, y: y + h1, w: hw, h: h - h1 }, ZALOM);
                    }
                }
            }
        }
        // čiara a veta
        p.tvar(Obd { x: kx, y: r.ciara_y, w: r.w - 2 * kx, h: v(1.0, s).max(1) }, 0.0, t.ciara.0, t.ciara.1);
    }
    let lh = v(RIADOK_VETY, s);
    for (i, riadok) in riadky_vety(p, &pis.veta, &k.veta, r.veta.w).iter().enumerate() {
        let o = Obd { x: r.veta.x, y: r.veta.y + i as i32 * lh, w: r.veta.w + v(2.0, s), h: lh };
        p.text(&pis.veta, t.text2, riadok, o, DT_VCENTER | DT_SINGLELINE);
    }
    // tlačidlá
    let podrobnosti = if k.oznam == Some(Oznam::Priecinok) { tr!("Nastavenia", "Settings") } else { tr!("Podrobnosti", "Details") };
    tlacidlo(p, t, r.podrobnosti, podrobnosti, &pis.tlac, s, nad == Some(Ciel::Podrobnosti));
    tlacidlo(p, t, r.zavriet, tr!("Zavrieť", "Close"), &pis.tlac, s, nad == Some(Ciel::Zavriet));
}

/// Celá karta ako pixely 0xAARRGGBB so zaoblenými rohmi (mimo rohov priehľadné) a okrajom okna; pre --snapshot.
pub fn obraz_karty(k: &Karta, tmava: bool, s: f32) -> Option<(Vec<u32>, i32, i32)> {
    let t = Tema::nova(tmava);
    let pis = Pisma::nove(s);
    let meraj = Platno::new(1, 1)?;
    let r = rozloz(&meraj, k, &pis, s);
    let p = Platno::new(r.w, r.h)?;
    kresli(&p, k, &t, &pis, &r, s, None);
    // okraj okna 1 px a rohy 8 px ako DWM pri DWMWCP_ROUND
    let o = Obd { x: 0, y: 0, w: r.w, h: r.h };
    p.tvar_obrys(o, 8.0 * s, v(1.0, s).max(1) as f32, t.okraj_okna, 1.0);
    let px = p.pixely();
    let mut out = Vec::with_capacity(px.len());
    for y in 0..r.h {
        for x in 0..r.w {
            let a = crate::kresba::pokrytie(x as f32 + 0.5, y as f32 + 0.5, 0.0, 0.0, r.w as f32, r.h as f32, 8.0 * s);
            let a = (a * 255.0).round() as u32;
            out.push((a << 24) | (px[(y * r.w + x) as usize] & 0xFF_FFFF));
        }
    }
    Some((out, r.w, r.h))
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::karta::{ukazka, z_rozboru};

    #[test]
    fn rozlozenie_pri_100_a_200_percentach() {
        let k = z_rozboru(&ukazka("card-green").unwrap());
        let p = Platno::new(1, 1).unwrap();
        let r1 = rozloz(&p, &k, &Pisma::nove(1.0), 1.0);
        assert_eq!(r1.w, 364);
        assert!(r1.velkost_vedla, "meno a 7,0 MB sa zmestia na jeden riadok");
        assert!(r1.h > 300 && r1.h < 420, "výška {}", r1.h);
        let r2 = rozloz(&p, &k, &Pisma::nove(2.0), 2.0);
        assert_eq!(r2.w, 728);
        assert!((r2.h - 2 * r1.h).abs() <= 12, "200 %: {} proti {}", r2.h, r1.h);
        // tlačidlá a krížik sa dajú trafiť
        assert_eq!(r1.ciel(r1.zavriet.x + 5, r1.zavriet.y + 5), Some(Ciel::Zavriet));
        assert_eq!(r1.ciel(r1.krizik.x + 14, r1.krizik.y + 14), Some(Ciel::Krizik));
        assert_eq!(r1.ciel(r1.podrobnosti.x + 1, r1.podrobnosti.y + 1), Some(Ciel::Podrobnosti));
        assert_eq!(r1.ciel(r1.viac.x + 2, r1.viac.y + 2), Some(Ciel::Viac));
        assert_eq!(r1.ciel(5, r1.h / 2), None);
    }

    #[test]
    fn veta_13_px_na_3_riadky_a_ciara_hned_pod_riadkami() {
        // zelená veta v troch riadkoch po 18 px, čiara 4 px pod riadkom Podpis
        let k = z_rozboru(&ukazka("card-green").unwrap());
        let p = Platno::new(1, 1).unwrap();
        let r = rozloz(&p, &k, &Pisma::nove(2.0), 2.0);
        let (y, h) = r.riadky[2];
        assert_eq!(r.ciara_y, y + h + 8);
        assert_eq!(r.veta.h, 3 * 36, "{:?}", riadky_vety(&p, &Pisma::nove(2.0).veta, &k.veta, r.veta.w));
        assert_eq!(r.h, 678);
    }

    #[test]
    fn oznam_bez_riadkov_je_nizsi() {
        let p = Platno::new(1, 1).unwrap();
        let k = crate::karta::oznam_priecinka(r"E:\Downloads");
        let r = rozloz(&p, &k, &Pisma::nove(1.0), 1.0);
        assert_eq!(r.riadky, [(0, 0); 3]);
        assert_eq!(r.veta.y, r.pecat.y + r.pecat.h + 12);
        assert!(r.h < rozloz(&p, &z_rozboru(&ukazka("card-red").unwrap()), &Pisma::nove(1.0), 1.0).h);
        assert_eq!(r.ciel(r.zavriet.x + 5, r.zavriet.y + 5), Some(Ciel::Zavriet));
        assert!(obraz_karty(&k, true, 1.0).is_some());
    }

    #[test]
    fn dlhe_meno_sa_zalomi_a_karta_narastie() {
        let mut r = ukazka("card-grey").unwrap();
        r.meno = "velmi-dlhe-meno-instalatora-ktore-sa-nezmesti-na-jeden-riadok-karty-v2.2.1-x86_64.exe".into();
        let k = z_rozboru(&r);
        let p = Platno::new(1, 1).unwrap();
        let kr = z_rozboru(&ukazka("card-grey").unwrap());
        let a = rozloz(&p, &kr, &Pisma::nove(1.0), 1.0);
        let b = rozloz(&p, &k, &Pisma::nove(1.0), 1.0);
        assert!(!b.velkost_vedla);
        assert!(b.h > a.h);
    }

    #[test]
    fn obraz_ma_priehladne_rohy_a_farbu_stavu() {
        for (sc, tmava) in [("card-green", false), ("card-red", true), ("card-grey", false)] {
            let k = z_rozboru(&ukazka(sc).unwrap());
            let (px, w, h) = obraz_karty(&k, tmava, 1.0).unwrap();
            assert_eq!(w, 364);
            assert_eq!(px[0] >> 24, 0, "{sc}: roh priehľadný");
            assert_eq!(px[(h / 2 * w + w / 2) as usize] >> 24, 255);
            // stred pečate má farbu pozadia stavu
            let t = Tema::nova(tmava);
            let stred = px[(60 * w + 330) as usize] & 0xFF_FFFF;
            let cakana = match k.stav {
                Stav::Zelena => t.ok_pozadie,
                Stav::Cervena => t.zle_pozadie,
                Stav::Siva => mix(t.pozadie, t.siva_pozadie.0, t.siva_pozadie.1),
            };
            let blizko = [0, 8, 16].iter().all(|&b| (((stred >> b) & 0xFF) as i32 - ((cakana >> b) & 0xFF) as i32).abs() <= 2);
            assert!(blizko, "{sc}: {stred:06X} proti {cakana:06X}");
        }
    }
}

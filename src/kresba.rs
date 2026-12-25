// Kreslenie karty: GDI do 32-bitovej bitmapy v pamäti (dvojitý buffer), text cez DrawTextW pri skutočnom DPI,
// vyhladené tvary vlastným pokrytím (Platno, Pismo, pokrytie, mix, vzdialenosť k úsečke, PNG bez cudzích crates).
use crate::w32::*;
use std::ffi::c_void;
use std::ptr::null_mut;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Obd {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Obd {
    pub fn obsahuje(&self, x: i32, y: i32) -> bool {
        self.w > 0 && self.h > 0 && x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

/// Pamäťová bitmapa 32 bit (pixely 0x00RRGGBB, zhora nadol) s kontextom na kreslenie.
pub struct Platno {
    pub dc: HDC,
    pub bmp: HBITMAP,
    stara: HGDIOBJ,
    pub bity: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Platno {
    pub fn new(w: i32, h: i32) -> Option<Platno> {
        let (w, h) = (w.max(1), h.max(1));
        unsafe {
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..Default::default() },
                bmiColors: [0],
            };
            let dc = CreateCompatibleDC(0);
            if dc == 0 {
                return None;
            }
            let mut bity: *mut c_void = null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bity, 0, 0);
            if bmp == 0 || bity.is_null() {
                DeleteDC(dc);
                return None;
            }
            let stara = SelectObject(dc, bmp);
            SetBkMode(dc, TRANSPARENT);
            Some(Platno { dc, bmp, stara, bity: bity as *mut u32, w, h })
        }
    }

    /// Pixely len na čítanie.
    pub fn pixely(&self) -> &[u32] {
        unsafe { GdiFlush() };
        unsafe { std::slice::from_raw_parts(self.bity, (self.w * self.h) as usize) }
    }

    /// Farba jedného pixelu 0xRRGGBB (mimo plátna najbližší okraj).
    pub fn pixel(&self, x: i32, y: i32) -> u32 {
        let (x, y) = (x.clamp(0, self.w - 1), y.clamp(0, self.h - 1));
        self.pixely()[(y * self.w + x) as usize] & 0xFF_FFFF
    }

    /// Pre okno s rozšíreným rámom DWM: pixely presne vo farbe `pozadie` budú priehľadné (0, predpočítaná alfa),
    /// všetky ostatné nepriehľadné (alfa 255). GDI alfu nenastavuje, preto sa volá tesne pred BitBlt do okna.
    pub fn priehladne_pozadie(&self, pozadie: u32) {
        let px = unsafe { self.px() };
        let kluc = pozadie & 0xFF_FFFF;
        for p in px.iter_mut() {
            *p = if *p & 0xFF_FFFF == kluc { 0 } else { *p | 0xFF00_0000 };
        }
    }

    /// Meniteľné pixely pre kresliace metódy s &self.
    /// SAFETY: volá ju len metóda plátna, ktorá drží jediný rez po celý čas kreslenia a medzitým nevolá GDI na
    /// tomto DC; plátno nie je Sync (surový ukazovateľ), takže iné vlákno rez mať nemôže.
    #[allow(clippy::mut_from_ref)]
    unsafe fn px(&self) -> &mut [u32] {
        GdiFlush();
        std::slice::from_raw_parts_mut(self.bity, (self.w * self.h) as usize)
    }

    fn orez(&self, r: Obd) -> (i32, i32, i32, i32) {
        let x0 = r.x.max(0);
        let y0 = r.y.max(0);
        let x1 = (r.x + r.w).min(self.w);
        let y1 = (r.y + r.h).min(self.h);
        if x1 <= x0 || y1 <= y0 {
            (0, 0, 0, 0)
        } else {
            (x0, y0, x1, y1)
        }
    }

    /// Vyplní obdĺžnik farbou.
    pub fn vypln(&self, r: Obd, c: u32) {
        let (x0, y0, x1, y1) = self.orez(r);
        if x0 >= x1 {
            return;
        }
        let px = unsafe { self.px() };
        for y in y0..y1 {
            px[(y * self.w + x0) as usize..(y * self.w + x1) as usize].fill(c & 0xFF_FFFF);
        }
    }

    /// Vyhladený zaoblený obdĺžnik (výplň) s krytím `alfa`.
    pub fn tvar(&self, r: Obd, polomer: f32, c: u32, alfa: f32) {
        self.tvar_f(r.x as f32, r.y as f32, r.w as f32, r.h as f32, polomer, c, alfa);
    }

    /// Zaoblený obdĺžnik v desatinných súradniciach.
    #[allow(clippy::too_many_arguments)]
    pub fn tvar_f(&self, x: f32, y: f32, w: f32, h: f32, polomer: f32, c: u32, alfa: f32) {
        let (x0, y0, x1, y1) = self.orez(Obd { x: x.floor() as i32, y: y.floor() as i32, w: w.ceil() as i32 + 2, h: h.ceil() as i32 + 2 });
        if x0 >= x1 {
            return;
        }
        let px = unsafe { self.px() };
        for yy in y0..y1 {
            for xx in x0..x1 {
                let a = pokrytie(xx as f32 + 0.5, yy as f32 + 0.5, x, y, x + w, y + h, polomer) * alfa;
                if a > 0.0 {
                    let i = (yy * self.w + xx) as usize;
                    px[i] = mix(px[i], c, a);
                }
            }
        }
    }

    /// Vyhladený zaoblený obrys hrúbky t (vnútri obdĺžnika).
    pub fn tvar_obrys(&self, r: Obd, polomer: f32, t: f32, c: u32, alfa: f32) {
        let (x0, y0, x1, y1) = self.orez(r);
        if x0 >= x1 {
            return;
        }
        let px = unsafe { self.px() };
        let (l, tp, rr, b) = (r.x as f32, r.y as f32, (r.x + r.w) as f32, (r.y + r.h) as f32);
        for y in y0..y1 {
            for x in x0..x1 {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let von = pokrytie(fx, fy, l, tp, rr, b, polomer);
                let dnu = pokrytie(fx, fy, l + t, tp + t, rr - t, b - t, (polomer - t).max(0.0));
                let a = (von - dnu).max(0.0) * alfa;
                if a > 0.0 {
                    let i = (y * self.w + x) as usize;
                    px[i] = mix(px[i], c, a);
                }
            }
        }
    }

    /// Kreslenie podľa vzdialenostnej funkcie (záporná vnútri) v obdĺžniku `r`.
    pub fn kresli_sdf(&self, r: Obd, c: u32, alfa: f32, sdf: impl Fn(f32, f32) -> f32) {
        let (x0, y0, x1, y1) = self.orez(r);
        if x0 >= x1 {
            return;
        }
        let px = unsafe { self.px() };
        for y in y0..y1 {
            for x in x0..x1 {
                let d = sdf(x as f32 + 0.5, y as f32 + 0.5);
                let a = (0.5 - d).clamp(0.0, 1.0) * alfa;
                if a > 0.0 {
                    let i = (y * self.w + x) as usize;
                    px[i] = mix(px[i], c, a);
                }
            }
        }
    }

    /// Plný kruh.
    pub fn kruh(&self, cx: f32, cy: f32, r: f32, c: u32) {
        let o = Obd { x: (cx - r - 2.0) as i32, y: (cy - r - 2.0) as i32, w: (2.0 * r + 5.0) as i32, h: (2.0 * r + 5.0) as i32 };
        self.kresli_sdf(o, c, 1.0, |x, y| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r);
    }

    /// Lomená čiara s okrúhlymi koncami (body v px), hrúbka `t`.
    pub fn ciara(&self, body: &[(f32, f32)], t: f32, c: u32) {
        if body.len() < 2 {
            return;
        }
        let (mut l, mut tp, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in body {
            l = l.min(x);
            tp = tp.min(y);
            r = r.max(x);
            b = b.max(y);
        }
        let o = Obd { x: (l - t - 2.0) as i32, y: (tp - t - 2.0) as i32, w: (r - l + 2.0 * t + 5.0) as i32, h: (b - tp + 2.0 * t + 5.0) as i32 };
        self.kresli_sdf(o, c, 1.0, |x, y| {
            body.windows(2).map(|s| sdf_usecka(x, y, s[0].0, s[0].1, s[1].0, s[1].1)).fold(f32::MAX, f32::min) - t / 2.0
        });
    }

    /// Text v obdĺžniku, `priznaky` sú DT_*. Pôvodné písmo DC sa po kreslení vráti.
    pub fn text(&self, pismo: &Pismo, c: u32, text: &str, r: Obd, priznaky: u32) {
        if r.w <= 0 || text.is_empty() {
            return;
        }
        unsafe {
            GdiFlush();
            let stare = SelectObject(self.dc, pismo.0);
            SetTextColor(self.dc, cref(c));
            let t: Vec<u16> = text.encode_utf16().collect();
            let mut rc = RECT { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h.max(1) };
            DrawTextW(self.dc, t.as_ptr(), t.len() as i32, &mut rc, priznaky | DT_NOPREFIX);
            SelectObject(self.dc, stare);
            GdiFlush();
        }
    }

    /// Výška textu zalomeného na šírku `w` (DT_CALCRECT, nič nekreslí).
    pub fn vyska_textu(&self, pismo: &Pismo, text: &str, w: i32, priznaky: u32) -> i32 {
        if text.is_empty() {
            return 0;
        }
        unsafe {
            let stare = SelectObject(self.dc, pismo.0);
            let t: Vec<u16> = text.encode_utf16().collect();
            let mut rc = RECT { left: 0, top: 0, right: w.max(1), bottom: 0 };
            DrawTextW(self.dc, t.as_ptr(), t.len() as i32, &mut rc, priznaky | DT_CALCRECT | DT_NOPREFIX);
            SelectObject(self.dc, stare);
            rc.bottom - rc.top
        }
    }

    pub fn sirka(&self, pismo: &Pismo, text: &str) -> i32 {
        unsafe {
            let stare = SelectObject(self.dc, pismo.0);
            let t: Vec<u16> = text.encode_utf16().collect();
            let mut s = SIZE::default();
            GetTextExtentPoint32W(self.dc, t.as_ptr(), t.len() as i32, &mut s);
            SelectObject(self.dc, stare);
            s.cx
        }
    }
}

impl Drop for Platno {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.stara);
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

pub struct Pismo(pub HFONT);

impl Pismo {
    /// Písmo s menom, výška em v px (záporná výška pre CreateFontW), váha 400 alebo 600.
    ///
    /// GDI pozná rezy Segoe UI Variable ako samostatné rodiny. Pri váhe 600 by
    /// „Segoe UI Variable Text“ vzal rez Regular a tučnosť len simuloval, preto sa
    /// berie rodina rezu Semibold. Keď ju GDI nemá (Windows 10), padne na
    /// „Segoe UI Semibold“.
    pub fn s_menom(meno: &str, vyska: i32, vaha: i32, kvalita: u32) -> Pismo {
        if vaha >= 600 {
            if let Some(rez) = rez_semibold(meno) {
                if let Some(p) = Pismo::presne(rez, vyska, vaha, kvalita) {
                    return p;
                }
                if let Some(p) = Pismo::presne("Segoe UI Semibold", vyska, vaha, kvalita) {
                    return p;
                }
            }
        }
        Pismo::vytvor(meno, vyska, vaha, kvalita)
    }

    fn vytvor(meno: &str, vyska: i32, vaha: i32, kvalita: u32) -> Pismo {
        let t = ws(meno);
        let h = unsafe { CreateFontW(-vyska.max(1), 0, 0, 0, vaha, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, kvalita, DEFAULT_PITCH, t.as_ptr()) };
        Pismo(h)
    }

    /// Písmo len vtedy, keď GDI naozaj vybralo rodinu s týmto menom (GetTextFaceW).
    fn presne(meno: &str, vyska: i32, vaha: i32, kvalita: u32) -> Option<Pismo> {
        let p = Pismo::vytvor(meno, vyska, vaha, kvalita);
        if p.0 == 0 {
            return None;
        }
        // GDI meno je najviac 31 znakov ("… Display Semib"), GetTextFaceW môže vrátiť dlhšie celé meno
        if p.meno_rodiny().is_some_and(|m| m.to_lowercase().starts_with(&meno.to_lowercase())) {
            Some(p)
        } else {
            None
        }
    }

    /// Meno rodiny, ktorú GDI pre toto písmo skutočne vybralo.
    pub fn meno_rodiny(&self) -> Option<String> {
        unsafe {
            let dc = CreateCompatibleDC(0);
            if dc == 0 {
                return None;
            }
            let stare = SelectObject(dc, self.0);
            let mut buf = [0u16; 64];
            let n = GetTextFaceW(dc, buf.len() as i32, buf.as_mut_ptr());
            SelectObject(dc, stare);
            DeleteDC(dc);
            if n <= 0 {
                return None;
            }
            let dlzka = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..dlzka]))
        }
    }
}

/// Meno rodiny rezu Semibold pre písma Segoe UI Variable (GDI meno najviac 31 znakov).
fn rez_semibold(meno: &str) -> Option<&'static str> {
    match meno {
        "Segoe UI Variable Text" => Some("Segoe UI Variable Text Semibold"),
        "Segoe UI Variable Display" => Some("Segoe UI Variable Display Semib"),
        "Segoe UI" => Some("Segoe UI Semibold"),
        _ => None,
    }
}

impl Drop for Pismo {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { DeleteObject(self.0) };
        }
    }
}

/// Pokrytie pixela (stred px, py) zaobleným obdĺžnikom, 0 až 1, okraj vyhladený na 1 px.
pub fn pokrytie(px: f32, py: f32, l: f32, t: f32, r: f32, b: f32, polomer: f32) -> f32 {
    if r <= l || b <= t {
        return 0.0;
    }
    let pol = polomer.min((r - l) / 2.0).min((b - t) / 2.0).max(0.0);
    let qx = (px - (l + r) / 2.0).abs() - ((r - l) / 2.0 - pol);
    let qy = (py - (t + b) / 2.0).abs() - ((b - t) / 2.0 - pol);
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - pol;
    (0.5 - d).clamp(0.0, 1.0)
}

/// Vzdialenosť bodu od úsečky.
pub fn sdf_usecka(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
}

/// COLORREF (0x00BBGGRR) z 0xRRGGBB.
pub fn cref(c: u32) -> u32 {
    ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

/// Zmes farieb a a b (k = 0 celé a, 1 celé b).
pub fn mix(a: u32, b: u32, k: f32) -> u32 {
    if k <= 0.0 {
        return a & 0xFF_FFFF;
    }
    if k >= 1.0 {
        return b & 0xFF_FFFF;
    }
    let f = |s: u32| -> u32 {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        ((x + (y - x) * k).round() as u32).min(255) << s
    };
    f(16) | f(8) | f(0)
}

// --- PNG bez cudzích crates ---

fn crc32(data: &[u8]) -> u32 {
    let mut tab = [0u32; 256];
    for (n, t) in tab.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = tab[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// Súbor ICO s obrázkami PNG (Windows Vista a novšie): hlavička, položky a dáta PNG za sebou.
pub fn ico(obrazy: &[(Vec<u32>, i32)]) -> Vec<u8> {
    let pngy: Vec<Vec<u8>> = obrazy.iter().map(|(px, n)| png(px, *n, *n)).collect();
    let mut o = vec![0u8, 0, 1, 0];
    o.extend_from_slice(&(obrazy.len() as u16).to_le_bytes());
    let mut posun = 6 + 16 * obrazy.len() as u32;
    for ((_, n), p) in obrazy.iter().zip(&pngy) {
        let b = if *n >= 256 { 0 } else { *n as u8 };
        o.extend_from_slice(&[b, b, 0, 0]);
        o.extend_from_slice(&1u16.to_le_bytes());
        o.extend_from_slice(&32u16.to_le_bytes());
        o.extend_from_slice(&(p.len() as u32).to_le_bytes());
        o.extend_from_slice(&posun.to_le_bytes());
        posun += p.len() as u32;
    }
    for p in pngy {
        o.extend_from_slice(&p);
    }
    o
}

/// PNG (RGBA 8 bit) z pixelov 0xAARRGGBB, deflate bez kompresie (bloky po 65535 B).
pub fn png(px: &[u32], w: i32, h: i32) -> Vec<u8> {
    let mut surove = Vec::with_capacity(((w * 4 + 1) * h) as usize);
    for y in 0..h {
        surove.push(0u8);
        for x in 0..w {
            let c = px[(y * w + x) as usize];
            surove.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8]);
        }
    }
    let mut z = vec![0x78u8, 0x01];
    let mut kusy = surove.chunks(65535).peekable();
    if kusy.peek().is_none() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(k) = kusy.next() {
        z.push(if kusy.peek().is_none() { 1 } else { 0 });
        let n = k.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(k);
    }
    z.extend_from_slice(&adler32(&surove).to_be_bytes());
    let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut kus = |typ: &[u8], data: &[u8]| {
        v.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = typ.to_vec();
        c.extend_from_slice(data);
        v.extend_from_slice(&c);
        v.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    kus(b"IHDR", &ihdr);
    kus(b"IDAT", &z);
    kus(b"IEND", &[]);
    v
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn pixel_a_priehladne_pozadie() {
        let p = Platno::new(4, 1).unwrap();
        p.vypln(Obd { x: 0, y: 0, w: 4, h: 1 }, 0xF3F3F3);
        p.vypln(Obd { x: 1, y: 0, w: 1, h: 1 }, 0xFBFBFB);
        p.vypln(Obd { x: 2, y: 0, w: 1, h: 1 }, 0xF3F3F4);
        assert_eq!(p.pixel(1, 0), 0xFBFBFB);
        assert_eq!(p.pixel(-5, 9), 0xF3F3F3, "mimo plátna najbližší okraj");
        p.priehladne_pozadie(0xF3F3F3);
        assert_eq!(p.pixely(), &[0, 0xFFFB_FBFB, 0xFFF3_F3F4, 0]);
    }

    #[test]
    fn tlacidlo_ma_svetly_obrys_ako_css() {
        // tlačidlo na karte #F9F9F9: výplň, obrys a spodok nepriehľadne, obrys nie tmavší ako #E8E8E8
        let t = crate::vzhlad::Tema::nova(false);
        let (pod, okraj, spodok) = crate::vzhlad::farby_tlacidla(&t, t.pozadie);
        assert_eq!(pod, 0xFDFDFD);
        assert!((okraj & 0xFF) >= 0xE8 && (okraj & 0xFF) <= 0xF0, "{okraj:06X}");
        assert!((spodok & 0xFF) >= 0xD0 && (spodok & 0xFF) <= 0xD6, "{spodok:06X}");
        let t = crate::vzhlad::Tema::nova(true);
        let (_, okraj, spodok) = crate::vzhlad::farby_tlacidla(&t, t.pozadie);
        assert!((okraj & 0xFF) > (spodok & 0xFF) && (okraj & 0xFF) <= 0x4D, "{okraj:06X} {spodok:06X}");
    }

    #[test]
    fn vaha_600_je_skutocny_rez_semibold() {
        // Pri váhe 600 nesmie GDI tučnosť simulovať z Regular.
        let p = Platno::new(4, 4).unwrap();
        let text = "Origin\u{e1}l vydania";
        let semi = Pismo::s_menom("Segoe UI Variable Text", 32, 600, CLEARTYPE_QUALITY);
        let meno = semi.meno_rodiny().unwrap_or_default();
        let simulovane = Pismo::vytvor("Segoe UI Variable Text", 32, 600, CLEARTYPE_QUALITY);
        let regular = Pismo::s_menom("Segoe UI Variable Text", 32, 400, CLEARTYPE_QUALITY);
        let (w_semi, w_sim) = (p.sirka(&semi, text), p.sirka(&simulovane, text));
        eprintln!("rodina {meno}, semibold {w_semi} px, simulovane {w_sim} px, regular {} px", p.sirka(&regular, text));
        if Pismo::presne("Segoe UI Variable Text Semibold", 32, 600, CLEARTYPE_QUALITY).is_some() {
            assert_eq!(meno, "Segoe UI Variable Text Semibold");
            assert_eq!(w_semi, 236, "skutočný Semibold pri 32 px");
            assert_ne!(w_sim, w_semi, "simulované stučnenie má inú šírku");
            let d = Pismo::s_menom("Segoe UI Variable Display", 40, 600, CLEARTYPE_QUALITY);
            let dm = d.meno_rodiny().unwrap_or_default();
            eprintln!("nadpis: rodina {dm}");
            assert!(dm.starts_with("Segoe UI Variable Display Semib"), "{dm}");
        } else {
            assert_eq!(meno, "Segoe UI Semibold", "Windows 10 bez Segoe UI Variable");
        }
        // Váha 400 a iné písma ostávajú pod pôvodným menom.
        assert_eq!(regular.meno_rodiny().as_deref(), Some("Segoe UI Variable Text"));
        let ik = Pismo::s_menom("Segoe Fluent Icons", 20, 400, ANTIALIASED_QUALITY);
        assert_eq!(ik.meno_rodiny().as_deref(), Some("Segoe Fluent Icons"));
    }

    #[test]
    fn mix_a_cref() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
        assert_eq!(mix(0x123456, 0xFFFFFF, 0.0), 0x123456);
        assert_eq!(cref(0x112233), 0x332211);
    }

    #[test]
    fn png_hlavicka_a_crc() {
        let p = png(&[0xFF00_0000, 0xFFFF_FFFF], 2, 1);
        assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&p[12..16], b"IHDR");
        // CRC IEND je známa hodnota AE 42 60 82
        assert_eq!(&p[p.len() - 4..], &[0xAE, 0x42, 0x60, 0x82]);
    }

    #[test]
    fn pokrytie_okraj() {
        assert_eq!(pokrytie(5.0, 5.0, 0.0, 0.0, 10.0, 10.0, 2.0), 1.0);
        assert_eq!(pokrytie(20.0, 5.0, 0.0, 0.0, 10.0, 10.0, 2.0), 0.0);
        // roh zaoblený: pixel v rohu mimo oblúka
        assert!(pokrytie(0.2, 0.2, 0.0, 0.0, 10.0, 10.0, 4.0) < 0.1);
    }
}

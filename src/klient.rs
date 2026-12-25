// HTTPS GET na api.github.com cez WinHTTP (súčasť Windows, bez cudzích knižníc).
// Strop tela 5 MB namiesto 2 KB, časový limit 15 s, hlavičky User-Agent, Accept a If-None-Match (ETag),
// navyše čítanie hlavičiek ETag a X-RateLimit-Remaining.
// Von ide len cesta dotazu (vlastník, repo, značka alebo číslo repa), nikdy súbor, hash ani cesta k súboru.
use std::ffi::c_void;
use std::time::{Duration, Instant};

/// Strop tela odpovede; väčšia odpoveď sa označí ako orezaná a nepoužije sa.
pub const STROP_TELA: usize = 5 * 1024 * 1024;
/// Časový limit celého dotazu (preklad mena, spojenie, poslanie, prijatie aj čítanie tela).
pub const LIMIT: Duration = Duration::from_secs(15);
pub const HOST_API: &str = "api.github.com";

/// Odpoveď servera. kod 0 znamená, že spojenie sa nenadviazalo, vypršal čas alebo zlyhal certifikát.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Odpoved {
    pub kod: u16,
    pub etag: Option<String>,
    /// X-RateLimit-Remaining (koľko dotazov bez prihlásenia ostáva v tejto hodine).
    pub zostava: Option<u64>,
    pub telo: Vec<u8>,
    /// Telo bolo väčšie ako STROP_TELA.
    pub orezane: bool,
    /// Odpoveď je z cache: vek uloženého záznamu v sekundách (None: priamo zo siete).
    pub z_cache: Option<u64>,
    /// Uložená odpoveď nahradila dotaz, ktorý zlyhal (limit, výpadok, chyba servera).
    pub nahradna: bool,
}

/// Zvyšok časového limitu v ms pre ďalšiu fázu dotazu; None, keď limit vypršal.
pub fn zvysok_ms(ubehlo: Duration) -> Option<i32> {
    let z = LIMIT.checked_sub(ubehlo)?.as_millis();
    (z > 0).then(|| z.min(i32::MAX as u128) as i32)
}

/// User-Agent: GitHub bez neho vráti 403 (overené 13. 12. 2026).
pub fn agent() -> String {
    format!("Whence/{}", env!("CARGO_PKG_VERSION"))
}

/// ETag smie ísť späť do hlavičky len ako tlačiteľné ASCII bez CR a LF, najviac 200 znakov.
pub fn cisty_etag(e: &str) -> Option<String> {
    let e = e.trim();
    (!e.is_empty() && e.len() <= 200 && e.bytes().all(|b| (0x20..0x7f).contains(&b))).then(|| e.to_string())
}

/// Hlavičky dotazu (bez User-Agent, ten nastaví WinHttpOpen).
pub fn hlavicky(etag: Option<&str>) -> String {
    let mut h = String::from("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n");
    if let Some(e) = etag.and_then(cisty_etag) {
        h.push_str("If-None-Match: ");
        h.push_str(&e);
        h.push_str("\r\n");
    }
    h
}

#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(agent: *const u16, pristup: u32, proxy: *const u16, obchadzka: *const u16, priznaky: u32) -> *mut c_void;
    fn WinHttpConnect(s: *mut c_void, server: *const u16, port: u16, r: u32) -> *mut c_void;
    fn WinHttpOpenRequest(c: *mut c_void, sloveso: *const u16, objekt: *const u16, verzia: *const u16,
                          referer: *const u16, typy: *const *const u16, priznaky: u32) -> *mut c_void;
    fn WinHttpSetTimeouts(h: *mut c_void, preklad: i32, spojenie: i32, poslanie: i32, prijatie: i32) -> i32;
    fn WinHttpSendRequest(r: *mut c_void, hlavicky: *const u16, dlzka: u32, telo: *const c_void,
                          dlzka_tela: u32, celkom: u32, kontext: usize) -> i32;
    fn WinHttpReceiveResponse(r: *mut c_void, rezerva: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(r: *mut c_void, info: u32, meno: *const u16, buf: *mut c_void,
                           dlzka: *mut u32, index: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: *mut c_void) -> i32;
    fn WinHttpReadData(r: *mut c_void, buf: *mut c_void, dlzka: u32, precitane: *mut u32) -> i32;
}

const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_ETAG: u32 = 54;
const WINHTTP_QUERY_CUSTOM: u32 = 65535;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
/// WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY (systémové proxy ako prehliadač)
const WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;

/// Textová hlavička odpovede (ETag alebo vlastná podľa mena).
unsafe fn hlavicka(poziadavka: *mut c_void, info: u32, meno: Option<&str>) -> Option<String> {
    let meno_w = meno.map(crate::ffi::w);
    let meno_p = meno_w.as_ref().map(|m| m.as_ptr()).unwrap_or(std::ptr::null());
    let mut buf = [0u16; 256];
    let mut dlzka = (buf.len() * 2) as u32;
    if WinHttpQueryHeaders(poziadavka, info, meno_p, buf.as_mut_ptr() as *mut c_void, &mut dlzka, std::ptr::null_mut()) == 0 {
        return None;
    }
    let n = (dlzka as usize / 2).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..n]))
}

/// GET https://api.github.com<cesta> s hlavičkami Whence; voliteľne If-None-Match s ETag z cache.
pub fn get(cesta: &str, etag: Option<&str>) -> Odpoved {
    get_z(HOST_API, cesta, etag)
}

/// GET na ľubovoľný https host (testy a budúce použitie); vždy cez TLS s overením certifikátu.
pub fn get_z(host: &str, cesta: &str, etag: Option<&str>) -> Odpoved {
    use crate::ffi::w;
    let mut o = Odpoved::default();
    let zaciatok = Instant::now();
    // Limit platí na celý dotaz: pred každou fázou sa časové limity WinHTTP nastavia na zvyšok.
    let nastav = |h: *mut c_void| -> bool {
        match zvysok_ms(zaciatok.elapsed()) {
            Some(ms) => {
                unsafe { WinHttpSetTimeouts(h, ms, ms, ms, ms) };
                true
            }
            None => false,
        }
    };
    unsafe {
        let relacia = WinHttpOpen(w(&agent()).as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if relacia.is_null() {
            return o;
        }
        nastav(relacia);
        let spojenie = WinHttpConnect(relacia, w(host).as_ptr(), 443, 0);
        if !spojenie.is_null() {
            let poziadavka = WinHttpOpenRequest(spojenie, w("GET").as_ptr(), w(cesta).as_ptr(), std::ptr::null(),
                                                std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE);
            if !poziadavka.is_null() {
                let h = w(&hlavicky(etag));
                if nastav(poziadavka)
                    && WinHttpSendRequest(poziadavka, h.as_ptr(), u32::MAX, std::ptr::null(), 0, 0, 0) != 0
                    && nastav(poziadavka)
                    && WinHttpReceiveResponse(poziadavka, std::ptr::null_mut()) != 0 {
                    let mut kod: u32 = 0;
                    let mut dlzka = 4u32;
                    if WinHttpQueryHeaders(poziadavka, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, std::ptr::null(),
                                           &mut kod as *mut u32 as *mut c_void, &mut dlzka, std::ptr::null_mut()) == 0 {
                        kod = 0;
                    }
                    o.etag = hlavicka(poziadavka, WINHTTP_QUERY_ETAG, None).and_then(|e| cisty_etag(&e));
                    o.zostava = hlavicka(poziadavka, WINHTTP_QUERY_CUSTOM, Some("X-RateLimit-Remaining"))
                        .and_then(|z| z.trim().parse().ok());
                    let mut kus = vec![0u8; 64 * 1024];
                    let mut uplne = false;
                    loop {
                        if !nastav(poziadavka) {
                            break;
                        }
                        let mut n = 0u32;
                        if WinHttpReadData(poziadavka, kus.as_mut_ptr() as *mut c_void, kus.len() as u32, &mut n) == 0 {
                            break;
                        }
                        if n == 0 {
                            uplne = true;
                            break;
                        }
                        if o.telo.len() + n as usize > STROP_TELA {
                            o.orezane = true;
                            uplne = true;
                            break;
                        }
                        o.telo.extend_from_slice(&kus[..n as usize]);
                    }
                    // Neúplné telo (výpadok počas čítania alebo časový limit) sa správa ako výpadok siete.
                    o.kod = if uplne { kod.min(u16::MAX as u32) as u16 } else { 0 };
                    if o.orezane {
                        o.telo.clear();
                    }
                }
                WinHttpCloseHandle(poziadavka);
            }
            WinHttpCloseHandle(spojenie);
        }
        WinHttpCloseHandle(relacia);
    }
    o
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn hlavicky_a_etag() {
        assert!(agent().starts_with("Whence/"));
        let h = hlavicky(Some("W/\"abc\""));
        assert!(h.contains("Accept: application/vnd.github+json\r\n"));
        assert!(h.contains("If-None-Match: W/\"abc\"\r\n"));
        // ETag s CR a LF by vložil cudziu hlavičku, preto sa zahodí
        assert!(!hlavicky(Some("\"a\"\r\nX-Zle: 1")).contains("If-None-Match"));
        assert!(!hlavicky(None).contains("If-None-Match"));
        assert_eq!(cisty_etag(&"a".repeat(201)), None);
    }

    #[test]
    fn limit_na_cely_dotaz() {
        // každá fáza dostane len zvyšok z 15 s, nie celých 15 s
        assert_eq!(zvysok_ms(Duration::ZERO), Some(15_000));
        assert_eq!(zvysok_ms(Duration::from_millis(14_000)), Some(1_000));
        assert_eq!(zvysok_ms(Duration::from_secs(15)), None);
        assert_eq!(zvysok_ms(Duration::from_secs(40)), None);
    }
}

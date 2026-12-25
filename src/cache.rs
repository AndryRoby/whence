// Cache odpovedí API GitHubu v %LOCALAPPDATA%\Whence\cache\ kvôli limitu 60 dotazov za hodinu bez prihlásenia.
// Kľúč je len z cesty dotazu (vlastník, repo, značka alebo číslo repa). V cache nikdy nie je hash súboru,
// cesta k súboru ani HostUrl; ukladá sa ETag, verejné telo odpovede GitHubu a čas dotazu.
//
// GitHub bez prihlásenia ráta do limitu aj odpoveď 304 (overené 14. 12. 2026), preto:
// - čerstvá cache (dotaz pred menej ako 10 minútami) sa použije bez siete;
// - pri vyčerpanom limite (403 alebo 429), výpadku siete (kód 0) a chybe servera (5xx) sa použije uložená
//   odpoveď a odpoveď nesie jej vek (`z_cache`, `nahradna`), aby výstup povedal, že je z cache.
// Súbeh: záznam nesie čas odoslania dotazu; starší dotaz nikdy neprepíše novší záznam,
// zápis ide pod zámkom súboru a cez jedinečný dočasný súbor.
use crate::json::{self, J};
use crate::klient::{self, Odpoved};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Strop jedného súboru cache (telo najviac 5 MB plus obálka a escapovanie).
const STROP_SUBORU: u64 = 12 * 1024 * 1024;
/// Do tohto veku sa uložená odpoveď použije bez dotazu.
pub const CERSTVA_MS: u64 = 10 * 60 * 1000;
/// Ako dlho sa čaká na zámok iného procesu pri zápise.
const CAKAJ_NA_ZAMOK: Duration = Duration::from_secs(2);

pub fn priecinok() -> PathBuf {
    crate::ffi::lokalny_priecinok().join("cache")
}

/// Kľúč cache z cesty dotazu: vlastník a repo malými písmenami (GitHub ich nerozlišuje), značka ostane presne.
pub fn kluc(cesta: &str) -> String {
    match cesta.strip_prefix("/repos/") {
        Some(z) => {
            let mut casti = z.splitn(3, '/');
            let v = casti.next().unwrap_or("").to_ascii_lowercase();
            let r = casti.next().unwrap_or("").to_ascii_lowercase();
            match casti.next() {
                Some(zvysok) => format!("/repos/{v}/{r}/{zvysok}"),
                None => format!("/repos/{v}/{r}"),
            }
        }
        None => cesta.to_string(),
    }
}

/// Meno súboru z kľúča: bezpečné znaky ostanú, ostatné ako %XX; dlhý kľúč ako SHA-256 kľúča (nie súboru).
pub fn meno_suboru(kluc: &str) -> String {
    let mut o = String::with_capacity(kluc.len() + 5);
    for &c in kluc.as_bytes() {
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_') {
            o.push(c as char);
        } else if c == b'/' {
            o.push('~');
        } else {
            o.push_str(&format!("%{c:02X}"));
        }
    }
    if o.len() > 150 {
        let h = crate::sha::sha256_bajtov(kluc.as_bytes()).map(|h| crate::sha::hex(&h)).unwrap_or_default();
        o = format!("k-{}", &h[..h.len().min(40)]);
    }
    o.push_str(".json");
    o
}

/// Uložená odpoveď.
#[derive(Debug, Clone, PartialEq)]
pub struct Ulozene {
    pub etag: String,
    pub telo: Vec<u8>,
    /// Čas odoslania dotazu, z ktorého odpoveď pochádza (ms od 1970).
    pub cas_ms: u64,
}

pub fn nacitaj(priecinok: &Path, kluc: &str) -> Option<Ulozene> {
    let b = crate::ffi::citaj_so_stropom(&priecinok.join(meno_suboru(kluc)), STROP_SUBORU)?;
    let j = json::parsuj(std::str::from_utf8(&b).ok()?)?;
    if j.get("key").s()? != kluc {
        return None;
    }
    let etag = klient::cisty_etag(j.get("etag").s()?)?;
    let telo = j.get("body").s()?.as_bytes().to_vec();
    // záznam zo staršej verzie bez času je najstarší možný
    let cas_ms = j.get("time_ms").presne().unwrap_or(0);
    Some(Ulozene { etag, telo, cas_ms })
}

/// Uloží odpoveď dotazu odoslaného v čase `cas_ms`. Novší záznam (z dotazu odoslaného neskôr) neprepíše.
/// Vráti true, keď je záznam s týmto časom na disku. Zápis ide pod zámkom; bez zámku sa nezapíše nič.
pub fn uloz(priecinok: &Path, kluc: &str, etag: &str, telo: &[u8], cas_ms: u64) -> bool {
    let Ok(t) = std::str::from_utf8(telo) else { return false };
    let cesta = priecinok.join(meno_suboru(kluc));
    let Some(_zamok) = crate::ffi::zamkni(&cesta, CAKAJ_NA_ZAMOK) else { return false };
    if let Some(u) = nacitaj(priecinok, kluc) {
        // záznam „z budúcnosti“ (posunuté hodiny o viac ako deň) poradie neblokuje
        let realne = crate::ffi::teraz_ms().saturating_add(24 * 3600 * 1000);
        if u.cas_ms > cas_ms && u.cas_ms <= realne {
            return false;
        }
    }
    let j = J::obj(vec![
        ("key", J::str(kluc)),
        ("etag", J::str(etag)),
        ("time_ms", J::cele(cas_ms)),
        ("body", J::str(t)),
    ]);
    crate::ffi::zapis_atomicky(&cesta, json::zapis(&j).as_bytes()).is_ok()
}

/// Dotaz s cache v reálnom čase.
pub fn s_cache(priecinok: &Path, cesta: &str, siet: &mut dyn FnMut(&str, Option<&str>) -> Odpoved) -> Odpoved {
    s_cache_v(priecinok, cesta, crate::ffi::teraz_ms(), siet)
}

/// Odpoveď z uloženého záznamu.
fn z_ulozeneho(u: Ulozene, teraz_ms: u64, zostava: Option<u64>, nahradna: bool) -> Odpoved {
    Odpoved {
        kod: 200,
        etag: Some(u.etag),
        zostava,
        telo: u.telo,
        orezane: false,
        z_cache: Some(teraz_ms.saturating_sub(u.cas_ms) / 1000),
        nahradna,
    }
}

/// Je odpoveď vyčerpaný limit (403 alebo 429)?
pub fn je_limit(o: &Odpoved) -> bool {
    matches!(o.kod, 403 | 429) && (o.zostava == Some(0) || String::from_utf8_lossy(&o.telo).to_ascii_lowercase().contains("rate limit"))
}

/// Dotaz s cache; `teraz_ms` je čas odoslania dotazu (v testoch pevný).
/// Čerstvý záznam vráti bez siete. Inak pošle If-None-Match; 304 vráti uložené telo ako 200.
/// Pri limite, výpadku a chybe servera vráti uložený záznam s `nahradna` = true, ak nejaký je.
/// `siet` je samotný dotaz (v appke klient::get, v testoch pripravené odpovede).
pub fn s_cache_v(priecinok: &Path, cesta: &str, teraz_ms: u64, siet: &mut dyn FnMut(&str, Option<&str>) -> Odpoved) -> Odpoved {
    let k = kluc(cesta);
    let ulozene = nacitaj(priecinok, &k);
    if let Some(u) = &ulozene {
        if teraz_ms >= u.cas_ms && teraz_ms - u.cas_ms < CERSTVA_MS {
            return z_ulozeneho(u.clone(), teraz_ms, None, false);
        }
    }
    let odp = siet(cesta, ulozene.as_ref().map(|u| u.etag.as_str()));
    match (odp.kod, ulozene) {
        (304, Some(u)) => {
            // GitHub potvrdil, že sa nič nezmenilo: záznam dostane čas tohto dotazu
            uloz(priecinok, &k, &u.etag, &u.telo, teraz_ms);
            let mut o = z_ulozeneho(u, teraz_ms, odp.zostava, false);
            o.z_cache = Some(0);
            o
        }
        (200, _) => {
            if let (Some(e), false) = (odp.etag.as_deref(), odp.orezane) {
                if json::parsuj(&String::from_utf8_lossy(&odp.telo)).is_some() {
                    uloz(priecinok, &k, e, &odp.telo, teraz_ms);
                }
            }
            odp
        }
        (kod, Some(u)) if kod == 0 || (500..=599).contains(&kod) || je_limit(&odp) => z_ulozeneho(u, teraz_ms, odp.zostava, true),
        _ => odp,
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    const T0: u64 = 1_765_000_000_000;

    fn telo(t: &str) -> Vec<u8> {
        format!("{{\"tag_name\":\"{t}\"}}").into_bytes()
    }

    fn ok(e: &str, t: &str) -> Odpoved {
        Odpoved { kod: 200, etag: Some(format!("\"{e}\"")), telo: telo(t), ..Default::default() }
    }

    #[test]
    fn etag_a_304() {
        let p = crate::testovaci_priecinok("cache");
        let cesta = "/repos/example-org/sample-notes/releases/tags/v2.4.1";
        let mut dotazy: Vec<Option<String>> = Vec::new();
        let mut siet = |_: &str, e: Option<&str>| {
            dotazy.push(e.map(String::from));
            if e == Some("\"e1\"") {
                Odpoved { kod: 304, ..Default::default() }
            } else {
                ok("e1", "v2.4.1")
            }
        };
        let a = s_cache_v(&p, cesta, T0, &mut siet);
        // po 11 minútach už záznam nie je čerstvý: ide dotaz s ETag
        let b = s_cache_v(&p, cesta, T0 + 11 * 60_000, &mut siet);
        assert_eq!(a.kod, 200);
        assert_eq!(b.kod, 200);
        assert_eq!(b.telo, a.telo);
        assert_eq!(dotazy, vec![None, Some("\"e1\"".to_string())]);
        // 304 obnoví čas záznamu
        assert_eq!(nacitaj(&p, cesta).unwrap().cas_ms, T0 + 11 * 60_000);
        // meno súboru je len z cesty dotazu
        let m = meno_suboru(cesta);
        assert!(p.join(&m).is_file(), "{m}");
        assert!(!m.contains('/') && !m.contains('\\'));
        assert!(meno_suboru(&"x".repeat(300)).starts_with("k-"));
    }

    #[test]
    fn cerstva_cache_bez_dotazu() {
        // GitHub ráta do limitu aj 304, preto čerstvý záznam nesmie ísť na sieť vôbec
        let p = crate::testovaci_priecinok("cache-cerstva");
        let cesta = "/repositories/123456789";
        let dotazy = std::cell::Cell::new(0);
        let mut siet = |_: &str, _: Option<&str>| {
            dotazy.set(dotazy.get() + 1);
            Odpoved { kod: 200, etag: Some("\"r\"".into()), telo: br#"{"full_name":"example-org/sample-notes"}"#.to_vec(), ..Default::default() }
        };
        let a = s_cache_v(&p, cesta, T0, &mut siet);
        assert_eq!(a.z_cache, None);
        let b = s_cache_v(&p, cesta, T0 + 9 * 60_000, &mut siet);
        assert_eq!(dotazy.get(), 1, "druhý dotaz do 10 minút ide z cache");
        assert_eq!(b.kod, 200);
        assert_eq!(b.telo, a.telo);
        assert_eq!(b.z_cache, Some(540));
        assert!(!b.nahradna);
        s_cache_v(&p, cesta, T0 + 10 * 60_000, &mut siet);
        assert_eq!(dotazy.get(), 2, "po 10 minútach znova dotaz");
        // záznam „z budúcnosti“ (hodiny posunuté späť) nie je čerstvý
        s_cache_v(&p, cesta, T0 - 60_000, &mut siet);
        assert_eq!(dotazy.get(), 3);
    }

    #[test]
    fn limit_a_vypadok_pouziju_ulozenu_odpoved() {
        let p = crate::testovaci_priecinok("cache-limit");
        let cesta = "/repos/example-org/sample-notes/releases/tags/v2.4.1";
        s_cache_v(&p, cesta, T0, &mut |_, _| ok("e1", "v2.4.1"));
        let neskor = T0 + 2 * 3600 * 1000;
        let limit = Odpoved { kod: 403, zostava: Some(0), telo: br#"{"message":"API rate limit exceeded"}"#.to_vec(), ..Default::default() };
        for chyba in [limit.clone(), Odpoved { kod: 429, telo: b"rate limit".to_vec(), ..Default::default() }, Odpoved::default(), Odpoved { kod: 502, ..Default::default() }] {
            let o = s_cache_v(&p, cesta, neskor, &mut |_, _| chyba.clone());
            assert_eq!(o.kod, 200, "pri kóde {} sa má použiť cache", chyba.kod);
            assert!(o.nahradna);
            assert_eq!(o.z_cache, Some(7200));
            assert_eq!(o.telo, telo("v2.4.1"));
        }
        // 404 a obyčajné 403 (nie limit) cache nenahradí
        let o = s_cache_v(&p, cesta, neskor, &mut |_, _| Odpoved { kod: 404, ..Default::default() });
        assert_eq!(o.kod, 404);
        let o = s_cache_v(&p, cesta, neskor, &mut |_, _| Odpoved { kod: 403, zostava: Some(12), ..Default::default() });
        assert_eq!(o.kod, 403);
        // bez uloženého záznamu ostane chyba
        let o = s_cache_v(&p, "/repos/a/b/releases/tags/c", neskor, &mut |_, _| limit.clone());
        assert_eq!(o.kod, 403);
        assert!(!o.nahradna);
    }

    #[test]
    fn odlozene_odpovede_v_oboch_poradiach() {
        // Proces A pošle dotaz v čase T0, proces B v čase T0 + 11 min (keď záznam už nie je čerstvý).
        // Odpoveď B je novšia; nech príde prvá alebo druhá, na disku ostane B.
        let cesta = "/repos/example-org/sample-notes/releases/latest";
        let tb = T0 + 11 * 60_000;

        // poradie A, B: A sa zapíše, potom B
        let p = crate::testovaci_priecinok("cache-poradie-ab");
        s_cache_v(&p, cesta, T0, &mut |_, _| ok("a", "v1"));
        s_cache_v(&p, cesta, tb, &mut |_, _| ok("b", "v2"));
        let u = nacitaj(&p, cesta).unwrap();
        assert_eq!((u.etag.as_str(), u.cas_ms), ("\"b\"", tb));

        // poradie B, A: A čaká na sieť, medzitým B dostane a zapíše novšiu odpoveď, potom príde stará odpoveď A
        let p = crate::testovaci_priecinok("cache-poradie-ba");
        let p2 = p.clone();
        let a = s_cache_v(&p, cesta, T0, &mut |_, _| {
            let b = s_cache_v(&p2, cesta, tb, &mut |_, _| ok("b", "v2"));
            assert_eq!(b.telo, telo("v2"));
            ok("a", "v1")
        });
        assert_eq!(a.telo, telo("v1"), "proces A dostane svoju odpoveď");
        let u = nacitaj(&p, cesta).unwrap();
        assert_eq!((u.etag.as_str(), u.cas_ms, u.telo.clone()), ("\"b\"", tb, telo("v2")), "stará odpoveď neprepíše novšiu");

        // to isté pre 304: starý potvrdený záznam neprepíše novší
        assert!(!uloz(&p, cesta, "\"a\"", &telo("v1"), T0 + 1));
        assert!(uloz(&p, cesta, "\"c\"", &telo("v3"), tb + 1));
    }

    #[test]
    fn kluc_bez_velkosti_pismen_repa() {
        assert_eq!(kluc("/repos/Example-Org/SAMPLE-NOTES/releases/tags/V2.4.1"), "/repos/example-org/sample-notes/releases/tags/V2.4.1");
        assert_eq!(kluc("/repositories/1"), "/repositories/1");
        let p = crate::testovaci_priecinok("cache-kluc");
        let mut dotazy = 0;
        let mut siet = |_: &str, _: Option<&str>| {
            dotazy += 1;
            ok("e", "v2.4.1")
        };
        s_cache_v(&p, "/repos/example-org/sample-notes/releases/tags/v2.4.1", T0, &mut siet);
        s_cache_v(&p, "/repos/Example-Org/SAMPLE-NOTES/releases/tags/v2.4.1", T0 + 1000, &mut siet);
        assert_eq!(dotazy, 1, "ten istý repozitár s inou veľkosťou písmen má ten istý záznam");
    }

    #[test]
    fn zly_obsah_cache_sa_ignoruje() {
        let p = crate::testovaci_priecinok("cache-zla");
        std::fs::write(p.join(meno_suboru("/a")), b"{nie json").unwrap();
        assert!(nacitaj(&p, "/a").is_none());
        // neplatné telo (nie JSON) sa neuloží
        let mut siet = |_: &str, _: Option<&str>| Odpoved { kod: 200, etag: Some("\"x\"".into()), telo: b"<html>".to_vec(), ..Default::default() };
        s_cache_v(&p, "/b", T0, &mut siet);
        assert!(nacitaj(&p, "/b").is_none());
    }
}

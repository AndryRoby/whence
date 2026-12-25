// Jazyk rozhrania: slovensky alebo anglicky. Predvolene podľa jazyka používateľa
// (GetUserDefaultUILanguage: slovenčina a čeština = slovensky, inak anglicky), voľba --lang sk|en má prednosť.
// Texty sa píšu makrom tr!("slovensky", "English") priamo v kóde, takže každý text má oba preklady už pri zostave;
// test nižšie navyše prečíta zdrojáky a overí, že anglická verzia nie je prázdna, nemá diakritiku, žiadny text nemá
// pomlčku a slovo „bezpečný“ (safe) je len v povinnej vete. Kľúče JSON ostávajú v oboch jazykoch rovnaké.
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Prepis jazyka len pre jedno vlákno (testy bežia súbežne a nesmú si meniť jazyk navzájom).
    static PREPIS: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Je rozhranie anglicky?
pub fn en() -> bool {
    PREPIS.with(|p| p.get()).unwrap_or_else(|| EN.load(Ordering::Relaxed))
}

/// Nastaví jazyk celého procesu (volá len main).
pub fn nastav(en: bool) {
    EN.store(en, Ordering::Relaxed);
}

/// Jazyk z LANGID používateľa: primárny jazyk 0x1B slovenčina, 0x05 čeština = slovensky.
pub fn en_z_langid(langid: u16) -> bool {
    !matches!(langid & 0x3FF, 0x1B | 0x05)
}

/// Jazyk podľa Windows.
pub fn en_zo_systemu() -> bool {
    en_z_langid(unsafe { crate::w32::GetUserDefaultUILanguage() })
}

/// Hodnota voľby --lang: sk, en (aj cs ako slovensky); iné None.
pub fn z_volby(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "sk" | "cs" | "slovensky" => Some(false),
        "en" | "english" => Some(true),
        _ => None,
    }
}

/// Vyberie jazyk z argumentov (--lang sk|en) alebo zo systému a odstráni voľbu z argumentov.
/// Neznáma hodnota je chyba (kód 3 v príkazovom režime).
pub fn z_argumentov(a: &mut Vec<String>) -> Result<bool, String> {
    let mut en = None;
    let mut i = 0;
    while i < a.len() {
        if a[i] == "--lang" {
            let h = a.get(i + 1).cloned().unwrap_or_default();
            let Some(e) = z_volby(&h) else {
                a.drain(i..(i + 2).min(a.len()));
                return Err(format!("Voľba --lang potrebuje sk alebo en. / Option --lang needs sk or en, not \"{h}\"."));
            };
            en = Some(e);
            a.drain(i..i + 2);
        } else {
            i += 1;
        }
    }
    Ok(en.unwrap_or_else(en_zo_systemu))
}

/// Spustí `f` s jazykom len v tomto vlákne (pre testy a snímky).
pub fn s_jazykom<R>(en: bool, f: impl FnOnce() -> R) -> R {
    let stary = PREPIS.with(|p| p.replace(Some(en)));
    let r = f();
    PREPIS.with(|p| p.set(stary));
    r
}

/// Text v jazyku rozhrania: `tr!("Zavrieť", "Close")` dá &'static str, `tr!("Súbor {x}", "File {x}")` alebo
/// s argumentmi `tr!("{} B", "{} B", n)` dá String (format!).
#[macro_export]
macro_rules! tr {
    ($sk:literal, $en:literal) => {
        if $crate::jazyk::en() { $en } else { $sk }
    };
    ($sk:literal, $en:literal, $($a:tt)*) => {
        if $crate::jazyk::en() { format!($en, $($a)*) } else { format!($sk, $($a)*) }
    };
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn jazyk_z_langid() {
        assert!(!en_z_langid(0x041B), "sk-SK");
        assert!(!en_z_langid(0x0405), "cs-CZ");
        assert!(en_z_langid(0x0409), "en-US");
        assert!(en_z_langid(0x0407), "de-DE");
        assert!(en_z_langid(0x0415), "pl-PL");
    }

    #[test]
    fn volba_jazyk() {
        let mut a: Vec<String> = ["subor.exe", "--lang", "en", "--json"].iter().map(|s| s.to_string()).collect();
        assert_eq!(z_argumentov(&mut a), Ok(true));
        assert_eq!(a, vec!["subor.exe", "--json"]);
        let mut a: Vec<String> = ["--lang", "SK"].iter().map(|s| s.to_string()).collect();
        assert_eq!(z_argumentov(&mut a), Ok(false));
        assert!(a.is_empty());
        let mut a: Vec<String> = ["--lang", "de"].iter().map(|s| s.to_string()).collect();
        assert!(z_argumentov(&mut a).is_err());
        let mut a: Vec<String> = ["--lang"].iter().map(|s| s.to_string()).collect();
        assert!(z_argumentov(&mut a).is_err());
    }

    #[test]
    fn prepis_len_vo_vlakne() {
        let a = s_jazykom(true, || tr!("Zavrieť", "Close"));
        let b = s_jazykom(false, || tr!("Zavrieť", "Close"));
        assert_eq!((a, b), ("Close", "Zavrieť"));
        let n = 3;
        assert_eq!(s_jazykom(true, || tr!("{} súbory", "{} files", n)), "3 files");
    }

    // --- Kontrola všetkých textov v zdrojákoch -----------------------------------------------------------------

    /// Zdrojáky, ktorých texty idú používateľovi.
    pub(crate) const ZDROJE: &[(&str, &str)] = &[
        ("analyza.rs", include_str!("analyza.rs")),
        ("github.rs", include_str!("github.rs")),
        ("karta.rs", include_str!("karta.rs")),
        ("menu.rs", include_str!("menu.rs")),
        ("okno.rs", include_str!("okno.rs")),
        ("okno_nastaveni.rs", include_str!("okno_nastaveni.rs")),
        ("okno_rozboru.rs", include_str!("okno_rozboru.rs")),
        ("okno_uvitanie.rs", include_str!("okno_uvitanie.rs")),
        ("podpis.rs", include_str!("podpis.rs")),
        ("po_spusteni.rs", include_str!("po_spusteni.rs")),
        ("stiahnute.rs", include_str!("stiahnute.rs")),
        ("zone.rs", include_str!("zone.rs")),
        ("nastavenia.rs", include_str!("nastavenia.rs")),
        ("adresa.rs", include_str!("adresa.rs")),
        ("cache.rs", include_str!("cache.rs")),
        ("klient.rs", include_str!("klient.rs")),
        ("lnk.rs", include_str!("lnk.rs")),
        ("rezim_karty.rs", include_str!("rezim_karty.rs")),
        ("sha.rs", include_str!("sha.rs")),
        ("vystup.rs", include_str!("vystup.rs")),
        ("vzhlad.rs", include_str!("vzhlad.rs")),
        ("bin/whence.rs", include_str!("bin/whence.rs")),
    ];

    /// Reťazcový literál od úvodzovky na pozícii `i` (vráti obsah a index za koncom).
    fn literal(s: &str, i: usize) -> Option<(String, usize)> {
        let b = s.as_bytes();
        if b.get(i) != Some(&b'"') {
            return None;
        }
        let mut o = String::new();
        let mut j = i + 1;
        let mut esc = false;
        for (k, c) in s[j..].char_indices() {
            if esc {
                o.push(c);
                esc = false;
                continue;
            }
            match c {
                '\\' => {
                    esc = true;
                    o.push(c);
                }
                '"' => return Some((o, i + 1 + k + 1)),
                _ => o.push(c),
            }
            j = i + 1 + k;
        }
        let _ = j;
        None
    }

    fn preskoc_medzery(s: &str, mut i: usize) -> usize {
        let b = s.as_bytes();
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        i
    }

    /// Všetky dvojice (sk, en) z makier tr! v texte.
    pub(crate) fn dvojice(src: &str) -> Vec<(String, String)> {
        let mut o = Vec::new();
        let mut od = 0;
        while let Some(p) = src[od..].find("tr!(") {
            let i = preskoc_medzery(src, od + p + 4);
            od = od + p + 4;
            let Some((sk, j)) = literal(src, i) else { continue };
            let j = preskoc_medzery(src, j);
            if src.as_bytes().get(j) != Some(&b',') {
                o.push((sk, String::new()));
                continue;
            }
            let j = preskoc_medzery(src, j + 1);
            let (en, k) = literal(src, j).unwrap_or_default();
            // bez argumentov makro vráti text bez format!, zástupné znaky {} by ostali v texte
            let bez_argumentov = src.as_bytes().get(preskoc_medzery(src, k)) == Some(&b')');
            if bez_argumentov {
                assert!(!sk.contains('{') && !en.contains('{'), "tr! bez argumentov so zástupným znakom: {sk}");
            }
            o.push((sk, en));
        }
        o
    }

    /// Kód bez testov (od prvého #[cfg(test)]) a bez komentárov po riadkoch.
    pub(crate) fn kod_bez_testov(src: &str) -> String {
        let kod = src.split("#[cfg(test)]").next().unwrap_or(src);
        kod.lines()
            .filter(|r| {
                let t = r.trim_start();
                !t.starts_with("//")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    const DIAKRITIKA: &str = "áäčďéíĺľňóôŕšťúýžÁÄČĎÉÍĹĽŇÓÔŔŠŤÚÝŽ";
    const POVINNA_SK: &str = "To ešte neznamená, že je program bezpečný.";
    const POVINNA_EN: &str = "That does not mean the program is safe.";

    fn ma_pomlcku(t: &str) -> bool {
        t.contains(['\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}']) || t.contains(" - ")
    }

    #[test]
    fn kazdy_text_ma_oba_preklady() {
        let mut pocet = 0;
        for (meno, src) in ZDROJE {
            for (sk, en) in dvojice(&kod_bez_testov(src)) {
                pocet += 1;
                assert!(!sk.is_empty() && !en.is_empty(), "{meno}: chýba preklad pri „{sk}“");
                assert!(!en.contains(|c| DIAKRITIKA.contains(c)), "{meno}: anglický text má diakritiku: {en}");
                assert!(!ma_pomlcku(&sk) && !ma_pomlcku(&en), "{meno}: pomlčka v „{sk}“ / „{en}“");
                let sk_bez = sk.replace(POVINNA_SK, "");
                let en_bez = en.replace(POVINNA_EN, "");
                assert!(!sk_bez.to_lowercase().contains("bezpečn"), "{meno}: „bezpečný“ mimo povinnej vety: {sk}");
                assert!(!en_bez.to_lowercase().contains("safe"), "{meno}: „safe“ mimo povinnej vety: {en}");
                // počet zástupných znakov {…} musí sedieť, inak by preklad stratil údaj
                assert_eq!(sk.matches('{').count(), en.matches('{').count(), "{meno}: iné zástupné znaky v „{sk}“ / „{en}“");
            }
        }
        assert!(pocet > 150, "makier tr! je len {pocet}");
    }

    /// Slovenské vety pre človeka bez žargónu (asset, digest, „Najbližší podľa mena“,
    /// „zo zóny“). Kľúče JSON a anglické texty sa nekontrolujú; riadok okna „Digest z GitHubu“ a riadok karty
    /// „SHA-256 sedí s digestom“ sú zámerne.
    #[test]
    fn slovenske_vety_bez_zargonu() {
        let povolene = ["Digest z GitHubu", "SHA-256 sedí s digestom"];
        for (meno, src) in ZDROJE {
            for (sk, _) in dvojice(&kod_bez_testov(src)) {
                if povolene.iter().any(|p| sk.contains(p)) {
                    continue;
                }
                // meno voľby --asset je príkaz, nie žargón vo vete
                let mut m = sk.to_lowercase().replace("--asset", "");
                // mená premenných v zástupných znakoch {s_digestom} používateľ nevidí
                while let (Some(a), Some(b)) = (m.find('{'), m.find('}')) {
                    if b < a {
                        break;
                    }
                    m.replace_range(a..=b, "");
                }
                for zle in ["asset", "digest", "najbližší podľa mena", "zo zóny"] {
                    assert!(!m.contains(zle), "{meno}: žargón „{zle}“ v „{sk}“");
                }
            }
        }
    }

    /// Slovenský text mimo tr! v kóde, ktorý ide používateľovi, je chyba (zabudnutý preklad).
    #[test]
    fn ziadny_slovensky_text_mimo_prekladu() {
                let mut zle = Vec::new();
        for (meno, src) in ZDROJE {
            let kod = kod_bez_testov(src);
            // vyhoď obsah makier tr!(…) po koniec riadku, kde makro začína, a ďalšie riadky do zátvorky
            let mut bez = String::new();
            let mut od = 0;
            while let Some(p) = kod[od..].find("tr!(") {
                bez.push_str(&kod[od..od + p]);
                let mut j = od + p + 4;
                let mut hlbka = 1;
                let mut v_texte = false;
                let mut esc = false;
                let b = kod.as_bytes();
                while j < b.len() && hlbka > 0 {
                    let c = b[j];
                    if v_texte {
                        if esc {
                            esc = false;
                        } else if c == b'\\' {
                            esc = true;
                        } else if c == b'"' {
                            v_texte = false;
                        }
                    } else if c == b'"' {
                        v_texte = true;
                    } else if c == b'(' {
                        hlbka += 1;
                    } else if c == b')' {
                        hlbka -= 1;
                    }
                    j += 1;
                }
                od = j;
            }
            bez.push_str(&kod[od..]);
            let mut i = 0;
            while let Some(p) = bez[i..].find('"') {
                let z = i + p;
                // znakový literál '"' preskoč
                if z > 0 && bez.as_bytes()[z - 1] == b'\'' {
                    i = z + 1;
                    continue;
                }
                match literal(&bez, z) {
                    Some((t, k)) => {
                        if t.contains(|c| DIAKRITIKA.contains(c)) {
                            zle.push(format!("{meno}: {t}"));
                        }
                        i = k;
                    }
                    None => break,
                }
            }
        }
        assert!(zle.is_empty(), "slovenské texty bez anglického prekladu:\n{}", zle.join("\n"));
    }
}

// Filter typov pre kartu Stiahnutých: sleduje spustiteľné súbory, inštalátory, archívy,
// skripty a dokumenty s makrami; dočasné súbory prehliadača (.part, .crdownload, .tmp) ignoruje, kým sa nepremenujú.

/// Predvolené sledované prípony (malými písmenami, s bodkou).
pub const PREDVOLENE: [&str; 11] = [".exe", ".msi", ".msix", ".zip", ".7z", ".bat", ".cmd", ".ps1", ".docm", ".xlsm", ".pptm"];

/// Dočasné prípony počas sťahovania (Firefox .part, Chrome a Edge .crdownload, iné .tmp).
pub const DOCASNE: [&str; 3] = [".part", ".crdownload", ".tmp"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posudok {
    /// Sledovaný typ: po ustálení veľkosti sa overí.
    Sledovat,
    /// Dočasný súbor počas sťahovania: čakať na premenovanie.
    Docasny,
    /// Iný typ: nevšímať si.
    Ignorovat,
}

/// Prípona malými písmenami s bodkou; meno bez bodky alebo končiace bodkou nemá príponu.
/// Windows pri mene odreže koncové bodky a medzery, preto ich odrežeme tiež („a.exe.“ je „a.exe“).
pub fn pripona(meno: &str) -> Option<String> {
    let meno = meno.trim_end_matches(['.', ' ']);
    let meno = meno.rsplit(['\\', '/']).next().unwrap_or(meno);
    let i = meno.rfind('.')?;
    let p = &meno[i..];
    (p.len() > 1).then(|| p.to_lowercase())
}

/// Normalizuje príponu z nastavení: malé písmená, bodka na začiatku, len písmená a číslice, najviac 16 znakov.
pub fn normalizuj(p: &str) -> Option<String> {
    let p = p.trim();
    let p = p.strip_prefix("*.").or_else(|| p.strip_prefix('.')).unwrap_or(p);
    if p.is_empty() || p.len() > 16 || !p.chars().all(|c| c.is_alphanumeric()) {
        return None;
    }
    Some(format!(".{}", p.to_lowercase()))
}

/// Posúdi meno súboru podľa sledovaných typov (z nastavení alebo PREDVOLENE).
pub fn posud<S: AsRef<str>>(meno: &str, sledovane: &[S]) -> Posudok {
    let Some(p) = pripona(meno) else { return Posudok::Ignorovat };
    if DOCASNE.contains(&p.as_str()) {
        return Posudok::Docasny;
    }
    if sledovane.iter().any(|s| s.as_ref().eq_ignore_ascii_case(&p)) {
        Posudok::Sledovat
    } else {
        Posudok::Ignorovat
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn sledovane_typy() {
        for m in [
            "SampleNotes-Setup-x64.exe",
            "nastroj.msi",
            "balik.msix",
            "zdrojaky.zip",
            "archiv.7z",
            "spusti.bat",
            "spusti.cmd",
            "skript.ps1",
            "faktura.docm",
            "tabulka.xlsm",
            "prezentacia.pptm",
            "VELKE.EXE",
            "Setup (1).exe",
            "a.tar.zip",
            "a.exe.",
        ] {
            assert_eq!(posud(m, &PREDVOLENE), Posudok::Sledovat, "{m}");
        }
    }

    #[test]
    fn docasne_sa_cakaju() {
        for m in ["Setup.exe.part", "x1y2z3.part", "Unconfirmed 123456.crdownload", "Setup.exe.crdownload", "a.TMP", "~WRL0001.tmp"] {
            assert_eq!(posud(m, &PREDVOLENE), Posudok::Docasny, "{m}");
        }
    }

    #[test]
    fn ostatne_sa_ignoruju() {
        for m in ["fotka.png", "dokument.pdf", "text.txt", "faktura.docx", "bez-pripony", "koniec.", ".", "", "exe", "a.exe.txt", "a.zip.png"] {
            assert_eq!(posud(m, &PREDVOLENE), Posudok::Ignorovat, "{m}");
        }
    }

    #[test]
    fn vlastne_typy_z_nastaveni() {
        let vlastne: Vec<String> = ["exe", "*.JAR", ".apk", "zlé typy!", "", ".a/b"].iter().filter_map(|p| normalizuj(p)).collect();
        assert_eq!(vlastne, vec![".exe", ".jar", ".apk"]);
        assert_eq!(posud("hra.jar", &vlastne), Posudok::Sledovat);
        assert_eq!(posud("nastroj.msi", &vlastne), Posudok::Ignorovat, "msi nie je vo vlastnom zozname");
        assert_eq!(posud("hra.jar.part", &vlastne), Posudok::Docasny, "dočasné sa čakajú vždy");
        assert_eq!(pripona(r"C:\Users\x\Downloads\a.EXE"), Some(".exe".into()));
        assert_eq!(pripona(r"C:\x.d\subor"), None, "bodka v priečinku nie je prípona");
    }
}

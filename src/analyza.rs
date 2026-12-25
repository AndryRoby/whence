// Jadro rozboru jedného súboru: SHA-256, Mark of the Web, podpis a porovnanie s vydaním na GitHube.
// Rovnaké pre príkazový režim (bin/whence.rs) aj pre kartu Stiahnutých (rezim_karty.rs).
// Súbor sa len číta (hash so zdieľaním čítania, zápisu aj mazania a prúd Zone.Identifier); nikdy sa nespúšťa,
// neotvára v inej appke, nerozbaľuje a nikam neposiela. Na GitHub ide len vlastník, repo a značka (alebo číslo repa).
use crate::adresa::{self, Volby};
use crate::vystup::Rozbor;
use crate::{cache, ffi, github, klient, podpis, sha, zone};
use std::path::{Path, PathBuf};

/// Veľkosť a čas zápisu súboru (na zistenie, či sa súbor počas overovania nezmenil).
pub fn odtlacok(cesta: &Path) -> Option<(u64, std::time::SystemTime)> {
    let m = std::fs::metadata(cesta).ok()?;
    Some((m.len(), m.modified().ok()?))
}

/// Chybové hlásenie OS po slovensky pre bežné prípady.
pub fn veta_chyby(cesta: &str, e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match (e.kind(), e.raw_os_error()) {
        (ErrorKind::NotFound, _) | (_, Some(2)) | (_, Some(3)) => tr!("Súbor {cesta} neexistuje.", "File {cesta} does not exist.",),
        (ErrorKind::PermissionDenied, _) | (_, Some(5)) => tr!("K súboru {cesta} nie je prístup.", "Access to file {cesta} is denied.",),
        (_, Some(32)) | (_, Some(33)) => tr!("Súbor {cesta} má zamknutý iný program.", "File {cesta} is locked by another program.",),
        (ErrorKind::InvalidInput, None) => tr!(
            "{cesta} nie je súbor na disku (zariadenie alebo rúra), Whence overuje len súbory.",
            "{cesta} is not a file on disk (a device or a pipe), Whence checks files only.",
        ),
        _ => tr!("Súbor {} sa nedá prečítať (chyba Windows {}).", "File {} cannot be read (Windows error {}).", cesta, e.raw_os_error().unwrap_or(0)),
    }
}

/// Chyba rozboru: cesta (ak je známa) a veta pre používateľa (kód 3).
#[derive(Debug, Clone, PartialEq)]
pub struct Chyba {
    pub cesta: Option<String>,
    pub veta: String,
}

/// Rozbor súboru. `ladenie` vypíše cez `log` dotazy na GitHub (WHENCE_DEBUG=1 v príkazovom režime).
pub fn rozober(subor: &str, volby: &Volby, odvolanie: bool, log: Option<&dyn Fn(&str)>) -> Result<Rozbor, Chyba> {
    let cesta = std::path::absolute(subor).unwrap_or_else(|_| PathBuf::from(subor));
    let cesta_text = cesta.display().to_string();
    let chyba = |veta: String| Chyba { cesta: Some(cesta_text.clone()), veta };
    // zariadenie (CON, NUL) a pomenovanú rúru odmietne podľa textu cesty, skôr ako by ju čokoľvek otvorilo
    if sha::je_zariadenie(&cesta) || sha::je_zariadenie(Path::new(subor)) {
        return Err(chyba(tr!(
            "{cesta_text} nie je súbor na disku (zariadenie alebo rúra), Whence overuje len súbory.",
            "{cesta_text} is not a file on disk (a device or a pipe), Whence checks files only.",
        )));
    }
    if cesta.is_dir() {
        return Err(chyba(tr!("{cesta_text} je priečinok, Whence overuje súbory.", "{cesta_text} is a folder, Whence checks files.",)));
    }
    let pred = odtlacok(&cesta);
    let (hash, velkost) = sha::sha256_suboru(&cesta).map_err(|e| chyba(veta_chyby(&cesta_text, &e)))?;
    let hex = sha::hex(&hash);
    let motw = zone::citaj(&cesta);
    let meno = cesta.file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
    let v = adresa::z_adries(
        motw.as_ref().and_then(|m| m.host_url.as_deref()),
        motw.as_ref().and_then(|m| m.referrer_url.as_deref()),
        &meno,
        volby,
    );

    let lokalny = ffi::lokalny_priecinok();
    let podpis = podpis::over(&cesta, odvolanie, &lokalny).map_err(|e| tr!("Podpis sa nepodarilo overiť. {}", "The signature could not be checked. {}", veta_chyby(&cesta_text, &e)));
    // Hash a podpis čítajú súbor dvoma otvoreniami; keď ho medzitým niekto zapisoval, opisovali by rôzny obsah.
    let po = odtlacok(&cesta);
    if pred.is_none() || pred != po || pred.map(|p| p.0) != Some(velkost) {
        return Err(chyba(tr!(
            "Súbor {cesta_text} sa počas overovania zmenil, asi ho ešte zapisuje prehliadač. Skús to znova o chvíľu.",
            "File {cesta_text} changed while it was being checked, the browser is probably still writing it. Try again in a moment.",
        )));
    }

    let cache_priecinok = cache::priecinok();
    let mut siet = |cesta_dotazu: &str| {
        let o = cache::s_cache(&cache_priecinok, cesta_dotazu, &mut |c: &str, etag: Option<&str>| {
            let o = klient::get(c, etag);
            if let Some(l) = log {
                l(&format!("GET {c}: HTTP {}, ETag {}, remaining {:?}, body {} B", o.kod, etag.is_some(), o.zostava, o.telo.len()));
            }
            o
        });
        if let (Some(l), Some(_)) = (log, o.z_cache) {
            l(&format!("{cesta_dotazu}: from cache, age {:?} s, fallback {}", o.z_cache, o.nahradna));
        }
        o
    };
    let porovnanie = github::over(&v, &hex, volby.asset.is_some(), &mut siet);
    Ok(Rozbor { cesta: cesta_text, meno, velkost, sha256: hex, motw, vydanie: v, podpis, github: porovnanie })
}

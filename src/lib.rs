// Whence: pôvod, podpis a zhoda stiahnutého programu s vydaním na GitHube.
// Bez cudzích crates, Win32 cez vlastné FFI.
// Súbor, ktorý sa overuje, sa nikdy nespúšťa, neotvára v inej appke, nerozbaľuje a nikam neposiela;
// číta sa len na hashovanie a jeho prúd Zone.Identifier.

#[macro_use]
pub mod jazyk;
pub mod adresa;
pub mod analyza;
pub mod cache;
pub mod ffi;
pub mod github;
pub mod json;
pub mod karta;
pub mod klient;
pub mod kresba;
pub mod lnk;
pub mod menu;
pub mod nastavenia;
pub mod okno;
pub mod okno_nastaveni;
pub mod okno_rozboru;
pub mod okno_uvitanie;
pub mod po_spusteni;
pub mod podpis;
pub mod resfile;
pub mod rezim_karty;
pub mod sha;
pub mod stiahnute;
pub mod typy;
pub mod vystup;
pub mod vzhlad;
pub mod w32;
pub mod zone;

/// Priečinok pre testovacie súbory pod %TEMP%\whence-test\jednotkove, podpriečinok podľa testu.
#[cfg(test)]
pub(crate) fn testovaci_priecinok(meno: &str) -> std::path::PathBuf {
    let zaklad = std::env::temp_dir().join("whence-test").join("jednotkove");
    let p = zaklad.join(meno);
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).expect("testovací priečinok v %TEMP%");
    p
}

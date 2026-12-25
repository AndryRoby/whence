// Nastavenia Whence: %APPDATA%\Whence\settings.json.
// Poškodený, príliš veľký alebo nečitateľný súbor dá predvolené nastavenia a appka nikdy nepadne;
// pole so zlým typom dostane svoju predvolenú hodnotu, ostatné polia ostanú.
use crate::json::{self, J};
use crate::typy;
use std::path::{Path, PathBuf};

pub const MENO_SUBORU: &str = "settings.json";
/// Väčší súbor nastavení je poškodený (bežný má pod 1 KB).
const STROP: u64 = 64 * 1024;
const NAJVIAC_TYPOV: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Nastavenia {
    /// Karta sleduje priečinok Stiahnuté.
    pub sledovat_stiahnute: bool,
    /// Sledované prípony malými písmenami s bodkou.
    pub typy: Vec<String>,
    /// Kontrola odvolania certifikátu (ide na servery certifikačnej autority), predvolene vypnutá.
    pub odvolanie: bool,
    /// Karta sa spúšťa s Windows (odkaz v Po spustení). Predvolene vypnuté: zapne to len človek v uvítaní alebo
    /// v nastaveniach.
    pub spustat_s_windows: bool,
}

impl Default for Nastavenia {
    fn default() -> Self {
        Nastavenia {
            sledovat_stiahnute: true,
            typy: typy::PREDVOLENE.iter().map(|s| s.to_string()).collect(),
            odvolanie: false,
            spustat_s_windows: false,
        }
    }
}

impl Nastavenia {
    /// Z textu JSON; čokoľvek neplatné dá predvolené (nikdy panic).
    pub fn z_textu(t: &str) -> Nastavenia {
        Nastavenia::z_platneho_textu(t).unwrap_or_default()
    }

    /// Z textu JSON; None, keď text nie je objekt JSON.
    pub fn z_platneho_textu(t: &str) -> Option<Nastavenia> {
        Nastavenia::z_textu_a_start(t).map(|(n, _)| n)
    }

    /// Nastavenia a pole start_with_windows tak, ako je v texte (None: chýba alebo nie je true či false).
    fn z_textu_a_start(t: &str) -> Option<(Nastavenia, Option<bool>)> {
        let p = Nastavenia::default();
        let t = t.strip_prefix('\u{feff}').unwrap_or(t);
        let Some(j @ J::Obj(_)) = json::parsuj(t) else { return None };
        let typy = match j.get("types") {
            J::Arr(v) => {
                let mut o: Vec<String> = Vec::new();
                for p in v.iter().filter_map(|x| x.s()).filter_map(typy::normalizuj) {
                    if !o.contains(&p) && o.len() < NAJVIAC_TYPOV {
                        o.push(p);
                    }
                }
                o
            }
            _ => p.typy.clone(),
        };
        let start = j.get("start_with_windows").b();
        let n = Nastavenia {
            sledovat_stiahnute: j.get("watch_downloads").b().unwrap_or(p.sledovat_stiahnute),
            typy,
            odvolanie: j.get("revocation").b().unwrap_or(p.odvolanie),
            spustat_s_windows: start.unwrap_or(p.spustat_s_windows),
        };
        Some((n, start))
    }

    pub fn do_textu(&self) -> String {
        let j = J::obj(vec![
            ("watch_downloads", J::Bool(self.sledovat_stiahnute)),
            ("types", J::Arr(self.typy.iter().map(|t| J::str(t.as_str())).collect())),
            ("revocation", J::Bool(self.odvolanie)),
            ("start_with_windows", J::Bool(self.spustat_s_windows)),
        ]);
        json::zapis_pekne(&j) + "\n"
    }

    /// Načíta z priečinka; chýbajúci, poškodený alebo veľký súbor dá predvolené.
    pub fn nacitaj(priecinok: &Path) -> Nastavenia {
        Nastavenia::nacitaj_platne(priecinok).unwrap_or_default()
    }

    /// Načíta z priečinka; None, keď súbor chýba alebo je poškodený.
    pub fn nacitaj_platne(priecinok: &Path) -> Option<Nastavenia> {
        Nastavenia::precitaj(priecinok).map(|(n, _)| n)
    }

    /// Pole start_with_windows zo súboru; None, keď súbor chýba, je poškodený alebo v ňom pole nemá true či false.
    /// Vtedy sa nevie, čo človek chcel, a odkaz v Po spustení má ostať, ako je.
    pub fn start_zo_suboru(priecinok: &Path) -> Option<bool> {
        Nastavenia::precitaj(priecinok)?.1
    }

    /// Nastavenia pre okno a zápis: čo v súbore je, platí; čo sa z neho nedá zistiť, ostane podľa `zaloha`.
    pub fn nacitaj_so_zalohou(priecinok: &Path, zaloha: &Nastavenia) -> Nastavenia {
        match Nastavenia::precitaj(priecinok) {
            Some((n, start)) => Nastavenia { spustat_s_windows: start.unwrap_or(zaloha.spustat_s_windows), ..n },
            None => zaloha.clone(),
        }
    }

    /// Súbor nastavení je na disku, ale nedá sa prečítať ako nastavenia.
    pub fn poskodeny(priecinok: &Path) -> bool {
        priecinok.join(MENO_SUBORU).exists() && Nastavenia::precitaj(priecinok).is_none()
    }

    fn precitaj(priecinok: &Path) -> Option<(Nastavenia, Option<bool>)> {
        let cesta = priecinok.join(MENO_SUBORU);
        match std::fs::metadata(&cesta) {
            Ok(m) if m.is_file() && m.len() <= STROP => {}
            _ => return None,
        }
        Nastavenia::z_textu_a_start(&String::from_utf8(std::fs::read(&cesta).ok()?).ok()?)
    }

    /// Zmení v súbore len to, čo zmení `zmena`: pod zámkom ho prečíta znova, zmení a zapíše. Ručná úprava spravená
    /// po otvorení okna tak ostane. Keď súbor chýba alebo je poškodený, vychádza sa zo `zaloha`.
    pub fn zmen(priecinok: &Path, zaloha: &Nastavenia, zmena: impl FnOnce(&mut Nastavenia)) -> std::io::Result<Nastavenia> {
        let _zamok = Nastavenia::zamkni(priecinok)?;
        Nastavenia::zmen_pod_zamkom(priecinok, zaloha, zmena)
    }

    /// Zámok settings.json medzi procesmi (okno nastavení a karta na pozadí), čaká najviac 2 s.
    pub(crate) fn zamkni(priecinok: &Path) -> std::io::Result<crate::ffi::Zamok> {
        std::fs::create_dir_all(priecinok)?;
        crate::ffi::zamkni(&priecinok.join(MENO_SUBORU), std::time::Duration::from_secs(2)).ok_or_else(|| {
            std::io::Error::other(tr!(
                "do priečinka {} sa nedá zapisovať alebo ho práve používa iný program",
                "the folder {} cannot be written to or another program is using it",
                priecinok.display()
            ))
        })
    }

    /// Ako `zmen`, keď volajúci už drží zámok.
    pub(crate) fn zmen_pod_zamkom(priecinok: &Path, zaloha: &Nastavenia, zmena: impl FnOnce(&mut Nastavenia)) -> std::io::Result<Nastavenia> {
        let mut n = Nastavenia::nacitaj_so_zalohou(priecinok, zaloha);
        zmena(&mut n);
        n.uloz(priecinok)?;
        Ok(n)
    }

    /// Prvé spustenie: keď súbor nastavení ešte nie je, zapíše predvolené (bez spúšťania s Windows) a vráti true.
    pub fn prve_spustenie(priecinok: &Path) -> std::io::Result<bool> {
        if priecinok.join(MENO_SUBORU).exists() {
            return Ok(false);
        }
        Nastavenia::default().uloz(priecinok)?;
        Ok(true)
    }

    /// Uloží atomicky (dočasný súbor s jedinečným menom a premenovanie, ffi::zapis_atomicky), priečinok vytvorí.
    /// Čitateľ (bežiaca karta) tak vždy vidí celý starý alebo celý nový súbor.
    pub fn uloz(&self, priecinok: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(priecinok)?;
        crate::ffi::zapis_atomicky(&priecinok.join(MENO_SUBORU), self.do_textu().as_bytes())
    }
}

/// %APPDATA%\Whence (pri chýbajúcej premennej priečinok vedľa dočasného, nikdy pád).
pub fn priecinok() -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(a) if !a.is_empty() => PathBuf::from(a).join("Whence"),
        _ => std::env::temp_dir().join("Whence"),
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn predvolene() {
        let n = Nastavenia::default();
        assert!(n.sledovat_stiahnute);
        assert!(!n.odvolanie, "odvolanie ide na servery CA, preto predvolene vypnuté");
        assert!(!n.spustat_s_windows, "so spustením s Windows musí človek súhlasiť");
        assert_eq!(n.typy.len(), 11);
        assert!(priecinok().ends_with("Whence"));
    }

    #[test]
    fn poskodene_nastavenia_daju_predvolene() {
        let p = Nastavenia::default();
        for t in [
            "",
            "{",
            "nie je json",
            "[1,2,3]",
            "null",
            "\"text\"",
            "{\"watch_downloads\": tru}",
            "{\"a\":1} navyse",
            &"[".repeat(1000),
        ] {
            assert_eq!(Nastavenia::z_textu(t), p, "{t:.30}");
        }
    }

    #[test]
    fn zle_typy_poli_dostanu_predvolene() {
        let n = Nastavenia::z_textu("{\"watch_downloads\": \"ano\", \"types\": 5, \"revocation\": true, \"start_with_windows\": null}");
        assert!(n.sledovat_stiahnute, "reťazec namiesto bool");
        assert_eq!(n.typy, Nastavenia::default().typy, "číslo namiesto poľa");
        assert!(n.odvolanie, "platné pole ostane");
        assert!(!n.spustat_s_windows, "null namiesto bool");
        let n = Nastavenia::z_textu("\u{feff}{\"types\": [\"EXE\", \"*.jar\", 7, \"..\", \"exe\", \"zlé typy\"], \"start_with_windows\": false}");
        assert_eq!(n.typy, vec![".exe", ".jar"]);
        assert!(!n.spustat_s_windows);
        assert!(Nastavenia::z_textu("{\"start_with_windows\": true}").spustat_s_windows);
        let n = Nastavenia::z_textu("{\"types\": []}");
        assert!(n.typy.is_empty(), "prázdny zoznam je platná voľba");
    }

    #[test]
    fn prve_spustenie_len_raz_a_bez_startu_s_windows() {
        let d = crate::testovaci_priecinok("prve-spustenie").join("nove");
        assert!(Nastavenia::prve_spustenie(&d).unwrap());
        assert!(!Nastavenia::nacitaj_platne(&d).unwrap().spustat_s_windows);
        std::fs::write(d.join(MENO_SUBORU), "{\"revocation\": true}").unwrap();
        assert!(!Nastavenia::prve_spustenie(&d).unwrap(), "druhé spustenie nie je prvé");
        assert!(Nastavenia::nacitaj(&d).odvolanie, "existujúci súbor sa neprepíše");
    }

    #[test]
    fn zmena_pise_len_svoje_pole() {
        let d = crate::testovaci_priecinok("zmena-pola");
        let zaloha = Nastavenia::default();
        zaloha.uloz(&d).unwrap();
        // niekto medzitým ručne upraví iné polia
        std::fs::write(d.join(MENO_SUBORU), "{\"types\": [\".exe\", \".jar\"], \"watch_downloads\": false}").unwrap();
        let n = Nastavenia::zmen(&d, &zaloha, |n| n.odvolanie = true).unwrap();
        assert_eq!(n, Nastavenia { sledovat_stiahnute: false, typy: vec![".exe".into(), ".jar".into()], odvolanie: true, spustat_s_windows: false });
        assert_eq!(Nastavenia::nacitaj(&d), n);
        // poškodený súbor: vychádza sa zo zálohy
        std::fs::write(d.join(MENO_SUBORU), "{").unwrap();
        assert_eq!(Nastavenia::zmen(&d, &n, |_| {}).unwrap(), n);
    }

    /// Čo sa zo súboru nedá zistiť, sa nesmie tváriť ako „nespúšťať s Windows“.
    #[test]
    fn neznamy_start_s_windows_ostane_podla_zalohy() {
        let d = crate::testovaci_priecinok("neznamy-start");
        let zaloha = Nastavenia { spustat_s_windows: true, ..Default::default() };
        assert_eq!(Nastavenia::start_zo_suboru(&d), None, "súbor chýba");
        assert!(!Nastavenia::poskodeny(&d), "chýbajúci súbor nie je poškodený");
        for (text, start, poskodeny) in [
            ("{\"start_with_windows\": true, \"watch_dow", None, true),
            ("{\"types\": [\".jar\"]}", None, false),
            ("{\"start_with_windows\": null}", None, false),
            ("{\"start_with_windows\": false}", Some(false), false),
        ] {
            std::fs::write(d.join(MENO_SUBORU), text).unwrap();
            assert_eq!(Nastavenia::start_zo_suboru(&d), start, "{text}");
            assert_eq!(Nastavenia::poskodeny(&d), poskodeny, "{text}");
            assert_eq!(Nastavenia::nacitaj_so_zalohou(&d, &zaloha).spustat_s_windows, start.unwrap_or(true), "{text}");
            let n = Nastavenia::zmen(&d, &zaloha, |n| n.odvolanie = true).unwrap();
            assert_eq!(n.spustat_s_windows, start.unwrap_or(true), "zápis iného poľa: {text}");
        }
    }

    #[test]
    fn subor_tam_a_spat_a_poskodeny_na_disku() {
        let d = crate::testovaci_priecinok("settings");
        assert_eq!(Nastavenia::nacitaj(&d), Nastavenia::default(), "chýbajúci súbor");
        let n = Nastavenia { sledovat_stiahnute: false, typy: vec![".exe".into(), ".msi".into()], odvolanie: true, spustat_s_windows: false };
        n.uloz(&d).unwrap();
        assert_eq!(Nastavenia::nacitaj(&d), n);
        assert!(!d.join("settings.json.tmp").exists(), "dočasný súbor neostal");

        let cesta = d.join(MENO_SUBORU);
        std::fs::write(&cesta, b"{\"watch_downloads\": fal").unwrap();
        assert_eq!(Nastavenia::nacitaj(&d), Nastavenia::default(), "orezaný súbor");
        std::fs::write(&cesta, [0xFFu8, 0xFE, 0x00, 0x7B]).unwrap();
        assert_eq!(Nastavenia::nacitaj(&d), Nastavenia::default(), "neplatné UTF-8");
        std::fs::write(&cesta, vec![b' '; 70 * 1024]).unwrap();
        assert_eq!(Nastavenia::nacitaj(&d), Nastavenia::default(), "príliš veľký súbor");
        std::fs::remove_file(&cesta).unwrap();
        std::fs::create_dir(&cesta).unwrap();
        assert_eq!(Nastavenia::nacitaj(&d), Nastavenia::default(), "priečinok namiesto súboru");
    }
}

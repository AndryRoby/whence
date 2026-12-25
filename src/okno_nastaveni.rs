// Okno nastavení (whence.exe bez argumentov po prvom spustení, whence.exe --settings) v tom istom štýle ako okno
// rozboru: sledovať Stiahnuté, sledované typy, kontrola odvolania, spúšťať s Windows a stav kontextového menu.
// Klik zmení v settings.json len svoje pole (Nastavenia::zmen), takže ručná úprava iného poľa spravená po otvorení
// okna ostane. Zapíše sa atomicky a bežiaca karta dostane správu WM_NASTAVENIA. Pri zapnutom sledovaní okno kartu
// spustí a každú sekundu sa jej pýta, či naozaj stráži, aby prepínač „zapnuté“ nikdy nezakryl, že sa nestráži nič. Tlačidlo menu zapíše HKCU\Software\Classes\*\shell\Whence.
use crate::nastavenia::{self, Nastavenia};
use crate::okno::{kus, riadok, Akcia, Appka, Kus, Ovladac, Pata, Prvok, Riadok, Styl, TlacidloPaty};
use crate::w32::*;
use crate::rezim_karty::Strazenie;
use crate::{po_spusteni, rezim_karty, typy};
use std::path::PathBuf;

pub const ID_SLEDOVAT: u32 = 1;
pub const ID_ODVOLANIE: u32 = 2;
pub const ID_START: u32 = 3;
pub const ID_MENU: u32 = 4;
pub const ID_ZAVRIET: u32 = 5;
pub const ID_SUBOR: u32 = 6;
/// Čipy typov: ID_TYP + index.
pub const ID_TYP: u32 = 100;
const CASOVAC_STRAZENIA: usize = 11;
/// Karta štartuje aj niekoľko sekúnd (vyťažený počítač, čakanie na predošlý proces), dovtedy sa „nebeží“ nehlási.
const NEBEZI_PO: u32 = 6;

pub struct OknoNastaveni {
    pub nast: Nastavenia,
    priecinok: PathBuf,
    /// Príkaz kontextového menu, keď je pridané.
    pub menu: Option<String>,
    /// Smie okno zapisovať (false pri --snapshot a v testoch).
    zapis: bool,
    /// Smie okno hovoriť s kartou na pozadí a spustiť ju (v testoch false).
    karta: bool,
    /// Priečinok Po spustení a exe, na ktoré má ukazovať odkaz.
    po: Option<PathBuf>,
    exe: PathBuf,
    strazenie: Strazenie,
    /// Koľkokrát po sebe karta nebežala.
    nebezi: u32,
    pub chyba: Option<String>,
}

/// Hlásenie o chybe hneď pod nadpisom okna, kde ho vidno bez rolovania.
pub fn hlasenie(titul: &str, veta: &str) -> Prvok {
    Prvok::Pecat { stav: crate::karta::Stav::Siva, titul: titul.into(), veta: veta.into() }
}

impl OknoNastaveni {
    pub fn nove() -> OknoNastaveni {
        let menu = crate::menu::stav(HKEY_CURRENT_USER, crate::menu::KLUC);
        OknoNastaveni::otvorene(nastavenia::priecinok(), po_spusteni::priecinok(), std::env::current_exe().unwrap_or_default(), menu, true)
    }

    /// Čo sa zo súboru nedá zistiť: predvolené, a spúšťanie s Windows podľa toho, či odkaz v Po spustení naozaj je.
    /// Prvá zmena tak nezruší odkaz, ktorý si človek zapol pred poškodením súboru.
    fn otvorene(priecinok: PathBuf, po: Option<PathBuf>, exe: PathBuf, menu: Option<String>, karta: bool) -> OknoNastaveni {
        let zaloha = Nastavenia { spustat_s_windows: po.as_ref().is_some_and(|p| po_spusteni::je_zapnuty(p, &exe)), ..Default::default() };
        let chyba = Nastavenia::poskodeny(&priecinok).then(|| {
            tr!(
                "Súbor settings.json je poškodený alebo sa nedá prečítať, preto platia predvolené nastavenia. Najbližšia zmena ho nahradí.",
                "The file settings.json is damaged or cannot be read, so the default settings apply. The next change replaces it."
            )
            .to_string()
        });
        let nast = Nastavenia::nacitaj_so_zalohou(&priecinok, &zaloha);
        OknoNastaveni { nast, priecinok, menu, zapis: true, karta, po, exe, strazenie: Strazenie::Nezistene, nebezi: 0, chyba }
    }

    /// Bez zápisu na disk a do registra (snímky, testy).
    pub fn ukazka(nast: Nastavenia, menu: Option<String>) -> OknoNastaveni {
        OknoNastaveni { nast, priecinok: PathBuf::new(), menu, zapis: false, karta: false, po: None, exe: PathBuf::new(), strazenie: Strazenie::Nezistene, nebezi: 0, chyba: None }
    }

    /// Všetky typy na čipoch: predvolené a vlastné z nastavení.
    pub fn vsetky_typy(&self) -> Vec<String> {
        let mut v: Vec<String> = typy::PREDVOLENE.iter().map(|s| s.to_string()).collect();
        for t in &self.nast.typy {
            if !v.contains(t) {
                v.push(t.clone());
            }
        }
        v
    }

    /// Zapíše jednu zmenu do settings.json a povie o nej karte. Vráti true, keď sa zapísala.
    fn zmen(&mut self, zmena: impl FnOnce(&mut Nastavenia)) -> bool {
        if !self.zapis {
            zmena(&mut self.nast);
            return true;
        }
        let vysledok = Nastavenia::zmen(&self.priecinok, &self.nast, zmena).map_err(|e| tr!("Nastavenia sa nepodarilo uložiť: {}", "Settings could not be saved: {}", e));
        self.prijmi(vysledok)
    }

    /// Zapne alebo vypne spúšťanie s Windows: odkaz aj nastavenie, alebo ani jedno.
    fn zmen_start(&mut self, chce: bool) {
        if !self.zapis {
            self.nast.spustat_s_windows = chce;
            return;
        }
        let vysledok = match &self.po {
            Some(po) => po_spusteni::nastav(chce, po, &self.exe, &self.priecinok, &self.nast),
            None => Err(tr!("Priečinok Po spustení sa nenašiel.", "The Startup folder was not found.").into()),
        };
        self.prijmi(vysledok);
    }

    /// Po zápise: nové nastavenia prevezme okno aj karta, chybu ukáže okno. Vráti true, keď sa zapísalo.
    fn prijmi(&mut self, vysledok: Result<Nastavenia, String>) -> bool {
        match vysledok {
            Ok(n) => {
                self.nast = n;
                self.chyba = None;
                if self.karta {
                    rezim_karty::oznam_karte();
                }
                true
            }
            Err(e) => {
                self.chyba = Some(e);
                false
            }
        }
    }

    /// Prevezme, čo o sebe povedala karta. Vráti true, keď sa má okno prekresliť.
    fn zapis_strazenie(&mut self, nove: Strazenie) -> bool {
        self.nebezi = if nove == Strazenie::Nebezi { self.nebezi + 1 } else { 0 };
        if (nove == Strazenie::Nebezi && self.nebezi < NEBEZI_PO) || nove == Strazenie::Nezistene {
            return false;
        }
        std::mem::replace(&mut self.strazenie, nove) != nove
    }

    /// Popis prepínača Sledovať Stiahnuté: pri zapnutom povie aj to, keď sa práve nestráži nič.
    fn popis_sledovania(&self) -> Vec<Kus> {
        let dovod = match self.strazenie {
            Strazenie::BezPriecinka => tr!(
                "Priečinok {} sa nedá otvoriť. Whence to skúša znova každých {} sekúnd.",
                "The folder {} cannot be opened. Whence tries again every {} seconds.",
                rezim_karty::meno_priecinka(),
                crate::stiahnute::OPAKOVANIE.as_secs()
            ),
            Strazenie::Nebezi => tr!(
                "Karta na pozadí nebeží. Spustíš ju tým, že sledovanie vypneš a zapneš.",
                "The background card is not running. Turn this off and on to start it."
            )
            .to_string(),
            _ => String::new(),
        };
        if dovod.is_empty() || !self.nast.sledovat_stiahnute {
            return vec![kus(tr!("Po dobehnutí sťahovania ukáže kartu s výsledkom vpravo dole nad lištou.", "When a download finishes, a card with the result appears above the taskbar."), Styl::Text2)];
        }
        vec![kus("\u{25CF}", Styl::Kruh(crate::karta::Stav::Siva)), kus(tr!("Práve sa nestráži nič. ", "Nothing is being watched right now. "), Styl::Tucny), kus(dovod, Styl::Text2)]
    }
}

/// Príkaz „whence.exe --voľba“ ako jeden nedeliteľný kus: zalomenie nesmie dať riadok začínajúci „--“
/// (okno::zalom láme len na obyčajnej medzere, NBSP drží slová spolu).
pub fn nedelitelne_prikazy(t: &str) -> String {
    t.replace("whence.exe --", "whence.exe\u{a0}--")
}

/// Päta nastavení: čo Whence posiela von. Pri zapnutej kontrole odvolania sa pýta aj certifikačnej autority.
pub fn napoveda_paty(odvolanie: bool) -> &'static str {
    if odvolanie {
        tr!(
            "Zmeny sa uložia hneď a bežiaca karta ich prevezme. Súbor sa nikam neposiela, na GitHub ide len vlastník, repozitár a značka. Pri kontrole odvolania sa Whence pýta aj certifikačnej autority.",
            "Changes are saved at once and a running card picks them up. The file is never sent anywhere, only the owner, repository and tag go to GitHub. The revocation check also asks the certificate authority."
        )
    } else {
        tr!(
            "Zmeny sa uložia hneď a bežiaca karta ich prevezme. Súbor sa nikam neposiela, na GitHub ide len vlastník, repozitár a značka.",
            "Changes are saved at once and a running card picks them up. The file is never sent anywhere, only the owner, repository and tag go to GitHub."
        )
    }
}

fn prepinac(kluc: &str, popis: &str, id: u32, zapnute: bool) -> Riadok {
    let mut r = riadok(kluc, vec![kus(popis, Styl::Text2)]);
    r.ovladac = Ovladac::Prepinac { id, zapnute };
    r
}

impl Appka for OknoNastaveni {
    fn titul(&self) -> String {
        tr!("Whence, nastavenia", "Whence settings").into()
    }
    fn sirka(&self) -> i32 {
        640
    }
    fn obsah(&self) -> Vec<Prvok> {
        let n = &self.nast;
        let mut o = vec![Prvok::Appka {
            meno: tr!("Nastavenia", "Settings").into(),
            pozn: tr!(
                "Whence overí stiahnutý program: odkiaľ prišiel, kto ho podpísal a či sa zhoduje s vydaním na GitHube.",
                "Whence checks a downloaded program: where it came from, who signed it and whether it matches the GitHub release."
            )
            .into(),
        }];
        if let Some(c) = &self.chyba {
            o.push(hlasenie(tr!("Chyba", "Error"), c));
        }
        o.push(Prvok::Skupina(tr!("Karta pre Stiahnuté", "Downloads card").into()));
        let mut typy_r = riadok(
            tr!("Sledované typy", "Watched types"),
            vec![kus(tr!("Karta sa ukáže len pri týchto príponách. Kliknutím typ zapneš alebo vypneš.", "The card appears only for these extensions. Click a type to turn it on or off."), Styl::Text2)],
        );
        typy_r.cipy = self.vsetky_typy().into_iter().enumerate().map(|(i, t)| (ID_TYP + i as u32, t.clone(), n.typy.contains(&t))).collect();
        let mut sledovat = riadok(tr!("Sledovať Stiahnuté", "Watch Downloads"), self.popis_sledovania());
        sledovat.ovladac = Ovladac::Prepinac { id: ID_SLEDOVAT, zapnute: n.sledovat_stiahnute };
        o.push(Prvok::Blok(vec![
            sledovat,
            typy_r,
            prepinac(
                tr!("Kontrola odvolania", "Revocation check"),
                tr!(
                    "Karta sa pri podpise spýta servera certifikačnej autority, či certifikát nebol odvolaný. Predvolene vypnuté.",
                    "The card asks the certificate authority server whether the certificate was revoked. Off by default."
                ),
                ID_ODVOLANIE,
                n.odvolanie,
            ),
            prepinac(
                tr!("Spúšťať s Windows", "Start with Windows"),
                tr!("Zapnuté pridá do priečinka Po spustení odkaz Whence.lnk, vypnuté ho zmaže.", "On adds the shortcut Whence.lnk to your Startup folder, Off deletes it."),
                ID_START,
                n.spustat_s_windows,
            ),
        ]));
        o.push(Prvok::Skupina(tr!("Kontextové menu", "Context menu").into()));
        let (stav, tlac) = match &self.menu {
            Some(_) => (vec![kus(tr!("pridané ", "added "), Styl::Text), kus(tr!("(Zobraziť ďalšie možnosti, Overiť pôvod vo Whence)", "(Show more options, Check origin with Whence)"), Styl::Text2)], tr!("Odobrať", "Remove")),
            None => (vec![kus(tr!("nepridané", "not added"), Styl::Text)], tr!("Pridať", "Add")),
        };
        let mut menu = riadok(tr!("Stav", "Status"), stav);
        menu.ovladac = Ovladac::Tlacidlo { id: ID_MENU, text: tlac.into(), ikona: None };
        o.push(Prvok::Blok(vec![
            menu,
            riadok(
                tr!("Ako ho pridať", "How to add it"),
                vec![kus(
                    nedelitelne_prikazy(tr!(
                        "Tlačidlom Pridať alebo z terminálu príkazom whence.exe --add-menu, odobrať ho dá whence.exe --remove-menu. Položka je pri každom súbore pod Zobraziť ďalšie možnosti a otvorí okno rozboru.",
                        "With the Add button or from a terminal with whence.exe --add-menu; whence.exe --remove-menu removes it. The entry is under Show more options for every file and opens the analysis window."
                    )),
                    Styl::Text2,
                )],
            ),
        ]));
        o
    }
    fn pata(&self) -> Pata {
        Pata {
            napoveda: napoveda_paty(self.nast.odvolanie).into(),
            tlacidla: vec![TlacidloPaty { id: ID_SUBOR, text: tr!("Overiť súbor…", "Check a file…").into(), ikona: None, akcent: false }, TlacidloPaty { id: ID_ZAVRIET, text: tr!("Zavrieť", "Close").into(), ikona: None, akcent: true }],
        }
    }
    fn start(&mut self, h: HWND) {
        if self.karta {
            unsafe { SetTimer(h, CASOVAC_STRAZENIA, 1000, std::ptr::null()) };
        }
    }
    fn sprava(&mut self, m: u32, w: WPARAM, _l: LPARAM) -> bool {
        m == WM_TIMER && w == CASOVAC_STRAZENIA && self.nast.sledovat_stiahnute && self.zapis_strazenie(rezim_karty::zisti_strazenie())
    }
    /// Návrat do okna: ukáže, čo je v súbore a v registri teraz (napríklad po ručnej úprave settings.json).
    fn aktivne(&mut self) -> bool {
        if !self.zapis {
            return false;
        }
        let nast = Nastavenia::nacitaj_so_zalohou(&self.priecinok, &self.nast);
        let menu = crate::menu::stav(HKEY_CURRENT_USER, crate::menu::KLUC);
        let zmena = nast != self.nast || menu != self.menu;
        (self.nast, self.menu) = (nast, menu);
        zmena
    }
    /// Prepínač dostane opak toho, čo človek vidí v okne; ostatné polia sa berú zo súboru.
    fn klik(&mut self, id: u32, _h: HWND) -> Akcia {
        match id {
            ID_ZAVRIET => return Akcia::Zavri,
            ID_SUBOR => return Akcia::VyberSubor,
            ID_SLEDOVAT => {
                let nove = !self.nast.sledovat_stiahnute;
                if self.zmen(|n| n.sledovat_stiahnute = nove) && nove && self.karta {
                    self.chyba = rezim_karty::spusti_na_pozadi().err();
                }
                (self.strazenie, self.nebezi) = (Strazenie::Nezistene, 0);
            }
            ID_ODVOLANIE => {
                let nove = !self.nast.odvolanie;
                self.zmen(|n| n.odvolanie = nove);
            }
            ID_START => {
                self.zmen_start(!self.nast.spustat_s_windows);
            }
            ID_MENU => {
                if !self.zapis {
                    return Akcia::Nic;
                }
                let vysl = match (&self.menu, std::env::current_exe()) {
                    (Some(_), _) => crate::menu::odober(HKEY_CURRENT_USER, crate::menu::KLUC),
                    (None, Ok(exe)) => crate::menu::pridaj(HKEY_CURRENT_USER, crate::menu::KLUC, &exe),
                    (None, Err(e)) => Err(e.to_string()),
                };
                self.chyba = vysl.err();
                self.menu = crate::menu::stav(HKEY_CURRENT_USER, crate::menu::KLUC);
            }
            i if i >= ID_TYP => {
                let vsetky = self.vsetky_typy();
                let Some(t) = vsetky.get((i - ID_TYP) as usize) else { return Akcia::Nic };
                let zapnut = !self.nast.typy.contains(t);
                self.zmen(|n| {
                    n.typy.retain(|x| x != t);
                    if zapnut {
                        // poradie podľa zoznamu čipov
                        n.typy.push(t.clone());
                        n.typy.sort_by_key(|x| vsetky.iter().position(|y| y == x).unwrap_or(usize::MAX));
                    }
                });
            }
            _ => return Akcia::Nic,
        }
        if self.chyba.is_some() {
            Akcia::PrekresliZhora
        } else {
            Akcia::Prekresli
        }
    }
}

/// Spustí okno nastavení (jedno naraz: druhé spustenie len ukáže prvé okno). Pri zapnutom sledovaní spustí aj kartu
/// na pozadí, keď ešte nebeží, aby okno neukazovalo „zapnuté“ pri ničom.
pub fn spusti() -> i32 {
    let karta = if Nastavenia::nacitaj(&nastavenia::priecinok()).sledovat_stiahnute { rezim_karty::spusti_na_pozadi() } else { Ok(()) };
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, ws(&format!("Local\\ARLing.Whence.Settings{}", rezim_karty::pripona())).as_ptr()) };
    if mutex == 0 || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        crate::okno::ukaz_otvorene(tr!("Whence, nastavenia", "Whence settings"));
        return 0;
    }
    let mut o = OknoNastaveni::nove();
    o.chyba = karta.err().or(o.chyba);
    crate::okno::spusti(Box::new(o))
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::jazyk::s_jazykom;

    #[test]
    fn prepinace_a_typy_bez_zapisu() {
        s_jazykom(false, || {
            let mut o = OknoNastaveni::ukazka(Nastavenia::default(), None);
            let p = o.obsah();
            assert!(matches!(&p[2], Prvok::Blok(r) if r.len() == 4));
            let Prvok::Blok(r) = &p[2] else { unreachable!() };
            assert_eq!(r[0].ovladac, Ovladac::Prepinac { id: ID_SLEDOVAT, zapnute: true });
            assert_eq!(r[2].ovladac, Ovladac::Prepinac { id: ID_ODVOLANIE, zapnute: false });
            assert_eq!(r[3].ovladac, Ovladac::Prepinac { id: ID_START, zapnute: false });
            assert_eq!(r[1].cipy.len(), 11);
            assert!(r[1].cipy.iter().all(|c| c.2));
            // klik na .zip ho vypne, druhý klik zapne na pôvodnom mieste
            let zip = ID_TYP + 3;
            o.klik(zip, 0);
            assert!(!o.nast.typy.contains(&".zip".to_string()));
            assert_eq!(o.vsetky_typy().len(), 11, "vypnutý predvolený typ ostáva na čipe");
            o.klik(zip, 0);
            assert_eq!(o.nast.typy, Nastavenia::default().typy);
            o.klik(ID_ODVOLANIE, 0);
            assert!(o.nast.odvolanie);
            // tlačidlo menu v ukážke nič nezapíše
            assert!(matches!(o.klik(ID_MENU, 0), Akcia::Nic));
            assert!(o.menu.is_none());
        });
    }

    #[test]
    fn vlastny_typ_a_stav_menu() {
        s_jazykom(true, || {
            let mut n = Nastavenia::default();
            n.typy.push(".jar".into());
            let o = OknoNastaveni::ukazka(n, Some("\"C:\\x\\whence.exe\" --analyze \"%1\"".into()));
            assert_eq!(o.vsetky_typy().len(), 12);
            let p = o.obsah();
            let Prvok::Blok(r) = &p[4] else { panic!("{p:?}") };
            assert_eq!(r[0].hodnota[0].text, "added ");
            assert_eq!(r[0].ovladac, Ovladac::Tlacidlo { id: ID_MENU, text: "Remove".into(), ikona: None });
            assert_eq!(o.titul(), "Whence settings");
        });
    }

    /// Príkaz sa nezalomí pred „--“ a päta pri zapnutej kontrole odvolania povie,
    /// že sa Whence pýta certifikačnej autority.
    #[test]
    fn prikazy_nedelitelne_a_pata_podla_odvolania() {
        for en in [false, true] {
            s_jazykom(en, || {
                let mut o = OknoNastaveni::ukazka(Nastavenia::default(), None);
                let p = o.obsah();
                let Prvok::Blok(r) = &p[4] else { panic!("{p:?}") };
                let t = &r[1].hodnota[0].text;
                assert!(t.contains("whence.exe\u{a0}--add-menu") && t.contains("whence.exe\u{a0}--remove-menu"), "{t}");
                // okno::zalom láme len na obyčajnej medzere: žiadne slovo po medzere nezačína „--“
                assert!(t.split_inclusive(' ').all(|s| !s.starts_with("--")), "{t}");
                let vypnute = o.pata().napoveda;
                assert!(!vypnute.contains("certifik"), "{vypnute}");
                o.klik(ID_ODVOLANIE, 0);
                let zapnute = o.pata().napoveda;
                let ca = if en { "certificate authority" } else { "certifikačnej autority" };
                assert!(zapnute.contains(ca), "{zapnute}");
                assert!(zapnute.starts_with(&vypnute), "pri zapnutej kontrole je veta navyše");
            });
        }
    }

    /// Okno nad testovacím priečinkom: zapisuje, ale s kartou na pozadí nehovorí.
    fn testovacie_okno(meno: &str) -> (OknoNastaveni, PathBuf) {
        let d = crate::testovaci_priecinok(meno);
        let po = d.join("startup");
        std::fs::create_dir_all(&po).unwrap();
        let exe = d.join("whence.exe");
        std::fs::write(&exe, b"").unwrap();
        (OknoNastaveni::otvorene(d.clone(), Some(po), exe, None, false), d)
    }

    #[test]
    fn ulozenie_je_atomicke_a_citatelne() {
        let (mut o, d) = testovacie_okno("okno_nastaveni");
        o.klik(ID_SLEDOVAT, 0);
        assert_eq!(o.chyba, None);
        assert!(!Nastavenia::nacitaj(&d).sledovat_stiahnute);
        // po zápise neostal dočasný súbor ani zámok
        let mut mena: Vec<String> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        mena.sort();
        assert_eq!(mena, ["settings.json", "startup", "whence.exe"]);
    }

    /// Ručná úprava settings.json medzi otvorením okna a klikom ostane; klik zmení len svoje pole.
    #[test]
    fn klik_neprepise_rucnu_upravu() {
        let (mut o, d) = testovacie_okno("rucna_uprava");
        let subor = d.join("settings.json");
        std::fs::write(&subor, r#"{"watch_downloads": false, "types": [".exe", ".jar"], "revocation": false, "start_with_windows": false}"#).unwrap();
        o.klik(ID_ODVOLANIE, 0);
        let ocakavane = Nastavenia { sledovat_stiahnute: false, typy: vec![".exe".into(), ".jar".into()], odvolanie: true, spustat_s_windows: false };
        assert_eq!(Nastavenia::nacitaj(&d), ocakavane);
        assert_eq!(o.nast, ocakavane, "okno po kliku ukazuje celý súbor");
        // to isté pri čipe typu: .zip pridá, .jar ostane
        std::fs::write(&subor, r#"{"types": [".jar"]}"#).unwrap();
        o.nast.typy = vec![".jar".into()];
        o.klik(ID_TYP + 3, 0);
        assert_eq!(Nastavenia::nacitaj(&d).typy, vec![".zip".to_string(), ".jar".to_string()]);
    }

    /// Zlyhaný zápis nechá odkaz aj prepínač tak, ako boli, a chyba je hneď pod nadpisom.
    #[test]
    fn chyba_zapisu_nezmeni_odkaz() {
        let (mut o, d) = testovacie_okno("start_chyba_zapisu");
        let lnk = d.join("startup").join(po_spusteni::MENO_ODKAZU);
        Nastavenia::default().uloz(&d).unwrap();
        po_spusteni::len_na_citanie(&d, true);
        assert!(matches!(o.klik(ID_START, 0), Akcia::PrekresliZhora));
        assert!(!lnk.exists() && !o.nast.spustat_s_windows, "odkaz nevznikol a prepínač ostal vypnutý");
        assert!(matches!(&o.obsah()[1], Prvok::Pecat { .. }), "chyba je nad prvou skupinou");
        po_spusteni::len_na_citanie(&d, false);
        assert!(matches!(o.klik(ID_START, 0), Akcia::Prekresli));
        assert!(lnk.exists() && o.nast.spustat_s_windows && o.chyba.is_none());
        po_spusteni::len_na_citanie(&d, true);
        o.klik(ID_START, 0);
        assert!(lnk.exists() && o.nast.spustat_s_windows && o.chyba.is_some(), "vypnutie zlyhalo: odkaz ostal, prepínač ostal zapnutý");
        po_spusteni::len_na_citanie(&d, false);
    }

    /// Poškodený súbor pri zapnutom odkaze: okno to povie, prepínač ukáže skutočnosť a iná zmena odkaz nezruší.
    #[test]
    fn poskodeny_subor_nezrusi_start() {
        let (mut o, d) = testovacie_okno("start_poskodeny_subor");
        o.klik(ID_START, 0);
        std::fs::write(d.join("settings.json"), "{\"watch_downloads\": true, \"start").unwrap();
        let mut o = OknoNastaveni::otvorene(d.clone(), o.po.clone(), o.exe.clone(), None, false);
        assert!(o.nast.spustat_s_windows && o.chyba.is_some());
        o.klik(ID_ODVOLANIE, 0);
        assert_eq!(o.chyba, None);
        let n = Nastavenia::nacitaj_platne(&d).unwrap();
        assert!(n.spustat_s_windows && n.odvolanie);
        po_spusteni::podla_nastaveni(o.po.as_ref().unwrap(), &o.exe, &d).unwrap();
        assert!(d.join("startup").join(po_spusteni::MENO_ODKAZU).exists());
    }

    /// Zapnutý prepínač nesmie zakryť, že karta nebeží alebo nemá priečinok.
    #[test]
    fn okno_povie_ze_sa_nestrazi() {
        s_jazykom(true, || {
            let text = |o: &OknoNastaveni| o.popis_sledovania().iter().map(|k| k.text.as_str()).collect::<String>();
            let mut o = OknoNastaveni::ukazka(Nastavenia::default(), None);
            assert!(!o.zapis_strazenie(Strazenie::Nezistene));
            for _ in 1..NEBEZI_PO {
                assert!(!o.zapis_strazenie(Strazenie::Nebezi), "karta možno ešte štartuje");
            }
            assert!(text(&o).starts_with("When a download finishes"));
            assert!(o.zapis_strazenie(Strazenie::Nebezi));
            assert!(text(&o).contains("Nothing is being watched right now. The background card is not running."));
            assert!(o.zapis_strazenie(Strazenie::BezPriecinka));
            assert!(text(&o).contains("cannot be opened. Whence tries again every 5 seconds."));
            assert!(o.zapis_strazenie(Strazenie::Strazi));
            assert!(text(&o).starts_with("When a download finishes"));
            // pri vypnutom prepínači sa nestráži zámerne
            o.zapis_strazenie(Strazenie::BezPriecinka);
            o.klik(ID_SLEDOVAT, 0);
            assert!(text(&o).starts_with("When a download finishes"));
        });
    }

    /// Prepínač Spúšťať s Windows pracuje s odkazom sám, aj keď karta nebeží.
    #[test]
    fn start_s_windows_vytvori_a_zmaze_odkaz() {
        let (mut o, d) = testovacie_okno("start_s_windows");
        let lnk = d.join("startup").join(po_spusteni::MENO_ODKAZU);
        o.klik(ID_START, 0);
        assert_eq!(o.chyba, None);
        assert!(lnk.exists() && Nastavenia::nacitaj(&d).spustat_s_windows);
        o.klik(ID_START, 0);
        assert!(!lnk.exists() && !Nastavenia::nacitaj(&d).spustat_s_windows);
        // keď odkaz nevznikne, nastavenie ostane vypnuté a okno povie prečo
        std::fs::remove_dir(d.join("startup")).unwrap();
        o.klik(ID_START, 0);
        assert!(o.chyba.is_some() && !Nastavenia::nacitaj(&d).spustat_s_windows);
    }
}

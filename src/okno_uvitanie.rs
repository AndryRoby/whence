// Uvítacie okno: ukáže sa pri prvom spustení whence.exe bez argumentov. Povie, čo Whence práve robí a čo znamenajú tri
// výsledky, dá overiť prvý súbor a spýta sa na spúšťanie s Windows. Odkaz v Po spustení vznikne až po kliknutí
// na Áno; Teraz nie, krížik aj Esc nechajú Po spustení tak. Ďalšie spustenia otvoria nastavenia.
use crate::karta::Stav;
use crate::nastavenia::{self, Nastavenia};
use crate::okno::{kus, riadok, Akcia, Appka, Ovladac, Pata, Prvok, Riadok, Styl, TlacidloPaty};
use crate::w32::*;
use crate::{okno_nastaveni, po_spusteni, rezim_karty};
use std::path::PathBuf;

pub const ID_ANO: u32 = 1;
pub const ID_NIE: u32 = 2;
pub const ID_SUBOR: u32 = 3;
pub const ID_ZAVRIET: u32 = 4;

pub struct OknoUvitanie {
    priecinok: PathBuf,
    /// Priečinok Po spustení (None: nezistil sa, spúšťanie s Windows sa nedá zapnúť).
    po: Option<PathBuf>,
    exe: PathBuf,
    /// Človek povedal áno a odkaz vznikol.
    pub spusta_sa: bool,
    pub chyba: Option<String>,
}

/// Riadok výsledku: znak a slovo vo farbe stavu, za ním vysvetlenie.
fn vysledok(kluc: &str, stav: Stav, titul: &str, veta: &str) -> Riadok {
    riadok(kluc, vec![kus("\u{25CF}", Styl::Kruh(stav)), kus(format!("{titul} "), Styl::Tucny), kus(veta, Styl::Text2)])
}

impl OknoUvitanie {
    pub fn nove(chyba: Option<String>) -> OknoUvitanie {
        OknoUvitanie { priecinok: nastavenia::priecinok(), po: po_spusteni::priecinok(), exe: std::env::current_exe().unwrap_or_default(), spusta_sa: false, chyba }
    }

    /// Bez zápisu (snímky).
    pub fn ukazka() -> OknoUvitanie {
        OknoUvitanie { priecinok: PathBuf::new(), po: None, exe: PathBuf::new(), spusta_sa: false, chyba: None }
    }

    /// Vytvorí odkaz a zapíše nastavenie; pri chybe neostane ani jedno.
    fn zapni_start(&mut self) -> Result<(), String> {
        let po = self.po.as_ref().ok_or_else(|| tr!("Priečinok Po spustení sa nenašiel.", "The Startup folder was not found.").to_string())?;
        po_spusteni::nastav(true, po, &self.exe, &self.priecinok, &Nastavenia::default()).map(|_| ())
    }
}

impl Appka for OknoUvitanie {
    fn titul(&self) -> String {
        tr!("Vitaj vo Whence", "Welcome to Whence").into()
    }
    fn sirka(&self) -> i32 {
        660
    }
    fn obsah(&self) -> Vec<Prvok> {
        let mut o = vec![Prvok::Appka {
            meno: tr!("Whence sleduje Stiahnuté", "Whence is watching your Downloads").into(),
            pozn: tr!(
                "Keď sa dostiahne program, vpravo dole sa ukáže karta: odkiaľ prišiel, kto ho podpísal a či je to súbor z vydania na GitHube.",
                "When a program finishes downloading, a card appears at the bottom right: where it came from, who signed it and whether it is the file from the GitHub release."
            )
            .into(),
        }];
        if let Some(c) = &self.chyba {
            o.push(okno_nastaveni::hlasenie(tr!("Chyba", "Error"), c));
        }
        o.push(Prvok::Skupina(tr!("Čo znamená karta", "What the card tells you").into()));
        o.push(Prvok::Blok(vec![
            vysledok(
                tr!("Zelená", "Green"),
                Stav::Zelena,
                tr!("Originál vydania.", "Original release file."),
                tr!("Zhoduje sa bajt po bajte s vydaním. To ešte neznamená, že je program bezpečný.", "Byte for byte the published file. That does not mean the program is safe."),
            ),
            vysledok(
                tr!("Červená", "Red"),
                Stav::Cervena,
                tr!("Nesedí s vydaním.", "Does not match the release."),
                tr!("Súbor je iný ako ten vo vydaní. Nespúšťaj ho.", "This is not the file the project published. Do not run it."),
            ),
            vysledok(
                tr!("Sivá", "Grey"),
                Stav::Siva,
                tr!("Nedá sa porovnať.", "Cannot be compared."),
                tr!("Napríklad neprišiel z GitHubu. Podpis a pôvod karta ukáže aj tak.", "For example, it did not come from GitHub. The card still shows its signature and origin."),
            ),
        ]));
        o.push(Prvok::Skupina(tr!("Vyskúšaj to", "Try it").into()));
        let mut subor = riadok(
            tr!("Overiť súbor", "Check a file"),
            vec![kus(tr!("Vyber súbor, ktorý už máš. Whence ho len prečíta, nespustí ho.", "Pick a file you already have. Whence only reads it, it does not run it."), Styl::Text2)],
        );
        subor.ovladac = Ovladac::Tlacidlo { id: ID_SUBOR, text: tr!("Vybrať súbor…", "Choose a file…").into(), ikona: None };
        o.push(Prvok::Blok(vec![
            subor,
            riadok(
                tr!("Kde ho nájdeš", "Where to find it"),
                vec![kus(
                    tr!(
                        "Whence nemá ikonu v lište. Nastavenia otvoríš novým spustením whence.exe, tam sa dá sledovanie aj vypnúť.",
                        "Whence has no tray icon. Start whence.exe again to open the settings, where you can also turn the watching off."
                    ),
                    Styl::Text2,
                )],
            ),
        ]));
        o
    }
    fn pata(&self) -> Pata {
        if self.spusta_sa {
            return Pata {
                napoveda: tr!("Hotovo. Whence sa bude spúšťať s Windows, vypneš to v nastaveniach.", "Done. Whence will start with Windows. You can turn that off in the settings.").into(),
                tlacidla: vec![TlacidloPaty { id: ID_ZAVRIET, text: tr!("Zavrieť", "Close").into(), ikona: None, akcent: true }],
            };
        }
        Pata {
            napoveda: tr!("Spúšťať Whence s Windows? Pridá jeden odkaz do priečinka Po spustení.", "Start Whence with Windows? This adds one shortcut to your Startup folder.").into(),
            tlacidla: vec![
                TlacidloPaty { id: ID_NIE, text: tr!("Teraz nie", "Not now").into(), ikona: None, akcent: false },
                TlacidloPaty { id: ID_ANO, text: tr!("Áno", "Yes").into(), ikona: None, akcent: true },
            ],
        }
    }
    /// Enter bez vybraného tlačidla nesmie nič zapnúť, súhlas je len vedomý klik.
    fn enter(&self) -> Option<u32> {
        self.spusta_sa.then_some(ID_ZAVRIET)
    }
    fn klik(&mut self, id: u32, _h: HWND) -> Akcia {
        match id {
            ID_NIE | ID_ZAVRIET => Akcia::Zavri,
            ID_SUBOR => Akcia::VyberSubor,
            ID_ANO => {
                self.chyba = self.zapni_start().err();
                self.spusta_sa = self.chyba.is_none();
                if self.spusta_sa {
                    Akcia::Prekresli
                } else {
                    Akcia::PrekresliZhora
                }
            }
            _ => Akcia::Nic,
        }
    }
}

/// whence.exe bez argumentov: pri prvom spustení zapíše predvolené nastavenia, spustí kartu na pozadí a otvorí
/// uvítanie; ďalšie spustenia otvoria nastavenia (tie dbajú, aby karta bežala).
pub fn otvor() -> i32 {
    let priecinok = nastavenia::priecinok();
    let (prve, mut chyba) = match Nastavenia::prve_spustenie(&priecinok) {
        Ok(p) => (p, None),
        Err(e) => (true, Some(tr!("Nastavenia sa nepodarilo uložiť: {}", "Settings could not be saved: {}", e))),
    };
    if !prve {
        return okno_nastaveni::spusti();
    }
    if Nastavenia::nacitaj(&priecinok).sledovat_stiahnute {
        if let Err(e) = rezim_karty::spusti_na_pozadi() {
            chyba = Some(e);
        }
    }
    crate::okno::spusti(Box::new(OknoUvitanie::nove(chyba)))
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::jazyk::s_jazykom;

    fn okno(meno: &str) -> (OknoUvitanie, PathBuf) {
        let d = crate::testovaci_priecinok(meno);
        let po = d.join("startup");
        std::fs::create_dir_all(&po).unwrap();
        let exe = d.join("whence.exe");
        std::fs::write(&exe, b"").unwrap();
        Nastavenia::prve_spustenie(&d).unwrap();
        (OknoUvitanie { priecinok: d.clone(), po: Some(po), exe, spusta_sa: false, chyba: None }, d)
    }

    #[test]
    fn teraz_nie_nezapise_nic() {
        let (mut o, d) = okno("uvitanie-nie");
        assert_eq!(o.enter(), None, "Enter hneď po otvorení nič nezapne");
        assert!(matches!(o.klik(ID_NIE, 0), Akcia::Zavri));
        assert_eq!(std::fs::read_dir(d.join("startup")).unwrap().count(), 0);
        assert!(!Nastavenia::nacitaj_platne(&d).unwrap().spustat_s_windows);
    }

    #[test]
    fn ano_vytvori_jeden_odkaz_a_zapise_nastavenie() {
        let (mut o, d) = okno("uvitanie-ano");
        assert!(matches!(o.klik(ID_ANO, 0), Akcia::Prekresli));
        assert_eq!(o.chyba, None);
        assert!(o.spusta_sa);
        let mena: Vec<_> = std::fs::read_dir(d.join("startup")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(mena, vec![po_spusteni::MENO_ODKAZU]);
        assert!(Nastavenia::nacitaj_platne(&d).unwrap().spustat_s_windows);
        assert_eq!(o.pata().tlacidla.len(), 1);
    }

    #[test]
    fn chyba_odkazu_nezapise_nastavenie() {
        let (mut o, d) = okno("uvitanie-chyba");
        std::fs::remove_dir(d.join("startup")).unwrap();
        o.klik(ID_ANO, 0);
        assert!(o.chyba.is_some() && !o.spusta_sa);
        assert!(!Nastavenia::nacitaj_platne(&d).unwrap().spustat_s_windows);
        assert!(matches!(o.obsah()[1], Prvok::Pecat { .. }), "chyba je hneď pod nadpisom");
    }

    /// Áno so zlyhaným zápisom nastavení nesmie nechať odkaz: človek potom klikne Teraz nie a nemá sa pridať nič.
    #[test]
    fn chyba_zapisu_nenecha_odkaz() {
        let (mut o, d) = okno("uvitanie-zapis");
        po_spusteni::len_na_citanie(&d, true);
        assert!(matches!(o.klik(ID_ANO, 0), Akcia::PrekresliZhora));
        assert!(o.chyba.is_some() && !o.spusta_sa);
        assert_eq!(o.pata().tlacidla.len(), 2, "otázka ostáva, dá sa skúsiť znova");
        assert_eq!(std::fs::read_dir(d.join("startup")).unwrap().count(), 0, "po chybe neostal odkaz");
        assert!(matches!(o.klik(ID_NIE, 0), Akcia::Zavri));
        assert_eq!(std::fs::read_dir(d.join("startup")).unwrap().count(), 0);
        po_spusteni::len_na_citanie(&d, false);
        o.klik(ID_ANO, 0);
        assert!(o.spusta_sa && o.chyba.is_none(), "druhý pokus po náprave prejde");
    }

    #[test]
    fn texty_v_oboch_jazykoch() {
        for (en, otazka) in [(true, "Start Whence with Windows?"), (false, "Spúšťať Whence s Windows?")] {
            s_jazykom(en, || {
                let o = OknoUvitanie::ukazka();
                assert!(o.pata().napoveda.starts_with(otazka));
                assert!(matches!(&o.obsah()[2], Prvok::Blok(r) if r.len() == 3));
            });
        }
    }
}

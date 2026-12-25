// Whence: pôvod, podpis a zhoda stiahnutého programu s vydaním na GitHube.
//
// Voľby vypíše whence --help. Bez argumentov otvorí okno (prvýkrát uvítanie, potom nastavenia) a spustí kartu na
// pozadí; so súborom je to príkazový režim s kódmi 0 originál vydania, 1 nesedí, 2 nedá sa porovnať, 3 chyba.
//
// Príkazový režim nikdy nemení nastavenia ani Po spustení. Súbor sa nikdy nespúšťa, neotvára v inej appke,
// nerozbaľuje a nikam neposiela; na GitHub ide len vlastník, repo a značka (alebo číslo repa).
#![windows_subsystem = "windows"]

use whence::adresa::{self, Volby};
use whence::json::{self, J};
use whence::tr;
use whence::vystup::{self, Rozbor};
use whence::w32::*;
use whence::{analyza, ffi, jazyk, kresba, lnk, menu, okno_nastaveni, okno_rozboru, okno_uvitanie, rezim_karty, vzhlad};
use std::io::Write;

fn pouzitie() -> &'static str {
    tr!(
        "Použitie: whence <súbor> [--json] [--repo vlastník/repo] [--tag značka] [--asset meno] [--revocation] [--lang sk|en]",
        "Usage: whence <file> [--json] [--repo owner/repo] [--tag tag] [--asset name] [--revocation] [--lang sk|en]"
    )
}

/// Nápoveda pre --help, -h a /? (stdout, kód 0).
fn napoveda() -> String {
    format!(
        "{}\n\n{}\n{}",
        tr!(
            "Whence overí pôvod, podpis a zhodu stiahnutého súboru s vydaním na GitHube. Súbor nikdy nespúšťa ani nikam neposiela.",
            "Whence checks the origin, signature and GitHub release match of a downloaded file. It never runs the file or sends it anywhere."
        ),
        pouzitie(),
        tr!(
            "Overenie súboru:
  --json                výstup ako JSON pre skript
  --repo <vlastník/repo> repozitár, keď súbor nemá Mark of the Web (napríklad example-org/sample-notes)
  --tag <značka>        značka vydania (napríklad v2.4.1)
  --asset <meno>        meno súboru vo vydaní, keď sa súbor na disku volá inak
  --revocation          overí aj odvolanie certifikátu, pýta sa pritom certifikačnej autority

Kódy návratu: 0 originál vydania, 1 nesedí s vydaním, 2 nedá sa porovnať, 3 chyba.

Okná:
  (bez argumentov)      prvýkrát uvítanie, potom nastavenia; spustí aj kartu na pozadí
  --analyze <súbor>     okno rozboru jedného súboru, voliteľne s --revocation
  --settings            okno nastavení; pri zapnutom sledovaní spustí aj kartu na pozadí
  --background          len karta pre Stiahnuté, bez okna
  --quit                zavrie kartu na pozadí

Prieskumník a odkazy:
  --add-menu            pridá položku do kontextového menu súborov
  --remove-menu         odoberie ju
  --shortcut <x.lnk>    vytvorí odkaz na Whence, ako spustenie bez argumentov
  --icon <x.ico>        zapíše ikonu appky

Ostatné:
  --snapshot <scéna> <x.png>  obrázok s vymyslenými údajmi, voliteľne --theme light|dark a --scale 1|1.25|1.5|2
                        scény: card-green, card-red, card-grey, card-grey-signature, card-no-folder, analysis-green,
                        analysis-red, analysis-grey, analysis-grey-signature, analysis-progress, settings, settings-revocation, welcome
  --lang sk|en          jazyk, inak podľa Windows
  --version, -V         verzia
  --help, -h, /?        tento text",
            "Check a file:
  --json                JSON output for scripts
  --repo <owner/repo>   repository, when the file has no Mark of the Web (for example example-org/sample-notes)
  --tag <tag>           release tag (for example v2.4.1)
  --asset <name>        file name in the release, when the file on disk is named differently
  --revocation          also checks certificate revocation, which asks the certificate authority

Exit codes: 0 original release file, 1 does not match the release, 2 cannot be compared, 3 error.

Windows:
  (no arguments)        welcome window the first time, then settings; also starts the background card
  --analyze <file>      analysis window for one file, optionally with --revocation
  --settings            settings window; also starts the background card when watching is on
  --background          only the Downloads card, no window
  --quit                closes the background card

Explorer and shortcuts:
  --add-menu            adds an entry to the context menu of files
  --remove-menu         removes it
  --shortcut <x.lnk>    creates a shortcut that starts Whence without arguments
  --icon <x.ico>        writes the app icon

Other:
  --snapshot <scene> <x.png>  picture with invented data, optionally --theme light|dark and --scale 1|1.25|1.5|2
                        scenes: card-green, card-red, card-grey, card-grey-signature, card-no-folder, analysis-green,
                        analysis-red, analysis-grey, analysis-grey-signature, analysis-progress, settings, settings-revocation, welcome
  --lang sk|en          language, otherwise from Windows
  --version, -V         version
  --help, -h, /?        this text"
        )
    )
}

fn je_napoveda(a: &[String]) -> bool {
    a.len() == 1 && matches!(a[0].as_str(), "--help" | "-h" | "/?" | "-?")
}

struct Argumenty {
    subor: Option<String>,
    json: bool,
    repo: Option<String>,
    tag: Option<String>,
    asset: Option<String>,
    odvolanie: bool,
}

fn argumenty(a: &[String]) -> Result<Argumenty, String> {
    let mut o = Argumenty { subor: None, json: false, repo: None, tag: None, asset: None, odvolanie: false };
    let mut i = 0;
    while i < a.len() {
        let x = a[i].as_str();
        let mut hodnota = |meno: &str| -> Result<String, String> {
            i += 1;
            a.get(i).cloned().ok_or_else(|| tr!("Voľba {} potrebuje hodnotu.", "Option {} needs a value.", meno))
        };
        match x {
            "--json" => o.json = true,
            "--revocation" => o.odvolanie = true,
            "--repo" => o.repo = Some(neprazdna("--repo", hodnota("--repo")?)?),
            "--tag" => o.tag = Some(neprazdna("--tag", hodnota("--tag")?)?),
            "--asset" => o.asset = Some(neprazdna("--asset", hodnota("--asset")?)?),
            _ if x.starts_with("--") => return Err(tr!("Voľbu {} Whence nepozná. {}", "Whence does not know the option {}. {}", x, pouzitie())),
            _ if o.subor.is_none() => o.subor = Some(x.to_string()),
            _ => return Err(tr!("Whence overuje naraz len jeden súbor.", "Whence checks one file at a time.").into()),
        }
        i += 1;
    }
    if let Some(r) = &o.repo {
        if adresa::platne_repo(r).is_none() {
            return Err(tr!("Voľba --repo potrebuje tvar vlastník/repo, nie {}.", "Option --repo needs the form owner/repo, not {}.", r));
        }
    }
    // --asset je meno súboru vo vydaní; s lomkou alebo riadiacim znakom by ho adresa.rs zahodila a porovnávalo by sa
    // potichu s menom súboru na disku, hoci asset je pevný
    if let Some(m) = &o.asset {
        if adresa::ciste_meno(m).is_none() {
            return Err(tr!(
                "Voľba --asset potrebuje meno súboru vo vydaní bez lomky a bez riadiacich znakov, nie {}.",
                "Option --asset needs a release file name without slashes or control characters, not {}.",
                m
            ));
        }
    }
    Ok(o)
}

/// Prázdna hodnota voľby (napríklad `--tag ""`) je chyba, nie „bez značky“.
fn neprazdna(meno: &str, h: String) -> Result<String, String> {
    if h.trim().is_empty() {
        Err(tr!("Voľba {} potrebuje neprázdnu hodnotu.", "Option {} needs a non empty value.", meno))
    } else {
        Ok(h)
    }
}

fn skonci(kod: i32) -> ! {
    let _ = std::io::stdout().lock().flush();
    std::process::exit(kod)
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    match jazyk::z_argumentov(&mut a) {
        Ok(en) => jazyk::nastav(en),
        Err(e) => {
            jazyk::nastav(jazyk::en_zo_systemu());
            ffi::konzola_rodica();
            skonci(chyba(a.iter().any(|x| x == "--json"), None, &e));
        }
    }
    if je_napoveda(&a) {
        ffi::konzola_rodica();
        vypis(false, &napoveda());
        skonci(0);
    }
    if a.len() == 1 && matches!(a[0].as_str(), "--version" | "-V") {
        ffi::konzola_rodica();
        vypis(false, concat!("whence ", env!("CARGO_PKG_VERSION")));
        skonci(0);
    }
    // čokoľvek mimo týchto volieb (aj preklep --jsn) je príkazový režim a chyba dá kód 3
    match a.first().map(String::as_str) {
        None => skonci(okno_uvitanie::otvor()),
        Some("--background") if a.len() == 1 => skonci(rezim_karty::spusti()),
        Some("--snapshot") => {
            ffi::konzola_rodica();
            skonci(match rezim_karty::snimka_z_argumentov(&a[1..]) {
                Ok(veta) => {
                    vypis(false, &veta);
                    0
                }
                Err(e) => {
                    vypis(true, &e);
                    3
                }
            });
        }
        Some("--analyze") => {
            let subor = a.get(1).filter(|s| !s.starts_with("--")).cloned();
            let zvysok: Vec<&String> = a.iter().skip(2).collect();
            let odvolanie = zvysok.iter().any(|x| *x == "--revocation");
            match subor {
                Some(s) if zvysok.iter().all(|x| *x == "--revocation") => skonci(okno_rozboru::spusti(&s, odvolanie)),
                _ => {
                    ffi::konzola_rodica();
                    skonci(chyba(false, None, tr!("Použitie: whence --analyze <súbor> [--revocation]", "Usage: whence --analyze <file> [--revocation]")));
                }
            }
        }
        Some("--settings") if a.len() == 1 => skonci(okno_nastaveni::spusti()),
        Some("--add-menu" | "--remove-menu" | "--shortcut" | "--icon" | "--quit") => {
            ffi::konzola_rodica();
            skonci(sprava(&a));
        }
        _ => {}
    }
    ffi::konzola_rodica();
    let kod = prikaz(&a);
    skonci(kod);
}

/// Voľby na odkaz, ikonu, menu a zatvorenie karty (výstup do konzoly, kód 0 alebo 3).
fn sprava(a: &[String]) -> i32 {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => return chyba(false, None, &e.to_string()),
    };
    match (a[0].as_str(), a.get(1), a.len()) {
        ("--add-menu", None, 1) => match menu::pridaj(HKEY_CURRENT_USER, menu::KLUC, &exe) {
            Ok(()) => {
                vypis(false, &tr!(
                    "Kontextové menu je pridané: pri každom súbore pod Zobraziť ďalšie možnosti je položka „{}“.",
                    "The context menu is added: every file has the entry \"{}\" under Show more options.",
                    menu::text_polozky()
                ));
                0
            }
            Err(e) => chyba(false, None, &e),
        },
        ("--remove-menu", None, 1) => match menu::odober(HKEY_CURRENT_USER, menu::KLUC) {
            Ok(()) => {
                vypis(false, tr!("Kontextové menu je odobraté.", "The context menu is removed."));
                0
            }
            Err(e) => chyba(false, None, &e),
        },
        ("--shortcut", Some(cesta), 2) => {
            let ico = exe.with_file_name("whence.ico");
            let ikona = ico.exists().then_some(ico.as_path());
            let popis = tr!("Whence: pôvod, podpis a zhoda stiahnutých programov s vydaním na GitHube", "Whence: origin, signature and GitHub release match of downloaded programs");
            // bez argumentov ako dvojklik: prvýkrát uvítanie, potom nastavenia, a vždy spustí kartu
            match lnk::vytvor_s(std::path::Path::new(cesta), &exe, "", ikona, popis) {
                Ok(()) => {
                    vypis(false, &tr!("Odkaz {} je vytvorený.", "Shortcut {} created.", cesta));
                    0
                }
                Err(e) => chyba(false, None, &tr!("Odkaz {} sa nepodarilo vytvoriť: {}", "Could not create shortcut {}: {}", cesta, e)),
            }
        }
        ("--icon", Some(cesta), 2) => {
            let obrazy: Vec<(Vec<u32>, i32)> = [16, 20, 24, 32, 40, 48, 64, 256].iter().map(|&n| (vzhlad::obraz_ikony(n), n)).collect();
            match std::fs::write(cesta, kresba::ico(&obrazy)) {
                Ok(()) => {
                    vypis(false, &tr!("Ikona {} je zapísaná.", "Icon {} written.", cesta));
                    0
                }
                Err(e) => chyba(false, None, &tr!("Ikonu {} sa nepodarilo zapísať: {}", "Could not write icon {}: {}", cesta, e)),
            }
        }
        ("--quit", None, 1) => {
            // zavrie bežiacu kartu tohto používateľa cez WM_CLOSE na jej skryté okno a počká najviac 5 s
            let h = rezim_karty::najdi_kartu();
            if h == 0 {
                vypis(false, tr!("Karta nebeží.", "The card is not running."));
                return 0;
            }
            unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
            for _ in 0..50 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if unsafe { IsWindow(h) } == 0 {
                    vypis(false, tr!("Karta je zatvorená.", "The card is closed."));
                    return 0;
                }
            }
            chyba(false, None, tr!("Karta sa do 5 s nezatvorila.", "The card did not close within 5 s."))
        }
        _ => chyba(false, None, &tr!("Voľba {} má zlý počet hodnôt.", "Option {} has a wrong number of values.", a[0])),
    }
}

/// Zápis na stdout alebo stderr; zavretú rúru (čitateľ skončil, napríklad `| head -1`) a iné chyby zápisu
/// ignoruje, aby kód návratu ostal podľa verdiktu (println! by pri zavretej rúre spanikáril).
fn vypis(chybovy: bool, text: &str) {
    if chybovy {
        let _ = writeln!(std::io::stderr().lock(), "{text}");
    } else {
        let _ = writeln!(std::io::stdout().lock(), "{text}");
    }
}

/// Chyba (kód 3): pri --json objekt s verdiktom, inak veta na stderr.
fn chyba(json_vystup: bool, cesta: Option<&str>, veta: &str) -> i32 {
    if json_vystup {
        let j = J::obj(vec![
            ("path", J::opt_str(cesta)),
            ("error", J::str(veta)),
            ("verdict", J::obj(vec![("code", J::cele(3)), ("status", J::str("error")), ("message", J::str(veta))])),
        ]);
        vypis(false, &json::zapis_pekne(&j));
    } else {
        vypis(true, &json::cisty_text(veta));
    }
    3
}

fn prikaz(a: &[String]) -> i32 {
    let json_vystup = a.iter().any(|x| x == "--json");
    let arg = match argumenty(a) {
        Ok(x) => x,
        Err(e) => return chyba(json_vystup, None, &e),
    };
    let Some(subor) = arg.subor.as_deref() else {
        return chyba(arg.json, None, &tr!("Chýba súbor. {}", "The file is missing. {}", pouzitie()));
    };
    // WHENCE_DEBUG=1 vypíše na stderr cestu dotazu, kód HTTP (304 = ETag z cache) a zvyšok limitu
    let ladenie = std::env::var_os("WHENCE_DEBUG").is_some();
    let log = |t: &str| vypis(true, t);
    // Príkazový režim berie odvolanie len z voľby --revocation; nastavenie odvolanie v settings.json patrí karte
    // (README), aby výsledok dávky cez --json nezávisel od skrytého stavu.
    let volby = Volby { repo: arg.repo.as_deref(), tag: arg.tag.as_deref(), asset: arg.asset.as_deref() };
    let r: Rozbor = match analyza::rozober(subor, &volby, arg.odvolanie, if ladenie { Some(&log) } else { None }) {
        Ok(r) => r,
        Err(e) => return chyba(arg.json, e.cesta.as_deref(), &e.veta),
    };
    if arg.json {
        vypis(false, &vystup::json_text(&r));
    } else {
        // prvý riadok (verdikt) farebne len v konzole, cez rúru a do súboru bez sekvencií VT
        let farby = ffi::farebna_konzola();
        for (i, riadok) in vystup::vety(&r).iter().enumerate() {
            if i == 0 && farby {
                vypis(false, &ffi::farebny_verdikt(riadok, r.kod()));
            } else {
                vypis(false, riadok);
            }
        }
    }
    r.kod()
}

// Príkazový režim cez rúru: kód návratu musí byť 0 až 3 aj vtedy, keď čitateľ rúry skončí skôr
// (napríklad `whence.exe … | head -1`), a neznáme alebo prázdne voľby dajú kód 3.
// Overuje sa len vymyslený textový súbor v %TEMP%\whence-test\ (nikdy sa nespúšťa), bez Mark of the Web
// a bez --repo, takže nejde nič na sieť. %LOCALAPPDATA% je presmerované do testovacieho priečinka.
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use whence::rezim_karty::{strazenie_okna, Strazenie};
use whence::w32::{ws, FindWindowW};

fn priecinok(meno: &str) -> PathBuf {
    let p = std::env::temp_dir().join("whence-test").join("jednotkove").join(meno);
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn prikaz(p: &PathBuf, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_whence"));
    // jazyk pevne slovensky, aby testy nezáviseli od jazyka Windows (bez voľby by na anglickom systéme bola angličtina)
    c.args(args).args(["--lang", "sk"]).env("LOCALAPPDATA", p.join("local")).env_remove("WHENCE_DEBUG");
    // mutex režimu karty podľa testu (nie skutočný mutex bežiacej karty)
    c.env("WHENCE_MUTEX", format!("test{}", p.file_name().unwrap().to_string_lossy()));
    c
}

fn testovaci_subor(p: &PathBuf) -> String {
    let s = p.join("vymysleny.txt");
    std::fs::write(&s, "vymyslený obsah, nikdy sa nespúšťa\n").unwrap();
    s.display().to_string()
}

#[test]
fn zavreta_rura_nezmeni_kod_navratu() {
    let p = priecinok("rura-zavreta");
    let s = testovaci_subor(&p);
    let chyba = p.join("neexistuje.exe").display().to_string();
    for (args, kod) in [
        (vec![s.as_str()], 2),
        (vec![s.as_str(), "--json"], 2),
        (vec![chyba.as_str(), "--json"], 3),
        (vec![chyba.as_str()], 3),
    ] {
        for _ in 0..3 {
            let mut c = prikaz(&p, &args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            // čitateľ skončí hneď: obe rúry sa zavrú skôr, ako whence.exe zapíše
            drop(c.stdout.take());
            drop(c.stderr.take());
            let st = c.wait().unwrap();
            assert_eq!(st.code(), Some(kod), "{args:?}: {st:?}");
        }
    }
}

#[test]
fn prvy_riadok_a_koniec_ako_head() {
    let p = priecinok("rura-head");
    let s = testovaci_subor(&p);
    let mut c = prikaz(&p, &[&s]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut prvy = String::new();
    BufReader::new(c.stdout.take().unwrap()).read_line(&mut prvy).unwrap();
    assert_eq!(prvy.trim_end(), "Nedá sa porovnať.");
    let st = c.wait().unwrap();
    assert_eq!(st.code(), Some(2));
}

#[test]
fn json_cez_ruru_a_kod() {
    let p = priecinok("rura-json");
    let s = testovaci_subor(&p);
    let o = prikaz(&p, &[&s, "--json"]).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    let t = String::from_utf8(o.stdout).unwrap();
    let j = whence::json::parsuj(t.trim()).expect("platný JSON");
    assert_eq!(j.get("verdict").get("code").u(), Some(2));
    assert_eq!(j.get("signature").get("revocation").s(), Some("not_checked"));
}

#[test]
fn nezname_a_prazdne_volby_daju_3() {
    let p = priecinok("rura-volby");
    let s = testovaci_subor(&p);
    for args in [
        vec!["--revocation"],
        vec!["--jsn"],
        vec!["--background", "navyse"],
        vec!["--help", "--json"],
        vec!["--json"],
        vec![s.as_str(), "--tag", ""],
        vec![s.as_str(), "--repo", " "],
        vec![s.as_str(), "--asset", ""],
        vec![s.as_str(), "--tag"],
        // --asset s lomkou alebo riadiacim znakom by sa potichu zahodilo, hoci asset má byť pevný
        vec![s.as_str(), "--repo", "priklad/nastroj", "--asset", "dir/a.exe"],
        vec![s.as_str(), "--repo", "priklad/nastroj", "--asset", "a\\b.exe"],
        vec![s.as_str(), "--repo", "priklad/nastroj", "--asset", "a\r\nb.exe"],
    ] {
        let o = prikaz(&p, &args).stdin(Stdio::null()).output().unwrap();
        assert_eq!(o.status.code(), Some(3), "{args:?}");
    }
    // pri --json je aj chyba platný JSON s kódom 3
    let o = prikaz(&p, &[s.as_str(), "--json", "--tag", ""]).stdin(Stdio::null()).output().unwrap();
    let j = whence::json::parsuj(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(j.get("verdict").get("code").u(), Some(3));
    assert!(j.get("error").s().unwrap().contains("--tag"));
}

/// --help, -h a /? vypíšu použitie na stdout s kódom 0 (nie chybu s kódom 3).
#[test]
fn napoveda_na_stdout_s_kodom_0() {
    let p = priecinok("rura-napoveda");
    for arg in ["--help", "-h", "/?"] {
        let o = prikaz(&p, &[arg]).stdin(Stdio::null()).output().unwrap();
        assert_eq!(o.status.code(), Some(0), "{arg}");
        let t = String::from_utf8(o.stdout).unwrap();
        assert!(t.contains("Použitie: whence <súbor>"), "{arg}: {t}");
        assert!(t.contains("Kódy návratu: 0 originál vydania, 1 nesedí s vydaním, 2 nedá sa porovnať, 3 chyba."), "{t}");
        assert!(o.stderr.is_empty(), "{arg}: stderr {:?}", String::from_utf8_lossy(&o.stderr));
    }
    // anglicky
    let mut c = Command::new(env!("CARGO_BIN_EXE_whence"));
    let o = c.args(["--help", "--lang", "en"]).env("LOCALAPPDATA", p.join("local")).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert!(String::from_utf8(o.stdout).unwrap().contains("Usage: whence <file>"));
}

/// Príkaz s vlastným APPDATA, Po spustení a Stiahnutými v testovacom priečinku; okná sa neukážu (WHENCE_NO_WINDOW).
fn izolovany(p: &PathBuf, args: &[&str]) -> Command {
    std::fs::create_dir_all(p.join("startup")).unwrap();
    std::fs::create_dir_all(p.join("downloads")).unwrap();
    let mut c = prikaz(p, args);
    c.env("APPDATA", p.join("appdata")).env("WHENCE_STARTUP_DIR", p.join("startup")).env("WHENCE_DOWNLOADS_DIR", p.join("downloads")).env("WHENCE_NO_WINDOW", "1");
    c
}

fn nastavenia(p: &PathBuf) -> whence::json::J {
    let t = std::fs::read_to_string(p.join("appdata").join("Whence").join("settings.json")).unwrap();
    whence::json::parsuj(&t).unwrap()
}

fn zapis_nastavenia(p: &PathBuf, t: &str) {
    std::fs::create_dir_all(p.join("appdata").join("Whence")).unwrap();
    std::fs::write(p.join("appdata").join("Whence").join("settings.json"), t).unwrap();
}

/// Zavrie kartu na pozadí tohto testu; vráti true, keď bežala. Karta štartuje chvíľu, preto viac pokusov.
fn zavri_kartu(p: &PathBuf) -> bool {
    for _ in 0..50 {
        let o = s_casovym_limitom(izolovany(p, &["--quit"]));
        assert_eq!(o.status.code(), Some(0));
        if String::from_utf8_lossy(&o.stdout).contains("Karta je zatvorená") {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Prvé spustenie bez argumentov: zapíše nastavenia bez spúšťania s Windows, do Po spustení nepridá nič a spustí
/// kartu na pozadí. Druhé spustenie nastavenia nemení.
#[test]
fn prve_spustenie_sa_na_start_s_windows_len_pyta() {
    let p = priecinok("prve-spustenie");
    let o = s_casovym_limitom(izolovany(&p, &[]));
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(nastavenia(&p).get("start_with_windows").b(), Some(false));
    assert_eq!(nastavenia(&p).get("watch_downloads").b(), Some(true));
    assert_eq!(std::fs::read_dir(p.join("startup")).unwrap().count(), 0, "odkaz nesmie vzniknúť bez súhlasu");
    assert!(zavri_kartu(&p), "po prvom spustení beží karta na pozadí");

    zapis_nastavenia(&p, r#"{"watch_downloads": false, "revocation": true}"#);
    assert_eq!(s_casovym_limitom(izolovany(&p, &[])).status.code(), Some(0));
    assert_eq!(nastavenia(&p).get("revocation").b(), Some(true));
    assert_eq!(std::fs::read_dir(p.join("startup")).unwrap().count(), 0);
}

/// Skryté okno karty tohto testu (0, keď karta nebeží) a čo o sebe karta povie.
fn strazenie(p: &PathBuf) -> Strazenie {
    let meno: String = format!("test{}", p.file_name().unwrap().to_string_lossy()).chars().filter(|c| c.is_ascii_alphanumeric()).take(32).collect();
    let h = unsafe { FindWindowW(ws("ARLing.Whence.Message").as_ptr(), ws(&format!("Whence{meno}")).as_ptr()) };
    strazenie_okna(h)
}

/// Čaká najviac 30 s, kým karta nepovie `chcem`.
fn pockaj_na(p: &PathBuf, chcem: Strazenie) -> bool {
    (0..300).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        strazenie(p) == chcem
    })
}

/// Okno nastavení pri zapnutom sledovaní spustí kartu (inak by ukazovalo „zapnuté“ a nestrážilo nič); pri vypnutom nie.
#[test]
fn nastavenia_spustia_kartu_len_pri_zapnutom_sledovani() {
    let p = priecinok("nastavenia-karta");
    zapis_nastavenia(&p, r#"{"watch_downloads": true, "start_with_windows": false}"#);
    assert_eq!(s_casovym_limitom(izolovany(&p, &["--settings"])).status.code(), Some(0));
    let strazi = pockaj_na(&p, Strazenie::Strazi);
    assert!(zavri_kartu(&p) && strazi, "po --settings karta beží a stráži");

    zapis_nastavenia(&p, r#"{"watch_downloads": false, "start_with_windows": false}"#);
    assert_eq!(s_casovym_limitom(izolovany(&p, &["--settings"])).status.code(), Some(0));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(strazenie(&p), Strazenie::Nebezi);
}

/// Poškodený settings.json pri štarte karty nezmaže odkaz, ktorý si človek zapol; karta stráži podľa predvolených.
#[test]
fn poskodene_nastavenia_nechaju_start_s_windows() {
    let p = priecinok("karta-poskodene");
    let odkaz = p.join("startup").join("Whence.lnk");
    zapis_nastavenia(&p, r#"{"watch_downloads": false, "start_with_windows": true}"#);
    assert_eq!(s_casovym_limitom(izolovany(&p, &["--background"])).status.code(), Some(0));
    assert!(odkaz.exists());
    zapis_nastavenia(&p, r#"{"watch_downloads": true, "start_with_wi"#);
    let mut karta = izolovany(&p, &["--background"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let strazi = pockaj_na(&p, Strazenie::Strazi);
    let zavrela_sa = zavri_kartu(&p);
    if !zavrela_sa {
        let _ = karta.kill();
    }
    let _ = karta.wait();
    assert!(strazi && zavrela_sa);
    assert!(odkaz.exists(), "poškodený súbor nesmie zrušiť spúšťanie s Windows");
}

/// Bez priečinka Stiahnuté karta beží, povie, že nestráži, a po vytvorení priečinka začne sama.
#[test]
fn chybajuce_stiahnute_sa_skusaju_znova() {
    let p = priecinok("karta-bez-priecinka");
    let mut c = izolovany(&p, &["--background"]);
    std::fs::remove_dir(p.join("downloads")).unwrap();
    let mut karta = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let bez = pockaj_na(&p, Strazenie::BezPriecinka);
    std::fs::create_dir(p.join("downloads")).unwrap();
    let strazi = pockaj_na(&p, Strazenie::Strazi);
    let zavrela_sa = zavri_kartu(&p);
    if !zavrela_sa {
        let _ = karta.kill();
    }
    let _ = karta.wait();
    assert!(bez && strazi && zavrela_sa, "bez {bez}, stráži {strazi}, zavrela sa {zavrela_sa}");
}

/// Karta na pozadí s vypnutým sledovaním hneď skončí; odkaz v Po spustení zosúladí s nastavením.
#[test]
fn karta_na_pozadi_zosuladi_odkaz() {
    let p = priecinok("karta-vypnuta");
    let odkaz = p.join("startup").join("Whence.lnk");
    for (start, je) in [("false", false), ("true", true), ("false", false)] {
        zapis_nastavenia(&p, &format!(r#"{{"watch_downloads": false, "start_with_windows": {start}}}"#));
        assert_eq!(s_casovym_limitom(izolovany(&p, &["--background"])).status.code(), Some(0));
        assert_eq!(odkaz.exists(), je, "start_with_windows {start}");
    }
}

/// Karta beží, kým ju niekto nezavrie; druhý proces (mutex) skončí s kódom 0.
#[test]
fn karta_len_v_jednom_procese() {
    let p = priecinok("karta-mutex");
    let mut prvy = izolovany(&p, &["--background"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let bezi = prvy.try_wait().unwrap().is_none();
    let druhy = s_casovym_limitom(izolovany(&p, &["--background"]));
    let zavrela_sa = zavri_kartu(&p);
    if !zavrela_sa {
        let _ = prvy.kill();
    }
    let _ = prvy.wait();
    assert!(bezi && zavrela_sa, "prvý proces beží a --quit ho zavrie");
    assert_eq!(druhy.status.code(), Some(0));
    assert_eq!(std::fs::read_dir(p.join("startup")).unwrap().count(), 0);
}

/// --help vypíše každú voľbu, ktorú program pozná, v oboch jazykoch; --version verziu z Cargo.toml.
#[test]
fn napoveda_ma_vsetky_volby_a_verzia() {
    let p = priecinok("rura-vsetky-volby");
    let mut volby: Vec<String> = Vec::new();
    for src in [include_str!("../src/bin/whence.rs"), include_str!("../src/rezim_karty.rs")] {
        for kus in src.split("\"--").skip(1) {
            let v: String = kus.chars().take_while(|c| c.is_ascii_lowercase() || *c == '-').collect();
            if kus[v.len()..].starts_with('"') && !volby.contains(&v) {
                volby.push(v);
            }
        }
    }
    assert!(volby.len() >= 18, "{volby:?}");
    for jazyk in ["sk", "en"] {
        let o = Command::new(env!("CARGO_BIN_EXE_whence")).args(["--help", "--lang", jazyk]).stdin(Stdio::null()).output().unwrap();
        let t = String::from_utf8(o.stdout).unwrap();
        for v in &volby {
            assert!(t.contains(&format!("--{v}")), "{jazyk}: v nápovede chýba --{v}");
        }
    }
    for v in ["--version", "-V"] {
        let o = prikaz(&p, &[v]).stdin(Stdio::null()).output().unwrap();
        assert_eq!(o.status.code(), Some(0));
        assert_eq!(String::from_utf8(o.stdout).unwrap().trim_end(), concat!("whence ", env!("CARGO_PKG_VERSION")));
    }
}

/// Spustí whence.exe a počká najviac 20 s; pri dlhšom behu ho ukončí a test zlyhá (CON by čakal na vstup).
fn s_casovym_limitom(mut c: Command) -> std::process::Output {
    let mut d = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let zaciatok = std::time::Instant::now();
    loop {
        if d.try_wait().unwrap().is_some() {
            return d.wait_with_output().unwrap();
        }
        if zaciatok.elapsed() > std::time::Duration::from_secs(20) {
            let _ = d.kill();
            panic!("whence.exe visí");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn zariadenie_a_rura_nie_su_subor() {
    let p = priecinok("rura-zariadenie");
    for c in ["NUL", "CON", "nul", r"\\.\pipe\whence-test-neexistuje", "COM1"] {
        for json in [false, true] {
            let mut args = vec![c];
            if json {
                args.push("--json");
            }
            let o = s_casovym_limitom(prikaz(&p, &args));
            assert_eq!(o.status.code(), Some(3), "{c}");
            let text = String::from_utf8_lossy(if json { &o.stdout } else { &o.stderr }).into_owned();
            assert!(text.contains("nie je súbor na disku"), "{c}: {text}");
            assert!(!text.contains("chyba Windows"), "{c}: {text}");
        }
    }
}

/// Pripraví čerstvý záznam cache pre vymyslené vydanie priklad/nastroj v1.0.0 s jedným assetom.
/// Záznam mladší ako 10 minút sa použije bez siete, preto test kódov 0 a 1 nepotrebuje internet.
fn priprav_cache(p: &PathBuf, asset: &str, sha: &str) {
    let cache = p.join("local").join("Whence").join("cache");
    let telo = format!(
        r#"{{"html_url":"https://github.com/priklad/nastroj/releases/tag/v1.0.0","tag_name":"v1.0.0","assets":[{{"name":"{asset}","digest":"sha256:{sha}","size":1}}]}}"#
    );
    let teraz = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert!(whence::cache::uloz(&cache, "/repos/priklad/nastroj/releases/tags/v1.0.0", "\"vymysleny\"", telo.as_bytes(), teraz));
}

#[test]
fn kody_0_a_1_offline_z_cache() {
    let p = priecinok("rura-cache");
    let s = p.join("nastroj.txt");
    let obsah = b"vymysleny asset, nikdy sa nespusta\n";
    std::fs::write(&s, obsah).unwrap();
    let sha = whence::sha::hex(&whence::sha::sha256_bajtov(obsah).unwrap());
    priprav_cache(&p, "nastroj.txt", &sha);
    let s = s.display().to_string();
    let args = [s.as_str(), "--repo", "priklad/nastroj", "--tag", "v1.0.0"];

    // zhodný súbor: zelená, kód 0, vety aj JSON
    let o = prikaz(&p, &args).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stdout));
    let t = String::from_utf8(o.stdout).unwrap();
    assert!(t.starts_with("Originál vydania."), "{t}");
    assert!(!t.contains('\u{1b}'), "cez rúru bez farebných sekvencií VT: {t:?}");
    assert!(t.contains("Súbor sa bajt po bajte zhoduje s vydaním priklad/nastroj v1.0.0. To ešte neznamená, že je program bezpečný."), "{t}");
    let o = prikaz(&p, &[&args[..], &["--json"]].concat()).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(0));
    let j = whence::json::parsuj(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(j.get("verdict").get("code").u(), Some(0));
    assert_eq!(j.get("verdict").get("status").s(), Some("original"));
    assert_eq!(j.get("github").get("match").b(), Some(true));
    assert_eq!(j.get("github").get("from_cache").b(), Some(true));
    assert_eq!(j.get("github").get("digest").s(), Some(format!("sha256:{sha}").as_str()));
    assert_eq!(j.get("sha256").s(), Some(sha.as_str()));

    // zmenený súbor s menom assetu: červená, kód 1
    std::fs::write(&s, b"zmeneny obsah, nikdy sa nespusta\n").unwrap();
    let o = prikaz(&p, &args).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(String::from_utf8(o.stdout).unwrap().starts_with("Nesedí s vydaním, nespúšťaj."));
    let o = prikaz(&p, &[&args[..], &["--json"]].concat()).stdin(Stdio::null()).output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    let j = whence::json::parsuj(String::from_utf8(o.stdout).unwrap().trim()).unwrap();
    assert_eq!(j.get("verdict").get("code").u(), Some(1));
    assert_eq!(j.get("verdict").get("status").s(), Some("mismatch"));
    assert_eq!(j.get("github").get("match").b(), Some(false));
}

/// --lang en dá anglické vety s tými istými kódmi; neznámy jazyk je chyba 3.
#[test]
fn jazyk_en_a_zly_jazyk() {
    let p = priecinok("rura-jazyk");
    let s = testovaci_subor(&p);
    let mut c = Command::new(env!("CARGO_BIN_EXE_whence"));
    c.args([s.as_str(), "--lang", "en"]).env("LOCALAPPDATA", p.join("local")).env_remove("WHENCE_DEBUG");
    let o = c.output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    let text = String::from_utf8(o.stdout).unwrap();
    assert_eq!(text.lines().next(), Some("Cannot be compared."), "{text}");
    assert!(text.contains("The file has no Mark of the Web"), "{text}");
    let mut c = Command::new(env!("CARGO_BIN_EXE_whence"));
    c.args([s.as_str(), "--lang", "de", "--json"]).env("LOCALAPPDATA", p.join("local"));
    let o = c.output().unwrap();
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8(o.stdout).unwrap().contains("\"code\": 3"));
}

/// Snímky okien rozboru a nastavení, ikona a odkaz len do testovacieho priečinka; --analyze bez súboru je chyba 3
/// (okno sa neotvorí).
#[test]
fn snimky_ikona_odkaz_a_zly_rozbor() {
    let p = priecinok("rura-okna");
    for sc in ["analysis-green", "analysis-red", "analysis-grey", "analysis-progress", "settings", "welcome", "card-green", "card-no-folder"] {
        for tema in ["light", "dark"] {
            let png = p.join(format!("{sc}-{tema}.png"));
            let o = prikaz(&p, &["--snapshot", sc, &png.display().to_string(), "--theme", tema]).output().unwrap();
            assert_eq!(o.status.code(), Some(0), "{sc} {tema}: {}", String::from_utf8_lossy(&o.stderr));
            assert_eq!(&std::fs::read(&png).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
        }
    }
    let ico = p.join("whence.ico");
    let o = prikaz(&p, &["--icon", &ico.display().to_string()]).output().unwrap();
    assert_eq!(o.status.code(), Some(0));
    let b = std::fs::read(&ico).unwrap();
    assert_eq!(&b[..6], &[0, 0, 1, 0, 8, 0], "ICO s 8 veľkosťami");
    let lnk = p.join("Whence.lnk");
    let o = prikaz(&p, &["--shortcut", &lnk.display().to_string()]).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let obsah = std::fs::read(&lnk).unwrap();
    // odkaz do ponuky Štart je ako dvojklik na whence.exe: bez argumentov, aby spustil aj kartu
    let utf16 = |t: &str| -> Vec<u8> { t.encode_utf16().flat_map(|u| u.to_le_bytes()).collect() };
    let ma = |t: &str| obsah.windows(t.len() * 2).any(|w| w == utf16(t).as_slice());
    assert!(ma("whence.exe") && !ma("--"), "odkaz má spúšťať whence.exe bez argumentov");
    for args in [vec!["--analyze"], vec!["--analyze", "--json"], vec!["--analyze", "a.exe", "--zle"], vec!["--shortcut"], vec!["--add-menu", "navyse"]] {
        let o = prikaz(&p, &args).output().unwrap();
        assert_eq!(o.status.code(), Some(3), "{args:?}");
    }
}

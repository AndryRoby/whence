// Karta pre Stiahnuté: údaje karty z rozboru a logika bez UI:
// poloha kariet nad lištou, časovač zmiznutia a poradie odpovedí (stará odpoveď neprepíše novšiu).
// Všetky cudzie texty (meno súboru, vydavateľ, odpoveď GitHubu) idú cez json::cisty_text, aby znaky smeru písma
// neobrátili meno súboru („faktura\u{202e}exe.pdf“).
use crate::github;
use crate::json::cisty_text;
use crate::podpis::{self, Odvolanie, Stav as PodpisStav};
use crate::vystup::{self, Rozbor};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stav {
    Zelena,
    Cervena,
    Siva,
}

/// Karta, ktorá nehovorí výsledok porovnania, ale že Whence práve niečo nestráži. Nemá riadky Súbor, Vydanie, Podpis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oznam {
    /// Priečinok Stiahnuté sa nedá otvoriť.
    Priecinok,
    /// Stiahnutý súbor sa nedá prečítať.
    Subor,
}

/// Kľúč karty o priečinku namiesto cesty (dvojbodka uprostred cestou byť nemôže).
pub const KLUC_PRIECINKA: &str = "whence:downloads";

#[derive(Debug, Clone, PartialEq)]
pub struct Karta {
    pub stav: Stav,
    /// „Originál vydania“, „Nesedí s vydaním, nespúšťaj“, „Nedá sa porovnať“.
    pub titul: String,
    /// Pod titulom: „sample-notes 2.4.1, github.com/example-org“.
    pub pod: String,
    pub subor: String,
    /// „7,0 MB“ (sivým písmom za menom).
    pub velkost: String,
    pub vydanie: String,
    pub podpis: String,
    /// Druhý riadok podpisu sivým písmom („odvolanie certifikátu neoverené“).
    pub podpis2: Option<String>,
    /// Veta pod čiarou (pri zelenej s povinnou vetou „To ešte neznamená, že je program bezpečný.“).
    pub veta: String,
    /// Sivá karta s varovaním podpisu (neplatný, nedôveryhodný, odvolaný): nezmizne sama, ako červená.
    pub varovanie: bool,
    /// Celá cesta k súboru (kľúč karty, nikam sa neposiela).
    pub cesta: String,
    /// Vety príkazového režimu na okno Podrobnosti.
    pub podrobnosti: Vec<String>,
    pub oznam: Option<Oznam>,
}

pub fn veta_cervena() -> &'static str {
    tr!(
        "Obsah sa líši od súboru, ktorý autor zverejnil na GitHube. Mohol sa poškodiť pri sťahovaní alebo ho niekto zmenil. Stiahni ho znova zo stránky vydania.",
        "The content differs from the file the author published on GitHub. It may have been damaged during download or changed by someone. Download it again from the release page."
    )
}
pub fn veta_bez_digestu() -> &'static str {
    tr!(
        "GitHub pri tomto staršom vydaní nezverejnil SHA-256 súborov, preto nie je s čím porovnať. Neznamená to, že je súbor zlý.",
        "GitHub did not publish SHA-256 digests for this older release, so there is nothing to compare with. It does not mean the file is bad."
    )
}
pub fn neznamena_zly() -> &'static str {
    tr!("Neznamená to, že je súbor zlý.", "It does not mean the file is bad.")
}

/// Veľkosť krátko: „812 B“, „34 kB“, „7,0 MB“, „1,2 GB“ (binárne násobky ako Prieskumník).
pub fn velkost_kratko(n: u64) -> String {
    const K: f64 = 1024.0;
    let f = n as f64;
    let s = if n < 1024 {
        format!("{n} B")
    } else if f < K * K {
        format!("{:.0} kB", f / K)
    } else if f < K * K * K {
        format!("{:.1} MB", f / K / K)
    } else {
        format!("{:.1} GB", f / K / K / K)
    };
    // desatinná čiarka len po slovensky, anglicky bodka
    if crate::jazyk::en() {
        s
    } else {
        s.replace('.', ",")
    }
}

/// „sample-notes 2.4.1, github.com/example-org“ z repa a značky.
pub fn kratke_vydanie(repo: &str, tag: Option<&str>) -> String {
    let (vlastnik, meno) = repo.split_once('/').unwrap_or((repo, repo));
    let t = tag.map(|t| t.strip_prefix('v').filter(|z| z.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(t));
    match t {
        Some(t) => format!("{meno} {t}, github.com/{vlastnik}"),
        None => format!("{meno}, github.com/{vlastnik}"),
    }
}

/// Doména z verejnej adresy (bez schémy a cesty).
fn domena(url: &str) -> Option<String> {
    let bez = url.split_once("://").map(|x| x.1).unwrap_or(url);
    let d = bez.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    (!d.is_empty()).then_some(d)
}

/// Vety dôvodu bez rád pre príkazový riadok (vety s voľbami --repo, --tag).
fn bez_volieb(t: &str) -> String {
    let mut o = Vec::new();
    for v in t.split_inclusive(". ") {
        if !v.contains("--") {
            o.push(v.trim());
        }
    }
    o.join(" ").trim().to_string()
}

/// Údaje karty z rozboru.
pub fn z_rozboru(r: &Rozbor) -> Karta {
    let (kod, _, veta_verdiktu) = github::verdikt(&r.github);
    let g = &r.github;
    let repo = g.repo.clone().or_else(|| r.vydanie.repo.clone());
    let tag = g.tag.clone().or_else(|| r.vydanie.tag.clone());
    let vydanie_meno = format!("{} {}", repo.as_deref().unwrap_or(""), tag.as_deref().unwrap_or("")).trim().to_string();
    let stav = match kod {
        0 => Stav::Zelena,
        1 => Stav::Cervena,
        _ => Stav::Siva,
    };
    let titul = match stav {
        Stav::Zelena => tr!("Originál vydania", "Original release file"),
        Stav::Cervena => tr!("Nesedí s vydaním, nespúšťaj", "Does not match the release, do not run it"),
        Stav::Siva => tr!("Nedá sa porovnať", "Cannot be compared"),
    }
    .to_string();
    let pod = match &repo {
        Some(rp) => kratke_vydanie(rp, tag.as_deref()),
        None => match r.motw.as_ref().and_then(|m| m.host_url_verejna()).and_then(|h| domena(&h)) {
            Some(d) => tr!("stiahnuté z {d}", "downloaded from {d}",),
            None => tr!("bez záznamu, odkiaľ prišiel", "no record of where it came from").to_string(),
        },
    };
    let vydanie = match stav {
        Stav::Zelena => tr!("{vydanie_meno}, SHA-256 sedí s digestom", "{vydanie_meno}, SHA-256 matches the digest",),
        Stav::Cervena => tr!("{vydanie_meno} má pre tento súbor iný SHA-256", "{vydanie_meno} has a different SHA-256 for this file",),
        Stav::Siva if g.bez_digestu => tr!("{vydanie_meno} nemá zverejnený odtlačok", "{vydanie_meno} has no published digest",),
        Stav::Siva if !vydanie_meno.is_empty() => tr!("{vydanie_meno}, nedá sa porovnať", "{vydanie_meno}, cannot be compared",),
        Stav::Siva => tr!("súbor nie je z vydania na GitHube", "the file is not from a GitHub release").to_string(),
    };
    let varovanie = r.varovanie();
    let veta = match stav {
        Stav::Zelena => veta_verdiktu,
        Stav::Cervena => veta_cervena().to_string(),
        // neplatný podpis: bez upokojenia „Neznamená to, že je súbor zlý.“, len varovanie
        Stav::Siva if varovanie.is_some() => varovanie.clone().unwrap_or_default(),
        Stav::Siva if g.bez_digestu => veta_bez_digestu().to_string(),
        Stav::Siva => {
            let d = bez_volieb(g.dovod.as_deref().unwrap_or(""));
            if d.is_empty() {
                neznamena_zly().to_string()
            } else {
                format!("{d} {}", neznamena_zly())
            }
        }
    };
    let (podpis, podpis2) = match &r.podpis {
        Ok(p) => {
            let dovod = podpis::zatried(p.hresult, p.odvolanie != Odvolanie::Neoverene).2;
            let neprijali = tr!("Windows ho neprijali", "Windows rejected it");
            let hlavny = match p.stav {
                PodpisStav::Platny => tr!("{}, platný", "{}, valid", p.vydavatel.as_deref().unwrap_or(tr!("neznámy vydavateľ", "unknown publisher"))),
                PodpisStav::Nepodpisany => tr!("nepodpísaný", "not signed").to_string(),
                PodpisStav::Neplatny => tr!("neplatný, {}", "invalid, {}", dovod.unwrap_or(neprijali)),
                PodpisStav::Nedoveryhodny => tr!("nedôveryhodný, {}", "not trusted, {}", dovod.unwrap_or(neprijali)),
            };
            let druhy = match p.stav {
                PodpisStav::Platny | PodpisStav::Nedoveryhodny => {
                    let mut d = match p.odvolanie {
                        Odvolanie::Neoverene => tr!("odvolanie certifikátu neoverené", "certificate revocation not checked"),
                        Odvolanie::Overene => tr!("odvolanie certifikátu overené", "certificate revocation checked"),
                        Odvolanie::Odvolany => tr!("certifikát je odvolaný", "the certificate is revoked"),
                        Odvolanie::Nedostupne => tr!("odvolanie sa nepodarilo overiť", "revocation could not be checked"),
                    }
                    .to_string();
                    if p.novy_vydavatel == Some(true) {
                        d.push_str(tr!(", vydavateľ prvýkrát na tomto počítači", ", publisher seen for the first time on this computer"));
                    }
                    Some(d)
                }
                _ => None,
            };
            (hlavny, druhy)
        }
        Err(_) => (tr!("podpis sa nepodarilo overiť", "the signature could not be checked").to_string(), None),
    };
    Karta {
        stav,
        titul,
        pod: cisty_text(&pod),
        subor: cisty_text(&r.meno),
        velkost: velkost_kratko(r.velkost),
        vydanie: cisty_text(&vydanie),
        podpis: cisty_text(&podpis),
        podpis2,
        veta: cisty_text(&veta),
        varovanie: varovanie.is_some(),
        cesta: r.cesta.clone(),
        podrobnosti: vystup::vety(r),
        oznam: None,
    }
}

fn oznam(o: Oznam, titul: &str, pod: &str, veta: String, cesta: String) -> Karta {
    Karta {
        stav: Stav::Siva,
        titul: titul.into(),
        pod: cisty_text(pod),
        subor: String::new(),
        velkost: String::new(),
        vydanie: String::new(),
        podpis: String::new(),
        podpis2: None,
        veta: cisty_text(&veta),
        // ostane, kým ju človek nezavrie: Whence práve nerobí to, na čo sa človek spolieha
        varovanie: true,
        cesta,
        podrobnosti: Vec::new(),
        oznam: Some(o),
    }
}

/// Priečinok Stiahnuté sa nedá sledovať.
pub fn oznam_priecinka(priecinok: &str) -> Karta {
    let veta = tr!(
        "Whence tento priečinok nevie otvoriť, takže nové stiahnuté súbory neoveruje. Skúša to znova každých {} sekúnd a táto karta sa potom zavrie sama.",
        "Whence cannot open this folder, so new downloads are not checked. It tries again every {} seconds, and this card closes by itself when the folder is back.",
        crate::stiahnute::OPAKOVANIE.as_secs()
    );
    oznam(Oznam::Priecinok, tr!("Stiahnuté sa nedajú sledovať", "Downloads cannot be watched"), priecinok, veta, KLUC_PRIECINKA.into())
}

/// Dostiahnutý súbor sa ani na druhý pokus nedal prečítať. Vo vete je namiesto celej cesty len meno súboru.
pub fn oznam_suboru(cesta: &str, veta: &str) -> Karta {
    let meno = std::path::Path::new(cesta).file_name().map(|m| m.to_string_lossy().into_owned()).unwrap_or_default();
    oznam(Oznam::Subor, tr!("Súbor sa nepodarilo overiť", "The file could not be checked"), &meno, veta.replace(cesta, &meno), cesta.into())
}

// --- Poloha kariet ----------------------------------------------------------------------------------------------

/// Šírka karty pri 100 % (šírka oznámenia Windows).
pub const SIRKA: i32 = 364;
/// Odstup karty od okraja pracovnej plochy a medzi kartami pri 100 %.
pub const OKRAJ: i32 = 12;
/// Najviac viditeľných kariet naraz; ďalšie čakajú v rade.
pub const NAJVIAC_KARIET: usize = 3;

pub fn px(logicke: i32, dpi: u32) -> i32 {
    (logicke as i64 * dpi as i64 / 96) as i32
}

/// Poloha kariet (ľavý horný roh v px obrazovky) vpravo dole na pracovnej ploche `(l, t, r, b)`.
/// `vysky` v px, index 0 je najnovšia karta (dole pri lište), staršie idú nad ňu. Karta, ktorá sa nezmestí
/// nad lištu, dostane None (počká, kým sa miesto uvoľní).
pub fn polohy(plocha: (i32, i32, i32, i32), dpi: u32, vysky: &[i32]) -> Vec<Option<(i32, i32)>> {
    let (l, t, r, b) = plocha;
    let sirka = px(SIRKA, dpi);
    let okraj = px(OKRAJ, dpi);
    let x = (r - okraj - sirka).max(l);
    let mut spodok = b - okraj;
    let mut o = Vec::with_capacity(vysky.len());
    let mut plne = false;
    for (i, &h) in vysky.iter().enumerate() {
        let y = spodok - h;
        if plne || i >= NAJVIAC_KARIET || (y < t && i > 0) {
            plne = true;
            o.push(None);
            continue;
        }
        o.push(Some((x, y.max(t))));
        spodok = y - okraj;
    }
    o
}

// --- Časovač zmiznutia ------------------------------------------------------------------------------------------

/// Zelená a sivá karta zmizne po 20 s; kým je nad ňou myš, čaká; po odchode myši ostane ešte aspoň 5 s.
/// Červená a sivá s varovaním podpisu ostanú, kým ich používateľ nezavrie.
#[derive(Debug, Clone, PartialEq)]
pub struct Zmiznutie {
    trvale: bool,
    zostava_ms: u64,
    bezi_od: Option<u64>,
}

pub const ZMIZNE_PO_MS: u64 = 20_000;
pub const PO_ODCHODE_MYSI_MS: u64 = 5_000;

impl Zmiznutie {
    pub fn nove(stav: Stav, teraz: u64) -> Zmiznutie {
        Zmiznutie { trvale: stav == Stav::Cervena, zostava_ms: ZMIZNE_PO_MS, bezi_od: Some(teraz) }
    }

    /// Časovač pre hotovú kartu: sivá karta s varovaním podpisu ostane ako červená, kým ju používateľ nezavrie.
    pub fn pre_kartu(k: &Karta, teraz: u64) -> Zmiznutie {
        let mut z = Zmiznutie::nove(k.stav, teraz);
        z.trvale |= k.varovanie;
        z
    }

    pub fn mys_vosla(&mut self, teraz: u64) {
        if let Some(od) = self.bezi_od.take() {
            self.zostava_ms = self.zostava_ms.saturating_sub(teraz.saturating_sub(od));
        }
    }

    pub fn mys_odisla(&mut self, teraz: u64) {
        if self.bezi_od.is_none() {
            self.zostava_ms = self.zostava_ms.max(PO_ODCHODE_MYSI_MS);
            self.bezi_od = Some(teraz);
        }
    }

    /// Koľko ms zostáva do zmiznutia; None = nezmizne sama (červená alebo myš je nad kartou).
    pub fn zostava(&self, teraz: u64) -> Option<u64> {
        if self.trvale {
            return None;
        }
        self.bezi_od.map(|od| self.zostava_ms.saturating_sub(teraz.saturating_sub(od)))
    }

    pub fn vyprsala(&self, teraz: u64) -> bool {
        self.zostava(teraz) == Some(0)
    }
}

// --- Poradie odpovedí -------------------------------------------------------------------------------------------

/// Pamätá si najnovšie poradie rozboru pre každú cestu. Odpoveď staršieho rozboru tej istej cesty, ktorá
/// dobehne až po novšej, sa zahodí; novšia odpoveď nahradí kartu staršej.
#[derive(Debug, Default)]
pub struct Rad {
    posledne: HashMap<String, u64>,
}

impl Rad {
    /// true = zobraziť (a nahradiť prípadnú kartu tej istej cesty), false = zahodiť.
    pub fn prijmi(&mut self, cesta: &str, poradie: u64) -> bool {
        let k = cesta.to_lowercase();
        match self.posledne.get(&k) {
            Some(&p) if p > poradie => false,
            _ => {
                if self.posledne.len() > 2000 {
                    self.posledne.clear();
                }
                self.posledne.insert(k, poradie);
                true
            }
        }
    }
}

// --- Ukážkové údaje len pre voľbu --snapshot ----------------------------------------------------------------------

/// Vymyslený ukážkový rozbor: v2.4.1 originál (zelená), pozmenená kópia (červená, podpis neplatný), v2.2.1 bez
/// digestu (sivá). Len pre --snapshot.
/// card-grey-signature: tá istá pozmenená kópia porovnaná s v2.2.1 (sivá, podpis neplatný, varovanie).
pub fn ukazka(scena: &str) -> Option<Rozbor> {
    use crate::adresa::{self, Volby};
    use crate::github::Porovnanie;
    use crate::podpis::Podpis;
    const ASSET: &str = "SampleNotes-Setup-x64.exe";
    if scena == "card-grey-signature" {
        let cervena = ukazka("card-red")?;
        let mut r = ukazka("card-grey")?;
        r.velkost = cervena.velkost;
        r.sha256 = cervena.sha256;
        r.podpis = cervena.podpis;
        return Some(r);
    }
    let (tag, velkost, sha, zhoda, podpis, digest, bez_digestu, dovod) = match scena {
        "card-green" | "analysis-green" => (
            "v2.4.1",
            7_296_664u64,
            "567865a7772d17f9522809dbf3239319be04c153928c23d690823755a0cb4ada",
            Some(true),
            Podpis {
                stav: PodpisStav::Platny,
                vydavatel: Some("Example Publisher".into()),
                odvolanie: Odvolanie::Neoverene,
                novy_vydavatel: Some(false),
                hresult: 0,
                veta: podpis::veta(PodpisStav::Platny, Some("Example Publisher"), Odvolanie::Neoverene, None, 0, Some(false)),
            },
            Some("sha256:567865a7772d17f9522809dbf3239319be04c153928c23d690823755a0cb4ada"),
            false,
            None,
        ),
        "card-red" => (
            "v2.4.1",
            7_296_664u64,
            "a064e1d377c4cacb6931067e16cd8c2b28322713ce81b121bd00d4c82903cdf1",
            Some(false),
            // ako skutočná zmenená kópia: meno z certifikátu sa vyčíta, ale je neoverené (vydavatel_neovereny)
            Podpis {
                stav: PodpisStav::Neplatny,
                vydavatel: Some("Example Publisher".into()),
                odvolanie: Odvolanie::Neoverene,
                novy_vydavatel: None,
                hresult: podpis::TRUST_E_BAD_DIGEST,
                veta: podpis::veta(
                    PodpisStav::Neplatny,
                    Some("Example Publisher"),
                    Odvolanie::Neoverene,
                    podpis::zatried(podpis::TRUST_E_BAD_DIGEST, false).2,
                    podpis::TRUST_E_BAD_DIGEST,
                    None,
                ),
            },
            Some("sha256:567865a7772d17f9522809dbf3239319be04c153928c23d690823755a0cb4ada"),
            false,
            Some(tr!(
                "Vydanie example-org/sample-notes v2.4.1 nemá súbor s týmto SHA-256. Súbor vydania s rovnakým menom SampleNotes-Setup-x64.exe má odtlačok sha256:567865a7…cb4ada.",
                "Release example-org/sample-notes v2.4.1 has no file with this SHA-256. The release file with the same name, SampleNotes-Setup-x64.exe, has the digest sha256:567865a7…cb4ada."
            )),
        ),
        "card-grey" => (
            "v2.2.1",
            6_176_216u64,
            "5f1011e4cdc0d0d4f482e0d036cb93c24c0d12ae1ab40f32bdd6b11449522668",
            None,
            Podpis {
                stav: PodpisStav::Platny,
                vydavatel: Some("Example Publisher".into()),
                odvolanie: Odvolanie::Neoverene,
                novy_vydavatel: Some(false),
                hresult: 0,
                veta: podpis::veta(PodpisStav::Platny, Some("Example Publisher"), Odvolanie::Neoverene, None, 0, Some(false)),
            },
            None,
            true,
            Some(tr!(
                "Vydanie example-org/sample-notes v2.2.1 nemá pri súbore vydania SampleNotes-Setup-x64.exe odtlačok SHA-256, GitHub ho pri starších vydaniach nezverejňuje.",
                "Release example-org/sample-notes v2.2.1 has no SHA-256 digest for the asset SampleNotes-Setup-x64.exe, GitHub does not publish it for older releases."
            )),
        ),
        _ => return None,
    };
    let vydanie = adresa::z_adries(None, None, ASSET, &Volby { repo: Some("example-org/sample-notes"), tag: Some(tag), asset: None });
    Some(Rozbor {
        cesta: format!(r"C:\Users\you\Downloads\{ASSET}"),
        meno: ASSET.into(),
        velkost,
        sha256: sha.into(),
        motw: None,
        vydanie,
        podpis: Ok(podpis),
        github: Porovnanie {
            repo: Some("example-org/sample-notes".into()),
            tag: Some(tag.into()),
            asset: Some(ASSET.into()),
            digest: digest.map(String::from),
            zhoda,
            dovod: dovod.map(String::from),
            bez_digestu,
            ..Default::default()
        },
    })
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn velkosti() {
        assert_eq!(velkost_kratko(7_296_664), "7,0 MB");
        assert_eq!(velkost_kratko(6_176_216), "5,9 MB");
        assert_eq!(velkost_kratko(812), "812 B");
        assert_eq!(velkost_kratko(35_000), "34 kB");
        assert_eq!(velkost_kratko(1_288_490_189), "1,2 GB");
    }

    #[test]
    fn kratke_mena_vydania() {
        assert_eq!(kratke_vydanie("example-org/sample-notes", Some("v2.4.1")), "sample-notes 2.4.1, github.com/example-org");
        assert_eq!(kratke_vydanie("a/b", Some("version-1")), "b version-1, github.com/a");
        assert_eq!(kratke_vydanie("a/b", None), "b, github.com/a");
    }

    #[test]
    fn karty_z_ukazok() {
        let z = z_rozboru(&ukazka("card-green").unwrap());
        assert_eq!(z.stav, Stav::Zelena);
        assert_eq!(z.titul, "Originál vydania");
        assert_eq!(z.pod, "sample-notes 2.4.1, github.com/example-org");
        assert_eq!(z.subor, "SampleNotes-Setup-x64.exe");
        assert_eq!(z.velkost, "7,0 MB");
        assert_eq!(z.vydanie, "example-org/sample-notes v2.4.1, SHA-256 sedí s digestom");
        assert_eq!(z.podpis, "Example Publisher, platný");
        assert_eq!(z.podpis2.as_deref(), Some("odvolanie certifikátu neoverené"));
        assert_eq!(z.veta, "Súbor sa bajt po bajte zhoduje s vydaním example-org/sample-notes v2.4.1. To ešte neznamená, že je program bezpečný.");

        let c = z_rozboru(&ukazka("card-red").unwrap());
        assert_eq!(c.stav, Stav::Cervena);
        assert_eq!(c.titul, "Nesedí s vydaním, nespúšťaj");
        assert_eq!(c.vydanie, "example-org/sample-notes v2.4.1 má pre tento súbor iný SHA-256");
        assert_eq!(c.podpis, "neplatný, súbor sa po podpísaní zmenil");
        assert_eq!(c.podpis2, None);
        assert_eq!(c.veta, veta_cervena());

        let s = z_rozboru(&ukazka("card-grey").unwrap());
        assert_eq!(s.stav, Stav::Siva);
        assert_eq!(s.pod, "sample-notes 2.2.1, github.com/example-org");
        assert_eq!(s.velkost, "5,9 MB");
        assert_eq!(s.vydanie, "example-org/sample-notes v2.2.1 nemá zverejnený odtlačok");
        assert_eq!(s.podpis, "Example Publisher, platný");
        assert_eq!(s.veta, veta_bez_digestu());
        assert!(ukazka("nic").is_none());
    }

    #[test]
    fn oznamy_nezmiznu_a_maju_dovod() {
        for en in [true, false] {
            crate::jazyk::s_jazykom(en, || {
                let p = oznam_priecinka(r"E:\Downloads");
                assert_eq!((p.stav, p.oznam, p.pod.as_str()), (Stav::Siva, Some(Oznam::Priecinok), r"E:\Downloads"));
                assert!(p.veta.contains(" 5 "), "{}", p.veta);
                assert_eq!(Zmiznutie::pre_kartu(&p, 0).zostava(10_000_000), None);
                let s = oznam_suboru(r"C:\Users\you\Downloads\a.exe", if en { r"File C:\Users\you\Downloads\a.exe is locked by another program." } else { "x" });
                assert_eq!(s.pod, "a.exe");
                assert!(!s.veta.contains("Downloads"), "{}", s.veta);
                assert_eq!(s.cesta, r"C:\Users\you\Downloads\a.exe", "úspešný rozbor tej istej cesty kartu nahradí");
            });
        }
    }

    #[test]
    fn slovo_bezpecny_len_v_povinnej_vete_a_bez_pomlciek() {
        for sc in ["card-green", "card-red", "card-grey"] {
            let k = z_rozboru(&ukazka(sc).unwrap());
            let vsetko = [&k.titul, &k.pod, &k.subor, &k.vydanie, &k.podpis, &k.veta].map(|s| s.as_str()).join(" ")
                + k.podpis2.as_deref().unwrap_or("");
            let bez = vsetko.replace("To ešte neznamená, že je program bezpečný.", "");
            assert!(!bez.to_lowercase().contains("bezpečn"), "{sc}: {vsetko}");
            assert!(!vsetko.contains('\u{2013}') && !vsetko.contains('\u{2014}') && !vsetko.contains(" - "), "{sc}");
        }
    }

    #[test]
    fn siva_bez_rad_pre_prikazovy_riadok() {
        let mut r = ukazka("card-grey").unwrap();
        r.github.bez_digestu = false;
        r.github.dovod = Some("Súbor nemá Mark of the Web s adresou GitHubu a nebola zadaná voľba --repo. Iná veta.".into());
        r.github.repo = None;
        r.github.tag = None;
        r.vydanie.repo = None;
        r.vydanie.tag = None;
        let k = z_rozboru(&r);
        assert_eq!(k.veta, format!("Iná veta. {}", neznamena_zly()));
        assert_eq!(k.vydanie, "súbor nie je z vydania na GitHube");
        assert_eq!(k.pod, "bez záznamu, odkiaľ prišiel");
    }

    /// Sivá karta pri neplatnom, nedôveryhodnom alebo odvolanom podpise nesmie upokojovať
    /// („Neznamená to, že je súbor zlý.“) a nesmie zmiznúť sama; farba ostáva sivá, lebo porovnať sa nedá.
    #[test]
    fn siva_s_neplatnym_podpisom_varuje_a_nezmizne() {
        fn s_podpisom(hr: u32, stav: PodpisStav, odv: Odvolanie, bez_digestu: bool) -> Karta {
            let mut r = ukazka("card-grey").unwrap();
            r.github.bez_digestu = bez_digestu;
            if !bez_digestu {
                r.github.dovod = Some("Vydanie nemá súbor s týmto menom. Iná veta.".into());
            }
            r.podpis = Ok(Podpis {
                stav,
                vydavatel: Some("Example Publisher".into()),
                odvolanie: odv,
                novy_vydavatel: None,
                hresult: hr,
                veta: String::new(),
            });
            z_rozboru(&r)
        }
        use crate::podpis::Podpis;
        for bez in [true, false] {
            let k = s_podpisom(podpis::TRUST_E_BAD_DIGEST, PodpisStav::Neplatny, Odvolanie::Neoverene, bez);
            assert_eq!(k.stav, Stav::Siva);
            assert!(k.varovanie);
            assert_eq!(k.veta, "Podpis je neplatný, súbor sa po podpísaní zmenil. Nespúšťaj ho a stiahni ho znova od autora.");
            assert!(!k.veta.contains(neznamena_zly()) && !k.veta.contains("Neznamená"), "{}", k.veta);
            let z = Zmiznutie::pre_kartu(&k, 0);
            assert_eq!(z.zostava(10_000_000), None, "sivá s varovaním nezmizne sama");
            assert!(!z.vyprsala(10_000_000));
        }
        // odvolaný certifikát (s --revocation) aj nedôveryhodný podpis
        let k = s_podpisom(podpis::CERT_E_REVOKED, PodpisStav::Nedoveryhodny, Odvolanie::Odvolany, false);
        assert!(k.varovanie && k.veta.starts_with("Certifikát vydavateľa bol odvolaný. Nespúšťaj"), "{}", k.veta);
        let k = s_podpisom(podpis::CERT_E_UNTRUSTEDROOT, PodpisStav::Nedoveryhodny, Odvolanie::Neoverene, true);
        assert!(k.varovanie && k.veta.contains("Nespúšťaj ho, kým si u autora neoveríš"), "{}", k.veta);
        assert!(!k.veta.contains("Neznamená"));
        // anglicky
        let k = crate::jazyk::s_jazykom(true, || s_podpisom(podpis::TRUST_E_BAD_DIGEST, PodpisStav::Neplatny, Odvolanie::Neoverene, true));
        assert_eq!(k.veta, "The signature is invalid, the file changed after it was signed. Do not run it and download it again from the author.");
        // platný a nepodpísaný: sivá ako doteraz, s upokojením a časovačom
        let s = z_rozboru(&ukazka("card-grey").unwrap());
        assert!(!s.varovanie);
        assert_eq!(Zmiznutie::pre_kartu(&s, 0).zostava(0), Some(ZMIZNE_PO_MS));
        let k = s_podpisom(podpis::TRUST_E_NOSIGNATURE, PodpisStav::Nepodpisany, Odvolanie::Neoverene, false);
        assert!(!k.varovanie && k.veta.ends_with(neznamena_zly()), "{}", k.veta);
        // červená s neplatným podpisom ostáva červená so svojou vetou, varovanie navyše netreba
        let c = z_rozboru(&ukazka("card-red").unwrap());
        assert!(!c.varovanie);
        assert_eq!(c.veta, veta_cervena());
        // ukážka pre --snapshot: pozmenená kópia porovnaná s v2.2.1
        let k = z_rozboru(&ukazka("card-grey-signature").unwrap());
        assert!(k.stav == Stav::Siva && k.varovanie);
        assert_eq!(k.podpis, "neplatný, súbor sa po podpísaní zmenil");
        assert_eq!(k.veta, "Podpis je neplatný, súbor sa po podpísaní zmenil. Nespúšťaj ho a stiahni ho znova od autora.");
    }

    #[test]
    fn meno_so_znakom_smeru_pisma_sa_neobrati() {
        let mut r = ukazka("card-green").unwrap();
        r.meno = "faktura\u{202e}exe.pdf".into();
        let k = z_rozboru(&r);
        assert!(!k.subor.contains('\u{202e}'), "{}", k.subor);
    }

    #[test]
    fn polohy_pri_roznych_plochach_a_dpi() {
        // 1920 × 1080 pri 100 %, lišta 48 px dole: pracovná plocha 0,0 až 1920,1032
        let p = polohy((0, 0, 1920, 1032), 96, &[400]);
        assert_eq!(p, vec![Some((1920 - 12 - 364, 1032 - 12 - 400))]);
        // 150 %: šírka 546, okraj 18
        let p = polohy((0, 0, 2560, 1368), 144, &[600]);
        assert_eq!(p, vec![Some((2560 - 18 - 546, 1368 - 18 - 600))]);
        // lišta vľavo (pracovná plocha začína na x 64) a monitor s posunom (záporné súradnice)
        let p = polohy((-1920 + 64, -200, 0, 880), 96, &[300]);
        assert_eq!(p, vec![Some((-12 - 364, 880 - 12 - 300))]);
        // tri karty nad sebou, najnovšia dole
        let p = polohy((0, 0, 1920, 1032), 96, &[300, 200, 100]);
        assert_eq!(p[0], Some((1544, 720)));
        assert_eq!(p[1], Some((1544, 720 - 12 - 200)));
        assert_eq!(p[2], Some((1544, 508 - 12 - 100)));
        // štvrtá čaká, nízka plocha: druhá sa nezmestí, ani ďalšie
        assert_eq!(polohy((0, 0, 1920, 1032), 96, &[100, 100, 100, 100])[3], None);
        let p = polohy((0, 0, 800, 500), 96, &[400, 400, 50]);
        assert_eq!(p, vec![Some((800 - 376, 88)), None, None]);
        // úzka plocha: karta sa prilepí k ľavému okraju, prvá vysoká karta sa oreže na vrch plochy
        assert_eq!(polohy((0, 0, 300, 200), 96, &[400]), vec![Some((0, 0))]);
    }

    #[test]
    fn casovac_zmiznutia() {
        let mut z = Zmiznutie::nove(Stav::Zelena, 1000);
        assert_eq!(z.zostava(1000), Some(20_000));
        assert_eq!(z.zostava(15_000), Some(6_000));
        // myš nad kartou: čas stojí
        z.mys_vosla(15_000);
        assert_eq!(z.zostava(60_000), None);
        assert!(!z.vyprsala(60_000));
        // po odchode myši ostáva zvyšok, ale aspoň 5 s
        z.mys_odisla(60_000);
        assert_eq!(z.zostava(60_000), Some(6_000));
        assert!(z.vyprsala(66_000));
        let mut z = Zmiznutie::nove(Stav::Siva, 0);
        z.mys_vosla(19_000);
        z.mys_odisla(30_000);
        assert_eq!(z.zostava(30_000), Some(5_000));
        // dvojité vojdenie alebo odchod nič nepokazí
        z.mys_odisla(31_000);
        assert_eq!(z.zostava(31_000), Some(4_000));
        // červená nezmizne nikdy sama
        let c = Zmiznutie::nove(Stav::Cervena, 0);
        assert_eq!(c.zostava(10_000_000), None);
        assert!(!c.vyprsala(10_000_000));
    }

    #[test]
    fn stara_odpoved_neprepise_novsiu_v_oboch_poradiach() {
        // A (poradie 1) a B (poradie 2) pre ten istý súbor: B príde prvá, A sa zahodí
        let mut r = Rad::default();
        assert!(r.prijmi(r"C:\D\a.exe", 2));
        assert!(!r.prijmi(r"C:\D\A.EXE", 1), "staršia odpoveď po novšej sa zahodí");
        // A príde prvá, B ju nahradí
        let mut r = Rad::default();
        assert!(r.prijmi(r"C:\D\a.exe", 1));
        assert!(r.prijmi(r"C:\D\a.exe", 2));
        // dva rôzne súbory: každý svoja karta
        assert!(r.prijmi(r"C:\D\b.exe", 3));
        assert!(r.prijmi(r"C:\D\c.exe", 0));
    }
}

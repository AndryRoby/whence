// Výstup príkazového režimu: JSON a slovenské vety.
// Oddelené od siete a podpisu, aby sa dalo testovať na pripravených údajoch.
use crate::adresa::{Vydanie, Zdroj};
use crate::github::{self, Porovnanie};
use crate::json::{self, J};
use crate::podpis::{self, Podpis};
use crate::zone::Motw;

pub struct Rozbor {
    pub cesta: String,
    pub meno: String,
    pub velkost: u64,
    pub sha256: String,
    pub motw: Option<Motw>,
    pub vydanie: Vydanie,
    /// Err: podpis sa nepodarilo overiť, veta prečo.
    pub podpis: Result<Podpis, String>,
    pub github: Porovnanie,
}

impl Rozbor {
    pub fn kod(&self) -> i32 {
        github::verdikt(&self.github).0
    }

    /// Varovanie pri sivom verdikte (kód 2), keď podpis hovorí, že so súborom niečo nie je v poriadku
    /// (neplatný, nedôveryhodný alebo odvolaný certifikát). S vydaním sa porovnať nedá, ale upokojenie
    /// „Neznamená to, že je súbor zlý.“ by tu nebolo pravdivé. Pri kóde 0 a 1 None (červená to hovorí sama,
    /// pri zelenej je súbor bajt po bajte ten od autora). Kód návratu sa nemení.
    pub fn varovanie(&self) -> Option<String> {
        if self.kod() != 2 {
            return None;
        }
        varovanie_podpisu(self.podpis.as_ref().ok()?)
    }
}

/// Veta varovania podľa podpisu (bez ohľadu na verdikt), None pri platnom a nepodpísanom súbore.
pub fn varovanie_podpisu(p: &Podpis) -> Option<String> {
    use podpis::{Odvolanie, Stav};
    let odvolany = p.odvolanie == Odvolanie::Odvolany || p.hresult == podpis::CERT_E_REVOKED || p.hresult == podpis::CRYPT_E_REVOKED;
    let dovod = podpis::zatried(p.hresult, p.odvolanie != Odvolanie::Neoverene).2;
    match p.stav {
        _ if odvolany => Some(
            tr!(
                "Certifikát vydavateľa bol odvolaný. Nespúšťaj ho a stiahni ho znova od autora.",
                "The publisher certificate was revoked. Do not run it and download it again from the author."
            )
            .to_string(),
        ),
        Stav::Neplatny if p.hresult == podpis::TRUST_E_BAD_DIGEST => Some(
            tr!(
                "Podpis je neplatný, súbor sa po podpísaní zmenil. Nespúšťaj ho a stiahni ho znova od autora.",
                "The signature is invalid, the file changed after it was signed. Do not run it and download it again from the author."
            )
            .to_string(),
        ),
        Stav::Neplatny => Some(tr!(
            "Podpis je neplatný, {}. Nespúšťaj ho a stiahni ho znova od autora.",
            "The signature is invalid, {}. Do not run it and download it again from the author.",
            dovod.unwrap_or(tr!("Windows ho neprijali", "Windows rejected it"))
        )),
        Stav::Nedoveryhodny => Some(tr!(
            "Podpis nie je dôveryhodný, {}. Nespúšťaj ho, kým si u autora neoveríš, že je to jeho súbor.",
            "The signature is not trusted, {}. Do not run it until you have confirmed with the author that it is their file.",
            dovod.unwrap_or(tr!("Windows ho neprijali", "Windows rejected it"))
        )),
        Stav::Platny | Stav::Nepodpisany => None,
    }
}

/// Celé číslo s nedeliteľnou medzerou medzi tisícami (7 296 664).
pub fn tisice(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            // slovensky nedeliteľná medzera, anglicky čiarka (7,296,664)
            o.push(if crate::jazyk::en() { ',' } else { '\u{a0}' });
        }
        o.push(c);
    }
    o
}

/// „1 bajt“, „2 bajty“, „5 bajtov“.
pub fn bajty(n: u64) -> String {
    let slovo = match n {
        1 => tr!("bajt", "byte"),
        2..=4 => tr!("bajty", "bytes"),
        _ => tr!("bajtov", "bytes"),
    };
    format!("{} {slovo}", tisice(n))
}

pub fn json(r: &Rozbor) -> J {
    let motw = match &r.motw {
        None => J::Null,
        Some(m) => J::obj(vec![
            ("zone", m.zona.map(|z| J::cele(z as u64)).unwrap_or(J::Null)),
            ("host_url", J::opt_str(m.host_url_verejna())),
            ("referrer_url", J::opt_str(m.referrer_url_verejna())),
        ]),
    };
    let g = &r.github;
    let mut gh = vec![
        ("repo", J::opt_str(g.repo.clone())),
        ("tag", J::opt_str(g.tag.clone())),
        ("asset", J::opt_str(g.asset.clone())),
        ("digest", J::opt_str(g.digest.clone())),
        ("match", g.zhoda.map(J::Bool).unwrap_or(J::Null)),
        ("reason", J::opt_str(g.dovod.clone())),
        ("source", J::str(g.zdroj.unwrap_or(r.vydanie.zdroj).kod())),
    ];
    if let Some(id) = r.vydanie.repo_id {
        gh.push(("repo_id", J::cele(id)));
    }
    if let Some(m) = &g.ine_meno {
        gh.push(("name_on_disk", J::str(m.as_str())));
    }
    gh.push(("from_cache", J::Bool(g.z_cache)));
    if let Some(p) = &g.cache_veta {
        gh.push(("cache", J::str(p.as_str())));
    }
    if let Some(p) = &g.poznamka {
        gh.push(("note", J::str(p.as_str())));
    }
    let (kod, stav, mut veta) = github::verdikt(g);
    // pri sivom verdikte a neplatnom podpise varovanie do vety aj do samostatného kľúča (kód ostáva 2)
    let varovanie = r.varovanie();
    if let Some(v) = &varovanie {
        veta = format!("{} {v}", veta.trim_end());
    }
    let podpis_j = match &r.podpis {
        Ok(p) => podpis::do_json(p),
        Err(e) => J::obj(vec![
            ("status", J::str("error")),
            ("publisher", J::Null),
            ("revocation", J::str("not_checked")),
            ("new_publisher", J::Null),
            ("message", J::str(e.as_str())),
        ]),
    };
    J::obj(vec![
        ("path", J::str(r.cesta.as_str())),
        ("size", J::cele(r.velkost)),
        ("sha256", J::str(r.sha256.as_str())),
        ("motw", motw),
        ("signature", podpis_j),
        ("github", J::obj(gh)),
        (
            "verdict",
            J::obj(vec![("code", J::cele(kod as u64)), ("status", J::str(stav)), ("message", J::str(veta)), ("warning", J::opt_str(varovanie))]),
        ),
    ])
}

pub fn json_text(r: &Rozbor) -> String {
    json::zapis_pekne(&json(r))
}

/// Tie isté údaje vetami po slovensky (poradie: verdikt, súbor, vydanie, podpis, pôvod).
/// Riadiace znaky a znaky smeru písma z cudzích textov (meno súboru, odpoveď GitHubu, vydavateľ) sú vypísané
/// ako \u{202e}, aby v termináli nevložili falošný riadok ani neobrátili meno súboru.
pub fn vety(r: &Rozbor) -> Vec<String> {
    vety_surove(r).iter().map(|s| json::cisty_text(s)).collect()
}

fn vety_surove(r: &Rozbor) -> Vec<String> {
    let (kod, _, veta) = github::verdikt(&r.github);
    let mut o = Vec::new();
    o.push(match kod {
        0 => tr!("Originál vydania.", "Original release file.").to_string(),
        1 => tr!("Nesedí s vydaním, nespúšťaj.", "Does not match the release, do not run it.").to_string(),
        _ => match r.varovanie() {
            // varovanie podpisu patrí do prvého riadku, inak by ho prekryl sivý verdikt
            Some(v) => format!("{} {v}", tr!("Nedá sa porovnať.", "Cannot be compared.")),
            None => tr!("Nedá sa porovnať.", "Cannot be compared.").to_string(),
        },
    });
    o.push(tr!("Súbor {} má {} a SHA-256 {}.", "File {} has {} and SHA-256 {}.", r.cesta, bajty(r.velkost), r.sha256));
    match kod {
        0 => {
            o.push(veta);
            if let (Some(a), Some(d)) = (&r.github.asset, &r.github.digest) {
                o.push(tr!("GitHub pri súbore vydania {a} uvádza odtlačok {d}.", "GitHub lists the digest {d} for the asset {a}.",));
            }
        }
        _ => {
            if let Some(d) = &r.github.dovod {
                o.push(d.clone());
            }
        }
    }
    if let Some(p) = &r.github.poznamka {
        o.push(p.clone());
    }
    // pri sivej a červenej je veta o cache už v dôvode
    if let (0, Some(c)) = (kod, &r.github.cache_veta) {
        o.push(c.clone());
    }
    match &r.podpis {
        Ok(p) => o.push(p.veta.clone()),
        Err(e) => o.push(e.clone()),
    }
    let z_volieb = r.vydanie.zdroj == Zdroj::Volby;
    let volby = if r.vydanie.tag_z_volby {
        tr!("repozitár a značka sú z volieb --repo a --tag", "the repository and tag come from the options --repo and --tag")
    } else {
        tr!("repozitár je z voľby --repo", "the repository comes from the option --repo")
    };
    match &r.motw {
        None if z_volieb => o.push(tr!("Súbor nemá Mark of the Web, {volby}.", "The file has no Mark of the Web, {volby}.",)),
        None => o.push(tr!("Súbor nemá Mark of the Web, prehliadač nezapísal, odkiaľ prišiel.", "The file has no Mark of the Web, the browser did not record where it came from.").to_string()),
        Some(m) => {
            match (m.povod_zony(), m.host_url_verejna()) {
                (Some(z), Some(h)) => o.push(tr!("Prišiel {z} z adresy {h}.", "It came {z} from the address {h}.",)),
                (Some(z), None) => o.push(tr!("Prišiel {z}, adresu prehliadač nezapísal.", "It came {z}, the browser did not record the address.",)),
                (None, Some(h)) => o.push(tr!("Prišiel z adresy {h}, zónu prehliadač nezapísal.", "It came from the address {h}, the browser did not record the zone.",)),
                (None, None) => o.push(
                    tr!("Súbor má Mark of the Web, ale prehliadač doň nezapísal zónu ani adresu.", "The file has a Mark of the Web, but the browser recorded neither the zone nor the address.").to_string(),
                ),
            }
            if let Some(rf) = m.referrer_url_verejna() {
                o.push(tr!("Odkaz naň viedol zo stránky {rf}.", "The link to it came from the page {rf}.",));
            }
            match r.vydanie.zdroj {
                Zdroj::Volby => o.push(tr!("Voľby majú prednosť pred adresou, {volby}.", "The options take precedence over the address, {volby}.",)),
                Zdroj::RepoId => {
                    if let Some(id) = r.vydanie.repo_id {
                        o.push(tr!(
                            "Repozitár Whence dohľadal podľa čísla {id} z adresy úložiska GitHubu.",
                            "Whence found the repository by the number {id} from the GitHub storage address.",
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    o
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::adresa::{self, Volby};
    use crate::podpis::{Odvolanie, Stav};

    fn rozbor(zhoda: Option<bool>) -> Rozbor {
        let v = adresa::z_adries(None, None, "zmeneny-sample-notes.exe", &Volby { repo: Some("example-org/sample-notes"), tag: Some("v2.4.1"), asset: None });
        Rozbor {
            cesta: r"C:\Temp\whence-test\zmeneny-sample-notes.exe".into(),
            meno: "zmeneny-sample-notes.exe".into(),
            velkost: 7_296_664,
            sha256: "a064e1d377c4cacb6931067e16cd8c2b28322713ce81b121bd00d4c82903cdf1".into(),
            motw: None,
            vydanie: v,
            podpis: Ok(Podpis {
                stav: Stav::Neplatny,
                vydavatel: None,
                odvolanie: Odvolanie::Neoverene,
                novy_vydavatel: None,
                hresult: podpis::TRUST_E_BAD_DIGEST,
                veta: "Podpis je neplatný, súbor sa po podpísaní zmenil. Odvolanie certifikátu neoverené.".into(),
            }),
            github: Porovnanie {
                repo: Some("example-org/sample-notes".into()),
                tag: Some("v2.4.1".into()),
                asset: Some("SampleNotes-Setup-x64.exe".into()),
                digest: Some(format!("sha256:{}", "a".repeat(64))),
                zhoda,
                dovod: if zhoda == Some(true) { None } else { Some("Dôvod.".into()) },
                ..Default::default()
            },
        }
    }

    #[test]
    fn kody_navratu() {
        assert_eq!(rozbor(Some(true)).kod(), 0);
        assert_eq!(rozbor(Some(false)).kod(), 1);
        assert_eq!(rozbor(None).kod(), 2);
    }

    #[test]
    fn json_podla_navrhu() {
        let t = json_text(&rozbor(Some(false)));
        let j = json::parsuj(&t).unwrap();
        for k in ["path", "size", "sha256", "motw", "signature", "github", "verdict"] {
            assert!(matches!(j, J::Obj(ref v) if v.iter().any(|(a, _)| a == k)), "{k}");
        }
        assert_eq!(j.get("motw"), &J::Null);
        assert_eq!(j.get("github").get("match"), &J::Bool(false));
        assert_eq!(j.get("github").get("source").s(), Some("options"));
        assert_eq!(j.get("signature").get("revocation").s(), Some("not_checked"));
        assert_eq!(j.get("verdict").get("code").u(), Some(1));
        assert_eq!(j.get("verdict").get("status").s(), Some("mismatch"));
        let j = json::parsuj(&json_text(&rozbor(Some(true)))).unwrap();
        assert_eq!(j.get("github").get("reason"), &J::Null);
        assert_eq!(j.get("verdict").get("status").s(), Some("original"));
    }

    #[test]
    fn vety_podla_verdiktu() {
        let v = vety(&rozbor(Some(false)));
        assert_eq!(v[0], "Nesedí s vydaním, nespúšťaj.");
        // celá cesta, nielen meno (tie isté údaje ako JSON)
        assert_eq!(v[1], "Súbor C:\\Temp\\whence-test\\zmeneny-sample-notes.exe má 7\u{a0}296\u{a0}664 bajtov a SHA-256 a064e1d377c4cacb6931067e16cd8c2b28322713ce81b121bd00d4c82903cdf1.");
        assert_eq!(v[3], "Podpis je neplatný, súbor sa po podpísaní zmenil. Odvolanie certifikátu neoverené.");
        assert_eq!(v[4], "Súbor nemá Mark of the Web, repozitár a značka sú z volieb --repo a --tag.");
        let v = vety(&rozbor(Some(true)));
        assert_eq!(v[0], "Originál vydania.");
        assert!(v[2].ends_with("To ešte neznamená, že je program bezpečný."));
        // pri zhode aj digest z GitHubu
        assert_eq!(v[3], format!("GitHub pri súbore vydania SampleNotes-Setup-x64.exe uvádza odtlačok sha256:{}.", "a".repeat(64)));
        // prázdna hodnota --tag nie je značka z volieb (veta nesmie tvrdiť, že je)
        let mut r = rozbor(None);
        r.vydanie = adresa::z_adries(None, None, "x.exe", &Volby { repo: Some("example-org/sample-notes"), tag: Some(""), asset: None });
        assert!(vety(&r).contains(&"Súbor nemá Mark of the Web, repozitár je z voľby --repo.".to_string()));
        // chyba podpisu má dôvod vo vete aj v JSON
        r.podpis = Err("Podpis sa nepodarilo overiť, súbor má zamknutý iný program.".into());
        assert!(vety(&r).contains(&"Podpis sa nepodarilo overiť, súbor má zamknutý iný program.".to_string()));
        let j = json::parsuj(&json_text(&r)).unwrap();
        assert_eq!(j.get("signature").get("status").s(), Some("error"));
        assert_eq!(j.get("signature").get("revocation").s(), Some("not_checked"));
        // „bezpečný“ len v povinnej vete, nikde inde a bez pomlčiek
        for z in [Some(true), Some(false), None] {
            let r = rozbor(z);
            let spolu = format!("{}\n{}", vety(&r).join("\n"), json_text(&r));
            let bez_povinnej = spolu.replace("To ešte neznamená, že je program bezpečný.", "");
            assert!(!bez_povinnej.contains("bezpečn"));
            assert!(!spolu.contains('\u{2014}') && !spolu.contains('\u{2013}'));
        }
        // Mark of the Web bez zóny a bez adresy (prázdny prúd): bez „zo zóny neznáma zóna“
        let mut r = rozbor(None);
        r.motw = Some(Motw::default());
        r.vydanie = adresa::z_adries(None, None, "x.exe", &Volby::default());
        let v = vety(&r);
        assert!(v.contains(&"Súbor má Mark of the Web, ale prehliadač doň nezapísal zónu ani adresu.".to_string()), "{v:?}");
        assert!(!v.join(" ").contains("neznáma"));
        r.motw = Some(Motw { zona: None, host_url: Some("https://priklad.sk/a.exe".into()), referrer_url: None });
        assert!(vety(&r).contains(&"Prišiel z adresy https://priklad.sk/a.exe, zónu prehliadač nezapísal.".to_string()));
        r.motw = Some(Motw { zona: Some(3), host_url: Some("https://priklad.sk/a.exe".into()), referrer_url: None });
        assert!(vety(&r).contains(&"Prišiel z internetu (zóna 3) z adresy https://priklad.sk/a.exe.".to_string()), "{:?}", vety(&r));
        r.motw = Some(Motw { zona: Some(3), host_url: None, referrer_url: None });
        assert!(vety(&r).contains(&"Prišiel z internetu (zóna 3), adresu prehliadač nezapísal.".to_string()));
        assert!(!vety(&r).join(" ").contains("zo zóny"));
        // riadiace znaky z cudzích textov nevložia v termináli falošný riadok ani neobrátia meno
        let mut r = rozbor(None);
        r.cesta = "C:\\Temp\\faktura\u{202e}exe.pdf".into();
        r.github.dovod = Some("Asset a\r\nOriginál vydania.\u{1b}[2K".into());
        let v = vety(&r);
        assert!(v.iter().all(|s| !s.chars().any(json::je_riadiaci)), "{v:?}");
        assert!(v[1].contains("faktura\\u{202e}exe.pdf"), "{}", v[1]);
        assert!(v.contains(&"Asset a\\u{d}\\u{a}Originál vydania.\\u{1b}[2K".to_string()), "{v:?}");
        assert_eq!(v.iter().filter(|s| s.starts_with("Originál vydania.")).count(), 0);
        // v JSON je znak smeru escapovaný a po načítaní ostane presne
        let t = json_text(&r);
        assert!(!t.contains('\u{202e}'));
        assert_eq!(json::parsuj(&t).unwrap().get("path").s(), Some("C:\\Temp\\faktura\u{202e}exe.pdf"));
        // github.zdroj nesie skutočný zdroj repa, keď ho porovnanie prepne
        let mut r = rozbor(Some(true));
        r.github.zdroj = Some(Zdroj::RepoId);
        assert_eq!(json::parsuj(&json_text(&r)).unwrap().get("github").get("source").s(), Some("repo_id"));
        assert_eq!(bajty(1), "1 bajt");
        assert_eq!(bajty(3), "3 bajty");
        assert_eq!(bajty(0), "0 bajtov");
    }

    /// Pri kóde 2 a neplatnom podpise nesie verdikt varovanie (JSON aj prvý riadok viet),
    /// kód návratu ostáva 2. Pri kóde 1 a 0 je varovanie null.
    #[test]
    fn varovanie_pri_sivej_a_neplatnom_podpise() {
        let r = rozbor(None);
        assert_eq!(r.kod(), 2);
        let varovanie = "Podpis je neplatný, súbor sa po podpísaní zmenil. Nespúšťaj ho a stiahni ho znova od autora.";
        let j = json::parsuj(&json_text(&r)).unwrap();
        assert_eq!(j.get("verdict").get("code").u(), Some(2));
        assert_eq!(j.get("verdict").get("status").s(), Some("cannot_compare"));
        assert_eq!(j.get("verdict").get("warning").s(), Some(varovanie));
        let veta = j.get("verdict").get("message").s().unwrap();
        assert!(veta.starts_with("Nedá sa porovnať.") && veta.ends_with(varovanie), "{veta}");
        let v = vety(&r);
        assert_eq!(v[0], format!("Nedá sa porovnať. {varovanie}"));
        // anglicky
        let en = crate::jazyk::s_jazykom(true, || json(&r));
        assert_eq!(
            en.get("verdict").get("warning").s(),
            Some("The signature is invalid, the file changed after it was signed. Do not run it and download it again from the author.")
        );
        // červená a zelená bez varovania, kľúč je null
        for z in [Some(false), Some(true)] {
            let j = json::parsuj(&json_text(&rozbor(z))).unwrap();
            assert_eq!(j.get("verdict").get("warning"), &J::Null);
        }
        // sivá s platným, nepodpísaným alebo neoveriteľným podpisom bez varovania
        let mut r = rozbor(None);
        if let Ok(p) = r.podpis.as_mut() {
            p.stav = Stav::Platny;
            p.hresult = 0;
        }
        assert_eq!(r.varovanie(), None);
        assert_eq!(vety(&r)[0], "Nedá sa porovnať.");
        r.podpis = Err("Podpis sa nepodarilo overiť.".into());
        assert_eq!(r.varovanie(), None);
        // odvolaný certifikát s --revocation
        let mut r = rozbor(None);
        r.podpis = Ok(Podpis { stav: Stav::Nedoveryhodny, vydavatel: None, odvolanie: Odvolanie::Odvolany, novy_vydavatel: None, hresult: podpis::CERT_E_REVOKED, veta: String::new() });
        assert!(r.varovanie().unwrap().starts_with("Certifikát vydavateľa bol odvolaný."));
    }

    /// Kľúče JSON a hodnoty stavov sú v oboch jazykoch rovnaké, mení sa len text viet.
    #[test]
    fn anglicky_vystup_ma_rovnake_kluce() {
        use crate::jazyk::s_jazykom;
        fn kluce(j: &J, cesta: &str, o: &mut Vec<String>) {
            if let J::Obj(v) = j {
                for (k, h) in v {
                    o.push(format!("{cesta}.{k}"));
                    kluce(h, &format!("{cesta}.{k}"), o);
                }
            }
        }
        for zhoda in [Some(true), Some(false), None] {
            let (sk, en) = (s_jazykom(false, || json(&rozbor(zhoda))), s_jazykom(true, || json(&rozbor(zhoda))));
            let (mut a, mut b) = (Vec::new(), Vec::new());
            kluce(&sk, "", &mut a);
            kluce(&en, "", &mut b);
            assert_eq!(a, b);
            assert_eq!(sk.get("verdict").get("code"), en.get("verdict").get("code"));
            assert_eq!(sk.get("verdict").get("status"), en.get("verdict").get("status"));
            // veta podpisu a dôvod sú v testovacích údajoch hotové slovenské texty, preto sa vynechajú
            let vety_en = s_jazykom(true, || vety(&rozbor(zhoda)))
                .into_iter()
                .filter(|x| !x.starts_with("Podpis je") && !x.contains("Dôvod."))
                .collect::<Vec<_>>()
                .join(" ");
            assert!(!vety_en.contains(|c: char| "áäčďéíĺľňóôŕšťúýž".contains(c)), "{vety_en}");
        }
        let v = s_jazykom(true, || vety(&rozbor(Some(true))));
        assert_eq!(v[0], "Original release file.");
        assert!(v[2].ends_with("That does not mean the program is safe."), "{v:?}");
        assert_eq!(s_jazykom(true, || bajty(1)), "1 byte");
    }
}

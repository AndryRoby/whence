// Porovnanie SHA-256 súboru s assets[].digest vydania na GitHube.
// Rozhodovanie je oddelené od siete: `over` dostane funkciu `siet`, ktorá pre cestu dotazu vráti odpoveď
// (v appke WinHTTP s cache, v testoch pripravené odpovede). Hash sa nikdy neposiela, porovnáva sa lokálne.
// Digest null, chýbajúci asset, 404, 403 pri limite, výpadok siete a zlý JSON dajú „nedá sa porovnať“, nikdy červenú.
use crate::adresa::{self, Druh, Vydanie, Zdroj};
use crate::json::{self, J};
use crate::klient::Odpoved;

/// Výsledok porovnania (do JSON ako objekt github).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Porovnanie {
    pub repo: Option<String>,
    pub tag: Option<String>,
    /// Asset, s ktorým sa porovnávalo (pri zhode s iným menom ten zhodný).
    pub asset: Option<String>,
    /// Digest assetu z API v tvare sha256:<64 hex>.
    pub digest: Option<String>,
    /// true zhoda, false nesedí, None nedá sa porovnať.
    pub zhoda: Option<bool>,
    /// Prečo sa nedá porovnať alebo prečo nesedí (veta); pri zhode None.
    pub dovod: Option<String>,
    /// Pri zhode s assetom iného mena: skutočné meno súboru na disku.
    pub ine_meno: Option<String>,
    /// Doplňujúca veta: súbor je z iného repa, než je stránka odkazu.
    pub poznamka: Option<String>,
    /// Veta, že odpoveď GitHubu je z cache namiesto zlyhaného dotazu (pri sivej a červenej aj v `dovod`).
    pub cache_veta: Option<String>,
    /// Aspoň jedna odpoveď GitHubu bola z cache (bez nového dotazu alebo namiesto zlyhaného).
    pub z_cache: bool,
    /// Skutočný zdroj repa, keď sa líši od odvodeného z adresy (repo zo stránky odkazu nahradené repom
    /// podľa čísla úložiska); do JSON ako github.zdroj.
    pub zdroj: Option<Zdroj>,
    /// Vydanie má asset rovnakého mena, ale GitHub preň digest nezverejnil (staršie vydania); karta to povie
    /// krátko „nemá zverejnený odtlačok“.
    pub bez_digestu: bool,
}

/// Vek záznamu ako „spred chvíľou“, „spred 5 minút“, „spred 2 hodín“.
pub fn spred(vek_s: u64) -> String {
    let m = vek_s / 60;
    let h = m / 60;
    match (h, m) {
        (_, 0) => tr!("spred chvíľou", "from a moment ago").into(),
        (0, 1) => tr!("spred 1 minúty", "from 1 minute ago").into(),
        (0, m) => tr!("spred {m} minút", "from {m} minutes ago",),
        (1, _) => tr!("spred 1 hodiny", "from 1 hour ago").into(),
        (h, _) if h < 48 => tr!("spred {h} hodín", "from {h} hours ago",),
        (h, _) => tr!("spred {} dní", "from {} days ago", h / 24),
    }
}

/// Repo vlastník/repo z html_url vydania (https://github.com/<v>/<r>/releases/tag/<t>), tak ako ho píše GitHub.
fn repo_z_html(rel: &J) -> Option<String> {
    let u = rel.get("html_url").s()?;
    let z = u.strip_prefix("https://github.com/")?;
    let mut s = z.split('/');
    adresa::platne_repo(&format!("{}/{}", s.next()?, s.next()?))
}

/// Meno súboru na disku do vety, keď sa líši od zhodného assetu.
fn ine_meno(zhodny: Option<&str>, disk: &str) -> Option<String> {
    (!disk.is_empty() && zhodny != Some(disk)).then(|| disk.to_string())
}

/// Počet vydaní v jednej strane zoznamu (záloha bez značky); viac strán sa kvôli limitu nečíta.
pub const NA_STRANU: u32 = 30;

/// Platný digest: sha256: a 64 hex znakov; vráti 64 malých hex znakov.
pub fn hex_z_digestu(d: &str) -> Option<String> {
    let h = d.strip_prefix("sha256:")?;
    (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| h.to_ascii_lowercase())
}

/// Skrátený digest do viet: sha256:567865a7…cb4ada.
pub fn kratky_digest(d: &str) -> String {
    match hex_z_digestu(d) {
        Some(h) => format!("sha256:{}\u{2026}{}", &h[..8], &h[58..]),
        None => d.to_string(),
    }
}

/// Meno bez prípony duplicity, ktorú pridá prehliadač: „setup (1).exe“ na „setup.exe“.
pub fn bez_duplicity(meno: &str) -> Option<String> {
    let (zaklad, pripona) = match meno.rfind('.') {
        Some(i) if i > 0 => (&meno[..i], &meno[i..]),
        _ => (meno, ""),
    };
    let z = zaklad.strip_suffix(')')?;
    let i = z.rfind(" (")?;
    let cislo = &z[i + 2..];
    (!cislo.is_empty() && cislo.len() <= 4 && cislo.bytes().all(|b| b.is_ascii_digit())).then(|| format!("{}{}", &z[..i], pripona))
}

/// Chybový stav HTTP ako veta; None pri 200 s použiteľným telom.
pub fn chyba_odpovede(o: &Odpoved, co: &str) -> Option<String> {
    let telo = String::from_utf8_lossy(&o.telo);
    match o.kod {
        200 if o.orezane => Some(tr!("Odpoveď GitHubu je väčšia ako 5 MB, Whence ju nečíta.", "The GitHub response is larger than 5 MB, Whence does not read it.").into()),
        200 => None,
        0 => Some(tr!("GitHub sa nepodarilo zastihnúť do 15 sekúnd, sieť je nedostupná alebo vypršal čas.", "GitHub could not be reached within 15 seconds, the network is down or the time ran out.").into()),
        404 => Some(tr!("{co} na GitHube neexistuje alebo nie je verejné (kód 404).", "{co} does not exist on GitHub or is not public (code 404).",)),
        403 | 429 if o.zostava == Some(0) || telo.to_ascii_lowercase().contains("rate limit") => Some(
            tr!(
                "GitHub dočasne odmieta dotazy bez prihlásenia, limit 60 dotazov za hodinu je vyčerpaný. Skús to o hodinu.",
                "GitHub is refusing requests without sign in for now, the limit of 60 requests per hour is used up. Try again in an hour."
            )
            .into(),
        ),
        403 => Some(tr!("GitHub dotaz odmietol (kód 403).", "GitHub refused the request (code 403).").into()),
        500..=599 => Some(tr!("GitHub má výpadok (kód {}).", "GitHub has an outage (code {}).", o.kod)),
        k => Some(tr!("GitHub vrátil nečakaný kód {k}.", "GitHub returned an unexpected code {k}.",)),
    }
}

/// Telo 200 ako JSON; zlý JSON dá vetu.
fn json_z(o: &Odpoved) -> Result<J, String> {
    std::str::from_utf8(&o.telo)
        .ok()
        .and_then(json::parsuj)
        .ok_or_else(|| tr!("Odpoveď GitHubu sa nedá prečítať ako JSON.", "The GitHub response cannot be read as JSON.").to_string())
}

fn neda(p: &mut Porovnanie, dovod: impl Into<String>) {
    p.zhoda = None;
    p.dovod = Some(dovod.into());
}

/// Porovnanie s jedným vydaním (objekt z /releases/tags/<t> alebo /releases/latest).
/// `asset_pevny`: asset určila voľba --asset, porovnáva sa len s ním. `disk`: skutočné meno súboru na disku.
pub fn porovnaj_vydanie(rel: &J, sha: &str, repo: &str, asset: Option<&str>, asset_pevny: bool, disk: &str) -> Porovnanie {
    let mut p = Porovnanie { repo: Some(repo.to_string()), asset: asset.map(String::from), ..Default::default() };
    if !matches!(rel, J::Obj(_)) {
        neda(&mut p, tr!("Odpoveď GitHubu nie je vydanie.", "The GitHub response is not a release."));
        return p;
    }
    p.tag = rel.get("tag_name").s().map(String::from);
    // meno repa tak, ako ho píše GitHub (nie ako ho napísal používateľ vo --repo)
    let repo = repo_z_html(rel).unwrap_or_else(|| repo.to_string());
    p.repo = Some(repo.clone());
    let meno_vydania = format!("{repo} {}", p.tag.as_deref().unwrap_or(""));
    let meno_vydania = meno_vydania.trim_end();
    let J::Arr(assety) = rel.get("assets") else {
        neda(&mut p, tr!("Odpoveď GitHubu nemá zoznam súborov vydania.", "The GitHub response has no list of release files."));
        return p;
    };
    let sha = sha.to_ascii_lowercase();
    let meno_a = |a: &J| a.get("name").s().map(String::from);
    let digest_a = |a: &J| a.get("digest").s().map(String::from);
    let s_menom = |m: &str| assety.iter().find(|a| a.get("name").s() == Some(m));

    // a) asset rovnakého mena so zhodným digestom
    if let Some(m) = asset {
        if let Some(a) = s_menom(m) {
            if let Some(d) = digest_a(a) {
                if hex_z_digestu(&d).as_deref() == Some(sha.as_str()) {
                    p.ine_meno = ine_meno(Some(m), disk);
                    p.digest = Some(d);
                    p.zhoda = Some(true);
                    return p;
                }
            }
        }
    }
    // b) bez --asset: zhoda s ktorýmkoľvek assetom vydania (Firefox pri duplicite pridá „ (1)“)
    if !asset_pevny {
        for a in assety {
            if let Some(d) = digest_a(a) {
                if hex_z_digestu(&d).as_deref() == Some(sha.as_str()) {
                    p.ine_meno = ine_meno(a.get("name").s(), disk);
                    p.asset = meno_a(a);
                    p.digest = Some(d);
                    p.zhoda = Some(true);
                    return p;
                }
            }
        }
    }
    // c) asset rovnakého mena (pri mene zo súboru aj bez „ (1)“) s iným digestom alebo bez digestu
    let rovnaky = asset.and_then(|m| {
        s_menom(m).or_else(|| if asset_pevny { None } else { bez_duplicity(m).and_then(|b| s_menom(&b)) })
    });
    if let Some(a) = rovnaky {
        p.asset = meno_a(a);
        let am = p.asset.clone().unwrap_or_default();
        match digest_a(a) {
            Some(d) if hex_z_digestu(&d).is_some() => {
                p.dovod = Some(tr!(
                    "Vydanie {} nemá súbor s týmto SHA-256. Súbor vydania s rovnakým menom {} má odtlačok {}.",
                    "Release {} has no file with this SHA-256. The release file with the same name, {}, has the digest {}.",
                    meno_vydania,
                    am,
                    kratky_digest(&d)
                ));
                p.digest = Some(d);
                p.zhoda = Some(false);
            }
            Some(d) => neda(
                &mut p,
                tr!("GitHub pri súbore vydania {} uvádza odtlačok v neznámom tvare ({}).", "GitHub lists a digest in an unknown form for the asset {} ({}).", am, d.chars().take(20).collect::<String>()),
            ),
            None => {
                neda(
                    &mut p,
                    tr!(
                        "Vydanie {meno_vydania} nemá pri súbore vydania {am} odtlačok SHA-256, GitHub ho pri starších vydaniach nezverejňuje.",
                        "Release {meno_vydania} has no SHA-256 digest for the asset {am}, GitHub does not publish it for older releases.",
                    ),
                );
                p.bez_digestu = true;
            }
        }
        return p;
    }
    // d) asset chýba
    let s_digestom = assety.iter().filter(|a| a.get("digest").s().and_then(hex_z_digestu).is_some()).count();
    let m = asset.unwrap_or(tr!("bez mena", "without a name"));
    if asset_pevny {
        neda(&mut p, tr!("Vydanie {meno_vydania} nemá súbor s menom {m}.", "Release {meno_vydania} has no asset named {m}.",));
    } else if s_digestom == 0 {
        neda(
            &mut p,
            tr!(
                "Vydanie {meno_vydania} nemá súbor s menom {m} a pri žiadnom súbore vydania neuvádza odtlačok SHA-256.",
                "Release {meno_vydania} has no asset named {m} and lists no SHA-256 digest for any asset.",
            ),
        );
    } else if s_digestom == 1 {
        neda(
            &mut p,
            tr!(
                "Vydanie {meno_vydania} nemá súbor s menom {m} a tento súbor sa nezhoduje ani s jediným súborom vydania, ktorý má zverejnený odtlačok.",
                "Release {meno_vydania} has no asset named {m} and the file does not match its only asset with a published digest.",
            ),
        );
    } else {
        neda(
            &mut p,
            tr!(
                "Vydanie {meno_vydania} nemá súbor s menom {m} a tento súbor sa nezhoduje so žiadnym z {s_digestom} súborov vydania so zverejneným odtlačkom.",
                "Release {meno_vydania} has no asset named {m} and the file matches none of its {s_digestom} assets with a published digest.",
            ),
        );
    }
    p
}

/// Záloha bez značky: zoznam vydaní (najviac jedna strana), hľadá sa asset so zhodným digestom.
/// Nezhoda tu nikdy nie je červená, lebo sa nevie, s ktorým vydaním súbor porovnať.
/// `najnovsie`: adresa bola releases/latest/download (najnovšie vydanie sa odvtedy mohlo zmeniť).
pub fn hladaj_v_zozname(rels: &J, sha: &str, repo: &str, asset: Option<&str>, disk: &str, najnovsie: bool) -> Porovnanie {
    let mut p = Porovnanie { repo: Some(repo.to_string()), asset: asset.map(String::from), ..Default::default() };
    let J::Arr(zoznam) = rels else {
        neda(&mut p, tr!("Odpoveď GitHubu nie je zoznam vydaní.", "The GitHub response is not a list of releases."));
        return p;
    };
    let repo = zoznam.iter().find_map(repo_z_html).unwrap_or_else(|| repo.to_string());
    p.repo = Some(repo.clone());
    let sha = sha.to_ascii_lowercase();
    let mut s_digestom = 0;
    for rel in zoznam {
        for a in rel.get("assets").arr() {
            let Some(d) = a.get("digest").s() else { continue };
            let Some(h) = hex_z_digestu(d) else { continue };
            s_digestom += 1;
            if h == sha {
                p.ine_meno = ine_meno(a.get("name").s(), disk);
                p.tag = rel.get("tag_name").s().map(String::from);
                p.asset = a.get("name").s().map(String::from);
                p.digest = Some(d.to_string());
                p.zhoda = Some(true);
                return p;
            }
        }
    }
    let n = zoznam.len();
    if n == 0 {
        neda(&mut p, tr!("Repozitár {repo} nemá na GitHube žiadne vydanie.", "Repository {repo} has no release on GitHub.",));
        return p;
    }
    let uvod = if najnovsie {
        tr!("Adresa ukazuje na najnovšie vydanie, ktoré sa odvtedy mohlo zmeniť,", "The address points to the latest release, which may have changed since,")
    } else {
        tr!("Značka vydania nie je známa", "The release tag is not known")
    };
    let (v_vydaniach, vydani) = if n == 1 {
        (tr!("v jedinom vydaní", "in the only release").to_string(), tr!("jediného vydania", "of the only release").to_string())
    } else {
        (tr!("v posledných {n} vydaniach", "in the last {n} releases",), tr!("posledných {n} vydaní", "of the last {n} releases",))
    };
    if s_digestom == 0 {
        neda(&mut p, tr!("{uvod} a {v_vydaniach} {repo} GitHub neuvádza odtlačok SHA-256. Zadaj --tag.", "{uvod} and GitHub lists no SHA-256 digest {v_vydaniach} of {repo}. Use --tag.",));
    } else {
        neda(&mut p, tr!("{uvod} a súbor sa nezhoduje so žiadnym súborom {vydani} {repo}. Zadaj --tag.", "{uvod} and the file matches no asset {vydani} of {repo}. Use --tag.",));
    }
    p
}

/// Meno repa podľa čísla (/repositories/<id>), tak ako ho píše GitHub; chyba ako veta.
fn meno_repa_z_id(id: u64, siet: &mut dyn FnMut(&str) -> Odpoved) -> Result<String, String> {
    let o = siet(&format!("/repositories/{id}"));
    if let Some(e) = chyba_odpovede(&o, &tr!("Repozitár číslo {id}", "Repository number {id}",)) {
        return Err(e);
    }
    let j = json_z(&o)?;
    j.get("full_name")
        .s()
        .and_then(adresa::platne_repo)
        .ok_or_else(|| tr!("GitHub pri repozitári číslo {id} neuviedol jeho meno.", "GitHub did not give the name of repository number {id}.",))
}

/// Celé overenie podľa vydania odvodeného z adresy a volieb.
/// `asset_pevny` je true pri voľbe --asset. `siet` dostane cestu dotazu na api.github.com.
/// Keď niektorá odpoveď nahradila zlyhaný dotaz uloženou odpoveďou z cache, výsledok to povie v `cache_veta`
/// (a pri sivej či červenej aj v `dovod`).
pub fn over(v: &Vydanie, sha: &str, asset_pevny: bool, siet: &mut dyn FnMut(&str) -> Odpoved) -> Porovnanie {
    let mut z_cache = false;
    let mut nahradna: Option<u64> = None;
    let mut p = {
        let mut dotaz = |c: &str| {
            let o = siet(c);
            z_cache |= o.z_cache.is_some();
            if o.nahradna {
                nahradna = Some(nahradna.unwrap_or(0).max(o.z_cache.unwrap_or(0)));
            }
            o
        };
        over_vnutro(v, sha, asset_pevny, &mut dotaz)
    };
    p.z_cache = z_cache;
    if let Some(vek) = nahradna {
        // Zlyhanie zatvára: pri limite, výpadku a 5xx je verdikt vždy
        // „nedá sa porovnať“, aj keď uložená odpoveď z cache by dala zelenú alebo červenú.
        let pozn = tr!(
            "Údaje o vydaní sú z cache {}, GitHub teraz neodpovedá (vyčerpaný limit dotazov alebo výpadok).",
            "The release data is from the cache {}, GitHub is not answering now (request limit used up or an outage).",
            spred(vek)
        );
        let potvrdit = tr!("Bez živej odpovede GitHubu sa výsledok nedá potvrdiť.", "Without a live answer from GitHub the result cannot be confirmed.");
        let vydanie = format!("{} {}", p.repo.as_deref().unwrap_or(""), p.tag.as_deref().unwrap_or("")).trim().to_string();
        let dovod = match (p.zhoda, p.dovod.take()) {
            (Some(true), _) => tr!(
                "Podľa uložených údajov sa súbor zhoduje so súborom {} vydania {}. {} {}",
                "According to the stored data the file matches the asset {} of release {}. {} {}",
                p.asset.as_deref().unwrap_or(tr!("bez mena", "without a name")),
                vydanie,
                pozn,
                potvrdit
            ),
            (Some(false), Some(d)) => tr!("Podľa uložených údajov: {d} {pozn} {potvrdit}", "According to the stored data: {d} {pozn} {potvrdit}",),
            (Some(false), None) => tr!(
                "Podľa uložených údajov súbor s vydaním {vydanie} nesedí. {pozn} {potvrdit}",
                "According to the stored data the file does not match release {vydanie}. {pozn} {potvrdit}",
            ),
            (None, Some(d)) => format!("{d} {pozn}"),
            (None, None) => pozn.clone(),
        };
        p.zhoda = None;
        p.dovod = Some(dovod);
        p.cache_veta = Some(pozn);
    }
    p
}

fn over_vnutro(v: &Vydanie, sha: &str, asset_pevny: bool, siet: &mut dyn FnMut(&str) -> Odpoved) -> Porovnanie {
    let disk = v.meno_suboru.as_str();
    let mut p = Porovnanie { repo: v.repo.clone(), tag: v.tag.clone(), asset: v.asset.clone(), ..Default::default() };
    match v.druh {
        Druh::Zdrojaky => {
            neda(
                &mut p,
                tr!(
                    "Zip zdrojákov z codeload.github.com nie je súbor vydania, GitHub preň odtlačok nezverejňuje.",
                    "A source zip from codeload.github.com is not a release file, GitHub publishes no digest for it."
                ),
            );
            return p;
        }
        Druh::Cudzia if v.repo.is_none() => {
            neda(&mut p, tr!("Súbor neprišiel z vydania na GitHube. Porovnať sa dá s voľbami --repo a --tag.", "The file did not come from a GitHub release. It can be compared with the options --repo and --tag."));
            return p;
        }
        Druh::Ziadna | Druh::Cudzia if v.repo.is_none() => {
            neda(&mut p, tr!("Súbor nemá Mark of the Web s adresou GitHubu a nebola zadaná voľba --repo.", "The file has no Mark of the Web with a GitHub address and the option --repo was not given."));
            return p;
        }
        _ => {}
    }
    let mut tag = v.tag.clone();
    let mut najnovsie = v.najnovsie;
    let mut tag_z_referrera = v.tag_z_referrera;
    let mut zdroj: Option<Zdroj> = None;
    let mut poznamka: Option<String> = None;
    // repo zo stránky odkazu (ReferrerUrl) sa nepotvrdilo číslom repa z adresy úložiska: nezhoda nie je červená
    let mut neovereny_referrer: Option<String> = None;
    let repo = match (&v.repo, v.repo_id) {
        // Stránka vydania repa A môže odkazovať na asset repa B (fork, zrkadlo). Úložisko nesie číslo repa B,
        // preto sa repo z ReferrerUrl overí podľa čísla (odpoveď je v cache, zvyčajne bez dotazu).
        (Some(r), Some(id)) if v.zdroj == Zdroj::ReferrerUrl => match meno_repa_z_id(id, siet) {
            Ok(skutocne) if skutocne.eq_ignore_ascii_case(r) => skutocne,
            Ok(skutocne) => {
                poznamka = Some(tr!(
                    "Odkaz viedol zo stránky repozitára {r}, ale súbor je z úložiska repozitára {skutocne} (číslo {id}), preto sa porovnáva s ním.",
                    "The link came from the page of repository {r}, but the file is from the storage of repository {skutocne} (number {id}), so it is compared with that one.",
                ));
                if !v.tag_z_volby {
                    tag = None;
                    najnovsie = false;
                    tag_z_referrera = false;
                }
                zdroj = Some(Zdroj::RepoId);
                skutocne
            }
            Err(e) => {
                neovereny_referrer = Some(tr!(
                    "Repozitár {r} je zo stránky odkazu a nedá sa overiť, že súbor pochádza z neho (adresa úložiska patrí repozitáru číslo {id}). {e}",
                    "Repository {r} comes from the linking page and it cannot be confirmed that the file comes from it (the storage address belongs to repository number {id}). {e}",
                ));
                r.clone()
            }
        },
        (Some(r), _) => r.clone(),
        (None, Some(id)) => match meno_repa_z_id(id, siet) {
            Ok(r) => r,
            Err(e) => {
                neda(&mut p, e);
                return p;
            }
        },
        (None, None) => {
            neda(&mut p, tr!("Z adresy sa nedá určiť repozitár. Zadaj --repo a --tag.", "The repository cannot be determined from the address. Use --repo and --tag."));
            return p;
        }
    };
    p.repo = Some(repo.clone());
    p.tag = tag.clone();
    p.poznamka = poznamka.clone();

    // releases/latest/download: dnešné najnovšie vydanie nemusí byť to, z ktorého bol súbor stiahnutý,
    // preto sa prehľadá zoznam vydaní (nezhoda je sivá, nikdy červená).
    let (cesta, co, zoznam) = if let Some(t) = &tag {
        (format!("/repos/{repo}/releases/tags/{}", adresa::zakoduj_segment(t)), tr!("Vydanie {repo} {t}", "Release {repo} {t}",), false)
    } else {
        (format!("/repos/{repo}/releases?per_page={NA_STRANU}"), tr!("Repozitár {repo}", "Repository {repo}",), true)
    };
    let o = siet(&cesta);
    if let Some(e) = chyba_odpovede(&o, &co) {
        neda(&mut p, e);
        return p;
    }
    let j = match json_z(&o) {
        Ok(j) => j,
        Err(e) => {
            neda(&mut p, e);
            return p;
        }
    };
    let mut vysledok = if zoznam {
        hladaj_v_zozname(&j, sha, &repo, v.asset.as_deref(), disk, najnovsie)
    } else {
        porovnaj_vydanie(&j, sha, &repo, v.asset.as_deref(), asset_pevny, disk)
    };
    if vysledok.tag.is_none() {
        vysledok.tag = tag.clone();
    }
    vysledok.poznamka = poznamka;
    vysledok.zdroj = zdroj;
    if let (Some(false), Some(d)) = (vysledok.zhoda, neovereny_referrer) {
        let povodny = vysledok.dovod.take().unwrap_or_default();
        neda(&mut vysledok, format!("{povodny} {d}").trim().to_string());
    }
    // Značka len zo stránky odkazu: stránka vydania A môže odkazovať na rovnomenný asset vydania B.
    // Nezhoda sa preto overí v zozname posledných vydaní; zhoda tam je zelená, zlyhaný dotaz sivý.
    if let (Some(false), true, Some(t)) = (vysledok.zhoda, tag_z_referrera, tag.as_deref()) {
        let povodny = vysledok.dovod.clone().unwrap_or_default();
        let o = siet(&format!("/repos/{repo}/releases?per_page={NA_STRANU}"));
        let zoznam = match chyba_odpovede(&o, &tr!("Repozitár {repo}", "Repository {repo}",)) {
            Some(e) => Err(e),
            None => json_z(&o),
        };
        match zoznam {
            Err(e) => neda(
                &mut vysledok,
                tr!(
                    "{povodny} Značka {t} je len zo stránky odkazu a v zozname vydaní sa to overiť nedá. {e}",
                    "{povodny} The tag {t} comes only from the linking page and it cannot be checked in the list of releases. {e}",
                ),
            ),
            Ok(j) => {
                let z = hladaj_v_zozname(&j, sha, &repo, v.asset.as_deref(), disk, false);
                if z.zhoda == Some(true) {
                    let iny_tag = z.tag.clone().unwrap_or_default();
                    let mut z = z;
                    let veta = tr!("Odkaz viedol zo stránky vydania {t}, ale súbor patrí k vydaniu {iny_tag}.", "The link came from the page of release {t}, but the file is an asset of release {iny_tag}.",);
                    z.poznamka = Some(match vysledok.poznamka.take() {
                        Some(p) => format!("{p} {veta}"),
                        None => veta,
                    });
                    z.zdroj = vysledok.zdroj;
                    vysledok = z;
                } else if j.arr().iter().any(|r| r.get("tag_name").s() == Some(t)) {
                    vysledok.dovod = Some(tr!("{povodny} Nesedí ani so žiadnym súborom posledných vydaní {repo}.", "{povodny} It matches no asset of the recent releases of {repo} either.",));
                } else {
                    // vydanie zo stránky nie je medzi poslednými (alebo odpoveď nie je zoznam): nevie sa,
                    // či súbor nie je asset staršieho vydania
                    neda(
                        &mut vysledok,
                        tr!(
                            "{povodny} Značka {t} je len zo stránky odkazu a súbor sa nezhoduje ani s poslednými vydaniami {repo}, staršie Whence neprehľadáva. Zadaj --tag.",
                            "{povodny} The tag {t} comes only from the linking page and the file matches none of the recent releases of {repo}, Whence does not search older ones. Use --tag.",
                        ),
                    );
                }
            }
        }
    }
    vysledok
}

/// Verdikt: (kód návratu, stav, veta).
pub fn verdikt(p: &Porovnanie) -> (i32, &'static str, String) {
    let vydanie = format!("{} {}", p.repo.as_deref().unwrap_or(""), p.tag.as_deref().unwrap_or("")).trim().to_string();
    match p.zhoda {
        Some(true) => {
            let ine = match (&p.ine_meno, &p.asset) {
                (Some(disk), Some(a)) => tr!(" Je to súbor vydania {a}, na disku sa volá {disk}.", " It is the asset {a}, the file on disk is named {disk}.",),
                _ => String::new(),
            };
            (
                0,
                "original",
                tr!(
                    "Súbor sa bajt po bajte zhoduje s vydaním {vydanie}.{ine} To ešte neznamená, že je program bezpečný.",
                    "The file matches release {vydanie} byte for byte.{ine} That does not mean the program is safe.",
                ),
            )
        }
        Some(false) => (1, "mismatch", tr!("Nesedí s vydaním, nespúšťaj.", "Does not match the release, do not run it.").to_string()),
        None => (2, "cannot_compare", tr!("Nedá sa porovnať. {}", "Cannot be compared. {}", p.dovod.as_deref().unwrap_or(""))),
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::adresa::Volby;

    const SHA: &str = "567865a7772d17f9522809dbf3239319be04c153928c23d690823755a0cb4ada";
    const INY: &str = "a064e1d377c4cacb6931067e16cd8c2b28322713ce81b121bd00d4c82903cdf1";
    const ASSET: &str = "SampleNotes-Setup-x64.exe";

    fn vydanie_json(digest: Option<&str>, vypln: usize) -> String {
        let d = digest.map(|d| format!("\"sha256:{d}\"")).unwrap_or_else(|| "null".into());
        format!(
            r#"{{"tag_name":"v2.4.1","body":"{}","assets":[
              {{"name":"SampleNotes-Mac-Intel.zip","digest":"sha256:{INY}","size":1}},
              {{"name":"{ASSET}","digest":{d},"size":7296664}},
              {{"name":"SampleNotes-Portable-x64.zip","digest":"sha256:{}","size":2}}]}}"#,
            "x".repeat(vypln),
            "ab".repeat(32)
        )
    }

    fn ok(telo: String) -> Odpoved {
        Odpoved { kod: 200, etag: Some("\"e\"".into()), telo: telo.into_bytes(), ..Default::default() }
    }

    fn vyd(asset: Option<&str>) -> Vydanie {
        adresa::z_adries(None, None, asset.unwrap_or(ASSET), &Volby { repo: Some("example-org/sample-notes"), tag: Some("v2.4.1"), asset: None })
    }

    fn s_odpovedou(v: &Vydanie, sha: &str, pevny: bool, o: Odpoved) -> (Porovnanie, Vec<String>) {
        let mut cesty = Vec::new();
        let p = over(v, sha, pevny, &mut |c: &str| {
            cesty.push(c.to_string());
            o.clone()
        });
        (p, cesty)
    }

    #[test]
    fn zhoda() {
        let (p, cesty) = s_odpovedou(&vyd(None), SHA, false, ok(vydanie_json(Some(SHA), 0)));
        assert_eq!(cesty, vec!["/repos/example-org/sample-notes/releases/tags/v2.4.1"]);
        assert_eq!(p.zhoda, Some(true));
        assert_eq!(p.asset.as_deref(), Some(ASSET));
        assert_eq!(p.digest.as_deref(), Some(format!("sha256:{SHA}").as_str()));
        assert_eq!(p.dovod, None);
        let (kod, stav, veta) = verdikt(&p);
        assert_eq!((kod, stav), (0, "original"));
        assert_eq!(veta, "Súbor sa bajt po bajte zhoduje s vydaním example-org/sample-notes v2.4.1. To ešte neznamená, že je program bezpečný.");
        // veľké písmená v digeste nevadia
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, ok(vydanie_json(Some(&SHA.to_uppercase()), 0)));
        assert_eq!(p.zhoda, Some(true));
    }

    #[test]
    fn nezhoda() {
        let zmeneny = "1".repeat(64);
        let (p, _) = s_odpovedou(&vyd(None), &zmeneny, false, ok(vydanie_json(Some(SHA), 0)));
        assert_eq!(p.zhoda, Some(false));
        assert_eq!(p.asset.as_deref(), Some(ASSET));
        assert!(p.dovod.as_deref().unwrap().contains("Súbor vydania s rovnakým menom SampleNotes-Setup-x64.exe má odtlačok sha256:567865a7\u{2026}cb4ada."));
        assert_eq!(verdikt(&p).0, 1);
        assert_eq!(verdikt(&p).1, "mismatch");
    }

    #[test]
    fn digest_null_nie_je_cervena() {
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, ok(vydanie_json(None, 0)));
        assert_eq!(p.zhoda, None);
        assert!(p.dovod.as_deref().unwrap().contains("nemá pri súbore vydania SampleNotes-Setup-x64.exe odtlačok SHA-256"));
        assert_eq!(verdikt(&p).0, 2);
        // digest v neznámom tvare tiež nie je červená
        let zly = vydanie_json(Some(SHA), 0).replace(&format!("\"sha256:{SHA}\""), "\"md5:abc\"");
        let (p, _) = s_odpovedou(&vyd(None), "1".repeat(64).as_str(), false, ok(zly));
        assert_eq!(p.zhoda, None);
    }

    #[test]
    fn asset_chyba() {
        let (p, _) = s_odpovedou(&vyd(Some("iny-subor.exe")), &"1".repeat(64), false, ok(vydanie_json(Some(SHA), 0)));
        assert_eq!(p.zhoda, None);
        assert!(p.dovod.as_deref().unwrap().contains("nemá súbor s menom iny-subor.exe"), "{:?}", p.dovod);
        // s --asset sa s inými assetmi neporovnáva, ani keď by sedel hash
        let v = adresa::z_adries(None, None, "x.exe", &Volby { repo: Some("example-org/sample-notes"), tag: Some("v2.4.1"), asset: Some("chyba.exe") });
        let (p, _) = s_odpovedou(&v, SHA, true, ok(vydanie_json(Some(SHA), 0)));
        assert_eq!(p.zhoda, None);
        assert_eq!(verdikt(&p).0, 2);
    }

    #[test]
    fn duplicita_zhodna_s_inym_assetom() {
        let v = vyd(Some("SampleNotes-Setup-x64 (1).exe"));
        let (p, _) = s_odpovedou(&v, SHA, false, ok(vydanie_json(Some(SHA), 0)));
        assert_eq!(p.zhoda, Some(true));
        assert_eq!(p.asset.as_deref(), Some(ASSET));
        assert_eq!(p.ine_meno.as_deref(), Some("SampleNotes-Setup-x64 (1).exe"));
        let veta = verdikt(&p).2;
        assert!(veta.contains("Je to súbor vydania SampleNotes-Setup-x64.exe, na disku sa volá SampleNotes-Setup-x64 (1).exe."), "{veta}");
        assert!(veta.ends_with("To ešte neznamená, že je program bezpečný."));
        // duplicita so zmeneným obsahom: porovná sa s assetom bez „ (1)“ a nesedí
        let (p, _) = s_odpovedou(&v, &"1".repeat(64), false, ok(vydanie_json(Some(SHA), 0)));
        assert_eq!(p.zhoda, Some(false));
        assert_eq!(p.asset.as_deref(), Some(ASSET));
        // zhoda s úplne iným assetom (Mac zip) je tiež zelená s menom assetu
        let (p, _) = s_odpovedou(&vyd(None), INY, false, ok(vydanie_json(Some(SHA), 0)));
        assert_eq!(p.zhoda, Some(true));
        assert_eq!(p.asset.as_deref(), Some("SampleNotes-Mac-Intel.zip"));
    }

    #[test]
    fn http_404_403_vypadok() {
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, Odpoved { kod: 404, telo: br#"{"message":"Not Found"}"#.to_vec(), ..Default::default() });
        assert_eq!(p.zhoda, None);
        assert!(p.dovod.as_deref().unwrap().contains("Vydanie example-org/sample-notes v2.4.1 na GitHube neexistuje"));
        let limit = Odpoved { kod: 403, zostava: Some(0), telo: br#"{"message":"API rate limit exceeded for 1.2.3.4."}"#.to_vec(), ..Default::default() };
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, limit);
        assert_eq!(p.zhoda, None);
        assert!(p.dovod.as_deref().unwrap().contains("limit 60 dotazov za hodinu"));
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, Odpoved { kod: 429, telo: b"rate limit".to_vec(), ..Default::default() });
        assert!(p.dovod.as_deref().unwrap().contains("limit 60"));
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, Odpoved::default());
        assert_eq!(p.zhoda, None);
        assert!(p.dovod.as_deref().unwrap().contains("15 sekúnd"));
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, Odpoved { kod: 502, ..Default::default() });
        assert_eq!(verdikt(&p).0, 2);
    }

    #[test]
    fn zly_json_a_strop() {
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, ok("{\"tag_name\":\"v2.4.1\",\"assets\":[".into()));
        assert_eq!(p.zhoda, None);
        assert!(p.dovod.as_deref().unwrap().contains("nedá prečítať ako JSON"));
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, ok("<html>nie</html>".into()));
        assert_eq!(verdikt(&p).0, 2);
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, ok("[1,2]".into()));
        assert_eq!(p.zhoda, None);
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, ok("{\"tag_name\":\"v2.4.1\"}".into()));
        assert_eq!(p.zhoda, None);
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, Odpoved { kod: 200, orezane: true, ..Default::default() });
        assert!(p.dovod.as_deref().unwrap().contains("5 MB"));
    }

    #[test]
    fn odpoved_nad_2_kb() {
        // odpoveď GitHubu na jedno vydanie má bežne nad 12 kB, nízky strop by ju odrezal
        let telo = vydanie_json(Some(SHA), 20_000);
        assert!(telo.len() > 2048);
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, ok(telo));
        assert_eq!(p.zhoda, Some(true));
    }

    #[test]
    fn zaloha_cez_cislo_repa() {
        let host = "https://release-assets.githubusercontent.com/github-production-release-asset/123456789/6f1d0c2a-3b7e-4c55-9a40-1e2f8d7b9c31?sp=r&response-content-disposition=attachment%3B%20filename%3DSampleNotes-Setup-x64.exe";
        let v = adresa::z_adries(Some(host), None, ASSET, &Volby::default());
        assert_eq!(v.zdroj, Zdroj::RepoId);
        let zoznam = format!("[{},{}]", vydanie_json(None, 0).replace("v2.4.1", "v2.5.0"), vydanie_json(Some(SHA), 0));
        let mut cesty = Vec::new();
        let p = over(&v, SHA, false, &mut |c: &str| {
            cesty.push(c.to_string());
            if c == "/repositories/123456789" {
                ok(r#"{"id":123456789,"full_name":"example-org/sample-notes"}"#.into())
            } else {
                ok(zoznam.clone())
            }
        });
        assert_eq!(cesty, vec!["/repositories/123456789".to_string(), "/repos/example-org/sample-notes/releases?per_page=30".to_string()]);
        assert_eq!(p.zhoda, Some(true));
        assert_eq!(p.repo.as_deref(), Some("example-org/sample-notes"));
        assert_eq!(p.tag.as_deref(), Some("v2.4.1"));
        // v zozname nič nesedí: nedá sa porovnať, nie červená (značka nie je známa)
        let p = over(&v, &"1".repeat(64), false, &mut |c: &str| {
            if c.starts_with("/repositories/") { ok(r#"{"full_name":"example-org/sample-notes"}"#.into()) } else { ok(zoznam.clone()) }
        });
        assert_eq!(p.zhoda, None);
        // hash ani meno súboru nejdú do cesty dotazu
        assert!(cesty.iter().all(|c| !c.contains(SHA) && !c.contains(".exe")));
    }

    /// Sieť z tabuľky cesta → odpoveď; neznáma cesta je 404. Zapisuje poradie dotazov.
    fn tabulka<'a>(t: &'a [(&'a str, Odpoved)], cesty: &'a mut Vec<String>) -> impl FnMut(&str) -> Odpoved + 'a {
        move |c: &str| {
            cesty.push(c.to_string());
            t.iter().find(|(k, _)| *k == c).map(|(_, o)| o.clone()).unwrap_or(Odpoved { kod: 404, ..Default::default() })
        }
    }

    // Vymyslená presmerovaná adresa rovnakého tvaru (číslo repa aj UUID sú vymyslené).
    const HOST_UKAZKY: &str = "https://release-assets.githubusercontent.com/github-production-release-asset/123456789/6f1d0c2a-3b7e-4c55-9a40-1e2f8d7b9c31?sp=r&jwt=A.B.C&response-content-disposition=attachment%3B%20filename%3DSampleNotes-Setup-x64.exe";

    #[test]
    fn referrer_ineho_repa_sa_overi_cislom() {
        // stránka vydania forku odkazuje na asset pôvodného repa s rovnakým menom: porovnáva sa s repom podľa čísla
        let v = adresa::z_adries(Some(HOST_UKAZKY), Some("https://github.com/fork/sample-notes/releases/tag/v2.4.1"), ASSET, &Volby::default());
        assert_eq!((v.repo.as_deref(), v.repo_id), (Some("fork/sample-notes"), Some(123456789)));
        let fork = ok(vydanie_json(Some(&"7".repeat(64)), 0));
        let zoznam = ok(format!("[{}]", vydanie_json(Some(SHA), 0)));
        let t = [
            ("/repositories/123456789", ok(r#"{"full_name":"example-org/sample-notes"}"#.into())),
            ("/repos/fork/sample-notes/releases/tags/v2.4.1", fork.clone()),
            ("/repos/example-org/sample-notes/releases?per_page=30", zoznam),
        ];
        let mut cesty = Vec::new();
        let p = over(&v, SHA, false, &mut tabulka(&t, &mut cesty));
        assert_eq!(p.zhoda, Some(true), "{:?}", p.dovod);
        assert_eq!(p.repo.as_deref(), Some("example-org/sample-notes"));
        assert_eq!(p.zdroj, Some(Zdroj::RepoId), "github.zdroj musí niesť skutočný zdroj repa");
        assert!(p.poznamka.as_deref().unwrap().contains("Odkaz viedol zo stránky repozitára fork/sample-notes"));
        assert!(!cesty.iter().any(|c| c.contains("fork")), "s repom zo stránky sa neporovnáva: {cesty:?}");
        // súbor nesedí s ničím v pôvodnom repe: sivá, nie červená
        let p = over(&v, &"1".repeat(64), false, &mut tabulka(&t, &mut Vec::new()));
        assert_eq!(p.zhoda, None);
        // číslo sa nedá overiť (limit): nezhoda s repom zo stránky je sivá
        let limit = Odpoved { kod: 403, zostava: Some(0), ..Default::default() };
        let t2 = [("/repositories/123456789", limit), ("/repos/fork/sample-notes/releases/tags/v2.4.1", fork)];
        let p = over(&v, SHA, false, &mut tabulka(&t2, &mut Vec::new()));
        assert_eq!(p.zhoda, None, "falošná červená pri neoverenom repe");
        assert!(p.dovod.as_deref().unwrap().contains("nedá sa overiť"), "{:?}", p.dovod);
        // to isté repo (iná veľkosť písmen) je v poriadku a porovnáva sa so značkou zo stránky
        let v = adresa::z_adries(Some(HOST_UKAZKY), Some("https://github.com/Example-Org/Sample-Notes/releases/tag/v2.4.1"), ASSET, &Volby::default());
        let t3 = [
            ("/repositories/123456789", ok(r#"{"full_name":"example-org/sample-notes"}"#.into())),
            ("/repos/example-org/sample-notes/releases/tags/v2.4.1", ok(vydanie_json(Some(SHA), 0))),
            ("/repos/example-org/sample-notes/releases?per_page=30", ok(format!("[{}]", vydanie_json(Some(SHA), 0)))),
        ];
        let p = over(&v, &"1".repeat(64), false, &mut tabulka(&t3, &mut Vec::new()));
        assert_eq!(p.zhoda, Some(false), "zmenený súbor z overeného repa je červený");
        assert_eq!(p.zdroj, None, "repo sa neprepínalo, zdroj ostáva z adresy");
    }

    #[test]
    fn znacka_zo_stranky_odkazu_sa_overi_v_zozname() {
        // stránka vydania v2.4.1 odkazuje na rovnomenný asset vydania v2.4.0 (iný obsah): nesmie to byť červená
        let v = adresa::z_adries(Some(HOST_UKAZKY), Some("https://github.com/example-org/sample-notes/releases/tag/v2.4.1"), ASSET, &Volby::default());
        assert!(v.tag_z_referrera);
        let stare = "4".repeat(64);
        let v240 = vydanie_json(Some(&stare), 0).replace("v2.4.1", "v2.4.0");
        let zoznam = ok(format!("[{},{v240}]", vydanie_json(Some(SHA), 0)));
        let id = ("/repositories/123456789", ok(r#"{"full_name":"example-org/sample-notes"}"#.into()));
        let tag = ("/repos/example-org/sample-notes/releases/tags/v2.4.1", ok(vydanie_json(Some(SHA), 0)));
        let t = [id.clone(), tag.clone(), ("/repos/example-org/sample-notes/releases?per_page=30", zoznam.clone())];
        let p = over(&v, &stare, false, &mut tabulka(&t, &mut Vec::new()));
        assert_eq!(p.zhoda, Some(true), "{:?}", p.dovod);
        assert_eq!(p.tag.as_deref(), Some("v2.4.0"));
        assert!(p.poznamka.as_deref().unwrap().contains("Odkaz viedol zo stránky vydania v2.4.1, ale súbor patrí k vydaniu v2.4.0."), "{:?}", p.poznamka);
        // zmenený súbor, vydanie zo stránky je v zozname a nič nesedí: červená ostáva
        let p = over(&v, &"1".repeat(64), false, &mut tabulka(&t, &mut Vec::new()));
        assert_eq!(p.zhoda, Some(false));
        assert!(p.dovod.as_deref().unwrap().contains("Nesedí ani so žiadnym súborom posledných vydaní example-org/sample-notes."), "{:?}", p.dovod);
        // zoznam sa nedá načítať (limit): sivá, nie červená
        let limit = Odpoved { kod: 403, zostava: Some(0), ..Default::default() };
        let t2 = [id.clone(), tag.clone(), ("/repos/example-org/sample-notes/releases?per_page=30", limit)];
        let p = over(&v, &"1".repeat(64), false, &mut tabulka(&t2, &mut Vec::new()));
        assert_eq!(p.zhoda, None, "{:?}", p.dovod);
        // vydanie zo stránky nie je medzi poslednými: sivá
        let t4 = [id, tag, ("/repos/example-org/sample-notes/releases?per_page=30", ok(format!("[{v240}]")))];
        let p = over(&v, &"1".repeat(64), false, &mut tabulka(&t4, &mut Vec::new()));
        assert_eq!(p.zhoda, None, "{:?}", p.dovod);
        // --tag a releases/download ostávajú červené bez zoznamu vydaní
        let mut cesty = Vec::new();
        let v = adresa::z_adries(Some("https://github.com/example-org/sample-notes/releases/download/v2.4.1/SampleNotes-Setup-x64.exe"), None, ASSET, &Volby::default());
        let p = over(&v, &"1".repeat(64), false, &mut tabulka(&t, &mut cesty));
        assert_eq!(p.zhoda, Some(false));
        assert!(!cesty.iter().any(|c| c.contains("per_page")), "{cesty:?}");
    }

    #[test]
    fn repo_bez_vydani_a_jedno_vydanie() {
        let v = adresa::z_adries(None, None, "x.exe", &Volby { repo: Some("example-org/no-releases"), tag: None, asset: None });
        let (p, _) = s_odpovedou(&v, SHA, false, ok("[]".into()));
        assert_eq!(p.dovod.as_deref(), Some("Repozitár example-org/no-releases nemá na GitHube žiadne vydanie."));
        let (p, _) = s_odpovedou(&v, &"1".repeat(64), false, ok(format!("[{}]", vydanie_json(Some(SHA), 0))));
        assert!(p.dovod.as_deref().unwrap().contains("žiadnym súborom jediného vydania example-org/no-releases"), "{:?}", p.dovod);
        let (p, _) = s_odpovedou(&v, SHA, false, ok(format!("[{}]", vydanie_json(None, 0).replace(&format!("sha256:{INY}"), "x").replace(&format!("sha256:{}", "ab".repeat(32)), "x"))));
        assert!(p.dovod.as_deref().unwrap().contains("v jedinom vydaní example-org/no-releases GitHub neuvádza"), "{:?}", p.dovod);
        let (p, _) = s_odpovedou(&v, &"1".repeat(64), false, ok(format!("[{0},{0},{0}]", vydanie_json(Some(SHA), 0))));
        assert!(p.dovod.as_deref().unwrap().contains("posledných 3 vydaní"), "{:?}", p.dovod);
    }

    #[test]
    fn najnovsie_sa_neporovnava_s_dnesnym_vydanim() {
        // releases/latest/download: medzičasom vyšlo v2.5.0 s rovnakým menom assetu
        let v = adresa::z_adries(Some("https://github.com/example-org/sample-notes/releases/latest/download/SampleNotes-Setup-x64.exe"), None, ASSET, &Volby::default());
        assert!(v.najnovsie);
        let nove = vydanie_json(Some(&"7".repeat(64)), 0).replace("v2.4.1", "v2.5.0");
        let t = [
            ("/repos/example-org/sample-notes/releases/latest", ok(nove.clone())),
            ("/repos/example-org/sample-notes/releases?per_page=30", ok(format!("[{nove},{}]", vydanie_json(Some(SHA), 0)))),
        ];
        let p = over(&v, SHA, false, &mut tabulka(&t, &mut Vec::new()));
        assert_eq!(p.zhoda, Some(true), "{:?}", p.dovod);
        assert_eq!(p.tag.as_deref(), Some("v2.4.1"));
        let p = over(&v, &"1".repeat(64), false, &mut tabulka(&t, &mut Vec::new()));
        assert_eq!(p.zhoda, None, "nezhoda pri najnovšom vydaní je sivá");
        assert!(p.dovod.as_deref().unwrap().contains("najnovšie vydanie"));
    }

    #[test]
    fn nahradna_odpoved_z_cache_je_vo_vete() {
        let mut o = ok(vydanie_json(Some(SHA), 0));
        o.z_cache = Some(7200);
        o.nahradna = true;
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, o.clone());
        // zlyhanie zatvára: ani zhoda z cache nie je zelená, keď GitHub neodpovedá
        assert_eq!(p.zhoda, None);
        assert!(p.z_cache);
        assert!(p.cache_veta.as_deref().unwrap().contains("z cache spred 2 hodín"), "{:?}", p.cache_veta);
        assert!(p.dovod.as_deref().unwrap().contains("Podľa uložených údajov sa súbor zhoduje so súborom SampleNotes-Setup-x64.exe"), "{:?}", p.dovod);
        let (p, _) = s_odpovedou(&vyd(Some("iny.exe")), &"1".repeat(64), false, o);
        assert!(p.dovod.as_deref().unwrap().ends_with("GitHub teraz neodpovedá (vyčerpaný limit dotazov alebo výpadok)."));
        // čerstvá cache bez výpadku poznámku nemá
        let mut c = ok(vydanie_json(Some(SHA), 0));
        c.z_cache = Some(30);
        let (p, _) = s_odpovedou(&vyd(None), SHA, false, c);
        assert!(p.z_cache);
        assert_eq!(p.cache_veta, None);
        assert_eq!(spred(30), "spred chvíľou");
        assert_eq!(spred(61), "spred 1 minúty");
        assert_eq!(spred(600), "spred 10 minút");
        assert_eq!(spred(3 * 86400), "spred 3 dní");
    }

    #[test]
    fn limit_a_vypadok_s_cache_nikdy_cervena_ani_zelena() {
        // Záznam v cache má rovnomenný asset s iným digestom. Pri 403 limite, výpadku (0) a 502 GitHub neodpovedá,
        // preto verdikt musí byť sivý (kód 2), nie červený z uloženej odpovede. To isté pre zhodný súbor.
        let p = crate::testovaci_priecinok("github-nahradna");
        let cesta = "/repos/example-org/sample-notes/releases/tags/v2.4.1";
        let t0: u64 = 1_765_000_000_000;
        crate::cache::s_cache_v(&p, cesta, t0, &mut |_, _| ok(vydanie_json(Some(SHA), 0)));
        let neskor = t0 + 2 * 3600 * 1000;
        let limit = Odpoved { kod: 403, zostava: Some(0), telo: br#"{"message":"API rate limit exceeded"}"#.to_vec(), ..Default::default() };
        for chyba in [limit, Odpoved::default(), Odpoved { kod: 502, ..Default::default() }] {
            for (sha, co) in [("1".repeat(64), "zmenený"), (SHA.to_string(), "zhodný")] {
                let mut siet = |c: &str| crate::cache::s_cache_v(&p, c, neskor, &mut |_, _| chyba.clone());
                let por = over(&vyd(None), &sha, false, &mut siet);
                assert_eq!(por.zhoda, None, "{co} súbor pri kóde {} musí byť sivý: {:?}", chyba.kod, por.dovod);
                assert_eq!(verdikt(&por).0, 2);
                assert!(por.z_cache);
                assert!(por.dovod.as_deref().unwrap().contains("z cache spred 2 hodín"), "{:?}", por.dovod);
                assert!(por.dovod.as_deref().unwrap().contains("nedá potvrdiť"), "{:?}", por.dovod);
            }
        }
        // s --asset (pevný asset) tiež sivá
        let v = adresa::z_adries(None, None, "x.exe", &Volby { repo: Some("example-org/sample-notes"), tag: Some("v2.4.1"), asset: Some(ASSET) });
        let mut siet = |c: &str| crate::cache::s_cache_v(&p, c, neskor, &mut |_, _| Odpoved::default());
        assert_eq!(over(&v, &"1".repeat(64), true, &mut siet).zhoda, None);
        // keď GitHub odpovie (304, záznam sa potvrdí), zmenený súbor je zase červený
        let mut siet = |c: &str| crate::cache::s_cache_v(&p, c, neskor, &mut |_, _| Odpoved { kod: 304, ..Default::default() });
        assert_eq!(over(&vyd(None), &"1".repeat(64), false, &mut siet).zhoda, Some(false));
    }

    #[test]
    fn meno_repa_podla_githubu() {
        let v = adresa::z_adries(None, None, ASSET, &Volby { repo: Some("Example-Org/SAMPLE-NOTES"), tag: Some("v2.4.1"), asset: None });
        let rel = vydanie_json(Some(SHA), 0).replacen("{", r#"{"html_url":"https://github.com/example-org/sample-notes/releases/tag/v2.4.1","#, 1);
        let (p, cesty) = s_odpovedou(&v, SHA, false, ok(rel));
        assert_eq!(p.repo.as_deref(), Some("example-org/sample-notes"));
        assert!(verdikt(&p).2.contains("vydaním example-org/sample-notes v2.4.1"));
        assert_eq!(crate::cache::kluc(&cesty[0]), "/repos/example-org/sample-notes/releases/tags/v2.4.1");
    }

    #[test]
    fn ine_meno_je_skutocne_meno_na_disku() {
        // filename= z adresy je meno assetu, na disku sa súbor volá inak: veta musí uviesť meno na disku
        let v = adresa::z_adries(Some(HOST_UKAZKY), Some("https://github.com/example-org/sample-notes/releases/tag/v2.4.1"), "stiahnute.exe", &Volby::default());
        let t = [
            ("/repositories/123456789", ok(r#"{"full_name":"example-org/sample-notes"}"#.into())),
            ("/repos/example-org/sample-notes/releases/tags/v2.4.1", ok(vydanie_json(Some(SHA), 0))),
        ];
        let p = over(&v, SHA, false, &mut tabulka(&t, &mut Vec::new()));
        assert_eq!(p.zhoda, Some(true));
        assert_eq!(p.ine_meno.as_deref(), Some("stiahnute.exe"));
        // filename= iný, ale na disku je presne meno zhodného assetu: žiadna nepravdivá veta
        let host = HOST_UKAZKY.replace("SampleNotes-Setup-x64.exe", "Ine-Meno.exe");
        let v = adresa::z_adries(Some(&host), Some("https://github.com/example-org/sample-notes/releases/tag/v2.4.1"), ASSET, &Volby::default());
        let p = over(&v, SHA, false, &mut tabulka(&t, &mut Vec::new()));
        assert_eq!(p.zhoda, Some(true));
        assert_eq!(p.ine_meno, None, "{:?}", verdikt(&p).2);
    }

    #[test]
    fn bez_adresy_a_zdrojaky_bez_siete() {
        let v = adresa::z_adries(None, None, "x.exe", &Volby::default());
        let (p, cesty) = s_odpovedou(&v, SHA, false, Odpoved::default());
        assert!(cesty.is_empty());
        assert_eq!(verdikt(&p).0, 2);
        let v = adresa::z_adries(Some("https://codeload.github.com/example-org/sample-notes/zip/refs/tags/v2.4.1"), None, "x.zip", &Volby::default());
        let (p, cesty) = s_odpovedou(&v, SHA, false, Odpoved::default());
        assert!(cesty.is_empty());
        assert!(p.dovod.unwrap().contains("codeload"));
    }

    #[test]
    fn pomocne() {
        assert_eq!(bez_duplicity("a (1).exe").as_deref(), Some("a.exe"));
        assert_eq!(bez_duplicity("a (12)").as_deref(), Some("a"));
        assert_eq!(bez_duplicity("a (x).exe"), None);
        assert_eq!(bez_duplicity("a.exe"), None);
        assert_eq!(hex_z_digestu(&format!("sha256:{}", "A".repeat(64))), Some("a".repeat(64)));
        assert_eq!(hex_z_digestu("sha256:abc"), None);
        assert_eq!(hex_z_digestu(&format!("sha512:{}", "a".repeat(64))), None);
    }
}

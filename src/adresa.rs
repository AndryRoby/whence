// Preklad Mark of the Web späť na repo, značku a asset vydania GitHubu.
// 1. asset: filename= v response-content-disposition presmerovanej HostUrl (percentá dekódované), inak meno súboru;
// 2. repo a značka: releases/download/<tag>/<asset> v HostUrl, inak ReferrerUrl github.com/<v>/<r>/releases/tag/<t>;
// 3. bez ReferrerUrl ostane číselné ID repa z cesty HostUrl (dohľadá ho sieťová časť cez /repositories/<id>);
// 4. --repo, --tag a --asset majú vždy prednosť.
// codeload.github.com (zip zdrojákov) nie je asset vydania, nemá digest.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Druh {
    /// Asset vydania GitHubu (pôvodná alebo presmerovaná adresa).
    Vydanie,
    /// Zdrojáky z codeload.github.com, nie asset vydania.
    Zdrojaky,
    /// Iná doména než GitHub.
    Cudzia,
    /// Bez použiteľnej adresy (chýba HostUrl, about:internet a podobne).
    Ziadna,
}

impl Druh {
    pub fn kod(self) -> &'static str {
        match self {
            Druh::Vydanie => "release",
            Druh::Zdrojaky => "source_code",
            Druh::Cudzia => "other_site",
            Druh::Ziadna => "none",
        }
    }
}

/// Odkiaľ sa vzalo repo (do JSON ako github.zdroj).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zdroj {
    Volby,
    HostUrl,
    ReferrerUrl,
    /// Len číselné ID repa z presmerovanej adresy, meno repa treba dohľadať.
    RepoId,
    Nic,
}

impl Zdroj {
    pub fn kod(self) -> &'static str {
        match self {
            Zdroj::Volby => "options",
            Zdroj::HostUrl => "host_url",
            Zdroj::ReferrerUrl => "referrer_url",
            Zdroj::RepoId => "repo_id",
            Zdroj::Nic => "none",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vydanie {
    pub druh: Druh,
    pub zdroj: Zdroj,
    /// vlastník/repo
    pub repo: Option<String>,
    pub tag: Option<String>,
    pub asset: Option<String>,
    /// Asset nie je z adresy ani z volby, len meno súboru na disku (Firefox pri duplicite pridá „ (1)“).
    pub asset_z_mena_suboru: bool,
    pub repo_id: Option<u64>,
    /// Adresa ukazuje na najnovšie vydanie (releases/latest/download), značku treba dohľadať.
    pub najnovsie: bool,
    /// Skutočné meno súboru na disku (do vety „na disku sa súbor volá“).
    pub meno_suboru: String,
    /// Značku určila voľba --tag (neprázdna).
    pub tag_z_volby: bool,
    /// Značka je len zo stránky odkazu (ReferrerUrl). Stránka vydania A môže odkazovať na rovnomenný asset
    /// vydania B, preto nezhoda s ňou sama osebe červená nie je (github.rs ju overí v zozname vydaní).
    pub tag_z_referrera: bool,
}

/// Voľby z príkazového riadka; majú prednosť pred adresou.
#[derive(Debug, Clone, Default)]
pub struct Volby<'a> {
    pub repo: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub asset: Option<&'a str>,
}

/// Rozložená adresa: doména malými písmenami, cesta po segmentoch (dekódovaných), query.
struct Url<'a> {
    host: String,
    segmenty: Vec<String>,
    query: &'a str,
}

fn rozloz(url: &str) -> Option<Url<'_>> {
    let (schema, zvysok) = url.split_once("://")?;
    if !schema.eq_ignore_ascii_case("https") && !schema.eq_ignore_ascii_case("http") {
        return None;
    }
    let bez_frag = zvysok.split('#').next().unwrap_or("");
    let (pred_q, query) = bez_frag.split_once('?').unwrap_or((bez_frag, ""));
    let (autorita, cesta) = pred_q.split_once('/').unwrap_or((pred_q, ""));
    let autorita = autorita.rsplit('@').next().unwrap_or("");
    let host = match autorita.rsplit_once(':') {
        Some((h, port)) if port.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => autorita,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let segmenty = cesta.split('/').filter(|s| !s.is_empty()).map(dekoduj).collect();
    Some(Url { host, segmenty, query })
}

/// Dekódovanie percent (%20 a podobne); neplatné sekvencie ostanú doslova, neplatné UTF-8 sa nahradí.
pub fn dekoduj(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|x| u8::from_str_radix(x, 16).ok());
            if let Some(h) = h {
                o.push(h);
                i += 3;
                continue;
            }
        }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// Zakódovanie jedného segmentu cesty pre adresu API (značka môže mať „/“, „+“ a iné znaky).
pub fn zakoduj_segment(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_' | b'~') {
            o.push(c as char);
        } else {
            o.push_str(&format!("%{c:02X}"));
        }
    }
    o
}

/// Meno vlastníka alebo repa na GitHube: písmená, číslice, „-“, „_“, „.“, najviac 100 znakov, nie „.“ ani „..“.
fn platne_meno(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s != "."
        && s != ".."
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Repo v tvare vlastník/repo; iné tvary (adresa, medzery, viac lomiek) = None.
pub fn platne_repo(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('/');
    let s = s.strip_suffix(".git").unwrap_or(s);
    let (v, r) = s.split_once('/')?;
    (platne_meno(v) && platne_meno(r)).then(|| format!("{v}/{r}"))
}

/// Hodnota parametra z query (dekódovaná), prvý výskyt.
fn parameter(query: &str, meno: &str) -> Option<String> {
    query.split('&').find_map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (dekoduj(k).eq_ignore_ascii_case(meno)).then(|| dekoduj(v))
    })
}

/// Meno súboru z Content-Disposition: filename*=UTF-8''... má prednosť pred filename=, úvodzovky sa zložia.
pub fn meno_z_disposition(d: &str) -> Option<String> {
    let mut obycajne = None;
    for cast in d.split(';') {
        let cast = cast.trim();
        let Some((k, v)) = cast.split_once('=') else { continue };
        let k = k.trim();
        let v = v.trim();
        if k.eq_ignore_ascii_case("filename*") {
            let hodnota = match v.split_once("''") {
                Some((_, h)) => h,
                None => v,
            };
            let m = dekoduj(hodnota.trim_matches('"'));
            if let Some(m) = ciste_meno(&m) {
                return Some(m);
            }
        } else if k.eq_ignore_ascii_case("filename") && obycajne.is_none() {
            obycajne = ciste_meno(v.trim_matches('"'));
        }
    }
    obycajne
}

/// Meno assetu bez cesty; prázdne, s lomkou alebo s riadiacim znakom (C0, DEL, C1, znaky smeru písma) = None.
/// Meno z response-content-disposition je cudzí vstup: %0D%0A alebo ESC by vo vetách v termináli vložili falošný riadok.
pub fn ciste_meno(m: &str) -> Option<String> {
    let m = m.trim();
    (!m.is_empty() && !m.contains(['/', '\\']) && m != "." && m != ".." && !m.chars().any(crate::json::je_riadiaci))
        .then(|| m.to_string())
}

fn je_github(host: &str) -> bool {
    host == "github.com" || host == "www.github.com"
}

/// Z adresy github.com/<v>/<r>/releases/download/<tag>/<asset> (aj releases/latest/download/<asset>).
fn z_releases_download(u: &Url) -> Option<(String, Option<String>, Option<String>, bool)> {
    let s = &u.segmenty;
    if !je_github(&u.host) || s.len() < 5 || s[2] != "releases" {
        return None;
    }
    let repo = platne_repo(&format!("{}/{}", s[0], s[1]))?;
    if s[3] == "download" && s.len() >= 6 {
        let tag = s[4..s.len() - 1].join("/");
        return Some((repo, Some(tag), ciste_meno(&s[s.len() - 1]), false));
    }
    if s[3] == "latest" && s.len() >= 6 && s[4] == "download" {
        return Some((repo, None, ciste_meno(&s[s.len() - 1]), true));
    }
    None
}

/// Presmerovaná adresa úložiska: release-assets.githubusercontent.com/github-production-release-asset/<id>/<uuid>
/// (staršie objects.githubusercontent.com/github-production-release-asset-2e65be/<id>/<uuid>).
fn z_uloziska(u: &Url) -> Option<(u64, Option<String>)> {
    if !(u.host == "release-assets.githubusercontent.com" || u.host == "objects.githubusercontent.com") {
        return None;
    }
    let s = &u.segmenty;
    if s.len() < 2 || !s[0].starts_with("github-production-release-asset") {
        return None;
    }
    let id: u64 = s[1].parse().ok()?;
    let asset = parameter(u.query, "response-content-disposition").and_then(|d| meno_z_disposition(&d));
    Some((id, asset))
}

/// ReferrerUrl github.com/<v>/<r>/releases/tag/<t> dá repo aj značku; github.com/<v>/<r>/releases dá len repo.
fn z_referrera(u: &Url) -> Option<(String, Option<String>)> {
    let s = &u.segmenty;
    if !je_github(&u.host) || s.len() < 3 || s[2] != "releases" {
        return None;
    }
    let repo = platne_repo(&format!("{}/{}", s[0], s[1]))?;
    if s.len() >= 5 && s[3] == "tag" {
        return Some((repo, Some(s[4..].join("/"))));
    }
    if s.len() >= 6 && s[3] == "download" {
        return Some((repo, Some(s[4..s.len() - 1].join("/"))));
    }
    Some((repo, None))
}

/// Celý preklad. `meno_suboru` je meno súboru na disku (záloha pre asset).
pub fn z_adries(host_url: Option<&str>, referrer_url: Option<&str>, meno_suboru: &str, volby: &Volby) -> Vydanie {
    let mut v = Vydanie {
        druh: Druh::Ziadna,
        zdroj: Zdroj::Nic,
        repo: None,
        tag: None,
        asset: None,
        asset_z_mena_suboru: false,
        repo_id: None,
        najnovsie: false,
        meno_suboru: meno_suboru.to_string(),
        tag_z_volby: false,
        tag_z_referrera: false,
    };
    let host = host_url.and_then(rozloz);
    let referrer = referrer_url.and_then(rozloz);

    if let Some(u) = &host {
        if let Some((repo, tag, asset, najnovsie)) = z_releases_download(u) {
            v.druh = Druh::Vydanie;
            v.zdroj = Zdroj::HostUrl;
            v.repo = Some(repo);
            v.tag = tag;
            v.asset = asset;
            v.najnovsie = najnovsie;
        } else if let Some((id, asset)) = z_uloziska(u) {
            v.druh = Druh::Vydanie;
            v.zdroj = Zdroj::RepoId;
            v.repo_id = Some(id);
            v.asset = asset;
        } else if u.host == "codeload.github.com" {
            v.druh = Druh::Zdrojaky;
            if u.segmenty.len() >= 2 {
                v.repo = platne_repo(&format!("{}/{}", u.segmenty[0], u.segmenty[1]));
                v.zdroj = if v.repo.is_some() { Zdroj::HostUrl } else { Zdroj::Nic };
            }
        } else {
            v.druh = Druh::Cudzia;
        }
    }

    // ReferrerUrl doplní repo a značku pri presmerovanej adrese (alebo keď HostUrl chýba).
    if v.repo.is_none() && matches!(v.druh, Druh::Vydanie | Druh::Ziadna) {
        if let Some((repo, tag)) = referrer.as_ref().and_then(z_referrera) {
            v.repo = Some(repo);
            if v.tag.is_none() {
                v.tag_z_referrera = tag.is_some();
                v.tag = tag;
            }
            v.zdroj = Zdroj::ReferrerUrl;
        }
    }

    // Voľby majú vždy prednosť. Keď --repo nie je to isté repo ako v adrese (alebo repo adresy nie je známe),
    // značka, najnovšie vydanie, číslo repa aj asset z adresy patria inému repu a zahodia sa;
    // asset sa potom vezme z --asset alebo z mena súboru.
    if let Some(r) = volby.repo.and_then(platne_repo) {
        let to_iste = v.druh == Druh::Vydanie && v.repo.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(&r));
        if !to_iste {
            v.druh = Druh::Vydanie;
            v.tag = None;
            v.asset = None;
            v.repo_id = None;
            v.najnovsie = false;
            v.tag_z_referrera = false;
        }
        v.repo = Some(r);
        v.zdroj = Zdroj::Volby;
    }
    if let Some(t) = volby.tag.map(str::trim).filter(|t| !t.is_empty()) {
        v.tag = Some(t.to_string());
        v.najnovsie = false;
        v.tag_z_volby = true;
        v.tag_z_referrera = false;
    }
    if let Some(a) = volby.asset.and_then(ciste_meno) {
        v.asset = Some(a);
    }
    if v.asset.is_none() && v.druh == Druh::Vydanie {
        if let Some(m) = ciste_meno(meno_suboru) {
            v.asset = Some(m);
            v.asset_z_mena_suboru = true;
        }
    }
    v
}

#[cfg(test)]
mod testy {
    use super::*;

    const NIC: Volby = Volby { repo: None, tag: None, asset: None };

    // Vymyslené adresy rovnakého tvaru ako skutočné, žiadne zo Stiahnutých.
    const PRESMEROVANA: &str = "https://release-assets.githubusercontent.com/github-production-release-asset/123456789/0f0e0d0c-1111-2222-3333-444455556666?sp=r&sv=2018-11-09&sr=b&spr=https&se=2026-12-13T04%3A10%3A00Z&rscd=attachment%3B+filename%3DNastroj-Setup-x86_64.exe&rsct=application%2Foctet-stream&skoid=aaaa&sig=QUJD%2BREVG&jwt=AAA.BBB.CCC&filename=Nastroj-Setup-x86_64.exe&response-content-disposition=attachment%3B%20filename%3DNastroj%20Setup%20x86_64.exe&response-content-type=application%2Foctet-stream";

    #[test]
    fn releases_download() {
        let v = z_adries(Some("https://github.com/priklad/nastroj/releases/download/v1.2.3/Nastroj-Setup.exe"), None, "Nastroj-Setup.exe", &NIC);
        assert_eq!(v.druh, Druh::Vydanie);
        assert_eq!(v.zdroj, Zdroj::HostUrl);
        assert_eq!(v.repo.as_deref(), Some("priklad/nastroj"));
        assert_eq!(v.tag.as_deref(), Some("v1.2.3"));
        assert_eq!(v.asset.as_deref(), Some("Nastroj-Setup.exe"));
        assert!(!v.asset_z_mena_suboru);
        // značka s lomkou a percentami v mene
        let v = z_adries(Some("https://github.com/priklad/nastroj/releases/download/release/2.0/Moj%20Nastroj.msi"), None, "x.msi", &NIC);
        assert_eq!(v.tag.as_deref(), Some("release/2.0"));
        assert_eq!(v.asset.as_deref(), Some("Moj Nastroj.msi"));
        // najnovšie vydanie
        let v = z_adries(Some("https://github.com/priklad/nastroj/releases/latest/download/a.zip"), None, "a.zip", &NIC);
        assert!(v.najnovsie);
        assert_eq!(v.tag, None);
        assert_eq!(v.asset.as_deref(), Some("a.zip"));
    }

    #[test]
    fn presmerovana_s_referrerom() {
        let v = z_adries(Some(PRESMEROVANA), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.3"), "Nastroj Setup x86_64 (1).exe", &NIC);
        assert_eq!(v.druh, Druh::Vydanie);
        assert_eq!(v.zdroj, Zdroj::ReferrerUrl);
        assert_eq!(v.repo_id, Some(123456789));
        assert_eq!(v.repo.as_deref(), Some("priklad/nastroj"));
        assert_eq!(v.tag.as_deref(), Some("v1.2.3"));
        assert_eq!(v.asset.as_deref(), Some("Nastroj Setup x86_64.exe"), "response-content-disposition s dekódovanými percentami, nie meno na disku");
        assert!(!v.asset_z_mena_suboru);
        assert!(v.tag_z_referrera, "značka je len zo stránky odkazu");
        // --tag značku zo stránky nahradí
        let v = z_adries(Some(PRESMEROVANA), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.3"), "x.exe", &Volby { tag: Some("v1.2.4"), ..NIC });
        assert!(!v.tag_z_referrera);
        // releases/download v HostUrl nie je značka zo stránky
        let v = z_adries(Some("https://github.com/priklad/nastroj/releases/download/v1.2.3/a.exe"), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.2"), "a.exe", &NIC);
        assert_eq!(v.tag.as_deref(), Some("v1.2.3"));
        assert!(!v.tag_z_referrera);
    }

    #[test]
    fn riadiace_znaky_v_disposition_sa_odmietnu() {
        // meno so CR LF alebo ESC by vo vetách v termináli vložilo falošný riadok („Originál vydania.“)
        for zle in ["a.exe%0D%0AOrigin%C3%A1l%20vydania.", "a%1B%5B2K.exe", "faktura%E2%80%AEexe.pdf", "a%C2%85b.exe", "a%7F.exe"] {
            let host = format!("https://release-assets.githubusercontent.com/github-production-release-asset/1/u?response-content-disposition=attachment%3B%20filename%3D{zle}");
            let v = z_adries(Some(&host), None, "na-disku.exe", &NIC);
            assert_eq!(v.asset.as_deref(), Some("na-disku.exe"), "{zle}: meno sa vezme z disku, nie z adresy");
            assert!(v.asset_z_mena_suboru);
            assert_eq!(meno_z_disposition(&format!("attachment; filename={}", dekoduj(zle))), None, "{zle}");
            assert_eq!(meno_z_disposition(&format!("attachment; filename*=UTF-8''{zle}")), None, "{zle}");
        }
        assert_eq!(ciste_meno("a\u{202e}exe.pdf"), None);
        assert_eq!(ciste_meno("Ľudový nástroj.exe").as_deref(), Some("Ľudový nástroj.exe"));
    }

    #[test]
    fn presmerovana_bez_referrera() {
        let v = z_adries(Some(PRESMEROVANA), None, "Nastroj.exe", &NIC);
        assert_eq!(v.zdroj, Zdroj::RepoId);
        assert_eq!(v.repo_id, Some(123456789));
        assert_eq!(v.repo, None);
        assert_eq!(v.tag, None);
        // referrer z koreňa github.com nič nedá (tento tvar zapísal Chrome 159 pri skúške s miestnym serverom)
        let v = z_adries(Some(PRESMEROVANA), Some("https://github.com/"), "Nastroj.exe", &NIC);
        assert_eq!(v.zdroj, Zdroj::RepoId);
        assert_eq!(v.repo, None);
        // cudzí referrer (stránka projektu) tiež nie
        let v = z_adries(Some(PRESMEROVANA), Some("https://nastroj.priklad.org/stiahnut"), "Nastroj.exe", &NIC);
        assert_eq!(v.repo, None);
        // staršia adresa objects.githubusercontent.com
        let v = z_adries(
            Some("https://objects.githubusercontent.com/github-production-release-asset-2e65be/987654/abcd?X-Amz-Algorithm=AWS4&response-content-disposition=attachment%3B%20filename%3Dstary.zip"),
            None,
            "stary.zip",
            &NIC,
        );
        assert_eq!(v.repo_id, Some(987654));
        assert_eq!(v.asset.as_deref(), Some("stary.zip"));
    }

    #[test]
    fn cudzia_domena_a_ziadna() {
        let v = z_adries(Some("https://download.priklad.org/nastroj/1.0/setup.exe?token=x"), Some("https://priklad.org/"), "setup.exe", &NIC);
        assert_eq!(v.druh, Druh::Cudzia);
        assert_eq!(v.repo, None);
        assert_eq!(v.asset, None, "cudzia doména nemá asset");
        // github.com, ale nie vydanie (napríklad raw súbor) je tiež cudzia
        let v = z_adries(Some("https://github.com/priklad/nastroj/raw/main/a.exe"), None, "a.exe", &NIC);
        assert_eq!(v.druh, Druh::Cudzia);
        let v = z_adries(Some("about:internet"), None, "obrazok.png", &NIC);
        assert_eq!(v.druh, Druh::Ziadna, "about:internet nie je adresa");
        let v = z_adries(None, None, "a.exe", &NIC);
        assert_eq!(v.druh, Druh::Ziadna);
        assert_eq!(v.zdroj, Zdroj::Nic);
        assert_eq!(v.asset, None);
        // podvrhnutá doména, ktorá len začína ako github
        let v = z_adries(Some("https://github.com.priklad.net/priklad/nastroj/releases/download/v1/a.exe"), None, "a.exe", &NIC);
        assert_eq!(v.druh, Druh::Cudzia);
    }

    #[test]
    fn codeload_nie_je_asset() {
        let v = z_adries(Some("https://codeload.github.com/priklad/nastroj/zip/refs/tags/v1.2.3"), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.3"), "nastroj-1.2.3.zip", &NIC);
        assert_eq!(v.druh, Druh::Zdrojaky);
        assert_eq!(v.repo.as_deref(), Some("priklad/nastroj"));
        assert_eq!(v.asset, None);
        assert_eq!(v.tag, None);
    }

    #[test]
    fn volby_maju_prednost() {
        let v = z_adries(
            Some("https://github.com/priklad/nastroj/releases/download/v1.2.3/a.exe"),
            Some("https://github.com/ine/repo/releases/tag/v9"),
            "a.exe",
            &Volby { repo: Some("example-org/sample-notes"), tag: Some("v2.4.1"), asset: Some("SampleNotes-Setup-x64.exe") },
        );
        assert_eq!(v.zdroj, Zdroj::Volby);
        assert_eq!(v.repo.as_deref(), Some("example-org/sample-notes"));
        assert_eq!(v.tag.as_deref(), Some("v2.4.1"));
        assert_eq!(v.asset.as_deref(), Some("SampleNotes-Setup-x64.exe"));
        // bez Mark of the Web: asset z mena súboru
        let v = z_adries(None, None, "SampleNotes-Setup-x64 (1).exe", &Volby { repo: Some("example-org/sample-notes"), tag: Some("v2.4.1"), asset: None });
        assert_eq!(v.druh, Druh::Vydanie);
        assert_eq!(v.asset.as_deref(), Some("SampleNotes-Setup-x64 (1).exe"));
        assert!(v.asset_z_mena_suboru);
        // len --tag pri presmerovanej adrese s referrerom
        let v = z_adries(Some(PRESMEROVANA), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.3"), "x.exe", &Volby { tag: Some("v1.2.4"), ..Volby::default() });
        assert_eq!(v.repo.as_deref(), Some("priklad/nastroj"));
        assert_eq!(v.tag.as_deref(), Some("v1.2.4"));
        // cudzia doména s --repo sa porovnáva s vydaním
        let v = z_adries(Some("https://zrkadlo.priklad.org/a.exe"), None, "a.exe", &Volby { repo: Some("priklad/nastroj"), ..Volby::default() });
        assert_eq!(v.druh, Druh::Vydanie);
        assert_eq!(v.asset.as_deref(), Some("a.exe"));
    }

    #[test]
    fn ine_repo_z_volby_zahodi_udaje_adresy() {
        // adresa repa A, --repo repa B: značka, najnovšie, číslo repa ani asset z adresy A sa s B nemiešajú
        let v = z_adries(Some("https://github.com/priklad/nastroj/releases/download/v1.2.3/a.exe"), None, "subor.exe", &Volby { repo: Some("ine/repo"), ..Volby::default() });
        assert_eq!(v.repo.as_deref(), Some("ine/repo"));
        assert_eq!(v.tag, None);
        assert_eq!(v.asset.as_deref(), Some("subor.exe"));
        assert!(v.asset_z_mena_suboru);
        let v = z_adries(Some("https://github.com/priklad/nastroj/releases/latest/download/a.exe"), None, "a.exe", &Volby { repo: Some("ine/repo"), ..Volby::default() });
        assert!(!v.najnovsie);
        let v = z_adries(Some(PRESMEROVANA), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.3"), "x.exe", &Volby { repo: Some("ine/repo"), ..Volby::default() });
        assert_eq!((v.tag.as_deref(), v.repo_id, v.asset.as_deref()), (None, None, Some("x.exe")));
        // len číslo repa v adrese: repo nie je známe, --repo ho nahradí celé
        let v = z_adries(Some(PRESMEROVANA), None, "x.exe", &Volby { repo: Some("ine/repo"), ..Volby::default() });
        assert_eq!((v.repo_id, v.asset.as_deref()), (None, Some("x.exe")));
        // --asset má prednosť aj tu
        let v = z_adries(Some(PRESMEROVANA), None, "x.exe", &Volby { repo: Some("ine/repo"), asset: Some("b.zip"), ..Volby::default() });
        assert_eq!(v.asset.as_deref(), Some("b.zip"));
        // to isté repo (aj inou veľkosťou písmen) údaje adresy ponechá
        let v = z_adries(Some("https://github.com/priklad/nastroj/releases/download/v1.2.3/a.exe"), None, "subor.exe", &Volby { repo: Some("Priklad/Nastroj"), ..Volby::default() });
        assert_eq!((v.tag.as_deref(), v.asset.as_deref()), (Some("v1.2.3"), Some("a.exe")));
        assert_eq!(v.meno_suboru, "subor.exe");
    }

    #[test]
    fn neplatne_repo_z_volby_sa_ignoruje() {
        assert_eq!(platne_repo("example-org/sample-notes"), Some("example-org/sample-notes".into()));
        assert_eq!(platne_repo("https://github.com/example-org/sample-notes"), None);
        assert_eq!(platne_repo("a/b/c"), None);
        assert_eq!(platne_repo("../x"), None);
        assert_eq!(platne_repo("a b/c"), None);
        assert_eq!(platne_repo("priklad/nastroj.git"), Some("priklad/nastroj".into()));
        let v = z_adries(None, None, "a.exe", &Volby { repo: Some("zle repo"), ..Volby::default() });
        assert_eq!(v.repo, None);
        assert_eq!(v.druh, Druh::Ziadna);
    }

    #[test]
    fn dekodovanie_a_kodovanie() {
        assert_eq!(dekoduj("a%20b%2Fc"), "a b/c");
        assert_eq!(dekoduj("100%"), "100%");
        assert_eq!(dekoduj("%zz%4"), "%zz%4");
        assert_eq!(dekoduj("%C4%BD"), "Ľ");
        assert_eq!(zakoduj_segment("release/2.0+b"), "release%2F2.0%2Bb");
        assert_eq!(meno_z_disposition("attachment; filename=a.exe"), Some("a.exe".into()));
        assert_eq!(meno_z_disposition("attachment; filename=\"a b.exe\""), Some("a b.exe".into()));
        assert_eq!(meno_z_disposition("attachment; filename=x.exe; filename*=UTF-8''%C4%BD.exe"), Some("Ľ.exe".into()));
        assert_eq!(meno_z_disposition("attachment; filename=../a.exe"), None);
        assert_eq!(meno_z_disposition("attachment"), None);
    }
}

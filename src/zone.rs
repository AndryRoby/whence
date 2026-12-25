// Mark of the Web: prúd <súbor>:Zone.Identifier čítaný cez std::fs.
// Firefox zapisuje ZoneId, HostUrl a pri kliknutí zo stránky aj ReferrerUrl, riadky končia CRLF.
// HostUrl nesie dočasné podpisy (jwt, sig): na výstup ide vždy len schéma, doména a cesta (host_url_verejna).
use std::path::Path;

/// Najväčší prúd, ktorý sa číta (bežný má pod 2 KB; väčší je podozrivý a zvyšok sa ignoruje).
const STROP: usize = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Motw {
    pub zona: Option<u32>,
    /// Celá adresa vrátane query; len na vnútorné čítanie (adresa.rs), nikdy na výstup ani do súboru.
    pub host_url: Option<String>,
    pub referrer_url: Option<String>,
}

/// Najdlhšia adresa na výstupe; dlhšia sa skráti a dostane „…“.
pub const STROP_ADRESY: usize = 2048;

impl Motw {
    /// HostUrl na výstup: len http a https, bez mena a hesla, query a fragmentu, najviac 2 KB.
    pub fn host_url_verejna(&self) -> Option<String> {
        self.host_url.as_deref().and_then(verejna)
    }
    /// ReferrerUrl na výstup: rovnako (môže niesť sledovacie parametre).
    pub fn referrer_url_verejna(&self) -> Option<String> {
        self.referrer_url.as_deref().and_then(verejna)
    }
    /// Meno zóny po slovensky pre vety (0 až 4 podľa URLZONE); neznáma alebo chýbajúca zóna None.
    pub fn meno_zony(&self) -> Option<&'static str> {
        match self.zona {
            Some(0) => Some(tr!("tento počítač", "this computer")),
            Some(1) => Some(tr!("miestna sieť", "local intranet")),
            Some(2) => Some(tr!("dôveryhodné stránky", "trusted sites")),
            Some(3) => Some("internet"),
            Some(4) => Some(tr!("zakázané stránky", "restricted sites")),
            _ => None,
        }
    }

    /// Odkiaľ súbor prišiel bežnými slovami s číslom zóny: „z internetu (zóna 3)“ (do viet príkazového režimu).
    pub fn povod_zony(&self) -> Option<String> {
        let z = self.zona?;
        let s = match z {
            0 => tr!("z tohto počítača", "from this computer"),
            1 => tr!("z miestnej siete", "from the local intranet"),
            2 => tr!("z dôveryhodnej stránky", "from a trusted site"),
            3 => tr!("z internetu", "from the internet"),
            4 => tr!("zo zakázanej stránky", "from a restricted site"),
            _ => return None,
        };
        Some(tr!("{s} (zóna {z})", "{s} (zone {z})",))
    }
}

/// Adresa na výstup: len http:// a https://, inak None (about:internet, smeti z poškodeného prúdu).
pub fn verejna(url: &str) -> Option<String> {
    let schema = url.get(..8).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
    if !(schema.starts_with("http://") || schema == "https://") {
        return None;
    }
    let mut s = bez_query(url);
    if s.len() > STROP_ADRESY {
        let mut k = STROP_ADRESY;
        while !s.is_char_boundary(k) {
            k -= 1;
        }
        s.truncate(k);
        s.push('\u{2026}');
    }
    Some(s)
}

/// Adresa bez mena a hesla v autorite, bez query a fragmentu (schéma, doména, cesta).
pub fn bez_query(url: &str) -> String {
    let koniec = url.find(['?', '#']).unwrap_or(url.len());
    let url = &url[..koniec];
    if let Some(i) = url.find("://") {
        let zac = i + 3;
        let kon_autority = url[zac..].find('/').map(|j| zac + j).unwrap_or(url.len());
        if let Some(at) = url[zac..kon_autority].rfind('@') {
            return format!("{}{}", &url[..zac], &url[zac + at + 1..]);
        }
    }
    url.to_string()
}

/// Prečíta prúd Zone.Identifier. Chýbajúci alebo nečitateľný prúd = None (v JSON null),
/// prázdny prúd = Some s prázdnymi poľami.
pub fn citaj(subor: &Path) -> Option<Motw> {
    use std::io::Read;
    let mut cesta = subor.as_os_str().to_owned();
    cesta.push(":Zone.Identifier");
    let f = std::fs::File::open(&cesta).ok()?;
    let mut bajty = Vec::new();
    f.take(STROP as u64).read_to_end(&mut bajty).ok()?;
    Some(parsuj_bajty(&bajty))
}

/// Text prúdu z bajtov: UTF-16 LE s BOM, UTF-8 s BOM alebo bez neho (neplatné znaky nahradené).
pub fn parsuj_bajty(b: &[u8]) -> Motw {
    if let Some(zvysok) = b.strip_prefix(&[0xFF, 0xFE]) {
        let u: Vec<u16> = zvysok.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return parsuj(&String::from_utf16_lossy(&u));
    }
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    parsuj(&String::from_utf8_lossy(b))
}

/// Riadky kľúč=hodnota v sekcii [ZoneTransfer] (alebo pred prvou sekciou); CRLF aj LF, kľúče bez ohľadu na veľkosť písmen.
pub fn parsuj(text: &str) -> Motw {
    let mut m = Motw::default();
    let mut v_sekcii = true;
    for riadok in text.split('\n') {
        let r = riadok.trim_end_matches('\r').trim();
        if r.is_empty() || r.starts_with(';') {
            continue;
        }
        if r.starts_with('[') {
            v_sekcii = r.eq_ignore_ascii_case("[ZoneTransfer]");
            continue;
        }
        if !v_sekcii {
            continue;
        }
        let Some((k, h)) = r.split_once('=') else { continue };
        let (k, h) = (k.trim(), h.trim());
        if k.eq_ignore_ascii_case("ZoneId") {
            m.zona = h.parse().ok();
        } else if k.eq_ignore_ascii_case("HostUrl") {
            m.host_url = (!h.is_empty()).then(|| h.to_string());
        } else if k.eq_ignore_ascii_case("ReferrerUrl") {
            m.referrer_url = (!h.is_empty()).then(|| h.to_string());
        }
    }
    m
}

#[cfg(test)]
mod testy {
    use super::*;

    // Vymyslené adresy rovnakého tvaru ako z Firefoxu (žiadne skutočné zo Stiahnutých).
    const FIREFOX_CRLF: &str = "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://github.com/priklad/nastroj/releases/tag/v1.2.3\r\nHostUrl=https://release-assets.githubusercontent.com/github-production-release-asset/123456789/0f0e0d0c-1111-2222-3333-444455556666?sp=r&sv=2018-11-09&jwt=AAA.BBB.CCC&response-content-disposition=attachment%3B%20filename%3DNastroj-Setup.exe\r\n";

    #[test]
    fn crlf_z_firefoxu() {
        let m = parsuj(FIREFOX_CRLF);
        assert_eq!(m.zona, Some(3));
        assert_eq!(m.referrer_url.as_deref(), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.3"));
        assert!(m.host_url.as_deref().unwrap().contains("jwt="), "vnútorne ostáva celá adresa");
        assert_eq!(
            m.host_url_verejna().as_deref(),
            Some("https://release-assets.githubusercontent.com/github-production-release-asset/123456789/0f0e0d0c-1111-2222-3333-444455556666")
        );
        assert_eq!(m.meno_zony(), Some("internet"));
    }

    #[test]
    fn verejna_adresa_bez_mena_hesla_a_smeti() {
        // meno a heslo v autorite nesmú ísť na výstup (vymyslené)
        assert_eq!(bez_query("https://meno:heslo@priklad.sk/a.exe?x=1"), "https://priklad.sk/a.exe");
        assert_eq!(bez_query("https://meno@priklad.sk"), "https://priklad.sk");
        assert_eq!(bez_query("https://priklad.sk/cesta@v2/a.exe"), "https://priklad.sk/cesta@v2/a.exe", "@ v ceste ostane");
        let m = Motw { zona: Some(3), host_url: Some("https://a:b@priklad.sk/x".into()), referrer_url: Some("http://c@priklad.sk/?q".into()) };
        assert_eq!(m.host_url_verejna().as_deref(), Some("https://priklad.sk/x"));
        assert_eq!(m.referrer_url_verejna().as_deref(), Some("http://priklad.sk/"));
        // about:internet a text, ktorý nie je adresa, sa nevypíše
        assert_eq!(verejna("about:internet"), None);
        assert_eq!(verejna(&"A".repeat(65_536)), None);
        assert_eq!(verejna("javascript:alert(1)"), None);
        assert_eq!(verejna("HTTPS://Priklad.sk/a").as_deref(), Some("HTTPS://Priklad.sk/a"));
        // dlhá adresa sa skráti na 2 KB
        let dlha = format!("https://priklad.sk/{}", "č".repeat(5000));
        let v = verejna(&dlha).unwrap();
        assert!(v.len() <= STROP_ADRESY + 3 && v.ends_with('\u{2026}'));
        // neznáma zóna nemá meno
        assert_eq!(Motw::default().meno_zony(), None);
        assert_eq!(Motw { zona: Some(9), ..Default::default() }.meno_zony(), None);
        // vety bežnými slovami s číslom zóny (nie „zo zóny internet“)
        assert_eq!(Motw { zona: Some(3), ..Default::default() }.povod_zony().as_deref(), Some("z internetu (zóna 3)"));
        assert_eq!(Motw { zona: Some(1), ..Default::default() }.povod_zony().as_deref(), Some("z miestnej siete (zóna 1)"));
        assert_eq!(crate::jazyk::s_jazykom(true, || Motw { zona: Some(3), ..Default::default() }.povod_zony()).as_deref(), Some("from the internet (zone 3)"));
        assert_eq!(Motw { zona: Some(9), ..Default::default() }.povod_zony(), None);
        assert_eq!(Motw::default().povod_zony(), None);
    }

    #[test]
    fn lf_a_ine_poradie() {
        let m = parsuj("[ZoneTransfer]\nHostUrl=https://priklad.sk/subor.exe?x=1#y\nZoneId=3\n");
        assert_eq!(m.zona, Some(3));
        assert_eq!(m.host_url_verejna().as_deref(), Some("https://priklad.sk/subor.exe"));
        assert_eq!(m.referrer_url, None);
    }

    #[test]
    fn chybajuce_polia() {
        let m = parsuj("[ZoneTransfer]\r\nZoneId=3\r\n");
        assert_eq!(m, Motw { zona: Some(3), host_url: None, referrer_url: None });
        let m = parsuj("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=about:internet\r\n");
        assert_eq!(m.host_url.as_deref(), Some("about:internet"));
        let m = parsuj("[ZoneTransfer]\r\nZoneId=x\r\nHostUrl=\r\nLastWriterPackageFamilyName=Microsoft.ScreenSketch_8wekyb3d8bbwe\r\n");
        assert_eq!(m, Motw::default(), "zlé číslo a prázdna adresa sú null");
    }

    #[test]
    fn prazdny_prud() {
        assert_eq!(parsuj(""), Motw::default());
        assert_eq!(parsuj_bajty(&[]), Motw::default());
        assert_eq!(parsuj("\r\n\r\n"), Motw::default());
    }

    #[test]
    fn ina_sekcia_sa_ignoruje_a_bom() {
        let m = parsuj("[Ine]\nZoneId=4\n[zonetransfer]\nzoneid=2\n");
        assert_eq!(m.zona, Some(2));
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice(b"[ZoneTransfer]\r\nZoneId=3\r\n");
        assert_eq!(parsuj_bajty(&b).zona, Some(3));
        let mut u = vec![0xFF, 0xFE];
        for c in "[ZoneTransfer]\r\nZoneId=1\r\n".encode_utf16() {
            u.extend_from_slice(&c.to_le_bytes());
        }
        assert_eq!(parsuj_bajty(&u).zona, Some(1));
    }

    #[test]
    fn subor_s_prudom_prazdnym_a_bez_prudu() {
        let d = crate::testovaci_priecinok("zone");
        let s = d.join("s-prudom.exe.txt");
        std::fs::write(&s, b"obsah").unwrap();
        let mut prud = s.as_os_str().to_owned();
        prud.push(":Zone.Identifier");
        std::fs::write(&prud, FIREFOX_CRLF).unwrap();
        let m = citaj(&s).expect("prúd sa prečíta");
        assert_eq!(m.zona, Some(3));
        assert_eq!(m.referrer_url.as_deref(), Some("https://github.com/priklad/nastroj/releases/tag/v1.2.3"));

        let p = d.join("prazdny-prud.txt");
        std::fs::write(&p, b"obsah").unwrap();
        let mut prud = p.as_os_str().to_owned();
        prud.push(":Zone.Identifier");
        std::fs::write(&prud, b"").unwrap();
        assert_eq!(citaj(&p), Some(Motw::default()), "prázdny prúd nie je null");

        let b = d.join("bez-prudu.txt");
        std::fs::write(&b, b"obsah").unwrap();
        assert_eq!(citaj(&b), None, "chýbajúci prúd je null");
        assert_eq!(citaj(&d.join("neexistuje.txt")), None);
    }
}

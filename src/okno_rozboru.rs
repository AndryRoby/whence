// Okno rozboru jedného súboru (whence.exe --analyze <súbor>, z kontextového menu a z tlačidla Podrobnosti na karte)
// ukáže: hlavička so súborom, veľká pečať,
// skupiny Vydanie na GitHube, Podpis, Súbor a pôvod ako karty Nastavení Windows 11, tlačidlá Overiť odvolanie,
// Kopírovať (SHA-256) a Kopírovať ako JSON, päta s vetou, že súbor sa nespúšťa ani neposiela.
// Rozbor beží vo vlákne (rovnaké jadro ako príkazový režim), okno medzitým ukazuje priebeh. Overiť odvolanie spustí
// rozbor znova s kontrolou odvolania. Súbor sa nikdy nespúšťa, neotvára v inej appke, nerozbaľuje ani neposiela.
use crate::adresa::{Volby, Zdroj};
use crate::analyza::{self, Chyba};
use crate::json::cisty_text;
use crate::karta::{self, Stav};
use crate::okno::{kus, riadok, Akcia, Appka, Ovladac, Pata, Prvok, Riadok, Styl, TlacidloPaty};
use crate::podpis::{self, Odvolanie, Stav as PodpisStav};
use crate::vystup::{self, Rozbor};
use crate::w32::*;
use std::sync::mpsc;

pub const ID_ODVOLANIE: u32 = 1;
pub const ID_KOPIRUJ_SHA: u32 = 2;
pub const ID_KOPIRUJ_JSON: u32 = 3;
pub const ID_ZAVRIET: u32 = 4;
const WM_HOTOVO: u32 = WM_APP + 1;
const CASOVAC_SKOPIROVANE: usize = 9;

/// Stav rozboru v okne.
pub enum Beh {
    Bezi { faza: f32 },
    Hotovo(Box<Rozbor>),
    Chyba(String),
}

/// Údaje o súbore, ktoré okno ukáže hneď (len metadata, nič sa nečíta z obsahu).
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub meno: String,
    /// „Priečinok Stiahnuté“ alebo „Priečinok C:\Temp“.
    pub priecinok: String,
    pub velkost: Option<u64>,
    /// Čas vytvorenia súboru na disku („13. 12. 2026 o 10:41“).
    pub cas: Option<String>,
    /// Má súbor Mark of the Web (stiahnutý prehliadačom)?
    pub motw: bool,
}

/// Dátum a čas po slovensky alebo anglicky.
pub fn cas_text(c: &SYSTEMTIME) -> String {
    const MESIACE: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if crate::jazyk::en() {
        let m = MESIACE[(c.mesiac.clamp(1, 12) - 1) as usize];
        format!("{} {m} {} at {}:{:02}", c.den, c.rok, c.hodina, c.minuta)
    } else {
        format!("{}. {}. {} o {}:{:02}", c.den, c.mesiac, c.rok, c.hodina, c.minuta)
    }
}

pub fn meta(subor: &str) -> Meta {
    let cesta = std::path::absolute(subor).unwrap_or_else(|_| subor.into());
    let meno = cesta.file_name().map(|m| m.to_string_lossy().to_string()).unwrap_or_else(|| subor.to_string());
    let rodic = cesta.parent().map(|p| p.to_path_buf());
    let stiahnute = priecinok_stiahnute();
    let priecinok = match (&rodic, &stiahnute) {
        (Some(r), Some(s)) if r.as_os_str().eq_ignore_ascii_case(s.as_os_str()) => tr!("Priečinok Stiahnuté", "Downloads folder").to_string(),
        (Some(r), _) => tr!("Priečinok {}", "Folder {}", r.display()),
        _ => String::new(),
    };
    let md = std::fs::metadata(&cesta).ok();
    let velkost = md.as_ref().filter(|m| m.is_file()).map(|m| m.len());
    let cas = md.and_then(|m| m.created().ok()).and_then(miestny_cas).map(|c| cas_text(&c));
    let motw = crate::zone::citaj(&cesta).is_some();
    Meta { meno: cisty_text(&meno), priecinok: cisty_text(&priecinok), velkost, cas, motw }
}

/// Poznámka pod menom: „Priečinok Stiahnuté, 7 296 664 bajtov (7,0 MB), stiahnutý 13. 12. 2026 o 10:41“.
pub fn poznamka(m: &Meta) -> String {
    let mut casti: Vec<String> = Vec::new();
    if !m.priecinok.is_empty() {
        casti.push(m.priecinok.clone());
    }
    if let Some(v) = m.velkost {
        casti.push(format!("{} ({})", vystup::bajty(v), karta::velkost_kratko(v)));
    }
    if let Some(c) = &m.cas {
        casti.push(if m.motw { tr!("stiahnutý {}", "downloaded {}", c) } else { tr!("uložený {}", "saved {}", c) });
    }
    casti.join(", ")
}

pub struct OknoRozboru {
    pub subor: String,
    pub meta: Meta,
    pub beh: Beh,
    pub odvolanie: bool,
    pub skopirovane: Option<u32>,
    hwnd: HWND,
    poradie: u64,
    prijem: Option<mpsc::Receiver<(u64, Result<Rozbor, Chyba>)>>,
}

impl OknoRozboru {
    pub fn nove(subor: &str, odvolanie: bool) -> OknoRozboru {
        OknoRozboru { subor: subor.to_string(), meta: meta(subor), beh: Beh::Bezi { faza: 0.0 }, odvolanie, skopirovane: None, hwnd: 0, poradie: 0, prijem: None }
    }

    /// Hotové okno s pripraveným rozborom (pre --snapshot a testy).
    pub fn s_rozborom(meta: Meta, beh: Beh) -> OknoRozboru {
        OknoRozboru { subor: String::new(), meta, beh, odvolanie: false, skopirovane: None, hwnd: 0, poradie: 0, prijem: None }
    }

    /// Spustí rozbor vo vlákne; výsledok príde správou WM_HOTOVO. Starší výsledok sa zahodí podľa poradia.
    fn spusti_rozbor(&mut self) {
        self.poradie += 1;
        self.beh = Beh::Bezi { faza: 0.0 };
        let (tx, rx) = mpsc::channel();
        self.prijem = Some(rx);
        let (subor, odv, poradie, h) = (self.subor.clone(), self.odvolanie, self.poradie, self.hwnd);
        let en = crate::jazyk::en();
        let _ = std::thread::Builder::new().name("rozbor".into()).stack_size(1024 * 1024).spawn(move || {
            crate::jazyk::nastav(en);
            let r = analyza::rozober(&subor, &Volby::default(), odv, None);
            if tx.send((poradie, r)).is_ok() {
                unsafe { PostMessageW(h, WM_HOTOVO, 0, 0) };
            }
        });
    }
}

/// Text stavu podpisu.
fn slovo_podpisu(s: PodpisStav) -> &'static str {
    match s {
        PodpisStav::Platny => tr!("platný", "valid"),
        PodpisStav::Nepodpisany => tr!("nepodpísaný", "not signed"),
        PodpisStav::Neplatny => tr!("neplatný", "invalid"),
        PodpisStav::Nedoveryhodny => tr!("nedôveryhodný", "not trusted"),
    }
}

fn domena(url: &str) -> String {
    let bez = url.split_once("://").map(|x| x.1).unwrap_or(url);
    bez.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase()
}

/// Skupiny okna z hotového rozboru.
pub fn skupiny(r: &Rozbor, skopirovane: Option<u32>) -> Vec<Prvok> {
    let g = &r.github;
    let (kod, _, _) = crate::github::verdikt(g);
    let mut o = Vec::new();
    // Vydanie na GitHube
    o.push(Prvok::Skupina(tr!("Vydanie na GitHube", "Release on GitHub").into()));
    let repo = g.repo.clone().or_else(|| r.vydanie.repo.clone());
    let tag = g.tag.clone().or_else(|| r.vydanie.tag.clone());
    let mut vyd: Vec<Riadok> = Vec::new();
    match &repo {
        Some(rp) => {
            let rt = match &tag {
                Some(t) => format!("{rp}, {t}"),
                None => rp.clone(),
            };
            vyd.push(riadok(tr!("Repozitár a značka", "Repository and tag"), vec![kus(cisty_text(&rt), Styl::Text)]));
            let asset = g.asset.clone().or_else(|| r.vydanie.asset.clone());
            vyd.push(riadok(
                tr!("Súbor vo vydaní", "File in the release"),
                match asset {
                    Some(a) => vec![kus(cisty_text(&a), Styl::Text)],
                    None => vec![kus(tr!("nenašiel sa", "not found"), Styl::Text2)],
                },
            ));
            let digest = match &g.digest {
                Some(d) => {
                    let mut v = vec![kus(crate::github::kratky_digest(d), Styl::Mono), kus("  ", Styl::Text)];
                    match g.zhoda {
                        Some(true) => v.extend([kus("\u{E73E}", Styl::Znak(Stav::Zelena)), kus(tr!("zhoda", "match"), Styl::Ok)]),
                        Some(false) => v.extend([kus("\u{E711}", Styl::Znak(Stav::Cervena)), kus(tr!("nezhoda", "mismatch"), Styl::Zle)]),
                        None => v.push(kus(tr!("neporovnané", "not compared"), Styl::Text2)),
                    }
                    v
                }
                None if g.bez_digestu => vec![kus(tr!("GitHub ho pri tomto vydaní nezverejnil", "GitHub did not publish it for this release"), Styl::Text2)],
                None => vec![kus(tr!("nie je k dispozícii", "not available"), Styl::Text2)],
            };
            vyd.push(riadok(tr!("Digest z GitHubu", "Digest from GitHub"), digest));
            let zdroj = match g.zdroj.unwrap_or(r.vydanie.zdroj) {
                Zdroj::ReferrerUrl => Some((tr!("zo stránky, z ktorej si súbor sťahoval", "from the page you downloaded the file from"), tr!("(ReferrerUrl v Mark of the Web)", "(ReferrerUrl in the Mark of the Web)"))),
                Zdroj::HostUrl => Some((tr!("z adresy, z ktorej sa súbor stiahol", "from the address the file was downloaded from"), tr!("(HostUrl v Mark of the Web)", "(HostUrl in the Mark of the Web)"))),
                Zdroj::RepoId => Some((tr!("podľa čísla repozitára v adrese úložiska GitHubu", "by the repository number in the GitHub storage address"), tr!("(HostUrl v Mark of the Web)", "(HostUrl in the Mark of the Web)"))),
                Zdroj::Volby => Some((tr!("z volieb príkazu", "from the command options"), tr!("(--repo a --tag)", "(--repo and --tag)"))),
                Zdroj::Nic => None,
            };
            if let Some((a, b)) = zdroj {
                vyd.push(riadok(tr!("Ako sme našli vydanie", "How we found the release"), vec![kus(format!("{a} "), Styl::Text), kus(b, Styl::Text2)]));
            }
            // bez digestu dôvod povie už pečať a riadok Digest z GitHubu, tretí raz ho okno neopakuje
            if kod != 0 && !g.bez_digestu {
                if let Some(d) = &g.dovod {
                    vyd.push(riadok(tr!("Dôvod", "Reason"), vec![kus(cisty_text(d), Styl::Text)]));
                }
            }
            if let Some(p) = &g.poznamka {
                vyd.push(riadok(tr!("Poznámka", "Note"), vec![kus(cisty_text(p), Styl::Text)]));
            }
            if let (0, Some(c)) = (kod, &g.cache_veta) {
                vyd.push(riadok(tr!("Údaje o vydaní", "Release data"), vec![kus(cisty_text(c), Styl::Text2)]));
            }
        }
        None => {
            let d = g.dovod.as_deref().map(cisty_text).unwrap_or_else(|| tr!("Súbor nepochádza z vydania na GitHube.", "The file does not come from a GitHub release.").to_string());
            vyd.push(riadok(tr!("Vydanie", "Release"), vec![kus(d, Styl::Text)]));
        }
    }
    o.push(Prvok::Blok(vyd));

    // Podpis
    o.push(Prvok::Skupina(tr!("Podpis", "Signature").into()));
    let mut pod: Vec<Riadok> = Vec::new();
    match &r.podpis {
        Err(e) => pod.push(riadok(tr!("Stav", "Status"), vec![kus(tr!("nepodarilo sa overiť ", "could not be checked "), Styl::Text), kus(cisty_text(e), Styl::Text2)])),
        Ok(p) => {
            let dovod = podpis::zatried(p.hresult, p.odvolanie != Odvolanie::Neoverene).2;
            let mut stav = vec![kus(slovo_podpisu(p.stav), if matches!(p.stav, PodpisStav::Neplatny) { Styl::Zle } else { Styl::Text })];
            match (p.stav, dovod) {
                (PodpisStav::Platny, _) => {}
                (PodpisStav::Nepodpisany, None) => stav.push(kus(
                    tr!(" (súbor nemá vložený podpis Authenticode; podpis katalógom Whence neoveruje)", " (the file has no embedded Authenticode signature; Whence does not check catalog signatures)"),
                    Styl::Text2,
                )),
                (_, Some(d)) => stav.push(kus(format!(" ({d})"), Styl::Text2)),
                (_, None) => {}
            }
            pod.push(riadok(tr!("Stav", "Status"), stav));
            if let Some(v) = &p.vydavatel {
                let pozn = match (p.stav, p.novy_vydavatel) {
                    (PodpisStav::Platny, Some(true)) => tr!(" (prvýkrát na tomto počítači)", " (first time on this computer)"),
                    (PodpisStav::Platny, Some(false)) => tr!(" (videný už predtým)", " (seen before)"),
                    (PodpisStav::Platny, None) => "",
                    _ => tr!(" (neoverené meno z certifikátu)", " (unverified name from the certificate)"),
                };
                let mut h = vec![kus(cisty_text(v), Styl::Text)];
                if !pozn.is_empty() {
                    h.push(kus(pozn, Styl::Text2));
                }
                pod.push(riadok(tr!("Vydavateľ", "Publisher"), h));
            }
            if matches!(p.stav, PodpisStav::Platny | PodpisStav::Nedoveryhodny) {
                let (hodnota, tlacidlo): (Vec<_>, Option<&str>) = match p.odvolanie {
                    Odvolanie::Neoverene => (
                        vec![kus(tr!("neoverené ", "not checked "), Styl::Text), kus(tr!("(kontrola ide na server certifikačnej autority)", "(the check contacts the certificate authority server)"), Styl::Text2)],
                        Some(tr!("Overiť odvolanie", "Check revocation")),
                    ),
                    Odvolanie::Overene => (vec![kus(tr!("overené, certifikát nie je odvolaný", "checked, the certificate is not revoked"), Styl::Text)], None),
                    Odvolanie::Odvolany => (vec![kus(tr!("certifikát je odvolaný", "the certificate is revoked"), Styl::Zle)], None),
                    Odvolanie::Nedostupne => (
                        vec![kus(tr!("nepodarilo sa overiť ", "could not be checked "), Styl::Text), kus(tr!("(server certifikačnej autority nebol dostupný)", "(the certificate authority server was not reachable)"), Styl::Text2)],
                        Some(tr!("Skúsiť znova", "Try again")),
                    ),
                };
                let mut rd = riadok(tr!("Odvolanie certifikátu", "Certificate revocation"), hodnota);
                if let Some(t) = tlacidlo {
                    rd.ovladac = Ovladac::Tlacidlo { id: ID_ODVOLANIE, text: t.into(), ikona: None };
                }
                pod.push(rd);
            }
        }
    }
    o.push(Prvok::Blok(pod));

    // Súbor a pôvod
    o.push(Prvok::Skupina(tr!("Súbor a pôvod", "File and origin").into()));
    let mut sub: Vec<Riadok> = Vec::new();
    let mut sha = riadok("SHA-256", vec![kus(r.sha256.clone(), Styl::Mono)]);
    sha.ovladac = if skopirovane == Some(ID_KOPIRUJ_SHA) {
        Ovladac::Tlacidlo { id: ID_KOPIRUJ_SHA, text: tr!("Skopírované", "Copied").into(), ikona: Some("\u{E73E}") }
    } else {
        Ovladac::Tlacidlo { id: ID_KOPIRUJ_SHA, text: tr!("Kopírovať", "Copy").into(), ikona: Some("\u{E8C8}") }
    };
    sub.push(sha);
    match &r.motw {
        None => sub.push(riadok(
            tr!("Zóna", "Zone"),
            vec![kus(tr!("bez Mark of the Web ", "no Mark of the Web "), Styl::Text), kus(tr!("(nevie sa, odkiaľ súbor prišiel)", "(where the file came from is unknown)"), Styl::Text2)],
        )),
        Some(m) => {
            let zona = match (m.meno_zony(), m.zona) {
                (Some(z), Some(n)) => vec![kus(format!("{} ", prvym_velkym(z)), Styl::Text), kus(tr!("(Mark of the Web, zóna {})", "(Mark of the Web, zone {})", n), Styl::Text2)],
                _ => vec![kus(tr!("neuvedená ", "not stated "), Styl::Text), kus("(Mark of the Web)", Styl::Text2)],
            };
            sub.push(riadok(tr!("Zóna", "Zone"), zona));
            if let Some(h) = m.host_url_verejna() {
                let d = domena(&h);
                let mut v = vec![kus(cisty_text(&d), Styl::Text)];
                if d == "release-assets.githubusercontent.com" || d == "objects.githubusercontent.com" {
                    v.push(kus(tr!(" (úložisko GitHubu po presmerovaní)", " (GitHub storage after redirect)"), Styl::Text2));
                }
                sub.push(riadok(tr!("Stiahnuté z", "Downloaded from"), v));
            }
        }
    }
    o.push(Prvok::Blok(sub));
    o
}

fn prvym_velkym(t: &str) -> String {
    let mut c = t.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Celý obsah okna.
pub fn obsah_okna(meta: &Meta, beh: &Beh, skopirovane: Option<u32>) -> Vec<Prvok> {
    let mut o = vec![Prvok::Subor { meno: meta.meno.clone(), pozn: poznamka(meta) }];
    match beh {
        Beh::Bezi { faza } => o.push(Prvok::Priebeh {
            titul: tr!("Overujem súbor", "Checking the file").into(),
            veta: tr!(
                "Počítam SHA-256, overujem podpis a pýtam sa GitHubu na vydanie. Súbor sa pri tom nespúšťa.",
                "Computing SHA-256, checking the signature and asking GitHub about the release. The file is not run."
            )
            .into(),
            faza: *faza,
        }),
        Beh::Chyba(v) => o.push(Prvok::Pecat { stav: Stav::Siva, titul: tr!("Súbor sa nedá overiť", "The file cannot be checked").into(), veta: cisty_text(v) }),
        Beh::Hotovo(r) => {
            let k = karta::z_rozboru(r);
            o.push(Prvok::Pecat { stav: k.stav, titul: k.titul, veta: k.veta });
            o.extend(skupiny(r, skopirovane));
        }
    }
    o
}

pub fn pata_okna(beh: &Beh, skopirovane: Option<u32>) -> Pata {
    let mut tl = Vec::new();
    if matches!(beh, Beh::Hotovo(_)) {
        let (text, ikona) = if skopirovane == Some(ID_KOPIRUJ_JSON) { (tr!("Skopírované", "Copied"), "\u{E73E}") } else { (tr!("Kopírovať ako JSON", "Copy as JSON"), "\u{E8C8}") };
        tl.push(TlacidloPaty { id: ID_KOPIRUJ_JSON, text: text.into(), ikona: Some(ikona), akcent: false });
    }
    tl.push(TlacidloPaty { id: ID_ZAVRIET, text: tr!("Zavrieť", "Close").into(), ikona: None, akcent: true });
    Pata {
        napoveda: tr!(
            "Whence súbor nespúšťa, nerozbaľuje ani nikam neposiela. Na GitHub ide len vlastník, repozitár a značka.",
            "Whence never runs, unpacks or uploads the file. Only the owner, repository and tag go to GitHub."
        )
        .into(),
        tlacidla: tl,
    }
}

impl Appka for OknoRozboru {
    fn titul(&self) -> String {
        tr!("Whence", "Whence").into()
    }
    fn sirka(&self) -> i32 {
        700
    }
    fn obsah(&self) -> Vec<Prvok> {
        obsah_okna(&self.meta, &self.beh, self.skopirovane)
    }
    fn pata(&self) -> Pata {
        pata_okna(&self.beh, self.skopirovane)
    }
    fn start(&mut self, h: HWND) {
        self.hwnd = h;
        if !self.subor.is_empty() {
            self.spusti_rozbor();
        }
    }
    fn animuje(&self) -> bool {
        matches!(self.beh, Beh::Bezi { .. })
    }
    fn tik(&mut self) -> bool {
        if let Beh::Bezi { faza } = &mut self.beh {
            *faza = (*faza + 0.02) % 1.0;
            return true;
        }
        false
    }
    fn klik(&mut self, id: u32, h: HWND) -> Akcia {
        match id {
            ID_ZAVRIET => Akcia::Zavri,
            ID_ODVOLANIE => {
                self.odvolanie = true;
                self.spusti_rozbor();
                Akcia::Prekresli
            }
            ID_KOPIRUJ_SHA | ID_KOPIRUJ_JSON => {
                let Beh::Hotovo(r) = &self.beh else { return Akcia::Nic };
                let text = if id == ID_KOPIRUJ_SHA { r.sha256.clone() } else { vystup::json_text(r) };
                if do_schranky(h, &text) {
                    self.skopirovane = Some(id);
                    unsafe { SetTimer(h, CASOVAC_SKOPIROVANE, 2000, std::ptr::null()) };
                }
                Akcia::Prekresli
            }
            _ => Akcia::Nic,
        }
    }
    fn sprava(&mut self, m: u32, w: WPARAM, _l: LPARAM) -> bool {
        match m {
            WM_HOTOVO => {
                let Some(rx) = &self.prijem else { return false };
                let mut zmena = false;
                while let Ok((poradie, r)) = rx.try_recv() {
                    if poradie != self.poradie {
                        continue;
                    }
                    self.beh = match r {
                        Ok(r) => Beh::Hotovo(Box::new(r)),
                        Err(e) => Beh::Chyba(e.veta),
                    };
                    zmena = true;
                }
                zmena
            }
            WM_TIMER if w == CASOVAC_SKOPIROVANE => {
                unsafe { KillTimer(self.hwnd, CASOVAC_SKOPIROVANE) };
                self.skopirovane = None;
                true
            }
            _ => false,
        }
    }
}

/// Spustí okno rozboru; vráti kód procesu.
pub fn spusti(subor: &str, odvolanie: bool) -> i32 {
    crate::okno::spusti(Box::new(OknoRozboru::nove(subor, odvolanie)))
}

/// Ukážkové okno pre --snapshot: analysis-green (vymyslené vydanie s Mark of the Web),
/// analysis-red (pozmenená kópia), analysis-progress.
pub fn ukazka(scena: &str) -> Option<OknoRozboru> {
    let karta_scena = match scena {
        "analysis-green" | "analysis-progress" => "card-green",
        "analysis-red" => "card-red",
        "analysis-grey" => "card-grey",
        "analysis-grey-signature" => "card-grey-signature",
        _ => return None,
    };
    let mut r = karta::ukazka(karta_scena)?;
    if !scena.starts_with("analysis-grey") {
        // tvar Mark of the Web z Firefoxu (vymyslené UUID), zdroj vydania zo stránky odkazu
        r.motw = Some(crate::zone::parsuj(
            "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://github.com/example-org/sample-notes/releases/tag/v2.4.1\r\nHostUrl=https://release-assets.githubusercontent.com/github-production-release-asset/123456789/00000000-0000-4000-8000-000000000000?sp=r&sig=PRIKLAD\r\n",
        ));
        r.github.zdroj = Some(Zdroj::ReferrerUrl);
    }
    let meta = Meta {
        meno: r.meno.clone(),
        priecinok: tr!("Priečinok Stiahnuté", "Downloads folder").into(),
        velkost: Some(r.velkost),
        cas: Some(cas_text(&SYSTEMTIME { rok: 2026, mesiac: 12, den: 13, hodina: 10, minuta: 41, ..Default::default() })),
        motw: r.motw.is_some(),
    };
    let beh = if scena == "analysis-progress" { Beh::Bezi { faza: 0.45 } } else { Beh::Hotovo(Box::new(r)) };
    Some(OknoRozboru::s_rozborom(meta, beh))
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::jazyk::s_jazykom;

    fn texty(p: &[Prvok]) -> Vec<String> {
        let mut o = Vec::new();
        for x in p {
            match x {
                Prvok::Subor { meno, pozn } | Prvok::Appka { meno, pozn } => o.extend([meno.clone(), pozn.clone()]),
                Prvok::Pecat { titul, veta, .. } | Prvok::Priebeh { titul, veta, .. } => o.extend([titul.clone(), veta.clone()]),
                Prvok::Skupina(t) => o.push(t.clone()),
                Prvok::Blok(r) => {
                    for r in r {
                        o.push(r.kluc.clone());
                        o.push(r.hodnota.iter().map(|k| k.text.as_str()).collect());
                        if let Ovladac::Tlacidlo { text, .. } = &r.ovladac {
                            o.push(text.clone());
                        }
                    }
                }
            }
        }
        o
    }

    #[test]
    fn zelena() {
        s_jazykom(false, || {
            let ok = ukazka("analysis-green").unwrap();
            let p = ok.obsah();
            let t = texty(&p);
            assert_eq!(t[0], "SampleNotes-Setup-x64.exe");
            assert_eq!(t[1], "Priečinok Stiahnuté, 7\u{a0}296\u{a0}664 bajtov (7,0 MB), stiahnutý 13. 12. 2026 o 10:41");
            assert_eq!(t[2], "Originál vydania");
            assert!(t[3].ends_with("To ešte neznamená, že je program bezpečný."), "{}", t[3]);
            for ocakavane in [
                "Vydanie na GitHube",
                "Repozitár a značka",
                "example-org/sample-notes, v2.4.1",
                "Súbor vo vydaní",
                "sha256:567865a7…cb4ada  \u{E73E}zhoda",
                "zo stránky, z ktorej si súbor sťahoval (ReferrerUrl v Mark of the Web)",
                "Podpis",
                "platný",
                "Example Publisher (videný už predtým)",
                "neoverené (kontrola ide na server certifikačnej autority)",
                "Overiť odvolanie",
                "Súbor a pôvod",
                "567865a7772d17f9522809dbf3239319be04c153928c23d690823755a0cb4ada",
                "Kopírovať",
                "Internet (Mark of the Web, zóna 3)",
                "release-assets.githubusercontent.com (úložisko GitHubu po presmerovaní)",
            ] {
                assert!(t.iter().any(|x| x == ocakavane), "chýba „{ocakavane}“ v {t:#?}");
            }
            // adresa s podpisom (sig) sa nikde neukáže
            assert!(!t.iter().any(|x| x.contains("sig=") || x.contains("PRIKLAD")));
            let pata = ok.pata();
            assert_eq!(pata.tlacidla.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Kopírovať ako JSON", "Zavrieť"]);
            assert!(pata.napoveda.contains("nespúšťa"));
        });
    }

    #[test]
    fn cervena_a_priebeh_a_chyba() {
        s_jazykom(false, || {
            let t = texty(&ukazka("analysis-red").unwrap().obsah());
            assert!(t.contains(&"Nesedí s vydaním, nespúšťaj".to_string()));
            assert!(t.iter().any(|x| x.contains("nezhoda")));
            assert!(t.iter().any(|x| x.starts_with("neplatný (súbor sa po podpísaní zmenil)")), "{t:#?}");
            assert!(!t.iter().any(|x| x == "Overiť odvolanie"), "pri neplatnom podpise sa odvolanie neoveruje");
            assert!(t.iter().any(|x| x == "Example Publisher (neoverené meno z certifikátu)"), "{t:#?}");
            // sivá bez digestu: dôvod len v pečati a v riadku Digest z GitHubu, riadok Dôvod nie je; skutočný SHA-256
            let s = texty(&ukazka("analysis-grey").unwrap().obsah());
            assert!(!s.iter().any(|x| x == "Dôvod"), "{s:#?}");
            assert!(s.iter().any(|x| x == "GitHub ho pri tomto vydaní nezverejnil"));
            assert!(s.iter().any(|x| x == "5f1011e4cdc0d0d4f482e0d036cb93c24c0d12ae1ab40f32bdd6b11449522668"), "{s:#?}");
            let pr = ukazka("analysis-progress").unwrap();
            assert!(pr.animuje());
            assert!(matches!(pr.obsah()[1], Prvok::Priebeh { .. }));
            assert_eq!(pr.pata().tlacidla.len(), 1, "počas rozboru sa nedá kopírovať JSON");
            let ch = OknoRozboru::s_rozborom(Meta::default(), Beh::Chyba("Súbor X neexistuje.".into()));
            assert!(matches!(&ch.obsah()[1], Prvok::Pecat { stav: Stav::Siva, .. }));
        });
    }

    #[test]
    fn anglicky_a_bez_pomlciek() {
        for en in [false, true] {
            s_jazykom(en, || {
                for sc in ["analysis-green", "analysis-red", "analysis-grey", "analysis-progress"] {
                    let o = ukazka(sc).unwrap();
                    let mut t = texty(&o.obsah());
                    t.push(o.pata().napoveda);
                    for x in &t {
                        assert!(!x.contains(['\u{2013}', '\u{2014}']), "{sc}: pomlčka v {x}");
                        let bez = x.replace("To ešte neznamená, že je program bezpečný.", "").replace("That does not mean the program is safe.", "");
                        assert!(!bez.to_lowercase().contains("bezpečn") && !bez.to_lowercase().contains("safe"), "{sc}: {x}");
                    }
                    if en && sc == "analysis-green" {
                        assert!(t.contains(&"Release on GitHub".to_string()), "{t:#?}");
                        assert!(t.iter().any(|x| x.contains("That does not mean the program is safe.")), "{t:#?}");
                    }
                }
            });
        }
    }

    #[test]
    fn poznamka_bez_casu_a_mimo_stiahnutych() {
        s_jazykom(false, || {
            let m = Meta { meno: "a.exe".into(), priecinok: r"Priečinok C:\Temp".into(), velkost: Some(1), cas: None, motw: false };
            assert_eq!(poznamka(&m), "Priečinok C:\\Temp, 1 bajt (1 B)");
            let m = Meta { cas: Some("1. 1. 2027 o 8:05".into()), ..m };
            assert!(poznamka(&m).ends_with("uložený 1. 1. 2027 o 8:05"));
        });
        let c = SYSTEMTIME { rok: 2027, mesiac: 1, den: 1, hodina: 8, minuta: 5, ..Default::default() };
        assert_eq!(s_jazykom(false, || cas_text(&c)), "1. 1. 2027 o 8:05");
        assert_eq!(s_jazykom(true, || cas_text(&c)), "1 Jan 2027 at 8:05");
    }
}

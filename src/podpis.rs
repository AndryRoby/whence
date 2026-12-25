// Podpis Authenticode cez WinVerifyTrust (wintrust.dll, WINTRUST_ACTION_GENERIC_VERIFY_V2, bez okien).
// Predvolene bez kontroly odvolania a bez sťahovania čohokoľvek (WTD_REVOKE_NONE, WTD_REVOCATION_CHECK_NONE,
// WTD_CACHE_ONLY_URL_RETRIEVAL), s --revocation WTD_REVOKE_WHOLECHAIN (ide na servery certifikačnej autority).
// Vydavateľ: WTHelperProvDataFromStateData, WTHelperGetProvSignerFromChain, CertGetNameStringW (crypt32.dll).
// Overuje sa len vložený podpis. Súbory podpísané katalógom (systémové súbory
// Windows, napríklad notepad.exe) Whence poctivo hlási ako „bez vloženého podpisu“, katalóg (CryptCATAdmin) neoveruje.
// Súbor sa len číta (WinVerifyTrust počíta hash obrazu), nikdy sa nespúšťa.
#![allow(non_snake_case)]
use crate::json::{self, J};
use std::ffi::c_void;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stav {
    Platny,
    Nepodpisany,
    Neplatny,
    Nedoveryhodny,
}

impl Stav {
    pub fn kod(self) -> &'static str {
        match self {
            Stav::Platny => "valid",
            Stav::Nepodpisany => "unsigned",
            Stav::Neplatny => "invalid",
            Stav::Nedoveryhodny => "untrusted",
        }
    }
}

/// Stav kontroly odvolania certifikátu (do JSON ako podpis.odvolanie).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Odvolanie {
    /// Bez --revocation (predvolené): nič nešlo na sieť.
    Neoverene,
    /// S --revocation a reťaz nie je odvolaná.
    Overene,
    /// S --revocation: certifikát je odvolaný.
    Odvolany,
    /// S --revocation: server autority nebol dostupný.
    Nedostupne,
}

impl Odvolanie {
    pub fn kod(self) -> &'static str {
        match self {
            Odvolanie::Neoverene => "not_checked",
            Odvolanie::Overene => "checked",
            Odvolanie::Odvolany => "revoked",
            Odvolanie::Nedostupne => "unavailable",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Podpis {
    pub stav: Stav,
    pub vydavatel: Option<String>,
    pub odvolanie: Odvolanie,
    /// Vydavateľa Whence na tomto počítači ešte nevidel (len pri platnom podpise, inak None).
    pub novy_vydavatel: Option<bool>,
    /// Návratová hodnota WinVerifyTrust (0 = platný).
    pub hresult: u32,
    /// Veta o podpise po slovensky.
    pub veta: String,
}

pub const TRUST_E_NOSIGNATURE: u32 = 0x800B_0100;
pub const TRUST_E_SUBJECT_FORM_UNKNOWN: u32 = 0x800B_0003;
pub const TRUST_E_PROVIDER_UNKNOWN: u32 = 0x800B_0001;
pub const TRUST_E_ACTION_UNKNOWN: u32 = 0x800B_0002;
pub const TRUST_E_SUBJECT_NOT_TRUSTED: u32 = 0x800B_0004;
pub const TRUST_E_EXPLICIT_DISTRUST: u32 = 0x800B_0111;
pub const TRUST_E_BAD_DIGEST: u32 = 0x8009_6010;
pub const TRUST_E_MALFORMED_SIGNATURE: u32 = 0x8009_6011;
pub const TRUST_E_CERT_SIGNATURE: u32 = 0x8009_6004;
pub const TRUST_E_NO_SIGNER_CERT: u32 = 0x8009_6002;
pub const TRUST_E_TIME_STAMP: u32 = 0x8009_6005;
pub const NTE_BAD_SIGNATURE: u32 = 0x8009_0006;
pub const CRYPT_E_BAD_MSG: u32 = 0x8009_200D;
pub const CRYPT_E_NO_MATCH: u32 = 0x8009_2009;
pub const CERT_E_EXPIRED: u32 = 0x800B_0101;
pub const CERT_E_UNTRUSTEDROOT: u32 = 0x800B_0109;
pub const CERT_E_CHAINING: u32 = 0x800B_010A;
pub const CERT_E_REVOKED: u32 = 0x800B_010C;
pub const CERT_E_UNTRUSTEDTESTROOT: u32 = 0x800B_010D;
pub const CERT_E_WRONG_USAGE: u32 = 0x800B_0110;
pub const CRYPT_E_REVOKED: u32 = 0x8009_2010;
pub const CRYPT_E_NO_REVOCATION_CHECK: u32 = 0x8009_2012;
pub const CRYPT_E_REVOCATION_OFFLINE: u32 = 0x8009_2013;
pub const CRYPT_E_SECURITY_SETTINGS: u32 = 0x8009_2026;

/// Zatriedenie návratovej hodnoty WinVerifyTrust: (stav, odvolanie, dôvod pri chybe).
pub fn zatried(hr: u32, s_odvolanim: bool) -> (Stav, Odvolanie, Option<&'static str>) {
    let ok_odv = if s_odvolanim { Odvolanie::Overene } else { Odvolanie::Neoverene };
    // pri nepodpísanom, neplatnom alebo nedôveryhodnom podpise sa odvolanie neoverí ani s --revocation
    let bez_odv = Odvolanie::Neoverene;
    match hr {
        0 => (Stav::Platny, ok_odv, None),
        TRUST_E_NOSIGNATURE | TRUST_E_PROVIDER_UNKNOWN | TRUST_E_ACTION_UNKNOWN => (Stav::Nepodpisany, bez_odv, None),
        TRUST_E_SUBJECT_FORM_UNKNOWN => (Stav::Nepodpisany, bez_odv, Some(tr!("tento typ súboru vložený podpis nenesie", "this file type carries no embedded signature"))),
        TRUST_E_BAD_DIGEST => (Stav::Neplatny, bez_odv, Some(tr!("súbor sa po podpísaní zmenil", "the file changed after it was signed"))),
        TRUST_E_MALFORMED_SIGNATURE | CRYPT_E_BAD_MSG => (Stav::Neplatny, bez_odv, Some(tr!("podpis je poškodený", "the signature is damaged"))),
        TRUST_E_CERT_SIGNATURE | NTE_BAD_SIGNATURE => (Stav::Neplatny, bez_odv, Some(tr!("podpis certifikátu nesedí", "the certificate signature does not match"))),
        TRUST_E_NO_SIGNER_CERT | CRYPT_E_NO_MATCH => (Stav::Neplatny, bez_odv, Some(tr!("chýba certifikát podpisovateľa", "the signer certificate is missing"))),
        // Bez --revocation Whence odvolanie neoveruje, pole odvolanie je vtedy vždy „neoverene“;
        // keď Windows aj tak nahlási odvolanie z uloženého zoznamu, povie to stav a dôvod.
        CERT_E_REVOKED | CRYPT_E_REVOKED if s_odvolanim => {
            (Stav::Nedoveryhodny, Odvolanie::Odvolany, Some(tr!("certifikát vydavateľa bol odvolaný", "the publisher certificate was revoked")))
        }
        CERT_E_REVOKED | CRYPT_E_REVOKED => {
            (Stav::Nedoveryhodny, bez_odv, Some(tr!("Windows hlási, že certifikát vydavateľa bol odvolaný", "Windows reports that the publisher certificate was revoked")))
        }
        CRYPT_E_REVOCATION_OFFLINE | CRYPT_E_NO_REVOCATION_CHECK if s_odvolanim => {
            (Stav::Platny, Odvolanie::Nedostupne, Some(tr!("server certifikačnej autority nebol dostupný", "the certificate authority server was not reachable")))
        }
        CRYPT_E_REVOCATION_OFFLINE | CRYPT_E_NO_REVOCATION_CHECK => (Stav::Platny, bez_odv, None),
        CERT_E_UNTRUSTEDROOT | CERT_E_UNTRUSTEDTESTROOT => {
            (Stav::Nedoveryhodny, bez_odv, Some(tr!("koreňový certifikát nie je na tomto počítači dôveryhodný", "the root certificate is not trusted on this computer")))
        }
        CERT_E_CHAINING => (Stav::Nedoveryhodny, bez_odv, Some(tr!("reťaz certifikátov sa nedá poskladať bez siete", "the certificate chain cannot be built without the network"))),
        CERT_E_EXPIRED | TRUST_E_TIME_STAMP => (
            Stav::Nedoveryhodny,
            bez_odv,
            Some(tr!("certifikát vypršal a podpis nemá platnú časovú pečiatku", "the certificate expired and the signature has no valid timestamp")),
        ),
        CERT_E_WRONG_USAGE => (Stav::Nedoveryhodny, bez_odv, Some(tr!("certifikát nie je určený na podpisovanie programov", "the certificate is not meant for code signing"))),
        TRUST_E_EXPLICIT_DISTRUST | TRUST_E_SUBJECT_NOT_TRUSTED => {
            (Stav::Nedoveryhodny, bez_odv, Some(tr!("certifikát je vo Windows výslovne nedôveryhodný", "the certificate is explicitly distrusted in Windows")))
        }
        CRYPT_E_SECURITY_SETTINGS => (Stav::Nedoveryhodny, bez_odv, Some(tr!("nastavenia zabezpečenia Windows podpis neprijali", "Windows security settings rejected the signature"))),
        _ => (Stav::Nedoveryhodny, bez_odv, Some(tr!("Windows podpis neprijali", "Windows rejected the signature"))),
    }
}

/// Veta o podpise; bez --revocation vždy „odvolanie certifikátu neoverené“ pri existujúcom podpise.
pub fn veta(stav: Stav, vydavatel: Option<&str>, odv: Odvolanie, dovod: Option<&str>, hr: u32, novy: Option<bool>) -> String {
    let v = vydavatel.map(|v| tr!(", vydavateľ {v}", ", publisher {v}",)).unwrap_or_default();
    // pri neplatnom a nedôveryhodnom podpise meno z certifikátu nie je overený vydavateľ (JSON ho má len vo
    // vydavatel_neovereny), veta to musí povedať, inak by meno známeho vydavateľa pôsobilo ako potvrdenie
    let v_neoverene = vydavatel
        .map(|v| tr!(", meno v certifikáte {v} (neoverené)", ", name in the certificate {v} (unverified)",))
        .unwrap_or_default();
    let neprijali = tr!("Windows ho neprijali", "Windows rejected it");
    let mut s = match stav {
        Stav::Platny => tr!("Podpis je platný{v}.", "The signature is valid{v}.",),
        Stav::Nepodpisany => match dovod {
            Some(d) => tr!("Súbor nemá vložený podpis Authenticode, {d}.", "The file has no embedded Authenticode signature, {d}.",),
            None => tr!(
                "Súbor nemá vložený podpis Authenticode. Podpis katalógom (systémové súbory Windows) Whence neoveruje.",
                "The file has no embedded Authenticode signature. Whence does not check catalog signatures (Windows system files)."
            )
            .to_string(),
        },
        Stav::Neplatny => tr!("Podpis je neplatný, {}{}.", "The signature is invalid, {}{}.", dovod.unwrap_or(neprijali), v_neoverene),
        Stav::Nedoveryhodny => tr!("Podpis nie je dôveryhodný, {} (kód 0x{:08X}){}.", "The signature is not trusted, {} (code 0x{:08X}){}.", dovod.unwrap_or(neprijali), hr, v_neoverene),
    };
    if stav != Stav::Nepodpisany {
        s.push_str(match odv {
            Odvolanie::Neoverene => tr!(" Odvolanie certifikátu neoverené.", " Certificate revocation not checked."),
            Odvolanie::Overene => tr!(" Odvolanie certifikátu overené, certifikát odvolaný nie je.", " Certificate revocation checked, the certificate is not revoked."),
            Odvolanie::Odvolany => tr!(" Certifikát je odvolaný.", " The certificate is revoked."),
            Odvolanie::Nedostupne => tr!(
                " Odvolanie certifikátu sa nepodarilo overiť, server certifikačnej autority nebol dostupný.",
                " Certificate revocation could not be checked, the certificate authority server was not reachable."
            ),
        });
    }
    if novy == Some(true) {
        s.push_str(tr!(" Tohto vydavateľa Whence na tomto počítači vidí prvýkrát.", " Whence sees this publisher for the first time on this computer."));
    }
    s
}

// --- FFI -------------------------------------------------------------------------------------------------------
#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

/// WINTRUST_ACTION_GENERIC_VERIFY_V2 {00AAC56B-CD44-11d0-8CC2-00C04FC295EE}
const WINTRUST_ACTION_GENERIC_VERIFY_V2: Guid =
    Guid { d1: 0x00AA_C56B, d2: 0xCD44, d3: 0x11d0, d4: [0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE] };

#[repr(C)]
struct WintrustFileInfo {
    cb_struct: u32,
    pcwsz_file_path: *const u16,
    h_file: isize,
    pg_known_subject: *const Guid,
}

#[repr(C)]
struct WintrustData {
    cb_struct: u32,
    p_policy_callback_data: *mut c_void,
    p_sip_client_data: *mut c_void,
    dw_ui_choice: u32,
    fdw_revocation_checks: u32,
    dw_union_choice: u32,
    p_file: *mut WintrustFileInfo,
    dw_state_action: u32,
    h_wvt_state_data: isize,
    pwsz_url_reference: *mut u16,
    dw_prov_flags: u32,
    dw_ui_context: u32,
    p_signature_settings: *mut c_void,
}

/// CRYPT_PROVIDER_SGNR, len začiatok po pasCertChain (ďalšie polia sa nečítajú).
#[repr(C)]
struct ProviderSgnr {
    cb_struct: u32,
    sft_verify_as_of: [u32; 2],
    cs_cert_chain: u32,
    pas_cert_chain: *const ProviderCert,
}

/// CRYPT_PROVIDER_CERT, len začiatok po pCert.
#[repr(C)]
struct ProviderCert {
    cb_struct: u32,
    p_cert: *const c_void,
}

const WTD_UI_NONE: u32 = 2;
const WTD_REVOKE_NONE: u32 = 0;
const WTD_REVOKE_WHOLECHAIN: u32 = 1;
const WTD_CHOICE_FILE: u32 = 1;
const WTD_STATEACTION_VERIFY: u32 = 1;
const WTD_STATEACTION_CLOSE: u32 = 2;
const WTD_REVOCATION_CHECK_NONE: u32 = 0x10;
const WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT: u32 = 0x80;
const WTD_CACHE_ONLY_URL_RETRIEVAL: u32 = 0x1000;
const WTD_DISABLE_MD2_MD4: u32 = 0x2000;
const CERT_NAME_SIMPLE_DISPLAY_TYPE: u32 = 4;

#[link(name = "wintrust")]
extern "system" {
    fn WinVerifyTrust(hwnd: isize, action: *const Guid, data: *mut c_void) -> i32;
    fn WTHelperProvDataFromStateData(state: isize) -> *mut c_void;
    fn WTHelperGetProvSignerFromChain(prov: *mut c_void, signer: u32, counter: i32, idx_counter: u32) -> *const ProviderSgnr;
}

#[link(name = "crypt32")]
extern "system" {
    fn CertGetNameStringW(cert: *const c_void, typ: u32, priznaky: u32, typ_para: *const c_void, buf: *mut u16, cch: u32) -> u32;
}

/// Meno vydavateľa z prvého certifikátu reťaze podpisovateľa.
unsafe fn vydavatel_zo_stavu(stav: isize) -> Option<String> {
    if stav == 0 {
        return None;
    }
    let prov = WTHelperProvDataFromStateData(stav);
    if prov.is_null() {
        return None;
    }
    let sgnr = WTHelperGetProvSignerFromChain(prov, 0, 0, 0);
    if sgnr.is_null() || (*sgnr).cs_cert_chain == 0 || (*sgnr).pas_cert_chain.is_null() {
        return None;
    }
    let cert = (*(*sgnr).pas_cert_chain).p_cert;
    if cert.is_null() {
        return None;
    }
    let mut buf = [0u16; 512];
    let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), buf.as_mut_ptr(), buf.len() as u32);
    if n <= 1 {
        return None;
    }
    let m = String::from_utf16_lossy(&buf[..(n as usize - 1).min(buf.len())]);
    let m = m.trim().to_string();
    (!m.is_empty()).then_some(m)
}

/// Surové overenie: (návratová hodnota WinVerifyTrust, vydavateľ). Súbor sa otvára so zdieľaním, len na čítanie.
pub fn over_surovo(cesta: &Path, s_odvolanim: bool) -> std::io::Result<(u32, Option<String>)> {
    use std::os::windows::io::AsRawHandle;
    let subor = crate::sha::otvor_zdielane(cesta)?;
    let siroka = crate::ffi::siroka_cesta(cesta);
    let mut info = WintrustFileInfo {
        cb_struct: std::mem::size_of::<WintrustFileInfo>() as u32,
        pcwsz_file_path: siroka.as_ptr(),
        h_file: subor.as_raw_handle() as isize,
        pg_known_subject: std::ptr::null(),
    };
    let (revoke, prov) = if s_odvolanim {
        (WTD_REVOKE_WHOLECHAIN, WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT | WTD_DISABLE_MD2_MD4)
    } else {
        (WTD_REVOKE_NONE, WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_DISABLE_MD2_MD4)
    };
    let mut data = WintrustData {
        cb_struct: std::mem::size_of::<WintrustData>() as u32,
        p_policy_callback_data: std::ptr::null_mut(),
        p_sip_client_data: std::ptr::null_mut(),
        dw_ui_choice: WTD_UI_NONE,
        fdw_revocation_checks: revoke,
        dw_union_choice: WTD_CHOICE_FILE,
        p_file: &mut info,
        dw_state_action: WTD_STATEACTION_VERIFY,
        h_wvt_state_data: 0,
        pwsz_url_reference: std::ptr::null_mut(),
        dw_prov_flags: prov,
        dw_ui_context: 0,
        p_signature_settings: std::ptr::null_mut(),
    };
    unsafe {
        let hr = WinVerifyTrust(0, &WINTRUST_ACTION_GENERIC_VERIFY_V2, &mut data as *mut WintrustData as *mut c_void) as u32;
        let vydavatel = vydavatel_zo_stavu(data.h_wvt_state_data);
        data.dw_state_action = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(0, &WINTRUST_ACTION_GENERIC_VERIFY_V2, &mut data as *mut WintrustData as *mut c_void);
        drop(subor);
        Ok((hr, vydavatel))
    }
}

// --- videní vydavatelia (len lokálne) --------------------------------------------------------------------------
pub const MENO_VYDAVATELOV: &str = "publishers.json";
const STROP_VYDAVATELOV: u64 = 256 * 1024;
const NAJVIAC_VYDAVATELOV: usize = 2000;

pub fn nacitaj_vydavatelov(priecinok: &Path) -> Vec<String> {
    let Some(b) = crate::ffi::citaj_so_stropom(&priecinok.join(MENO_VYDAVATELOV), STROP_VYDAVATELOV) else { return Vec::new() };
    let Some(j) = std::str::from_utf8(&b).ok().and_then(json::parsuj) else { return Vec::new() };
    j.get("publishers").arr().iter().filter_map(|v| v.s().map(String::from)).collect()
}

/// Výsledok zápisu vydavateľa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zaznam {
    /// Vydavateľ v zozname videných nebol (podľa zoznamu na disku).
    pub novy: bool,
    /// Vydavateľ je po zápise v zozname na disku (overené novým čítaním).
    pub ulozeny: bool,
}

/// Zapíše vydavateľa medzi videných. Čítanie, úprava a zápis idú pod zámkom súboru (súbeh karty a príkazu),
/// zápis sa overí novým čítaním. Pri chybe sa nič neoznačí ako uložené a appka nespadne.
pub fn zaznamenaj_vydavatela(priecinok: &Path, meno: &str) -> Zaznam {
    let cesta = priecinok.join(MENO_VYDAVATELOV);
    let Some(_zamok) = crate::ffi::zamkni(&cesta, std::time::Duration::from_secs(2)) else {
        let novy = !nacitaj_vydavatelov(priecinok).iter().any(|v| v == meno);
        return Zaznam { novy, ulozeny: !novy };
    };
    let mut zoznam = nacitaj_vydavatelov(priecinok);
    if zoznam.iter().any(|v| v == meno) {
        return Zaznam { novy: false, ulozeny: true };
    }
    zoznam.push(meno.to_string());
    if zoznam.len() > NAJVIAC_VYDAVATELOV {
        let nadbytok = zoznam.len() - NAJVIAC_VYDAVATELOV;
        zoznam.drain(..nadbytok);
    }
    let j = J::obj(vec![("publishers", J::Arr(zoznam.into_iter().map(J::Str).collect()))]);
    let zapisane = crate::ffi::zapis_atomicky(&cesta, json::zapis_pekne(&j).as_bytes()).is_ok();
    let ulozeny = zapisane && nacitaj_vydavatelov(priecinok).iter().any(|v| v == meno);
    Zaznam { novy: true, ulozeny }
}

/// Celé overenie podpisu so zápisom videných vydavateľov v `priecinok` (v appke %LOCALAPPDATA%\Whence).
pub fn over(cesta: &Path, s_odvolanim: bool, priecinok: &Path) -> std::io::Result<Podpis> {
    let (hr, vydavatel) = over_surovo(cesta, s_odvolanim)?;
    let (stav, odvolanie, dovod) = zatried(hr, s_odvolanim);
    // nepodpísaný súbor nemá vydavateľa, ani keby ho WinVerifyTrust vrátil
    let vydavatel = if stav == Stav::Nepodpisany { None } else { vydavatel };
    let novy = match (zapisat_vydavatela(stav, hr), &vydavatel) {
        (true, Some(v)) => Some(zaznamenaj_vydavatela(priecinok, v).novy),
        _ => None,
    };
    let veta = veta(stav, vydavatel.as_deref(), odvolanie, dovod, hr, novy);
    Ok(Podpis { stav, vydavatel, odvolanie, novy_vydavatel: novy, hresult: hr, veta })
}

/// Vydavateľ sa zapíše medzi videných len pri úplne platnom podpise (WinVerifyTrust vrátil 0), nie pri
/// nedostupnom serveri certifikačnej autority ani pri inom stave.
pub fn zapisat_vydavatela(stav: Stav, hr: u32) -> bool {
    stav == Stav::Platny && hr == 0
}

/// Podpis ako objekt JSON .
/// Pri neplatnom alebo nedôveryhodnom podpise je meno z certifikátu len v `vydavatel_neovereny`
/// a `vydavatel` je null, aby skript, ktorý číta len `vydavatel`, nevzal neoverené meno za vydavateľa.
pub fn do_json(p: &Podpis) -> J {
    let overeny = p.stav == Stav::Platny;
    let mut v = vec![
        ("status", J::str(p.stav.kod())),
        ("publisher", if overeny { J::opt_str(p.vydavatel.clone()) } else { J::Null }),
    ];
    if let (false, Some(m)) = (overeny, &p.vydavatel) {
        v.push(("publisher_unverified", J::str(m.as_str())));
    }
    v.extend([
        ("revocation", J::str(p.odvolanie.kod())),
        ("new_publisher", p.novy_vydavatel.map(J::Bool).unwrap_or(J::Null)),
    ]);
    if p.hresult != 0 {
        v.push(("windows_code", J::str(format!("0x{:08X}", p.hresult))));
    }
    v.push(("message", J::str(p.veta.as_str())));
    J::obj(v)
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zatriedenie() {
        assert_eq!(zatried(0, false).0, Stav::Platny);
        assert_eq!(zatried(0, false).1, Odvolanie::Neoverene);
        assert_eq!(zatried(0, true).1, Odvolanie::Overene);
        assert_eq!(zatried(TRUST_E_NOSIGNATURE, false).0, Stav::Nepodpisany);
        assert_eq!(zatried(TRUST_E_SUBJECT_FORM_UNKNOWN, false).0, Stav::Nepodpisany);
        assert_eq!(zatried(TRUST_E_BAD_DIGEST, false).0, Stav::Neplatny);
        assert_eq!(zatried(CERT_E_UNTRUSTEDROOT, false).0, Stav::Nedoveryhodny);
        assert_eq!(zatried(CERT_E_REVOKED, true), (Stav::Nedoveryhodny, Odvolanie::Odvolany, Some("certifikát vydavateľa bol odvolaný")));
        assert_eq!(zatried(CRYPT_E_REVOCATION_OFFLINE, true).1, Odvolanie::Nedostupne);
        assert_eq!(zatried(0x8000_4005, false).0, Stav::Nedoveryhodny);
    }

    #[test]
    fn bez_volby_odvolanie_vzdy_neoverene() {
        // bez --revocation je odvolanie vždy „neoverene“, aj keď Windows hlási odvolanie z cache
        for hr in [0, TRUST_E_NOSIGNATURE, TRUST_E_BAD_DIGEST, CERT_E_REVOKED, CRYPT_E_REVOKED, CRYPT_E_REVOCATION_OFFLINE, CRYPT_E_NO_REVOCATION_CHECK, CERT_E_UNTRUSTEDROOT] {
            assert_eq!(zatried(hr, false).1, Odvolanie::Neoverene, "0x{hr:08X}");
        }
        assert_eq!(zatried(CERT_E_REVOKED, false).0, Stav::Nedoveryhodny);
        assert_eq!(zatried(CRYPT_E_REVOCATION_OFFLINE, true).1, Odvolanie::Nedostupne);
        // vydavateľ sa zapíše len pri úplne platnom podpise
        assert!(zapisat_vydavatela(Stav::Platny, 0));
        assert!(!zapisat_vydavatela(Stav::Platny, CRYPT_E_REVOCATION_OFFLINE));
        assert!(!zapisat_vydavatela(Stav::Neplatny, TRUST_E_BAD_DIGEST));
    }

    #[test]
    fn neplatny_podpis_nema_vydavatela_v_json() {
        let p = Podpis {
            stav: Stav::Neplatny,
            vydavatel: Some("Example Publisher".into()),
            odvolanie: Odvolanie::Neoverene,
            novy_vydavatel: None,
            hresult: TRUST_E_BAD_DIGEST,
            veta: "x".into(),
        };
        let j = do_json(&p);
        assert_eq!(j.get("publisher"), &J::Null);
        assert_eq!(j.get("publisher_unverified").s(), Some("Example Publisher"));
        let p = Podpis { stav: Stav::Platny, hresult: 0, ..p };
        let j = do_json(&p);
        assert_eq!(j.get("publisher").s(), Some("Example Publisher"));
        assert_eq!(j.get("publisher_unverified"), &J::Null);
    }

    #[test]
    fn veta_neplatneho_podpisu_meno_len_ako_neoverene() {
        let s = veta(Stav::Neplatny, Some("Example Publisher"), Odvolanie::Neoverene, Some("súbor sa po podpísaní zmenil"), TRUST_E_BAD_DIGEST, None);
        assert_eq!(s, "Podpis je neplatný, súbor sa po podpísaní zmenil, meno v certifikáte Example Publisher (neoverené). Odvolanie certifikátu neoverené.");
        assert!(!s.contains("vydavateľ Example"), "{s}");
        let s = veta(Stav::Nedoveryhodny, Some("X s.r.o."), Odvolanie::Neoverene, Some("certifikát vypršal"), 0x800B0101, None);
        assert!(s.contains("meno v certifikáte X s.r.o. (neoverené)") && !s.contains("vydavateľ X"), "{s}");
        let s = crate::jazyk::s_jazykom(true, || veta(Stav::Neplatny, Some("Example Publisher"), Odvolanie::Neoverene, None, TRUST_E_BAD_DIGEST, None));
        assert!(s.contains("name in the certificate Example Publisher (unverified)") && !s.contains("publisher Example"), "{s}");
    }

    #[test]
    fn odvolanie_neoverene_bez_volby() {
        let s = veta(Stav::Platny, Some("Example Publisher"), Odvolanie::Neoverene, None, 0, Some(false));
        assert_eq!(s, "Podpis je platný, vydavateľ Example Publisher. Odvolanie certifikátu neoverené.");
        let p = Podpis { stav: Stav::Platny, vydavatel: Some("X".into()), odvolanie: Odvolanie::Neoverene, novy_vydavatel: Some(true), hresult: 0, veta: s };
        let j = json::zapis(&do_json(&p));
        assert!(j.contains("\"revocation\":\"not_checked\""), "{j}");
        assert!(j.contains("\"new_publisher\":true"));
        let s = veta(Stav::Neplatny, None, Odvolanie::Neoverene, Some("súbor sa po podpísaní zmenil"), TRUST_E_BAD_DIGEST, None);
        assert_eq!(s, "Podpis je neplatný, súbor sa po podpísaní zmenil. Odvolanie certifikátu neoverené.");
        // slovo „bezpečný“ sa v podpise nikdy neobjaví
        for hr in [0, TRUST_E_NOSIGNATURE, TRUST_E_BAD_DIGEST, CERT_E_UNTRUSTEDROOT, CERT_E_REVOKED, CRYPT_E_REVOCATION_OFFLINE] {
            for odv in [false, true] {
                let (st, o, d) = zatried(hr, odv);
                assert!(!veta(st, Some("V"), o, d, hr, Some(true)).contains("bezpečn"));
            }
        }
    }

    #[test]
    fn videni_vydavatelia() {
        let p = crate::testovaci_priecinok("publishers");
        assert_eq!(zaznamenaj_vydavatela(&p, "Example Publisher"), Zaznam { novy: true, ulozeny: true });
        assert_eq!(zaznamenaj_vydavatela(&p, "Example Publisher"), Zaznam { novy: false, ulozeny: true });
        assert!(zaznamenaj_vydavatela(&p, "Microsoft Corporation").novy);
        assert_eq!(nacitaj_vydavatelov(&p), vec!["Example Publisher", "Microsoft Corporation"]);
        std::fs::write(p.join(MENO_VYDAVATELOV), b"{zle").unwrap();
        assert!(nacitaj_vydavatelov(&p).is_empty());
        // zápis zlyhá (namiesto priečinka je súbor): nový podľa zoznamu, ale nič nie je označené ako uložené
        let subor = p.join("nie-priecinok");
        std::fs::write(&subor, b"x").unwrap();
        assert_eq!(zaznamenaj_vydavatela(&subor, "Ktokolvek"), Zaznam { novy: true, ulozeny: false });
    }

    #[test]
    fn videni_vydavatelia_subezne() {
        // 8 procesov (tu vlákien) naraz zapisuje iného vydavateľa; žiadny sa nesmie stratiť
        let p = crate::testovaci_priecinok("vydavatelia-subeh");
        let vlakna: Vec<_> = (0..8)
            .map(|i| {
                let p = p.clone();
                std::thread::spawn(move || zaznamenaj_vydavatela(&p, &format!("Vydavatel {i}")))
            })
            .collect();
        for v in vlakna {
            assert_eq!(v.join().unwrap(), Zaznam { novy: true, ulozeny: true });
        }
        let mut z = nacitaj_vydavatelov(&p);
        z.sort();
        assert_eq!(z, (0..8).map(|i| format!("Vydavatel {i}")).collect::<Vec<_>>());
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn velkosti_struktur_ffi() {
        // WINTRUST_DATA a WINTRUST_FILE_INFO na x64 podľa wintrust.h; zlá veľkosť by WinVerifyTrust odmietol alebo čítal mimo
        assert_eq!(std::mem::size_of::<WintrustData>(), 88);
        assert_eq!(std::mem::size_of::<WintrustFileInfo>(), 32);
        assert_eq!(std::mem::size_of::<Guid>(), 16);
        // CRYPT_PROVIDER_SGNR: cbStruct (4), sftVerifyAsOf (8), csCertChain (4), pasCertChain na posune 16
        assert_eq!(std::mem::offset_of!(ProviderSgnr, pas_cert_chain), 16);
        // CRYPT_PROVIDER_CERT: cbStruct (4), pCert na posune 8
        assert_eq!(std::mem::offset_of!(ProviderCert, p_cert), 8);
    }

    #[test]
    fn nepodpisany_subor() {
        // obyčajný textový súbor: WinVerifyTrust ho nevie podpísať (nepodpísaný), nič nespúšťa
        let p = crate::testovaci_priecinok("signature");
        let s = p.join("text.txt");
        std::fs::write(&s, b"len text").unwrap();
        let v = over(&s, false, &p).unwrap();
        assert_eq!(v.stav, Stav::Nepodpisany, "0x{:08X}", v.hresult);
        assert_eq!(v.vydavatel, None);
        assert_eq!(v.novy_vydavatel, None);
        // súbor, ktorý nemožno otvoriť, je chyba
        assert!(over(&p.join("nie-je.exe"), false, &p).is_err());
    }
}

// Kontextové menu Prieskumníka: HKCU\Software\Classes\*\shell\Whence s MUIVerb, Icon a podkľúčom
// command = "<cesta>\whence.exe" --analyze "%1". Vo Windows 11 je položka pod Zobraziť ďalšie možnosti.
// Funkcie dostanú koreň registra ako parameter: menu používa HKEY_CURRENT_USER, testy súkromný súbor registra
// načítaný cez RegLoadAppKeyW, takže registra používateľa sa nedotknú.
use crate::w32::*;
use std::path::Path;

/// Skutočný kľúč menu pod HKCU.
pub const KLUC: &str = r"Software\Classes\*\shell\Whence";

/// Text položky v menu podľa jazyka rozhrania.
pub fn text_polozky() -> &'static str {
    crate::tr!("Overiť pôvod vo Whence", "Check origin with Whence")
}

/// Príkaz, ktorý menu spustí.
pub fn prikaz(exe: &Path) -> String {
    format!("\"{}\" --analyze \"%1\"", exe.display())
}

/// Ikona položky: whence.ico vedľa exe, inak samotný exe.
pub fn ikona(exe: &Path) -> String {
    let ico = exe.with_file_name("whence.ico");
    if ico.exists() {
        format!("\"{}\"", ico.display())
    } else {
        format!("\"{}\",0", exe.display())
    }
}

struct Kluc(isize);

impl Drop for Kluc {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn vytvor(hk: isize, cesta: &str) -> Result<Kluc, String> {
    let mut k: isize = 0;
    let r = unsafe { RegCreateKeyExW(hk, ws(cesta).as_ptr(), 0, std::ptr::null(), 0, KEY_WRITE, std::ptr::null(), &mut k, std::ptr::null_mut()) };
    if r != 0 {
        return Err(crate::tr!("Kľúč HKCU\\{} sa nepodarilo vytvoriť (chyba Windows {}).", "Could not create key HKCU\\{} (Windows error {}).", cesta, r));
    }
    Ok(Kluc(k))
}

fn zapis(k: &Kluc, meno: Option<&str>, hodnota: &str) -> Result<(), String> {
    let data: Vec<u16> = hodnota.encode_utf16().chain(std::iter::once(0)).collect();
    let m = meno.map(ws);
    let r = unsafe {
        RegSetValueExW(k.0, m.as_ref().map(|m| m.as_ptr()).unwrap_or(std::ptr::null()), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32)
    };
    if r != 0 {
        return Err(crate::tr!("Hodnotu {} sa nepodarilo zapísať (chyba Windows {}).", "Could not write value {} (Windows error {}).", meno.unwrap_or("(default)"), r));
    }
    Ok(())
}

/// Zapíše položku menu pod `koren` (podkľúč `hk`).
pub fn pridaj(hk: isize, koren: &str, exe: &Path) -> Result<(), String> {
    let k = vytvor(hk, koren)?;
    zapis(&k, Some("MUIVerb"), text_polozky())?;
    zapis(&k, Some("Icon"), &ikona(exe))?;
    let c = vytvor(hk, &format!(r"{koren}\command"))?;
    zapis(&c, None, &prikaz(exe))
}

/// Zmaže položku menu aj s podkľúčmi; chýbajúca položka nie je chyba.
pub fn odober(hk: isize, koren: &str) -> Result<(), String> {
    // RegDeleteTreeW s menom podkľúča zmaže kľúč aj všetko pod ním
    let r = unsafe { RegDeleteTreeW(hk, ws(koren).as_ptr()) };
    if r != 0 && r != ERROR_FILE_NOT_FOUND {
        return Err(crate::tr!("Položku menu HKCU\\{} sa nepodarilo zmazať (chyba Windows {}).", "Could not delete menu entry HKCU\\{} (Windows error {}).", koren, r));
    }
    // keby ostal prázdny kľúč, zmaž ho cez rodiča
    if existuje(hk, koren) {
        if let Some((rodic, meno)) = koren.rsplit_once('\\') {
            let mut k: isize = 0;
            if unsafe { RegOpenKeyExW(hk, ws(rodic).as_ptr(), 0, KEY_WRITE, &mut k) } == 0 {
                let _k = Kluc(k);
                zmaz_prazdny(k, meno);
            }
        }
    }
    Ok(())
}

#[link(name = "advapi32")]
extern "system" {
    fn RegDeleteKeyW(k: isize, sub: *const u16) -> i32;
}

fn zmaz_prazdny(rodic: isize, meno: &str) {
    unsafe { RegDeleteKeyW(rodic, ws(meno).as_ptr()) };
}

/// Existuje kľúč?
pub fn existuje(hk: isize, koren: &str) -> bool {
    let mut k: isize = 0;
    let r = unsafe { RegOpenKeyExW(hk, ws(koren).as_ptr(), 0, KEY_READ, &mut k) };
    if r == 0 {
        drop(Kluc(k));
        true
    } else {
        false
    }
}

/// Prečíta textovú hodnotu (None = predvolená hodnota kľúča).
pub fn citaj(hk: isize, koren: &str, meno: Option<&str>) -> Option<String> {
    let m = meno.map(ws);
    let mut buf = vec![0u16; 2048];
    let mut n = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            hk,
            ws(koren).as_ptr(),
            m.as_ref().map(|m| m.as_ptr()).unwrap_or(std::ptr::null()),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut std::ffi::c_void,
            &mut n,
        )
    };
    if r != 0 {
        return None;
    }
    let dlzka = (n as usize / 2).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..dlzka]))
}

/// Stav menu pod `koren`: Some(príkaz), keď položka existuje.
pub fn stav(hk: isize, koren: &str) -> Option<String> {
    citaj(hk, &format!(r"{koren}\command"), None)
}

#[cfg(test)]
mod testy {
    use super::*;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegLoadAppKeyW(subor: *const u16, k: *mut isize, sam: u32, volby: u32, r: u32) -> i32;
    }

    #[test]
    fn prikaz_a_ikona_bez_zapisu() {
        let exe = Path::new(r"C:\Users\you\AppData\Local\Programs\Whence\whence.exe");
        assert_eq!(prikaz(exe), "\"C:\\Users\\you\\AppData\\Local\\Programs\\Whence\\whence.exe\" --analyze \"%1\"");
        assert!(ikona(exe).ends_with("whence.exe\",0"), "bez whence.ico ikona z exe");
        assert_eq!(crate::jazyk::s_jazykom(false, text_polozky), "Overiť pôvod vo Whence");
        assert_eq!(crate::jazyk::s_jazykom(true, text_polozky), "Check origin with Whence");
    }

    /// Celý cyklus nad skutočným kľúčom menu, ale v súkromnom súbore registra v %TEMP%.
    #[test]
    fn zapis_citanie_a_zmazanie_v_sukromnom_registri() {
        let subor = crate::testovaci_priecinok("menu").join("register.dat");
        let mut hk: isize = 0;
        // KEY_ALL_ACCESS 0xF003F; súbor vznikne prázdny a po zatvorení kľúča sa odpojí
        let r = unsafe { RegLoadAppKeyW(ws(&subor.display().to_string()).as_ptr(), &mut hk, 0xF_003F, 0, 0) };
        assert_eq!(r, 0, "súkromný register sa nenačítal");
        let _hk = Kluc(hk);
        let exe = Path::new(r"C:\Temp\whence-test\menu\whence.exe");
        assert!(stav(hk, KLUC).is_none());
        crate::jazyk::s_jazykom(false, || pridaj(hk, KLUC, exe)).unwrap();
        assert_eq!(citaj(hk, KLUC, Some("MUIVerb")).as_deref(), Some("Overiť pôvod vo Whence"));
        assert_eq!(citaj(hk, KLUC, Some("Icon")).as_deref(), Some("\"C:\\Temp\\whence-test\\menu\\whence.exe\",0"));
        assert_eq!(stav(hk, KLUC).as_deref(), Some("\"C:\\Temp\\whence-test\\menu\\whence.exe\" --analyze \"%1\""));
        // druhé pridanie prepíše hodnoty (aj jazyk)
        crate::jazyk::s_jazykom(true, || pridaj(hk, KLUC, exe)).unwrap();
        assert_eq!(citaj(hk, KLUC, Some("MUIVerb")).as_deref(), Some("Check origin with Whence"));
        odober(hk, KLUC).unwrap();
        assert!(stav(hk, KLUC).is_none());
        assert!(!existuje(hk, KLUC), "kľúč po odobratí ostal");
        assert!(existuje(hk, r"Software\Classes\*\shell"), "rodič ostane");
        // odobratie chýbajúcej položky nie je chyba
        odober(hk, KLUC).unwrap();
    }
}

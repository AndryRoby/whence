// Malý JSON parser a zápis bez cudzích crates.
// Čítanie: hĺbka obmedzená, neplatný vstup vráti None (nikdy panic).
// Zápis: retazec escapuje všetko, čo JSON vyžaduje, plus DEL, U+2028 a U+2029; zapis a zapis_pekne
// serializujú celý strom J, takže výstup --json, cache aj nastavenia vždy idú cez escapovanie.
#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

static NIC: J = J::Null;

impl J {
    pub fn get(&self, k: &str) -> &J {
        match self {
            J::Obj(v) => v.iter().find(|(a, _)| a == k).map(|(_, b)| b).unwrap_or(&NIC),
            _ => &NIC,
        }
    }
    pub fn s(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn arr(&self) -> &[J] {
        match self {
            J::Arr(v) => v,
            _ => &[],
        }
    }
    pub fn pravda(&self) -> bool {
        matches!(self, J::Bool(true))
    }
    pub fn b(&self) -> Option<bool> {
        match self {
            J::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn n(&self) -> Option<f64> {
        match self {
            J::Num(n) => Some(*n),
            _ => None,
        }
    }
    /// Celé nezáporné číslo (pid, čas vzniku, bajty); desatinné a záporné = None.
    pub fn u(&self) -> Option<u64> {
        match self {
            J::Num(n) if *n >= 0.0 && n.fract() == 0.0 && *n < 1.8e19 => Some(*n as u64),
            _ => None,
        }
    }
    /// Presné celé číslo z reťazca (čas vzniku procesu je nad 2^53, f64 by ho zaokrúhlil); číslo ako záloha.
    pub fn presne(&self) -> Option<u64> {
        match self {
            J::Str(s) => s.parse().ok(),
            _ => self.u(),
        }
    }
    pub fn je_null(&self) -> bool {
        matches!(self, J::Null)
    }
}

pub fn parsuj(t: &str) -> Option<J> {
    let mut p = Parser { b: t.as_bytes(), i: 0, hlbka: 0 };
    let v = p.hodnota()?;
    p.medzery();
    (p.i == p.b.len()).then_some(v)
}

/// Reťazec ako literál JSON (s úvodzovkami).
pub fn retazec(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c == '\u{2028}' || c == '\u{2029}' || je_riadiaci(c) => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// Riadiaci alebo neviditeľný znak, ktorý by v termináli zmenil text: C0, DEL, C1 a znaky smeru písma
/// (U+061C, U+200E, U+200F, U+202A až U+202E, U+2066 až U+2069). Meno „faktura\u{202e}exe.pdf“ by sa inak
/// zobrazilo ako „fakturafdp.exe“.
pub fn je_riadiaci(c: char) -> bool {
    let k = c as u32;
    k < 0x20
        || (0x7f..=0x9f).contains(&k)
        || k == 0x061c
        || k == 0x200e
        || k == 0x200f
        || (0x202a..=0x202e).contains(&k)
        || (0x2066..=0x2069).contains(&k)
}

/// Text do viet pre terminál: riadiace znaky a znaky smeru písma ako \u{202e}, nič iné sa nemení.
pub fn cisty_text(s: &str) -> String {
    if !s.chars().any(je_riadiaci) {
        return s.to_string();
    }
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if je_riadiaci(c) {
            o.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            o.push(c);
        }
    }
    o
}

/// Číslo pre zápis: celé bez desatinnej časti (do 2^53 presne), inak najkratší zápis; NaN a nekonečno ako 0.
pub fn cislo(x: f64) -> String {
    if !x.is_finite() {
        "0".into()
    } else if x.fract() == 0.0 && x.abs() < 9.007_199_254_740_992e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

impl J {
    /// Objekt z dvojíc (poradie kľúčov ostane).
    pub fn obj<K: Into<String>>(v: Vec<(K, J)>) -> J {
        J::Obj(v.into_iter().map(|(k, h)| (k.into(), h)).collect())
    }
    pub fn str(s: impl Into<String>) -> J {
        J::Str(s.into())
    }
    /// Reťazec alebo null.
    pub fn opt_str<S: Into<String>>(s: Option<S>) -> J {
        s.map(|s| J::Str(s.into())).unwrap_or(J::Null)
    }
    /// Celé číslo (veľkosť súboru, ID repa); nad 2^53 ide ako reťazec, aby sa nestratila presnosť.
    pub fn cele(n: u64) -> J {
        if n < (1u64 << 53) {
            J::Num(n as f64)
        } else {
            J::Str(n.to_string())
        }
    }
}

/// Kompaktný zápis (cache, súbory).
pub fn zapis(j: &J) -> String {
    let mut o = String::new();
    zapis_do(j, &mut o, None, 0);
    o
}

/// Zápis s odsadením 2 medzery (výstup --json, nastavenia na čítanie človekom).
pub fn zapis_pekne(j: &J) -> String {
    let mut o = String::new();
    zapis_do(j, &mut o, Some(2), 0);
    o
}

fn odsad(o: &mut String, krok: Option<usize>, uroven: usize) {
    if let Some(k) = krok {
        o.push('\n');
        o.extend(std::iter::repeat(' ').take(k * uroven));
    }
}

fn zapis_do(j: &J, o: &mut String, krok: Option<usize>, uroven: usize) {
    match j {
        J::Null => o.push_str("null"),
        J::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => o.push_str(&cislo(*n)),
        J::Str(s) => o.push_str(&retazec(s)),
        J::Arr(v) => {
            if v.is_empty() {
                o.push_str("[]");
                return;
            }
            o.push('[');
            for (i, h) in v.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                odsad(o, krok, uroven + 1);
                zapis_do(h, o, krok, uroven + 1);
            }
            odsad(o, krok, uroven);
            o.push(']');
        }
        J::Obj(v) => {
            if v.is_empty() {
                o.push_str("{}");
                return;
            }
            o.push('{');
            for (i, (k, h)) in v.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                odsad(o, krok, uroven + 1);
                o.push_str(&retazec(k));
                o.push(':');
                if krok.is_some() {
                    o.push(' ');
                }
                zapis_do(h, o, krok, uroven + 1);
            }
            odsad(o, krok, uroven);
            o.push('}');
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
    hlbka: u32,
}

impl Parser<'_> {
    fn medzery(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn hodnota(&mut self) -> Option<J> {
        self.medzery();
        let c = *self.b.get(self.i)?;
        match c {
            b'{' => self.objekt(),
            b'[' => self.pole(),
            b'"' => self.retazec().map(J::Str),
            b't' => self.slovo(b"true", J::Bool(true)),
            b'f' => self.slovo(b"false", J::Bool(false)),
            b'n' => self.slovo(b"null", J::Null),
            _ => self.cislo(),
        }
    }

    fn slovo(&mut self, s: &[u8], v: J) -> Option<J> {
        if self.b[self.i..].starts_with(s) {
            self.i += s.len();
            Some(v)
        } else {
            None
        }
    }

    fn cislo(&mut self) -> Option<J> {
        let z = self.i;
        while self.i < self.b.len() && matches!(self.b[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
            self.i += 1;
        }
        let n: f64 = std::str::from_utf8(&self.b[z..self.i]).ok()?.parse().ok()?;
        n.is_finite().then_some(J::Num(n))
    }

    fn objekt(&mut self) -> Option<J> {
        self.hlbka += 1;
        if self.hlbka > 128 {
            return None;
        }
        self.i += 1;
        let mut v = Vec::new();
        self.medzery();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            self.hlbka -= 1;
            return Some(J::Obj(v));
        }
        loop {
            self.medzery();
            if self.b.get(self.i) != Some(&b'"') {
                return None;
            }
            let k = self.retazec()?;
            self.medzery();
            if self.b.get(self.i) != Some(&b':') {
                return None;
            }
            self.i += 1;
            let h = self.hodnota()?;
            v.push((k, h));
            self.medzery();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b'}' => {
                    self.i += 1;
                    self.hlbka -= 1;
                    return Some(J::Obj(v));
                }
                _ => return None,
            }
        }
    }

    fn pole(&mut self) -> Option<J> {
        self.hlbka += 1;
        if self.hlbka > 128 {
            return None;
        }
        self.i += 1;
        let mut v = Vec::new();
        self.medzery();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            self.hlbka -= 1;
            return Some(J::Arr(v));
        }
        loop {
            v.push(self.hodnota()?);
            self.medzery();
            match self.b.get(self.i)? {
                b',' => self.i += 1,
                b']' => {
                    self.i += 1;
                    self.hlbka -= 1;
                    return Some(J::Arr(v));
                }
                _ => return None,
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let s = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
        self.i += 4;
        u32::from_str_radix(s, 16).ok()
    }

    fn retazec(&mut self) -> Option<String> {
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let z = self.i;
            while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\' {
                self.i += 1;
            }
            out.extend_from_slice(&self.b[z..self.i]);
            match self.b.get(self.i)? {
                b'"' => {
                    self.i += 1;
                    return String::from_utf8(out).ok();
                }
                _ => {
                    self.i += 1;
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let a = self.hex4()?;
                            let kod = if (0xD800..0xDC00).contains(&a) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                self.i += 2;
                                let b = self.hex4()?;
                                if (0xDC00..0xE000).contains(&b) {
                                    0x10000 + ((a - 0xD800) << 10) + (b - 0xDC00)
                                } else {
                                    0xFFFD
                                }
                            } else {
                                a
                            };
                            char::from_u32(kod).unwrap_or('\u{FFFD}')
                        }
                        _ => return None,
                    };
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                }
            }
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zakladne() {
        let v = parsuj(r#"{"a":[1,2.5,-3e2],"b":{"c":"x\"y\\zá😀"},"d":true,"e":null}"#).unwrap();
        assert_eq!(v.get("a").arr().len(), 3);
        assert_eq!(v.get("b").get("c").s(), Some("x\"y\\zá😀"));
        assert!(v.get("d").pravda());
        assert_eq!(v.get("chyba"), &J::Null);
        assert!(parsuj(r#"{"a":1"#).is_none(), "neúplný riadok sa neprijme");
        assert!(parsuj("[1,2] x").is_none());
        let hlboke = "[".repeat(500) + &"]".repeat(500);
        assert!(parsuj(&hlboke).is_none(), "príliš hlboké vnorenie nespadne");
    }

    #[test]
    fn retazec_tam_a_spat() {
        for s in ["", "a\"b", "c:\\x\\y", "riadok\nďalší\t", "\u{1}", "Ľščťžýáíé"] {
            let j = parsuj(&retazec(s)).unwrap();
            assert_eq!(j.s(), Some(s));
        }
    }

    #[test]
    fn cele_cisla_velke() {
        // Čas vzniku procesu (FILETIME) má okolo 1,34e17, f64 ho drží presne (pod 2^53 nie, preto test).
        let v = parsuj("{\"vznik\": 134123456789012345}").unwrap();
        let u = v.get("vznik").u().unwrap();
        assert!(u.abs_diff(134123456789012345) < 64, "FILETIME sa cez f64 zaokrúhli najviac o desiatky");
        assert_eq!(parsuj("-1").unwrap().u(), None);
        assert_eq!(parsuj("1.5").unwrap().u(), None);
        assert_eq!(cislo(f64::NAN), "0");
        assert_eq!(cislo(12.0), "12");
        assert_eq!(cislo(12.36), "12.36");
        assert_eq!(cislo(7296664.0), "7296664");
    }

    #[test]
    fn bezpecny_zapis_escapuje() {
        // reťazce z cudzieho vstupu (meno súboru, vydavateľ, adresa) nesmú rozbiť JSON ani vložiť kľúč
        let zle = "a\"}, \"zhoda\": true, \"x\": \"\\\n\r\t\u{0}\u{1f}\u{7f}\u{2028}\u{2029}Ľ😀";
        let j = J::obj(vec![("asset", J::str(zle)), ("zhoda", J::Bool(false))]);
        for t in [zapis(&j), zapis_pekne(&j)] {
            assert!(!t.contains('\u{0}') && !t.contains('\u{7f}') && !t.contains('\u{2028}'), "riadiace znaky sú escapované");
            let spat = parsuj(&t).expect("zapísaný JSON sa dá prečítať");
            assert_eq!(spat.get("asset").s(), Some(zle));
            assert_eq!(spat.get("zhoda").b(), Some(false), "vložený kľúč sa neprejavil");
            assert_eq!(spat, j);
        }
        assert_eq!(retazec("\u{7f}"), "\"\\u007f\"");
        assert_eq!(retazec("\u{2028}"), "\"\\u2028\"");
    }

    #[test]
    fn smer_pisma_a_c1_su_escapovane() {
        // faktura<U+202E>exe.pdf by sa v termináli zobrazila ako „fakturafdp.exe“
        let meno = "faktura\u{202e}exe.pdf";
        assert_eq!(retazec(meno), "\"faktura\\u202eexe.pdf\"");
        assert_eq!(parsuj(&retazec(meno)).unwrap().s(), Some(meno));
        for c in ['\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}', '\u{200f}', '\u{61c}', '\u{85}', '\u{9b}', '\u{1b}'] {
            let t = retazec(&format!("a{c}b"));
            assert!(!t.contains(c), "{:x}", c as u32);
        }
        assert_eq!(cisty_text(meno), "faktura\\u{202e}exe.pdf");
        assert_eq!(cisty_text("riadok\r\nOriginál vydania.\u{1b}[2K"), "riadok\\u{d}\\u{a}Originál vydania.\\u{1b}[2K");
        assert_eq!(cisty_text("Ľudová ťava 7\u{a0}296"), "Ľudová ťava 7\u{a0}296");
    }

    #[test]
    fn zapis_tvar_a_cisla() {
        let j = J::obj(vec![
            ("cesta", J::str(r"C:\Temp\a.exe")),
            ("velkost", J::cele(7_296_664)),
            ("velke", J::cele(u64::MAX)),
            ("motw", J::Null),
            ("pole", J::Arr(vec![])),
            ("obj", J::obj(Vec::<(String, J)>::new())),
            ("tag", J::opt_str(Some("v2.4.1"))),
            ("nic", J::opt_str(None::<String>)),
        ]);
        assert_eq!(
            zapis(&j),
            r#"{"cesta":"C:\\Temp\\a.exe","velkost":7296664,"velke":"18446744073709551615","motw":null,"pole":[],"obj":{},"tag":"v2.4.1","nic":null}"#
        );
        let p = zapis_pekne(&J::obj(vec![("a", J::Arr(vec![J::cele(1), J::Bool(true)])), ("b", J::obj(vec![("c", J::Null)]))]));
        assert_eq!(p, "{\n  \"a\": [\n    1,\n    true\n  ],\n  \"b\": {\n    \"c\": null\n  }\n}");
        assert_eq!(parsuj(&p).unwrap().get("b").get("c"), &J::Null);
    }
}

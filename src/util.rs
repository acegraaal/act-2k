//! Petites fonctions qui reproduisent exactement le comportement de la version d'origine
//! (espaces, decoupage des lignes, conversion des nombres, arrondis). Le format des valeurs
//! ecrites dans les fichiers doit etre identique au caractere pres : sinon le checksum change.

use serde_json::Value;

/// Espaces au sens de Python pour les caracteres 0..=0xFF (str.isspace / \s).
pub fn is_py_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0b' | '\x0c' | '\r' | '\x1c'..='\x1f' | ' ' | '\u{85}' | '\u{a0}')
        || (c as u32 > 0xff && c.is_whitespace())
}

pub fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

/// str.splitlines(keepends=True)
pub fn splitlines_keep(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b: Vec<(usize, char)> = s.char_indices().collect();
    let mut start = 0;
    let mut i = 0;
    while i < b.len() {
        let (pos, c) = b[i];
        let is_br = matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if is_br {
            let mut end = pos + c.len_utf8();
            if c == '\r' && i + 1 < b.len() && b[i + 1].1 == '\n' {
                end += 1;
                i += 1;
            }
            out.push(&s[start..end]);
            start = end;
        }
        i += 1;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// str.splitlines() (sans les fins de ligne)
pub fn splitlines(s: &str) -> Vec<&str> {
    splitlines_keep(s).into_iter().map(strip_eol_any).collect()
}

fn strip_eol_any(l: &str) -> &str {
    if let Some(x) = l.strip_suffix("\r\n") {
        return x;
    }
    let mut it = l.chars();
    match it.next_back() {
        Some(c) if matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}') => it.as_str(),
        _ => l,
    }
}

pub fn latin1_decode(b: &[u8]) -> String {
    b.iter().map(|&x| x as char).collect()
}

pub fn latin1_encode(s: &str) -> Result<Vec<u8>, String> {
    s.chars()
        .map(|c| if (c as u32) <= 0xff { Ok(c as u32 as u8) } else { Err(format!("caractère « {c} » impossible à écrire dans ce fichier")) })
        .collect()
}

/// float(texte) de Python (espaces autour, souligne entre chiffres, inf/nan).
pub fn py_float_str(s: &str) -> Option<f64> {
    let t = py_strip(s);
    if t.is_empty() {
        return None;
    }
    let low = t.to_ascii_lowercase();
    let body = low.trim_start_matches(['+', '-']);
    if matches!(body, "inf" | "infinity" | "nan") {
        return t.parse::<f64>().ok().or_else(|| {
            let neg = t.starts_with('-');
            let v = if body == "nan" { f64::NAN } else { f64::INFINITY };
            Some(if neg { -v } else { v })
        });
    }
    // caracteres autorises : chiffres, signe, point, exposant, souligne (entre deux chiffres)
    let chars: Vec<char> = t.chars().collect();
    let mut clean = String::with_capacity(t.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            let ok = i > 0 && i + 1 < chars.len() && chars[i - 1].is_ascii_digit() && chars[i + 1].is_ascii_digit();
            if !ok {
                return None;
            }
            continue;
        }
        if !(c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')) {
            return None;
        }
        clean.push(c);
    }
    if clean == "." || clean.ends_with(['e', 'E']) {
        return None;
    }
    clean.parse::<f64>().ok()
}

/// _num de la version d'origine : float(str(v).strip().replace(",", "."))
pub fn num(v: &str) -> Option<f64> {
    py_float_str(&py_strip(v).replace(',', "."))
}

/// repr(float) de Python
pub fn py_float_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0.0".into() } else { "0.0".into() };
    }
    let e = format!("{:e}", x); // chiffres les plus courts, ex. "1.5e-5"
    let (mant, exp) = e.split_once('e').unwrap();
    let exp: i32 = exp.parse().unwrap();
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if neg { "-" } else { "" };
    if (-4..16).contains(&exp) {
        let n = digits.len() as i32;
        if exp >= 0 {
            if n <= exp + 1 {
                format!("{sign}{}{}.0", digits, "0".repeat((exp + 1 - n) as usize))
            } else {
                let (a, b) = digits.split_at((exp + 1) as usize);
                format!("{sign}{a}.{b}")
            }
        } else {
            format!("{sign}0.{}{}", "0".repeat((-exp - 1) as usize), digits)
        }
    } else {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits.clone() };
        format!("{sign}{m}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// str(v) de Python pour une valeur JSON
pub fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True".into() } else { "False".into() },
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                py_float_repr(n.as_f64().unwrap_or(0.0))
            }
        }
        other => other.to_string(),
    }
}

/// float(v) de Python pour une valeur JSON
pub fn py_float(v: &Value) -> Result<f64, String> {
    match v {
        Value::Number(n) => n.as_f64().ok_or_else(|| "nombre invalide".into()),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => py_float_str(s).ok_or_else(|| format!("could not convert string to float: '{s}'")),
        _ => Err("nombre attendu".into()),
    }
}

/// round(x, 6) de Python (arrondi correct, a egalite au pair)
pub fn round6(x: f64) -> f64 {
    format!("{:.6}", x).parse().unwrap_or(x)
}

/// f"{x:.2f}".rstrip("0").rstrip(".") or "0"
pub fn fmt2(v: f64) -> String {
    let s = format!("{:.2}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.into() }
}

/// _fmt_like : meme nombre de decimales que l'original (au moins), sans perte de precision
pub fn fmt_like(orig: &str, x: f64) -> String {
    let o = py_strip(orig);
    let d0 = {
        let re_ok = {
            let b = o.strip_prefix('-').unwrap_or(o);
            let (ip, fp) = match b.split_once('.') {
                Some((a, f)) => (a, Some(f)),
                None => (b, None),
            };
            !ip.is_empty() && ip.chars().all(|c| c.is_ascii_digit()) && fp.map_or(true, |f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
        };
        if re_ok { o.split_once('.').map(|(_, f)| f.len()).unwrap_or(0) } else { 0 }
    };
    let mut x = round6(x);
    if x == 0.0 {
        x = 0.0;
    }
    let s6 = format!("{:.6}", x);
    let frac = s6.split_once('.').map(|(_, f)| f.trim_end_matches('0').len()).unwrap_or(0);
    let d = d0.max(frac).min(6);
    if d == 0 {
        format!("{}", x.round_ties_even() as i64)
    } else {
        format!("{:.*}", d, x)
    }
}

/// Valeur recalculee (pourcentage) : garde la precision de l'origine, sans decimales a rallonge.
/// 7000 x 1.0152 -> 7106 ; 1347 x 0.978 -> 1318 ; 0.72 -> 0.74 ; 0.0035 -> 0.0036
pub fn fmt_scaled(orig: &str, x: f64) -> String {
    let o = py_strip(orig);
    let d0 = o.split_once('.').map(|(_, f)| f.chars().take_while(|c| c.is_ascii_digit()).count()).unwrap_or(0);
    let d = if d0 == 0 && x.abs() >= 10.0 {
        0
    } else {
        // au moins 3 chiffres significatifs pour les petites valeurs
        let mag = if x.abs() > 0.0 { (-x.abs().log10().floor()) as i64 + 2 } else { 0 };
        (d0 as i64).max(mag).clamp(0, 6) as usize
    };
    let p = 10f64.powi(d as i32);
    let r = (x * p).round() / p;
    let r = if r == 0.0 { 0.0 } else { r };
    if d == 0 {
        format!("{}", r as i64)
    } else {
        let t = format!("{:.*}", d, r);
        // pas de zeros inutiles au-dela de la precision d'origine
        let keep = d0.min(d);
        let (ip, fp) = t.split_once('.').unwrap();
        let mut fp = fp.trim_end_matches('0').to_string();
        while fp.len() < keep {
            fp.push('0');
        }
        if fp.is_empty() { ip.to_string() } else { format!("{ip}.{fp}") }
    }
}

/// f"{x:.0f}"
pub fn fmt0(x: f64) -> String {
    let s = format!("{:.0}", x);
    if s == "-0" { "-0".into() } else { s }
}

pub fn safe_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('/') && !name.contains('\\') && !name.contains("..") && !name.contains(':')
}

pub fn md5_hex(b: &[u8]) -> String {
    format!("{:x}", md5::compute(b))
}

pub fn file_md5(p: &std::path::Path) -> String {
    std::fs::read(p).map(|b| md5_hex(&b)).unwrap_or_default()
}

/// Le meme travail sur chaque element, reparti sur plusieurs fils ; les resultats restent dans l'ordre
pub fn par_map<T: Sync, R: Send>(v: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(4, 8).min(v.len());
    if n < 2 {
        return v.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let l: Vec<_> = (0..n)
            .map(|_| s.spawn(|| {
                let mut o = vec![];
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(x) = v.get(i) else { return o };
                    o.push((i, f(x)));
                }
            }))
            .collect();
        l.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// Empreintes deja calculees : un fichier de meme taille et de meme date n'est pas relu au demarrage suivant
pub struct Md5Cache {
    file: std::path::PathBuf,
    old: serde_json::Map<String, serde_json::Value>,
    new: std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
}
impl Md5Cache {
    pub fn open(file: std::path::PathBuf) -> Md5Cache {
        let old = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Md5Cache { file, old, new: Default::default() }
    }
    pub fn md5(&self, p: &std::path::Path) -> String {
        let Ok(m) = p.metadata() else { return String::new() };
        let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        let (k, st) = (p.to_string_lossy().to_string(), format!("{}:{t}", m.len()));
        let known = self.old.get(&k).filter(|v| v[0] == st.as_str()).and_then(|v| v[1].as_str()).filter(|x| x.len() == 32).map(|x| x.to_string());
        let x = known.unwrap_or_else(|| file_md5(p));
        if !x.is_empty() && t > 0 {
            self.new.lock().unwrap().insert(k, serde_json::json!([st, x]));
        }
        x
    }
    pub fn save(self) {
        let n = self.new.into_inner().unwrap();
        if n != self.old {
            let tmp = self.file.with_extension("tmp");
            if std::fs::write(&tmp, serde_json::Value::Object(n).to_string()).is_ok() {
                let _ = std::fs::rename(&tmp, &self.file);
            }
        }
    }
}

pub fn code_of_md5(m: &str) -> String {
    if m.len() >= 8 { format!("{}-{}", &m[..4], &m[4..8]).to_uppercase() } else { String::new() }
}

/// Coupe une chaine a n caracteres (comme s[:n] en Python)
pub fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn today() -> String {
    // date locale approximative (UTC) au format AAAA-MM-JJ, sans dependance externe
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repr() {
        assert_eq!(py_float_repr(1.5), "1.5");
        assert_eq!(py_float_repr(1e-5), "1e-05");
        assert_eq!(py_float_repr(1e16), "1e+16");
        assert_eq!(py_float_repr(3000.0), "3000.0");
        assert_eq!(py_float_repr(0.0001), "0.0001");
        assert_eq!(py_float_repr(123456789012345.0), "123456789012345.0");
    }
    #[test]
    fn like() {
        assert_eq!(fmt_like("0.70", 0.7 * 1.2857142857), "0.90");
        assert_eq!(fmt_like("1500", 1500.5), "1500.5");
        assert_eq!(fmt_like("3000", 3375.0), "3375");
        assert_eq!(fmt_like("0.7", 0.9), "0.9");
        assert_eq!(fmt2(98.0 * 1.8), "176.4");
        assert_eq!(fmt2(0.0), "0");
    }
    #[test]
    fn lines() {
        assert_eq!(splitlines_keep("a\r\nb\nc"), vec!["a\r\n", "b\n", "c"]);
        assert_eq!(splitlines("a\r\nb\rc\n"), vec!["a", "b", "c"]);
    }
}

#[cfg(test)]
mod scaled_tests {
    use super::*;
    #[test]
    fn rounding() {
        assert_eq!(fmt_scaled("7000", 7106.060606), "7106");
        assert_eq!(fmt_scaled("1347", 1317.717391), "1318");
        assert_eq!(fmt_scaled("0.72", 0.7438), "0.744");
        assert_eq!(fmt_scaled("0", -0.5), "-0.5");
        assert_eq!(fmt_scaled("0.0035", 0.003612), "0.00361");
        assert_eq!(fmt_scaled("2.50", 2.6), "2.60");
        assert_eq!(fmt_scaled("5", 5.6), "5.6");
    }
}

//! Coeur : format data.acd, fichiers .ini / .lut, modifications ("edits"), reglages guides, presets.

use crate::util::*;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::sync::OnceLock;

pub type Files = IndexMap<String, Vec<u8>>;
pub type R<T> = Result<T, String>;

// --------------------------------------------------------------------------- //
//  data.acd
// --------------------------------------------------------------------------- //

pub fn acd_key(folder: &str) -> Vec<u8> {
    let o: Vec<i64> = folder.to_lowercase().chars().map(|c| c as i64).collect();
    let n = o.len();
    let k1 = o.iter().sum::<i64>() & 0xFF;
    let mut k2: i64 = 0;
    let mut i = 0;
    while n >= 1 && i < n - 1 {
        k2 = k2.wrapping_mul(o[i]).wrapping_sub(o[i + 1]);
        i += 2;
    }
    let k2 = k2 & 0xFF;
    let mut k3: i64 = 0;
    let mut i = 1;
    while n >= 3 && i < n - 3 {
        k3 *= o[i];
        k3 /= o[i + 1] + 0x1B; // int(a / b) : troncature vers zero
        k3 += -0x1B - o[i - 1];
        i += 3;
    }
    let k3 = k3 & 0xFF;
    let mut k4: i64 = 0x1683;
    for x in o.iter().skip(1) {
        k4 -= x;
    }
    let k4 = k4 & 0xFF;
    let mut k5: i64 = 0x42;
    let mut i = 1;
    while n >= 4 && i < n - 4 {
        k5 = (o[i] + 0xF).wrapping_mul(k5).wrapping_mul(o[i - 1] + 0xF).wrapping_add(0x16);
        i += 4;
    }
    let k5 = k5 & 0xFF;
    let mut k6: i64 = 0x65;
    let mut i = 0;
    while n >= 2 && i < n - 2 {
        k6 -= o[i];
        i += 2;
    }
    let k6 = k6 & 0xFF;
    let mut k7: i64 = 0xAB;
    let mut i = 0;
    while n >= 2 && i < n - 2 {
        k7 = k7.rem_euclid(o[i]);
        i += 2;
    }
    let k7 = k7 & 0xFF;
    let mut k8: i64 = 0xAB;
    for i in 0..n.saturating_sub(1) {
        k8 = k8 / o[i] + o[i + 1];
    }
    let k8 = k8 & 0xFF;
    [k1, k2, k3, k4, k5, k6, k7, k8].iter().map(|k| k.to_string()).collect::<Vec<_>>().join("-").into_bytes()
}

fn i32_at(d: &[u8], p: usize) -> Option<i32> {
    d.get(p..p + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn acd_header(raw: &[u8]) -> Vec<u8> {
    if raw.len() >= 8 && i32_at(raw, 0).unwrap_or(0) < 0 { raw[..8].to_vec() } else { Vec::new() }
}

/// Lit data.acd en memoire. only : noms a decoder (les autres sont sautes).
pub fn read_acd(data: &[u8], folder: &str, only: Option<&[&str]>) -> R<Files> {
    if data.len() < 12 {
        return Err("fichier data.acd vide ou tronqué".into());
    }
    let mut pos = if i32_at(data, 0).unwrap() < 0 { 8 } else { 0 };
    let key = acd_key(folder);
    let kl = key.len();
    let mut out = Files::new();
    let bad = || "structure inconnue".to_string();
    while pos < data.len() {
        let nl = i32_at(data, pos).ok_or_else(bad)?;
        if !(0 < nl && nl < 260) {
            return Err(bad());
        }
        pos += 4;
        let nl = nl as usize;
        let name_b = data.get(pos..pos + nl).ok_or_else(bad)?;
        let name = latin1_decode(name_b);
        pos += nl;
        let cl = i32_at(data, pos).ok_or_else(bad)?;
        if cl < 0 || pos + 4 + (cl as usize) * 4 > data.len() {
            return Err(bad());
        }
        pos += 4;
        let cl = cl as usize;
        if only.map_or(true, |o| o.contains(&name.as_str())) {
            let mut v = Vec::with_capacity(cl);
            for (i, j) in (pos..pos + cl * 4).step_by(4).enumerate() {
                v.push(data[j].wrapping_sub(key[i % kl]));
            }
            out.insert(name, v);
        }
        pos += cl * 4;
    }
    if only.map_or(true, |o| o.contains(&"car.ini")) {
        let ci = out.get("car.ini").map(|v| &v[..v.len().min(400)]).unwrap_or(&[]);
        let printable = ci.iter().filter(|&&c| c == 9 || c == 10 || c == 13 || (32..127).contains(&c)).count();
        if ci.is_empty() || !ci.contains(&b'[') || (printable as f64) < 0.95 * ci.len() as f64 {
            return Err("clé de déchiffrement non reconnue (car.ini illisible)".into());
        }
    }
    Ok(out)
}

/// Fabrique un data.acd (meme format que le jeu). Relire puis reecrire un original redonne les memes octets.
pub fn pack_acd(files: &Files, folder: &str, header: &[u8]) -> R<Vec<u8>> {
    let key = acd_key(folder);
    let kl = key.len();
    let mut out = header.to_vec();
    for (name, content) in files {
        let nb = latin1_encode(name)?;
        out.extend_from_slice(&(nb.len() as i32).to_le_bytes());
        out.extend_from_slice(&nb);
        out.extend_from_slice(&(content.len() as i32).to_le_bytes());
        out.reserve(content.len() * 4);
        for (i, b) in content.iter().enumerate() {
            out.push(b.wrapping_add(key[i % kl]));
            out.extend_from_slice(&[0, 0, 0]);
        }
    }
    Ok(out)
}

// --------------------------------------------------------------------------- //
//  .ini en conservant le format
// --------------------------------------------------------------------------- //
const W: &str = r"[\t\n\x0B\x0C\r\x1C-\x1F \x{85}\x{A0}]";
const NW: &str = r"\t\n\x0B\x0C\r\x1C-\x1F \x{85}\x{A0}";

fn sec_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(&format!(r"^{W}*\[([^\]]+)\]")).unwrap())
}
fn key_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(&format!(r"^({W}*)([^;\[\]={NW}][^=;]*?)({W}*={W}*)([^;\r\n]*?)({W}*)(;.*?)?(\r?\n?)$")).unwrap()
    })
}
fn lut_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        let n = r"-?[0-9]+(?:\.[0-9]+)?|-?\.[0-9]+";
        Regex::new(&format!(r"^({W}*)({n})({W}*\|{W}*)({n})({W}*(?:;|//).*|{W}*)$")).unwrap()
    })
}

pub struct IniRow {
    pub section: String,
    pub key: String,
    pub value: String,
}

pub fn parse_ini(text: &str) -> Vec<IniRow> {
    let mut rows = Vec::new();
    let mut sec = String::new();
    for line in splitlines_keep(text) {
        if let Some(m) = sec_re().captures(line) {
            sec = py_strip(&m[1]).to_string();
            continue;
        }
        if let Some(m) = key_re().captures(line) {
            rows.push(IniRow { section: sec.clone(), key: py_strip(&m[2]).to_string(), value: py_strip(&m[4]).to_string() });
        }
    }
    rows
}

pub fn resolve(files: &Files, fname: &str) -> Option<String> {
    if files.contains_key(fname) {
        return Some(fname.to_string());
    }
    let low = fname.to_lowercase();
    files.keys().find(|k| k.to_lowercase() == low).cloned()
}

pub fn get_value(files: &Files, fname: &str, section: &str, key: &str) -> Option<String> {
    let real = resolve(files, fname)?;
    let raw = files.get(&real)?;
    let (s, k) = (section.to_uppercase(), key.to_uppercase());
    INI_MEMO.with(|m| {
        let mut m = m.borrow_mut();
        // compare tout le contenu : jamais une valeur d'un autre fichier
        let i = match m.iter().position(|(b, _)| b == raw) {
            Some(i) => i,
            None => {
                let mut map = std::collections::HashMap::new();
                for r in parse_ini(&latin1_decode(raw)) {
                    map.entry((r.section.to_uppercase(), r.key.to_uppercase())).or_insert(r.value);
                }
                if m.len() >= 16 {
                    m.remove(0);
                }
                m.push((raw.clone(), map));
                m.len() - 1
            }
        };
        m[i].1.get(&(s, k)).cloned()
    })
}

type IniMap = std::collections::HashMap<(String, String), String>;
thread_local! {
    /// Derniers fichiers .ini lus : les limites et libelles demandent des dizaines de valeurs du meme fichier
    static INI_MEMO: std::cell::RefCell<Vec<(Vec<u8>, IniMap)>> = const { std::cell::RefCell::new(vec![]) };
}

/// Remplace la valeur d'une cle existante. Ok((texte, true)) = remplace, (texte, false) = cle absente.
pub fn set_ini_value(text: &str, section: &str, key: &str, value: &str) -> R<(String, bool)> {
    if value.contains('\n') || value.contains('\r') || (value.contains('[') && py_strip(value).starts_with('[')) {
        return Err("valeur invalide".into());
    }
    let lines = splitlines_keep(text);
    let (s, k) = (section.to_uppercase(), key.to_uppercase());
    let mut cur = String::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(m) = sec_re().captures(line) {
            cur = py_strip(&m[1]).to_uppercase();
            continue;
        }
        if cur != s {
            continue;
        }
        if let Some(m) = key_re().captures(line) {
            if py_strip(&m[2]).to_uppercase() == k {
                // cle sans valeur : les blancs apres « = » contiennent la fin de ligne, elle reste apres la valeur
                let (eq, end) = m[3].split_at(m[3].find(['\r', '\n']).unwrap_or(m[3].len()));
                let nl = format!("{}{}{}{}{}{}{}{end}", &m[1], &m[2], eq, value, &m[5], m.get(6).map_or("", |x| x.as_str()), &m[7]);
                let mut out = String::with_capacity(text.len() + value.len());
                for (j, l) in lines.iter().enumerate() {
                    out.push_str(if j == i { &nl } else { l });
                }
                return Ok((out, true));
            }
        }
    }
    Ok((text.to_string(), false))
}

// --------------------------------------------------------------------------- //
//  .lut
// --------------------------------------------------------------------------- //
pub fn parse_lut(text: &str) -> Vec<(f64, f64)> {
    let mut pts = Vec::new();
    for line in splitlines(text) {
        if let Some(m) = lut_re().captures(line) {
            if let (Ok(a), Ok(b)) = (m[2].parse::<f64>(), m[4].parse::<f64>()) {
                pts.push((a, b));
            }
        }
    }
    pts
}

pub fn scale_lut(text: &str, factor: f64) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    for line in splitlines_keep(text) {
        let body = line.trim_end_matches(['\r', '\n']);
        let eol = &line[body.len()..];
        match lut_re().captures(body) {
            Some(m) => {
                let v: f64 = m[4].parse().unwrap_or(0.0);
                out.push_str(&format!("{}{}{}{}{}", &m[1], &m[2], &m[3], fmt2(v * factor), &m[5]));
            }
            None => out.push_str(body),
        }
        out.push_str(eol);
    }
    out
}

// --------------------------------------------------------------------------- //
//  Modifications
// --------------------------------------------------------------------------- //
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edits {
    pub ini: IndexMap<String, IndexMap<String, IndexMap<String, String>>>,
    pub lut: IndexMap<String, String>,
    pub ops: Vec<(String, f64)>, // scale_lut : (fichier, facteur)
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.ini.is_empty() && self.lut.is_empty() && self.ops.is_empty()
    }
    pub fn set(&mut self, f: &str, s: &str, k: &str, v: &str) {
        self.ini.entry(f.into()).or_default().entry(s.into()).or_default().insert(k.into(), v.into());
    }
    pub fn remove(&mut self, f: &str, s: &str, k: &str) {
        if let Some(secs) = self.ini.get_mut(f) {
            if let Some(kv) = secs.get_mut(s) {
                kv.shift_remove(k);
                if kv.is_empty() {
                    secs.shift_remove(s);
                }
            }
            if secs.is_empty() {
                self.ini.shift_remove(f);
            }
        }
    }
    pub fn set_scale(&mut self, f: &str, factor: f64) {
        self.ops.retain(|(x, _)| x != f);
        if (factor - 1.0).abs() > 1e-9 {
            self.ops.push((f.to_string(), factor));
        }
    }
    pub fn get_scale(&self, f: &str) -> f64 {
        self.ops.iter().find(|(x, _)| x == f).map(|(_, v)| *v).unwrap_or(1.0)
    }
    pub fn to_json(&self) -> Value {
        let mut ini = Map::new();
        for (f, secs) in &self.ini {
            let mut sm = Map::new();
            for (s, kv) in secs {
                sm.insert(s.clone(), Value::Object(kv.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()));
            }
            ini.insert(f.clone(), Value::Object(sm));
        }
        json!({
            "ini": ini,
            "lut": Value::Object(self.lut.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect()),
            "ops": self.ops.iter().map(|(f, x)| json!({"type": "scale_lut", "file": f, "factor": x})).collect::<Vec<_>>(),
        })
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map_or(true, |x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// Valide des edits venant d'ailleurs (preset, interface).
pub fn sanitize_edits(e: &Value) -> R<Edits> {
    let o = e.as_object().ok_or("modifications invalides")?;
    let mut out = Edits::default();
    if truthy(o.get("ini")) {
        let ini = o["ini"].as_object().ok_or("modifications invalides")?;
        for (fname, secs) in ini {
            let secs = match secs.as_object() {
                Some(s) if safe_name(fname) => s,
                _ => return Err(format!("fichier invalide : {fname}")),
            };
            for (sec, kv) in secs {
                let kv = kv.as_object().ok_or("section invalide")?;
                for (k, v) in kv {
                    let v = py_strip(&py_str(v)).to_string();
                    let ks = format!("{k}{sec}");
                    if v.contains(['\r', '\n', '\0']) || ks.contains(['\r', '\n', '=', '[', ']', '\0']) {
                        return Err(format!("valeur invalide : {fname} [{sec}] {k}"));
                    }
                    out.set(fname, sec, k, &v);
                }
            }
        }
    }
    if truthy(o.get("lut")) {
        let lut = o["lut"].as_object().ok_or("modifications invalides")?;
        for (fname, text) in lut {
            match text.as_str() {
                Some(t) if safe_name(fname) && t.chars().count() <= 2_000_000 => {
                    out.lut.insert(fname.clone(), t.to_string());
                }
                _ => return Err(format!("fichier invalide : {fname}")),
            }
        }
    }
    if truthy(o.get("ops")) {
        let ops = o["ops"].as_array().ok_or("modifications invalides")?;
        for op in ops {
            let op = op.as_object().ok_or("opération inconnue")?;
            let file = op.get("file").and_then(|v| v.as_str()).unwrap_or("");
            if op.get("type").and_then(|v| v.as_str()) == Some("scale_lut") && safe_name(file) {
                let f = py_float(op.get("factor").ok_or("'factor'")?)?;
                if !(0.05..=10.0).contains(&f) {
                    return Err("facteur hors limites".into());
                }
                out.ops.push((file.to_string(), f));
            } else {
                return Err("operation inconnue".into());
            }
        }
    }
    Ok(out)
}

pub fn power_file(files: &Files) -> Option<String> {
    if let Some(name) = get_value(files, "engine.ini", "HEADER", "POWER_CURVE") {
        let name = py_strip(&name).to_lowercase();
        if let Some(c) = files.keys().find(|c| c.to_lowercase() == name) {
            return Some(c.clone());
        }
    }
    if files.contains_key("power.lut") { Some("power.lut".into()) } else { None }
}

/// Cles qu'on a le droit d'ajouter si elles n'existent pas (passage en transmission integrale).
fn addable(fname: &str, sec: &str, key: &str) -> bool {
    (fname.eq_ignore_ascii_case("drivetrain.ini") && sec.eq_ignore_ascii_case("AWD"))
        || (fname.eq_ignore_ascii_case("engine.ini") && sec.eq_ignore_ascii_case("TURBO_0"))
        || (fname.eq_ignore_ascii_case("engine.ini") && sec.eq_ignore_ascii_case("ENGINE_DATA") && key.eq_ignore_ascii_case("LIMITER_HZ"))
        || (fname.eq_ignore_ascii_case("engine.ini") && sec.eq_ignore_ascii_case(BOOST_SEC) && gear_of(key).is_some())
        || (fname.eq_ignore_ascii_case("sounds.ini") && pop_label(sec, key).is_some())
}
/// Petarades : quand le jeu les declenche (sounds.ini)
pub const POPS: [(&str, &str); 6] = [("MAXGAS", "gaz maxi pour péter"), ("TRIGGERGAS", "gaz à atteindre avant"), ("MINRPM", "à partir de"), ("MAXRPM", "jusqu'à"), ("VOLUME_IN", "volume cockpit"), ("VOLUME_OUT", "volume dehors")];
fn pop_label(sec: &str, key: &str) -> Option<String> {
    POPS.iter().find(|(k, _)| sec.eq_ignore_ascii_case("BACKFIRE") && k.eq_ignore_ascii_case(key)).map(|(_, l)| format!("Pétarades · {l}"))
}

// --------------------------------------------------------------------------- //
//  Boost par rapport : section a nous dans engine.ini (G1=60 ... en % de la pression max),
//  traduite a la construction en ctrl_turboN.ini, le controleur prevu par le jeu.
// --------------------------------------------------------------------------- //
pub const BOOST_SEC: &str = "ACT_BOOST_GEAR";
const CTRL_MARK: &str = "; --- AC Car Tuner ---";
fn gear_of(key: &str) -> Option<usize> {
    let n: usize = key.to_uppercase().strip_prefix('G')?.parse().ok()?;
    (1..=10).contains(&n).then_some(n)
}
pub fn gear_count(files: &Files) -> usize {
    get_value(files, "drivetrain.ini", "GEARS", "COUNT").and_then(|v| num(&v)).map(|x| x as usize).unwrap_or(6).clamp(1, 10)
}
/// Le jeu a deja un controleur de pression pour ce turbo (regime ou rapport) ?
pub fn has_turbo_ctrl(files: &Files) -> bool {
    (0..4).any(|i| resolve(files, &format!("ctrl_turbo{i}.ini")).is_some())
}
/// Ecriture unique d'un nombre ajoute par l'app (0.8, jamais 0.80) : meme reglage = meme fichier pour tous.
fn short_num(x: f64) -> String {
    format!("{}", (x * 1000.0).round() / 1000.0)
}
fn turbo_controllers(base: &Files, files: &mut Files) -> R<()> {
    let nv = |f: &Files, sec: &str, k: &str| get_value(f, "engine.ini", sec, k).and_then(|v| num(&v));
    let gears = gear_count(files);
    let pct: Vec<f64> = (1..=gears).map(|g| nv(files, BOOST_SEC, &format!("G{g}")).unwrap_or(100.0).clamp(0.0, 100.0)).collect();
    let by_gear = pct.iter().any(|p| (*p - 100.0).abs() > 1e-9);
    let same_gears = (1..=gears).all(|g| nv(base, BOOST_SEC, &format!("G{g}")).unwrap_or(100.0) == nv(files, BOOST_SEC, &format!("G{g}")).unwrap_or(100.0));
    let gear_lut = |f: &dyn Fn(f64) -> f64| {
        let mut l = format!("(|0={}", short_num(f(pct[0])));
        for (i, p) in pct.iter().enumerate() {
            l += &format!("|{}={}", i + 1, short_num(f(*p)));
        }
        l + "|)"
    };
    for i in 0..4 {
        let sec = format!("TURBO_{i}");
        let (m0, m1) = (nv(base, &sec, "MAX_BOOST").unwrap_or(0.0), nv(files, &sec, "MAX_BOOST").unwrap_or(0.0));
        let (w0, w1) = (nv(base, &sec, "WASTEGATE").unwrap_or(0.0), nv(files, &sec, "WASTEGATE").unwrap_or(0.0));
        for (name, old, new, gear) in [(format!("ctrl_turbo{i}.ini"), m0, m1, true), (format!("ctrl_wastegate{i}.ini"), w0, w1, false)] {
            let mut real = resolve(files, &name);
            // voiture deja preparee avec l'app (nos controleurs sont dans son data.acd) : ne pas les empiler
            if let Some(f) = real.clone() {
                let t = latin1_decode(&files[&f]);
                if let Some(at) = t.find(CTRL_MARK) {
                    if same_gears && (new - old).abs() <= 1e-9 {
                        continue;
                    }
                    if t[..at].trim().is_empty() {
                        files.shift_remove(&f);
                        real = None;
                    } else {
                        files.insert(f, latin1_encode(&t[..at])?);
                    }
                }
            }
            let mut extra: Vec<String> = vec![];
            if real.is_some() && old > 0.0 && (new - old).abs() > 1e-9 {
                // un controleur du mod remplace la pression d'engine.ini : sans ca, la changer n'avait aucun effet
                let r = short_num(new / old);
                extra.push(format!("INPUT=RPMS\nCOMBINATOR=MULT\nLUT=(|0={r}|20000={r}|)"));
            }
            if gear && by_gear && new > 0.0 {
                if real.is_some() {
                    extra.push(format!("INPUT=GEAR\nCOMBINATOR=MULT\nLUT={}", gear_lut(&|p| p / 100.0)));
                } else {
                    let cap = if w1 > 0.0 { new.min(w1) } else { new };
                    extra.push(format!("INPUT=GEAR\nCOMBINATOR=ADD\nLUT={}", gear_lut(&|p| if p >= 100.0 { new } else { cap * p / 100.0 })));
                }
            }
            if extra.is_empty() {
                continue;
            }
            let fname = real.unwrap_or(name);
            let mut text = files.get(&fname).map(|b| latin1_decode(b)).unwrap_or_default();
            let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
            if !text.is_empty() && !text.ends_with('\n') {
                text.push_str(nl);
            }
            let first = (0..32).find(|n| !text.to_uppercase().contains(&format!("[CONTROLLER_{n}]"))).unwrap_or(0);
            text.push_str(&format!("{CTRL_MARK}{nl}"));
            for (n, e) in extra.iter().enumerate() {
                text.push_str(&format!("[CONTROLLER_{}]\n{e}\nFILTER=0.95\nUP_LIMIT=10000\nDOWN_LIMIT=0\n\n", first + n).replace('\n', nl));
            }
            files.insert(fname, latin1_encode(&text)?);
        }
    }
    Ok(())
}

/// Ajoute une cle a la fin de sa section, ou cree la section en fin de fichier.
pub fn add_ini_value(text: &mut String, section: &str, key: &str, value: &str) -> bool {
    if value.contains(['\r', '\n', '\0']) || key.contains(['\r', '\n', '=', '[', ']', '\0']) || section.contains(['\r', '\n', '[', ']', '\0']) {
        return false;
    }
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let lines = splitlines_keep(text);
    let s = section.to_uppercase();
    let mut cur = String::new();
    let mut last_in_sec: Option<usize> = None;
    let mut found = false;
    for (i, line) in lines.iter().enumerate() {
        if let Some(m) = sec_re().captures(line) {
            cur = py_strip(&m[1]).to_uppercase();
            if cur == s {
                found = true;
                last_in_sec = Some(i);
            }
            continue;
        }
        if cur == s && key_re().is_match(line) {
            last_in_sec = Some(i);
        }
    }
    let new_line = format!("{key}={value}");
    if let (true, Some(at)) = (found, last_in_sec) {
        let mut out = String::with_capacity(text.len() + new_line.len() + 2);
        for (j, l) in lines.iter().enumerate() {
            out.push_str(l);
            if j == at {
                if !l.ends_with('\n') {
                    out.push_str(nl);
                }
                out.push_str(&new_line);
                out.push_str(nl);
            }
        }
        *text = out;
    } else {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(nl);
        }
        text.push_str(&format!("{nl}[{s}]{nl}{new_line}{nl}"));
    }
    true
}

/// Filet de securite : une voiture en AWD sans section [AWD] ne se charge pas dans le jeu.
fn ensure_awd_section(files: &mut Files) -> R<()> {
    let Some(real) = resolve(files, "drivetrain.ini") else { return Ok(()) };
    let t = get_value(files, &real, "TRACTION", "TYPE").map(|v| py_strip(&v).to_uppercase()).unwrap_or_default();
    if t != "AWD" || get_value(files, &real, "AWD", "FRONT_SHARE").is_some() {
        return Ok(());
    }
    let mut text = latin1_decode(&files[&real]);
    for (k, v) in awd_defaults(files, &real, 0.40) {
        if get_value(&text_files(&real, &text), &real, "AWD", &k).is_none() {
            add_ini_value(&mut text, "AWD", &k, &v);
        }
    }
    files.insert(real, latin1_encode(&text)?);
    Ok(())
}

fn text_files(name: &str, text: &str) -> Files {
    let mut f = Files::new();
    f.insert(name.to_string(), latin1_encode(text).unwrap_or_default());
    f
}

/// Valeurs d'une section [AWD] raisonnable, en reprenant le differentiel d'origine pour l'arriere.
fn awd_defaults(base: &Files, real: &str, front: f64) -> Vec<(String, String)> {
    let g = |k: &str, d: f64| get_value(base, real, "DIFFERENTIAL", k).and_then(|v| num(&v)).unwrap_or(d);
    let orig = get_value(base, real, "TRACTION", "TYPE").map(|v| py_strip(&v).to_uppercase()).unwrap_or_default();
    let (rp, rc, rl) = if orig == "RWD" { (g("POWER", 0.35), g("COAST", 0.2), g("PRELOAD", 15.0)) } else { (0.35, 0.20, 15.0) };
    let f2 = |x: f64| format!("{:.2}", x);
    vec![
        ("FRONT_SHARE".into(), format!("{}", (front * 100.0).round() as i64)),
        ("FRONT_DIFF_POWER".into(), "0.15".into()),
        ("FRONT_DIFF_COAST".into(), "0.05".into()),
        ("FRONT_DIFF_PRELOAD".into(), "0".into()),
        ("CENTRE_DIFF_POWER".into(), "0.30".into()),
        ("CENTRE_DIFF_COAST".into(), "0.20".into()),
        ("CENTRE_DIFF_PRELOAD".into(), "20".into()),
        ("REAR_DIFF_POWER".into(), f2(rp.clamp(0.0, 1.0))),
        ("REAR_DIFF_COAST".into(), f2(rc.clamp(0.0, 1.0))),
        ("REAR_DIFF_PRELOAD".into(), format!("{}", rl.max(0.0).round() as i64)),
    ]
}

/// Applique les modifications. Retourne (fichiers, elements ignores).
pub fn build_files(base: &Files, edits: &Edits) -> R<(Files, Vec<String>)> {
    let mut files = base.clone();
    let mut skipped = Vec::new();
    for (fname, secs) in &edits.ini {
        let fname = resolve(&files, fname).unwrap_or_else(|| fname.clone());
        let Some(raw) = files.get(&fname) else {
            skipped.push(format!("{fname} (fichier absent)"));
            continue;
        };
        let mut text = latin1_decode(raw);
        for (sec, kv) in secs {
            for (k, v) in kv {
                let st = match set_ini_value(&text, sec, k, v) {
                    Ok((t, found)) => {
                        text = t;
                        found
                    }
                    Err(_) => false,
                };
                let st = st || (addable(&fname, sec, k) && add_ini_value(&mut text, sec, k, v));
                if !st {
                    skipped.push(format!("{fname} [{sec}] {k}"));
                }
            }
        }
        files.insert(fname, latin1_encode(&text)?);
    }
    ensure_awd_section(&mut files)?;
    for (fname, text) in &edits.lut {
        if safe_name(fname) {
            let real = resolve(&files, fname).unwrap_or_else(|| fname.clone());
            files.insert(real, latin1_encode(text)?);
        }
    }
    for (f0, factor) in &edits.ops {
        let f = resolve(&files, f0).unwrap_or_else(|| f0.clone());
        if let Some(raw) = files.get(&f) {
            let t = scale_lut(&latin1_decode(raw), *factor);
            files.insert(f, latin1_encode(&t)?);
        } else {
            skipped.push(format!("{f} (fichier absent)"));
        }
    }
    turbo_controllers(base, &mut files)?;
    Ok((files, skipped))
}

// --------------------------------------------------------------------------- //
//  Aide et schema des reglages rapides
// --------------------------------------------------------------------------- //
/// Aides des « ? » : ce que c'est, puis ce qui se passe quand on monte (↑) ou baisse (↓), puis un conseil.
/// L'app ajoute elle-meme la valeur d'origine et la zone conseillee de la voiture.
fn help(key: &str) -> &'static str {
    match key {
        "TOTALMASS" => "Poids total de la voiture avec le pilote, sans l'essence.\n↑ Plus lourd : elle accélère et freine moins bien, mais bouge moins.\n↓ Plus léger : elle accélère, freine et tourne mieux.\nConseil : si tu enlèves beaucoup de poids, assouplis un peu les ressorts, sinon elle saute sur les bosses.",
        "LIMITER" => "Régime où le moteur coupe (la zone rouge).\n↑ Plus haut : tu gardes chaque vitesse plus longtemps.\n↓ Plus bas : tu dois passer les vitesses plus tôt.\nConseil : regarde la courbe de puissance. Si elle redescend avant le limiteur, le monter ne sert à rien.",
        "MINIMUM" => "Régime du moteur au ralenti, sans toucher l'accélérateur.\n↑ Plus haut : le moteur cale moins et repart plus vite.\n↓ Plus bas : ralenti plus calme.\nConseil : ça ne change presque rien en course.",
        "INERTIA@engine.ini" => "Le poids des pièces qui tournent dans le moteur (volant moteur, vilebrequin).\n↑ Plus haut : le moteur monte et descend lentement en régime, la voiture est plus douce.\n↓ Plus bas : il prend ses tours très vite, comme avec un volant moteur allégé.\nConseil : baisse un peu pour une voiture plus nerveuse, sans aller trop loin.",
        "DEFAULT_TURBO_ADJUSTMENT" => "Position de départ de la molette de turbo, sur les voitures qui en ont une dans l'habitacle.\n↑ 100 % = pleine pression.\n↓ 0 % = pression mini.\nConseil : laisse à 100 % pour avoir toute la puissance dès le départ.",
        "MAX_BOOST" => "Pression maximale que le turbo peut donner, en bar. À 1 bar, le moteur a environ deux fois plus de couple que sans turbo.\n↑ Plus haut : plus de puissance, mais les pneus et la boîte souffrent plus.\n↓ Plus bas : moins de puissance, plus facile à conduire.\nConseil : la wastegate limite cette pression. Monte les deux ensemble, ou utilise la carte « Turbo » qui le fait pour toi.",
        "WASTEGATE" => "La soupape qui s'ouvre pour empêcher le turbo de dépasser une pression, en bar.\n↑ Plus haut : le turbo peut souffler plus fort.\n↓ Plus bas : la pression est coupée plus tôt.\nConseil : si elle est plus basse que la pression max, c'est elle qui décide.",
        "CG_LOCATION" => "Part du poids posée sur les roues avant : 50 % = moitié devant, moitié derrière.\n↑ Plus haut (poids devant) : stable, mais la voiture va plus tout droit en virage.\n↓ Plus bas (poids derrière) : elle tourne mieux, mais l'arrière part plus facilement.\nConseil : 1 % se sent déjà. Bouge doucement.",
        "ARB" => "Barre qui relie la roue gauche et la roue droite pour empêcher la caisse de pencher.\n↑ Plus raide : la voiture penche moins et répond plus vite.\n↓ Plus souple : elle penche plus, mais les roues accrochent mieux sur les bosses.\nConseil : c'est le meilleur réglage pour l'équilibre. Elle va tout droit en virage : assouplis l'avant ou durcis l'arrière. Elle part en tête-à-queue : fais l'inverse.",
        "SPRING_RATE" => "Dureté du ressort de chaque roue.\n↑ Plus dur : la caisse bouge moins et réagit vite, mais la voiture saute sur les bosses.\n↓ Plus souple : elle colle mieux sur route bosselée, mais penche et plonge plus.\nConseil : si tu durcis les ressorts, durcis aussi la détente, sinon la voiture rebondit.",
        "DAMP_BUMP" => "Freine la suspension quand elle s'écrase doucement : au freinage, en virage, à l'accélération.\n↑ Plus dur : la caisse plonge et penche moins vite, la voiture est plus précise.\n↓ Plus souple : mouvements plus lents et plus confortables.\nConseil : change-le avec la détente lente, dans le même sens.",
        "DAMP_FAST_BUMP" => "Freine la suspension quand elle s'écrase d'un coup : vibreurs, trous, bosses sèches.\n↑ Plus dur : la voiture tape et peut sauter sur les vibreurs.\n↓ Plus souple : elle avale mieux les chocs.\nConseil : baisse-le si la voiture saute sur les vibreurs.",
        "DAMP_REBOUND" => "Freine la suspension quand elle se détend doucement, après un virage ou un freinage.\n↑ Plus dur : la caisse revient lentement, la voiture est posée.\n↓ Plus souple : elle revient vite et peut se balancer.\nConseil : en général plus fort que la compression. Si la voiture rebondit, monte-le.",
        "DAMP_FAST_REBOUND" => "Freine la suspension quand elle se détend d'un coup, juste après une bosse.\n↑ Plus dur : la roue met du temps à retoucher le sol après une bosse.\n↓ Plus souple : elle retombe vite et garde le contact.\nConseil : ne le monte pas trop, sinon la voiture se tasse sur les bosses qui se suivent.",
        "ROD_LENGTH" => "Hauteur de la voiture, en millimètres.\n↑ Plus haut : elle passe mieux les bosses, mais penche plus.\n↓ Plus bas : elle penche moins et tient mieux la route, jusqu'à ce qu'elle touche le sol.\nConseil : descends de 5 mm en 5 mm. Garde l'avant un peu plus bas que l'arrière.",
        "TOE_OUT" => "Angle des roues vues de dessus. Au-dessus de 0, elles s'ouvrent vers l'extérieur ; en dessous, elles se referment vers l'intérieur.\n↑ Plus ouvert : la voiture entre plus vite en virage, mais elle est nerveuse en ligne droite.\n↓ Plus fermé : plus stable, surtout à l'arrière.\nConseil : toutes petites valeurs seulement (0,0005). Trop, et les pneus chauffent tout droit.",
        "STATIC_CAMBER" => "Inclinaison des roues vues de face, en degrés. En négatif, le haut de la roue rentre vers la voiture.\n↑ Vers 0 : meilleur freinage et meilleure accélération.\n↓ Plus négatif : plus de grip en virage, jusqu'à un certain point.\nConseil : souvent entre -1° et -3,5°. Au-delà, le pneu ne touche plus le sol à plat et tu perds du grip.",
        "CAMBER_MIN" => "Le carrossage le plus négatif que tu pourras choisir dans le menu de réglages, dans le jeu.\nCe n'est pas le carrossage de la voiture, seulement la limite du menu.\nConseil : l'app l'élargit toute seule si ton carrossage dépasse.",
        "CAMBER_MAX" => "Le carrossage le plus proche de 0 (ou positif) que tu pourras choisir dans le menu de réglages, dans le jeu.\nCe n'est pas le carrossage de la voiture, seulement la limite du menu.",
        "BUMP_STOP_RATE" => "Dureté du tampon que la suspension touche quand elle est écrasée à fond.\n↑ Plus dur : gros choc quand elle arrive en bout de course.\n↓ Plus souple : choc amorti, mais la caisse descend plus et peut toucher le sol.\nConseil : à toucher surtout si tu as beaucoup baissé la voiture.",
        "DY0" | "DY_REF" => "Accroche du pneu sur le côté, donc en virage.\n↑ Plus haut : tu passes plus vite en virage et la voiture glisse moins.\n↓ Plus bas : elle glisse plus. Baisse seulement l'arrière pour drifter.\nConseil : 0,05 se sent déjà beaucoup. Garde l'avant et l'arrière proches pour ne pas casser l'équilibre.",
        "DX0" | "DX_REF" => "Accroche du pneu en ligne droite : accélération et freinage.\n↑ Plus haut : elle patine moins et freine plus court.\n↓ Plus bas : elle patine et bloque plus vite les roues.\nConseil : si tu ajoutes de la puissance et que ça patine, monte un peu les roues motrices.",
        "WIDTH" => "Largeur du pneu, en millimètres.\n↑ Plus large : le pneu travaille sur une plus grande surface et supporte mieux la charge.\n↓ Plus étroit : l'inverse.\nConseil : le dessin de la roue dans le jeu ne change pas. Reste proche de l'origine.",
        "RADIUS" => "Rayon de la roue avec son pneu, en millimètres.\n↑ Plus grand : vitesse max plus haute, accélération plus molle.\n↓ Plus petit : elle accélère plus fort, mais plafonne plus tôt.\nConseil : change l'avant et l'arrière pareil. Pour les vitesses, le rapport final est plus propre.",
        "RATE" => "Dureté du pneu lui-même quand il s'écrase, comme un petit ressort.\n↑ Plus dur : direction plus directe, mais la voiture saute sur les bosses.\n↓ Plus souple : elle absorbe mieux, mais répond moins vite.\nConseil : laisse l'origine si tu n'as pas de problème précis.",
        "MAX_TORQUE" => "Force totale des freins quand tu appuies à fond.\n↑ Plus fort : elle freine plus court, jusqu'à ce que les roues bloquent.\n↓ Plus doux : plus facile à doser, mais elle s'arrête plus loin.\nConseil : si les roues bloquent tout de suite (ou si l'ABS travaille tout le temps), baisse.",
        "FRONT_SHARE" => "Part du freinage envoyée aux roues avant.\n↑ Plus devant : stable au freinage, mais les roues avant bloquent et elle va tout droit.\n↓ Plus derrière : elle tourne mieux en freinant, mais l'arrière peut partir.\nConseil : bouge de 1 % en 1 %.",
        "HANDBRAKE_TORQUE" => "Force du frein à main sur les roues arrière.\n↑ Plus fort : l'arrière bloque d'un coup, pratique pour lancer un drift.\n↓ Plus doux : l'arrière glisse progressivement.",
        "FINAL" => "Rapport qui agit sur toutes les vitesses en même temps.\n↑ Plus haut (plus court) : elle accélère plus fort, mais la vitesse max baisse.\n↓ Plus bas (plus long) : vitesse max plus haute, accélération plus molle.\nConseil : règle-le pour arriver au bout de la dernière vitesse à la fin de la plus longue ligne droite.",
        "GEAR" => "Longueur de cette vitesse.\n↑ Plus haut (plus court) : elle pousse plus fort, mais tu changes plus tôt.\n↓ Plus bas (plus long) : elle va plus loin avant de changer.\nConseil : chaque vitesse doit rester plus petite que celle d'avant, avec des écarts réguliers.",
        "POWER@DIFFERENTIAL" => "Le différentiel laisse les deux roues motrices tourner à des vitesses différentes. Ici, son blocage quand tu accélères : 0 % = libre, 100 % = bloqué.\n↑ Plus bloqué : les deux roues poussent ensemble, elle sort mieux de virage, et l'arrière part plus facilement en propulsion.\n↓ Plus libre : plus doux, mais une roue peut patiner toute seule.\nConseil : 0,2 à 0,5 pour la route et le circuit, 0,8 et plus pour le drift.",
        "COAST@DIFFERENTIAL" => "Blocage du différentiel quand tu lèves le pied ou que tu freines : 0 % = libre, 100 % = bloqué.\n↑ Plus bloqué : l'arrière reste stable au freinage, mais la voiture tourne moins en entrée.\n↓ Plus libre : elle entre mieux en virage, mais l'arrière bouge plus.\nConseil : monte-le si l'arrière part quand tu lèves le pied.",
        "PRELOAD" => "Force de blocage du différentiel toujours présente, même sans accélérer ni freiner, en Nm.\n↑ Plus haut : réactions plus constantes, mais elle tourne moins bien à basse vitesse.\n↓ Plus bas : elle tourne plus librement.",
        "FRONT_SHARE@AWD" => "Part du couple moteur envoyée aux roues avant, en %.\n↑ Plus devant : elle tire droit et pardonne plus, comme une traction.\n↓ Plus derrière : elle est plus joueuse, comme une propulsion.\nConseil : 30 à 40 % pour une voiture sportive, 50 % pour du neutre.",
        "CENTRE_DIFF_POWER" | "FRONT_DIFF_POWER" | "REAR_DIFF_POWER" => "Blocage de ce différentiel à l'accélération : 0 % = libre, 100 % = bloqué.\n↑ Plus bloqué : plus de motricité, mais la voiture tourne moins.\n↓ Plus libre : elle tourne mieux, mais peut patiner.\nCentral : entre l'avant et l'arrière. Avant et arrière : entre la roue gauche et la roue droite.",
        "CENTRE_DIFF_COAST" | "FRONT_DIFF_COAST" | "REAR_DIFF_COAST" => "Blocage de ce différentiel quand tu lèves le pied : 0 % = libre, 100 % = bloqué.\n↑ Plus bloqué : plus stable au freinage.\n↓ Plus libre : elle entre mieux en virage.",
        "CENTRE_DIFF_PRELOAD" | "REAR_DIFF_PRELOAD" => "Force de blocage toujours présente dans ce différentiel, en Nm.\n↑ Plus haut : réactions plus constantes, elle tourne moins à basse vitesse.\n↓ Plus bas : elle tourne plus librement.",
        "PRESENT@ABS" | "PRESENT@ABS_V2" => "L'ABS empêche les roues de bloquer quand tu freines fort.\n• Avec : tu peux freiner à fond et continuer à tourner.\n• Sans : tu dois doser, sinon les roues bloquent et la voiture va tout droit.\nConseil : dans les aides du jeu, l'ABS doit être sur « Usine » pour suivre ce réglage.",
        "SLIP_RATIO_LIMIT@ABS" | "SLIP_RATIO_LIMIT@ABS_V2" => "Combien la roue peut glisser avant que l'ABS relâche le frein.\n↑ Plus haut : il intervient plus tard, tu freines plus fort mais les roues peuvent bloquer un peu.\n↓ Plus bas : il intervient très tôt, c'est sûr mais elle s'arrête plus loin.\nConseil : autour de 10 à 13 % en général.",
        "RATE_HZ@ABS" | "RATE_HZ@ABS_V2" => "Nombre de corrections de l'ABS par seconde.\n↑ Plus haut : freinage lisse et précis, comme une voiture récente.\n↓ Plus bas : la pédale vibre et le freinage est moins régulier, comme un vieil ABS.",
        "COCKPIT_ADJUSTABLE@DATA" => "Permet de changer la répartition avant / arrière en roulant, avec une touche du jeu.\n• Oui : pratique en course, tu l'adaptes virage par virage.\n• Non : la répartition reste fixe.",
        "FRONT_MAX_GLOW" | "REAR_MAX_GLOW" => "Lumière des disques quand les freins sont très chauds.\n↑ Plus haut : disques rouge vif après un gros freinage.\n↓ 0 : ils ne rougissent jamais.\nC'est seulement visuel, le freinage ne change pas.",
        "TORQUE_K@TEMPS_FRONT" | "TORQUE_K@TEMPS_REAR" => "Vitesse à laquelle les freins chauffent quand tu freines.\n↑ Plus haut : ils chauffent vite et finissent par freiner moins bien.\n↓ Plus bas : ils tiennent plus longtemps.\nConseil : baisse un peu si tes freins lâchent après quelques tours.",
        "COOL_TRANSFER" => "Vitesse à laquelle les freins refroidissent.\n↑ Plus haut : comme de grosses écopes, ils restent efficaces longtemps.\n↓ Plus bas : ils gardent la chaleur.\nConseil : des freins trop froids freinent mal aussi. Ne monte pas trop.",
        "PRESENT@TRACTION_CONTROL" | "PRESENT@TRACTION_CONTROL_V2" => "L'antipatinage coupe un peu le moteur quand les roues motrices patinent.\n• Avec : départs et sorties de virage plus faciles.\n• Sans : tu doses toi-même, obligatoire pour drifter.\nConseil : dans les aides du jeu, il doit être sur « Usine » pour suivre ce réglage.",
        "SLIP_RATIO_LIMIT" => "Combien les roues peuvent patiner avant que l'antipatinage coupe.\n↑ Plus haut : il laisse glisser plus, la voiture est plus vive.\n↓ Plus bas : il coupe très tôt, c'est sûr mais elle accélère moins.\nConseil : autour de 8 à 15 % en général.",
        "CHANGE_UP_TIME" => "Temps pour passer la vitesse au-dessus, en millièmes de seconde.\n↑ Plus haut : changement lent, comme une boîte manuelle tranquille.\n↓ Plus bas : changement rapide, comme une boîte de course.\nConseil : 50 à 100 pour une boîte à palettes, 200 à 300 pour une boîte manuelle.",
        "CHANGE_DN_TIME" => "Temps pour rétrograder, en millièmes de seconde.\n↑ Plus haut : plus lent, le frein moteur arrive plus tard.\n↓ Plus bas : tu descends les vitesses très vite.\nConseil : garde une valeur proche du passage vers le haut.",
        "MAX_TORQUE@CLUTCH" => "Couple maximal que l'embrayage peut passer aux roues, en Nm.\n↑ Plus haut : il ne patine pas, même avec beaucoup de puissance.\n↓ Plus bas : il patine à pleine charge et tu perds de l'accélération.\nConseil : il doit rester au-dessus du couple du moteur. À monter si tu ajoutes un turbo ou de la puissance.",
        "ELECTRONIC" => "Coup de gaz automatique quand tu rétrogrades, pour que le moteur tourne à la bonne vitesse.\n• Oui : rétrogradages doux, les roues arrière ne bloquent pas.\n• Non : tu fais le talon-pointe toi-même.",
        "ACTIVE@DOWNSHIFT_PROTECTION" => "Refuse de rétrograder si le moteur risque de dépasser son régime maximum.\n• Oui : le moteur est protégé.\n• Non : tu peux le casser en descendant trop de vitesses d'un coup.",
        "TORQUE@COAST_REF" => "Force avec laquelle le moteur ralentit la voiture quand tu lèves le pied.\n↑ Plus fort : elle ralentit sans freiner, mais l'arrière peut bouger en propulsion.\n↓ Plus faible : elle roule plus librement, comme en roue libre.\nConseil : baisse-le si l'arrière part quand tu lâches l'accélérateur.",
        "RPM_THRESHOLD" => "Régime à partir duquel le moteur s'abîme.\n↑ Plus haut : moteur plus solide.\n↓ Plus bas : il casse plus vite.\nConseil : garde-le au-dessus du limiteur. Si tu montes le limiteur, monte-le aussi.",
        "TURBO_BOOST_THRESHOLD" => "Pression de turbo à partir de laquelle le moteur s'abîme, en bar.\n↑ Plus haut : il supporte plus de pression.\n↓ Plus bas : il casse plus vite.\nConseil : garde-la au-dessus de la pression max du turbo.",
        "LAG_UP" => "Le temps que met le turbo pour arriver à 90 % de sa pression quand tu accélères, à peu près.\n↑ Plus long : il pousse en retard, comme un gros turbo à l'ancienne.\n↓ Plus court : il répond presque tout de suite.\nConseil : 0,1 s se sent déjà.",
        "LAG_DN" => "Le temps que met la pression à retomber quand tu lâches l'accélérateur, à peu près.\n↑ Plus long : elle reste, la relance est meilleure.\n↓ Plus court : elle tombe tout de suite.",
        "REFERENCE_RPM" => "Régime où le turbo donne toute sa pression.\n↑ Plus haut : gros turbo, il pousse tard mais fort.\n↓ Plus bas : petit turbo, il pousse tôt.\nConseil : baisse-le si la voiture est molle à bas régime.",
        "PROGRESSIVE_SPRING_RATE" => "Le ressort devient plus dur quand il s'écrase.\n↑ Plus haut : souple au début, ferme quand la voiture est chargée.\n↓ 0 : la même dureté tout le temps.",
        "PACKER_RANGE" => "Distance que la suspension peut parcourir avant de taper, en millimètres.\n↑ Plus long : elle avale les grosses bosses.\n↓ Plus court : elle tape vite, la caisse reste plate.\nConseil : ne le réduis pas si tu as déjà baissé la voiture.",
        "TRACK" => "Distance entre la roue gauche et la roue droite, en millimètres.\n↑ Plus large : elle penche moins et tient mieux en virage, comme avec des élargisseurs.\n↓ Plus étroit : elle penche plus.\nConseil : 10 à 30 mm suffisent. Au-delà, les roues sortent des ailes.",
        "PRESSURE_IDEAL" => "Pression où le pneu accroche le mieux, une fois chaud.\nCe n'est pas la pression de départ : c'est celle à atteindre en roulant.\nConseil : laisse l'origine, et règle plutôt la pression de départ pour arriver ici à chaud.",
        "STEER_LOCK" => "Angle maximal du volant d'un seul côté, en degrés. 450 = 900 degrés en tout.\n↑ Plus grand : volant doux et précis, il faut tourner beaucoup.\n↓ Plus petit : les roues tournent vite.\nConseil : mets la moitié de l'angle de ton volant.",
        "STEER_RATIO" => "Nombre de degrés de volant pour tourner les roues de 1 degré.\n↑ Plus haut : direction calme, il faut plus tourner.\n↓ Plus bas : direction vive, et les roues braquent plus. Utile en drift.\nConseil : 10 à 12 pour une voiture vive, 14 à 17 pour une voiture de route. Si le chiffre d'origine a un signe moins, garde-le.",
        "FFMULT" => "Force du retour dans ton volant pour cette voiture.\n↑ Plus fort : volant lourd, tu sens mieux la route.\n↓ Plus faible : volant léger.\nConseil : baisse si le volant sature, c'est-à-dire s'il est dur partout pareil.",
        "FUEL" => "Essence au départ, en litres. 1 litre pèse environ 0,75 kg.\n↑ Plus : tu roules plus longtemps, mais la voiture est plus lourde.\n↓ Moins : plus rapide, mais tu tombes en panne plus tôt.\nConseil : le menu du jeu peut remplacer cette valeur avant la course.",
        "MAX_FUEL" => "Taille du réservoir, en litres.\n↑ Plus grand : moins d'arrêts en course longue.\n↓ Plus petit : moins de poids possible.",
        "CONSUMPTION" => "Essence brûlée par le moteur.\n↑ Plus haut : elle boit plus.\n↓ Plus bas : elle va plus loin avec un plein.",
        "ANGLE" => "Inclinaison de l'aileron, en degrés.\n↑ Plus incliné : il appuie plus la voiture au sol, elle tient mieux dans les virages rapides, mais elle va moins vite en ligne droite.\n↓ Moins incliné : plus de vitesse max, moins de grip à haute vitesse.\nConseil : trop d'appui à l'arrière seulement, et l'avant ne tourne plus à haute vitesse.",
        "CL_GAIN" => "Force avec laquelle l'air plaque la voiture au sol à cet endroit.\n↑ Plus haut : plus de grip dans les virages rapides.\n↓ Plus bas : plus légère à haute vitesse.\nConseil : ça ne change presque rien sous 80 km/h.",
        "CD_GAIN" => "Force avec laquelle l'air freine la voiture à cet endroit.\n↑ Plus haut : vitesse max plus basse.\n↓ Plus bas : elle va plus vite en ligne droite.\nConseil : baisse celle de la carrosserie pour gagner en vitesse max.",
        _ => "",
    }
}

fn group_help(g: &str) -> &'static str {
    match g {
        "Poids" => "Le poids joue sur tout : accélération, freinage et tenue de route.",
        "Régime moteur" => "Jusqu'où le moteur monte dans les tours, et à quelle vitesse il réagit.\nLa puissance se règle dans la carte « Puissance », la pression dans la carte « Turbo ».",
        "Turbo · détail" => "Les vraies valeurs du turbo dans les fichiers du jeu.\nLa carte « Turbo » les règle déjà pour toi. À toucher seulement pour affiner.",
        "Hauteur et ressorts" => "À quelle hauteur roule la voiture et comment elle s'écrase sur les bosses.\nPlus ferme : elle penche moins. Plus souple : elle colle mieux à une route abîmée.\nConseil : si tu la baisses, durcis un peu les ressorts pour qu'elle ne tape pas.",
        "Amortisseurs" => "Ils freinent les mouvements de la caisse.\n« Lente » : quand la caisse penche ou plonge. « Rapide » : quand la roue prend un choc.\nCompression : la suspension s'écrase. Détente : elle remonte.\nConseil : change un seul réglage à la fois, puis fais quelques tours.",
        "Barres antiroulis" => "Elles empêchent la caisse de pencher et règlent l'équilibre entre l'avant et l'arrière.\nLa voiture va tout droit en virage : l'avant est trop raide. Elle part en tête-à-queue : c'est l'arrière.",
        "Pneus" => "Les valeurs affichées sont celles de la gomme montée au départ. Tes changements valent pour toutes les gommes de la voiture.",
        "Freins" => "Force des freins et partage entre l'avant et l'arrière.",
        "Boîte de vitesses" => "La longueur des vitesses.\nPlus court : elle accélère mieux. Plus long : elle va plus vite au bout.",
        "Différentiel" => "Il laisse les roues motrices gauche et droite tourner à des vitesses différentes en virage.\nPlus bloqué : les deux roues poussent ensemble. Plus libre : elle tourne plus facilement.",
        "4 roues motrices" => "Comment le couple est partagé entre l'avant et l'arrière, et le blocage de chaque différentiel.",
        "Carrossage, pincement et voie" => "La position des roues par rapport à la voiture.\nCarrossage : roues vues de face. Pincement : roues vues de dessus. Voie : largeur entre les deux roues.",
        "ABS" => "L'aide qui empêche les roues de bloquer au freinage.",
        "Disques" => "La température des freins et la lueur des disques chauds.\nSi la voiture a une chauffe réglable, ses freins perdent en force quand ils sont trop chauds ou trop froids. La lueur est seulement visuelle.",
        "Antipatinage" => "L'aide qui empêche les roues motrices de patiner à l'accélération.",
        "Embrayage et passages" => "La vitesse des changements de rapport et ce que l'embrayage peut supporter.",
        "Solidité du moteur" => "Les seuils à partir desquels le moteur s'abîme dans le jeu.\nÀ monter si tu augmentes le régime ou la pression du turbo.",
        "Ailerons et carrosserie" => "Comment l'air agit sur la voiture.\nAppui : l'air la plaque au sol, plus de grip en virage rapide. Traînée : l'air la freine, moins de vitesse max.",
        "Volant" => "Ce que tu sens et ce que tu dois tourner. Ça ne change pas la voiture elle-même.",
        "Essence" => "La quantité au départ, le réservoir et la consommation.",
        "Carrossage · menu du jeu" => "Les valeurs que tu pourras choisir au stand, dans le jeu.\nElles suivent toutes seules le carrossage choisi au-dessus.",
        _ => "",
    }
}

fn help_for(sec: &str, key: &str) -> &'static str {
    let k = key.to_uppercase();
    if k.starts_with("GEAR_") {
        return help("GEAR");
    }
    let a = help(&format!("{k}@{}", sec.to_uppercase()));
    if !a.is_empty() {
        return a;
    }
    if sec.to_uppercase() == "ENGINE_DATA" {
        let b = help(&format!("{k}@engine.ini"));
        if !b.is_empty() {
            return b;
        }
    }
    help(&k)
}

#[derive(Clone)]
pub struct Field {
    pub label: String,
    pub file: String,
    pub sec: String,
    pub key: String,
    pub unit: String,
    pub help: String,
}

fn q(label: &str, file: &str, sec: &str, key: &str, unit: &str) -> Field {
    Field { label: label.into(), file: file.into(), sec: sec.into(), key: key.into(), unit: unit.into(), help: help_for(sec, key).into() }
}

/// Suffixe de la gomme montee par defaut dans le jeu : "" pour FRONT/REAR, "_1" pour FRONT_1/REAR_1...
pub fn default_compound(files: &Files) -> String {
    let i = get_value(files, "tyres.ini", "COMPOUND_DEFAULT", "INDEX").and_then(|v| num(&v)).unwrap_or(0.0) as i64;
    let s = format!("_{i}");
    let has = |a: &str| get_value(files, "tyres.ini", &format!("{a}{s}"), "RADIUS").is_some();
    if i > 0 && has("FRONT") && has("REAR") { s } else { String::new() }
}

/// Toutes les gommes d'un essieu : FRONT, FRONT_1, FRONT_2... (`kind` = "FRONT", "THERMAL_REAR"...)
pub fn compounds(files: &Files, kind: &str, key: &str) -> Vec<(String, String)> {
    std::iter::once(kind.to_string()).chain((1..=9).map(|n| format!("{kind}_{n}"))).filter_map(|s| get_value(files, "tyres.ini", &s, key).map(|v| (s, v))).collect()
}

fn tyre_kind(sec: &str) -> Option<String> {
    let s = sec.to_uppercase();
    let k = s.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches('_');
    ["FRONT", "REAR", "THERMAL_FRONT", "THERMAL_REAR"].contains(&k).then(|| k.to_string())
}

/// Cle de grip lue par le jeu. Pneus version 10 : DY_REF / DX_REF, et DY0 / DX0 ne servent plus a rien.
pub fn grip_key(files: &Files, sec: &str, lateral: bool) -> &'static str {
    let (r, o) = if lateral { ("DY_REF", "DY0") } else { ("DX_REF", "DX0") };
    let v = get_value(files, "tyres.ini", "HEADER", "VERSION").and_then(|v| num(&v)).unwrap_or(10.0);
    let has = |k: &str| get_value(files, "tyres.ini", sec, k).is_some();
    if has(r) && (v >= 8.0 || !has(o)) { r } else { o }
}

/// Courbe de grip (DY_CURVE / DX_CURVE) : quand elle existe, le jeu la lit a la place du chiffre
pub fn grip_curve(files: &Files, sec: &str, lateral: bool) -> Option<String> {
    let n = get_value(files, "tyres.ini", sec, if lateral { "DY_CURVE" } else { "DX_CURVE" })?;
    resolve(files, py_strip(&n)).filter(|f| f.to_lowercase().ends_with(".lut"))
}

/// Les deux ecritures du meme grip : ancienne et actuelle
fn grip_pair(key: &str) -> Option<(&'static str, bool)> {
    match key.to_uppercase().as_str() {
        "DY0" => Some(("DY_REF", true)),
        "DY_REF" => Some(("DY0", true)),
        "DX0" => Some(("DX_REF", false)),
        "DX_REF" => Some(("DX0", false)),
        _ => None,
    }
}

/// Meme reglage sur les autres gommes de la voiture : sinon il ne marche qu'avec une seule gomme
pub fn tyre_twins(files: &Files, f: &Field) -> Vec<(String, String, String)> {
    if !f.file.eq_ignore_ascii_case("tyres.ini") {
        return vec![];
    }
    let Some(k) = tyre_kind(&f.sec) else { return vec![] };
    let me = f.key.to_uppercase();
    std::iter::once(me.clone()).chain(grip_pair(&me).map(|p| p.0.to_string()))
        .flat_map(|key| compounds(files, &k, &key).into_iter().map(move |(s, v)| (s, v, key.clone())))
        .filter(|(s, _, key)| !(s.eq_ignore_ascii_case(&f.sec) && *key == me)).collect()
}

/// Un reglage de pneus ecrit pour FRONT / REAR vaut pour toutes les gommes de la voiture
pub fn expand_tyres(base: &Files, ops: &[Op]) -> Vec<Op> {
    let sec_of = |o: &Op| match o { Op::Ini { file, sec, key, .. } if file.eq_ignore_ascii_case("tyres.ini") => Some((sec.to_uppercase(), key.to_uppercase())), _ => None };
    let known: Vec<(String, String)> = ops.iter().filter_map(sec_of).collect();
    let mut out = vec![];
    let mut curves: Vec<(String, String, f64)> = vec![]; // fichier, essieu, facteur
    let awd = awd_section(base);
    for o in ops {
        // sur une 4 roues motrices, le jeu ignore [DIFFERENTIAL] : c'est le differentiel arriere qui agit
        if let (Some(a), Op::Ini { file, sec, key, .. }) = (awd, o) {
            if file.eq_ignore_ascii_case("drivetrain.ini") && sec.eq_ignore_ascii_case("DIFFERENTIAL") {
                let mut n = o.clone();
                if let Op::Ini { sec, key: k, .. } = &mut n {
                    *sec = a.into();
                    *k = format!("REAR_DIFF_{key}");
                }
                out.push(n);
                continue;
            }
        }
        if let Op::Ini { file, sec, key, .. } = o {
            // pieces facultatives (turbos, elements aero, aides, casse, chaleur des freins, menu du jeu) : si la voiture ne les a pas, on passe
            let v2 = file == "electronics.ini" && get_value(base, file, &format!("{sec}_V2"), key).is_some();
            if !v2 && (["TURBO_", "WING_", "TEMPS_", "CAMBER_"].iter().any(|p| sec.starts_with(p)) || sec == "DAMAGE" || file == "electronics.ini") && resolve(base, file).and_then(|f| get_value(base, &f, sec, key)).and_then(|v| num(&v)).is_none() {
                continue;
            }
            // un element qui souleve la voiture ne doit pas la soulever plus
            if key == "CL_GAIN" && !crate::sim::wing_lift(base, sec).map_or(false, |v| v > 0.001) {
                continue;
            }
            // CSP lit la section _V2 quand elle existe
            if file == "electronics.ini" {
                let v2 = format!("{sec}_V2");
                if get_value(base, file, &v2, "PRESENT").is_some() {
                    let mut n = o.clone();
                    if let Op::Ini { sec, .. } = &mut n {
                        *sec = v2;
                    }
                    out.push(n);
                    continue;
                }
            }
        }
        let Some((s, k)) = sec_of(o) else { out.push(o.clone()); continue };
        if tyre_kind(&s).as_deref() != Some(s.as_str()) {
            out.push(o.clone());
            continue;
        }
        let ratio = match o { Op::Ini { kind, factor, .. } if kind == "scale" => Some(*factor), _ => None };
        let pair = grip_pair(&k).filter(|_| ratio.is_some());
        // la cle demandee n'existe pas ici mais son equivalent si : rien a signaler comme absent
        if get_value(base, "tyres.ini", &s, &k).is_some() || pair.map_or(true, |p| get_value(base, "tyres.ini", &s, p.0).is_none()) {
            out.push(o.clone());
        }
        for key in std::iter::once(k.clone()).chain(pair.map(|p| p.0.to_string())) {
            for (s2, _) in compounds(base, &s, &key) {
                if (s2 != s || key != k) && !known.contains(&(s2.clone(), key.clone())) {
                    let mut n = o.clone();
                    if let Op::Ini { sec, key: kk, .. } = &mut n {
                        *sec = s2;
                        *kk = key.clone();
                    }
                    out.push(n);
                }
            }
        }
        if let (Some((_, lat)), Some(f)) = (pair, ratio) {
            for n in std::iter::once(s.clone()).chain((1..=9).map(|n| format!("{s}_{n}"))) {
                if let Some(c) = grip_curve(base, &n, lat) {
                    if !curves.iter().any(|x| x.0 == c && x.1 == s) {
                        curves.push((c, s.clone(), f));
                    }
                }
            }
        }
    }
    // une courbe partagee avant / arriere ne bouge que si les deux essieux demandent la meme chose
    let shared = |c: &str| ["FRONT", "REAR"].iter().all(|a| std::iter::once(a.to_string()).chain((1..=9).map(|n| format!("{a}_{n}"))).any(|s| [true, false].iter().any(|l| grip_curve(base, &s, *l).as_deref() == Some(c))));
    let mut done: Vec<String> = vec![];
    for (c, _, f) in &curves {
        let same: Vec<f64> = curves.iter().filter(|x| x.0 == *c).map(|x| x.2).collect();
        let ok = if shared(c) { same.len() > 1 && same.iter().all(|x| x == f) } else { true };
        if ok && !done.contains(c) {
            done.push(c.clone());
            out.push(Op::ScaleLut { file: Some(c.clone()), factor: *f });
        }
    }
    out
}

pub struct Group {
    pub zone: &'static str,
    pub name: String,
    pub help: String,
    pub fields: Vec<(Field, String)>, // (champ avec nom de fichier reel, valeur d'origine)
}

/// Section de la transmission 4 roues motrices que le jeu lit vraiment (AWD2 a la sienne). None : 2 roues motrices.
fn awd_section(files: &Files) -> Option<&'static str> {
    let t = get_value(files, "drivetrain.ini", "TRACTION", "TYPE")?.trim().to_uppercase();
    match t.as_str() {
        "AWD2" => Some("AWD2"),
        t if t.starts_with("AWD") => Some("AWD"),
        _ => None,
    }
}

/// Les reglages ranges par partie de la voiture : (zone, titre, champs), dans l'ordre d'affichage.
/// Niveaux de l'antipatinage (tc) ou de l'ABS (abs), reglables en roulant : CURVE nomme un fichier « niveau|glisse permise ».
/// Sans fichier, la voiture n'a qu'un seuil : SLIP_RATIO_LIMIT.
pub struct Levels {
    pub sec: String,
    pub file: String,
    /// la voiture a deja ce fichier dans CURVE
    pub used: bool,
    pub rows: Vec<(f64, f64)>,
}
pub fn levels(files: &Files, tc: bool) -> Option<Levels> {
    let s = if tc { "TRACTION_CONTROL" } else { "ABS" };
    let e = resolve(files, "electronics.ini")?;
    let sec = [format!("{s}_V2"), s.to_string()].into_iter().find(|x| get_value(files, &e, x, "PRESENT").is_some())?;
    let curve = py_strip(&get_value(files, &e, &sec, "CURVE")?).to_string();
    // une courbe ecrite dans la ligne elle-meme (CSP) n'est pas un fichier : on n'y touche pas
    if !curve.is_empty() && !(safe_name(&curve) && curve.to_lowercase().ends_with(".lut")) {
        return None;
    }
    let rows = |f: &str| resolve(files, f).and_then(|r| files.get(&r)).map(|b| parse_lut(&latin1_decode(b))).unwrap_or_default();
    if curve.is_empty() {
        return Some(Levels { sec, file: if tc { "traction_control.lut" } else { "abs_control.lut" }.into(), used: false, rows: vec![] });
    }
    let r = rows(&curve);
    if r.len() > 40 || r.iter().any(|x| !(0.0..=2.0).contains(&x.1)) {
        return None;
    }
    Some(Levels { sec, file: resolve(files, &curve).unwrap_or(curve), used: true, rows: r })
}
pub fn quick_schema(files: &Files) -> Vec<Group> {
    let engine = vec![
        q("Limiteur de régime", "engine.ini", "ENGINE_DATA", "LIMITER", "tr/min"),
        q("Ralenti", "engine.ini", "ENGINE_DATA", "MINIMUM", "tr/min"),
        q("Inertie moteur", "engine.ini", "ENGINE_DATA", "INERTIA", "kg·m²"),
        q("Frein moteur", "engine.ini", "COAST_REF", "TORQUE", "Nm"),
    ];
    let solid = vec![q("Régime de casse", "engine.ini", "DAMAGE", "RPM_THRESHOLD", "tr/min"), q("Pression de casse", "engine.ini", "DAMAGE", "TURBO_BOOST_THRESHOLD", "bar")];
    let mut turbo = vec![];
    let many = get_value(files, "engine.ini", "TURBO_1", "MAX_BOOST").is_some();
    for i in 0..4 {
        let t = format!("TURBO_{i}");
        let n = if many { format!("Turbo {} · ", i + 1) } else { String::new() };
        let l = |x: &str| if many { format!("{n}{x}") } else { let mut c = x.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() };
        // une valeur hors de 0 a 1 ne se lit pas en secondes : elle reste telle quelle
        let lag = |k: &str| get_value(files, "engine.ini", &t, k).and_then(|v| num(&v)).map_or("", |v| if (0.0..0.9999).contains(&v) { "lag" } else { "" });
        turbo.push(q(&l("pression max"), "engine.ini", &t, "MAX_BOOST", "bar"));
        turbo.push(q(&l("wastegate"), "engine.ini", &t, "WASTEGATE", "bar"));
        turbo.push(q(&l("pleine pression à"), "engine.ini", &t, "REFERENCE_RPM", "tr/min"));
        turbo.push(q(&l("temps de montée"), "engine.ini", &t, "LAG_UP", lag("LAG_UP")));
        turbo.push(q(&l("temps de descente"), "engine.ini", &t, "LAG_DN", lag("LAG_DN")));
    }
    turbo.push(q("Molette de turbo au départ", "engine.ini", "ENGINE_DATA", "DEFAULT_TURBO_ADJUSTMENT", "ratio"));
    let mut gears = vec![q("Rapport final", "drivetrain.ini", "GEARS", "FINAL", ":1")];
    for i in 1..9 {
        gears.push(q(&format!("Vitesse {i}"), "drivetrain.ini", "GEARS", &format!("GEAR_{i}"), ":1"));
    }
    let awd_sec = awd_section(files);
    let diff = if awd_sec.is_some() { vec![] } else { vec![
        q("Blocage à l'accélération", "drivetrain.ini", "DIFFERENTIAL", "POWER", "ratio"),
        q("Blocage au lever de pied", "drivetrain.ini", "DIFFERENTIAL", "COAST", "ratio"),
        q("Précharge", "drivetrain.ini", "DIFFERENTIAL", "PRELOAD", "Nm"),
    ] };
    let shift = vec![
        q("Passage vers le haut", "drivetrain.ini", "GEARBOX", "CHANGE_UP_TIME", "ms"),
        q("Rétrogradage", "drivetrain.ini", "GEARBOX", "CHANGE_DN_TIME", "ms"),
        q("Couple max de l'embrayage", "drivetrain.ini", "CLUTCH", "MAX_TORQUE", "Nm"),
        q("Coup de gaz automatique", "drivetrain.ini", "AUTOBLIP", "ELECTRONIC", "bool"),
        q("Protection du moteur", "drivetrain.ini", "DOWNSHIFT_PROTECTION", "ACTIVE", "bool"),
    ];
    // les versions recentes de CSP lisent la section _V2 quand elle existe
    let v2 = |s: &str| { let n = format!("{s}_V2"); if get_value(files, "electronics.ini", &n, "PRESENT").is_some() { n } else { s.to_string() } };
    let (abs, tc) = (v2("ABS"), v2("TRACTION_CONTROL"));
    let tc = vec![q("Antipatinage", "electronics.ini", &tc, "PRESENT", "bool"), q("Seuil de déclenchement", "electronics.ini", &tc, "SLIP_RATIO_LIMIT", "ratio")];
    let abs = vec![q("ABS", "electronics.ini", &abs, "PRESENT", "bool"), q("Seuil de déclenchement", "electronics.ini", &abs, "SLIP_RATIO_LIMIT", "ratio"), q("Corrections par seconde", "electronics.ini", &abs, "RATE_HZ", "Hz")];
    let awd = ["FRONT_SHARE", "CENTRE_DIFF_POWER", "CENTRE_DIFF_COAST", "CENTRE_DIFF_PRELOAD", "FRONT_DIFF_POWER", "FRONT_DIFF_COAST", "REAR_DIFF_POWER", "REAR_DIFF_COAST", "REAR_DIFF_PRELOAD"]
        .iter()
        .filter(|_| awd_sec.is_some())
        .map(|k| q(drive_label("AWD", k).unwrap_or(k), "drivetrain.ini", awd_sec.unwrap_or("AWD"), k, if *k == "FRONT_SHARE" { "%" } else if k.ends_with("PRELOAD") { "Nm" } else { "ratio" }))
        .collect();
    let mut arb = vec![q("Raideur avant", "suspensions.ini", "ARB", "FRONT", "Nm/k"), q("Raideur arrière", "suspensions.ini", "ARB", "REAR", "Nm/k")];
    for f in arb.iter_mut() {
        f.help = help("ARB").into();
    }
    let mut groups: Vec<(&str, &str, Vec<Field>)> = vec![
        ("engine", "Régime moteur", engine),
        ("engine", "Turbo · détail", turbo),
        ("engine", "Solidité du moteur", solid),
        ("trans", "Boîte de vitesses", gears),
        ("trans", "Différentiel", diff),
        ("trans", "4 roues motrices", awd),
        ("trans", "Embrayage et passages", shift),
        ("trans", "Antipatinage", tc),
    ];
    // l'avant et l'arriere d'un meme reglage se suivent : l'interface les montre ensemble
    let both = |label: &str, key: &str, unit: &str| vec![q(&format!("{label} avant"), "suspensions.ini", "FRONT", key, unit), q(&format!("{label} arrière"), "suspensions.ini", "REAR", key, unit)];
    groups.push(("susp", "Hauteur et ressorts", [
        both("Hauteur de caisse", "ROD_LENGTH", "m"),
        both("Raideur du ressort", "SPRING_RATE", "N/m"),
        both("Ressort progressif", "PROGRESSIVE_SPRING_RATE", "N/m²"),
        both("Débattement", "PACKER_RANGE", "m"),
        both("Butée de suspension", "BUMP_STOP_RATE", "N/m"),
    ].concat()));
    groups.push(("susp", "Amortisseurs", [
        both("Compression lente", "DAMP_BUMP", "Ns/m"),
        both("Compression rapide", "DAMP_FAST_BUMP", "Ns/m"),
        both("Détente lente", "DAMP_REBOUND", "Ns/m"),
        both("Détente rapide", "DAMP_FAST_REBOUND", "Ns/m"),
    ].concat()));
    groups.push(("susp", "Barres antiroulis", arb));
    let mut range = vec![];
    for (sec, name) in [("CAMBER_LF", "Avant"), ("CAMBER_LR", "Arrière")] {
        for (k, l, h) in [("MIN", "mini", "CAMBER_MIN"), ("MAX", "maxi", "CAMBER_MAX")] {
            let mut a = q(&format!("{name} · {l}"), "setup.ini", sec, k, "°");
            a.help = help(h).into();
            range.push(a);
        }
    }
    let dc = default_compound(files);
    let mut axles: Vec<Vec<Field>> = vec![];
    for (axle, name) in [("FRONT", "avant"), ("REAR", "arrière")] {
        let axle = &format!("{axle}{dc}");
        let mut tyres = vec![];
        let mut p = q("Pression", "tyres.ini", axle, "PRESSURE_STATIC", "psi");
        p.help = format!("Pression des pneus au départ, encore froids. Elle monte toute seule en roulant.\n↑ Trop haute : le pneu gonfle, touche moins le sol et glisse.\n↓ Trop basse : il s'écrase, chauffe et la voiture devient molle.\nConseil : vise la pression idéale une fois les pneus chauds{}. Dans le jeu, repars du réglage par défaut, sinon un ancien réglage enregistré garde l'ancienne pression.",
            get_value(files, "tyres.ini", axle, "PRESSURE_IDEAL").map(|v| format!(" ({v} psi sur cette voiture)")).unwrap_or_default());
        tyres.push(p);
        // une courbe de grip remplace le chiffre : le regler ici ne ferait rien dans le jeu
        if grip_curve(files, axle, true).is_none() {
            tyres.push(q("Grip en virage", "tyres.ini", axle, grip_key(files, axle, true), "g"));
        }
        if grip_curve(files, axle, false).is_none() {
            tyres.push(q("Grip en ligne droite", "tyres.ini", axle, grip_key(files, axle, false), "g"));
        }
        tyres.push(q("Pression idéale à chaud", "tyres.ini", axle, "PRESSURE_IDEAL", "psi"));
        tyres.push(q("Largeur", "tyres.ini", axle, "WIDTH", "m"));
        tyres.push(q("Rayon", "tyres.ini", axle, "RADIUS", "m"));
        tyres.push(q("Raideur", "tyres.ini", axle, "RATE", "N/m"));
        for f in tyres.iter_mut() {
            f.label = format!("{} {name}", f.label);
        }
        axles.push(tyres);
    }
    // meme reglage, avant puis arriere ; un reglage present d'un seul cote reste a sa place
    let rear = axles.pop().unwrap_or_default();
    let mut tyres: Vec<Field> = vec![];
    let stem = |f: &Field| f.label.trim_end_matches(" avant").trim_end_matches(" arrière").to_string();
    for f in axles.pop().unwrap_or_default() {
        let k = stem(&f);
        tyres.push(f);
        tyres.extend(rear.iter().filter(|r| stem(r) == k).cloned());
    }
    let have: Vec<String> = tyres.iter().map(stem).collect();
    tyres.extend(rear.into_iter().filter(|r| !have.contains(&stem(r))));
    groups.push(("tyres", "Pneus", tyres));
    groups.push((
        "tyres",
        "Carrossage, pincement et voie",
        vec![
            q("Carrossage avant", "suspensions.ini", "FRONT", "STATIC_CAMBER", "°"),
            q("Carrossage arrière", "suspensions.ini", "REAR", "STATIC_CAMBER", "°"),
            q("Pincement avant", "suspensions.ini", "FRONT", "TOE_OUT", "m"),
            q("Pincement arrière", "suspensions.ini", "REAR", "TOE_OUT", "m"),
            q("Voie avant", "suspensions.ini", "FRONT", "TRACK", "m"),
            q("Voie arrière", "suspensions.ini", "REAR", "TRACK", "m"),
        ],
    ));
    groups.push(("tyres", "Carrossage · menu du jeu", range));
    groups.push((
        "brakes",
        "Freins",
        vec![
            q("Force de freinage", "brakes.ini", "DATA", "MAX_TORQUE", "Nm"),
            q("Répartition avant", "brakes.ini", "DATA", "FRONT_SHARE", "ratio"),
            q("Frein à main", "brakes.ini", "DATA", "HANDBRAKE_TORQUE", "Nm"),
            q("Répartition réglable en roulant", "brakes.ini", "DATA", "COCKPIT_ADJUSTABLE", "bool"),
        ],
    ));
    groups.push(("brakes", "ABS", abs));
    let two = |label: &str, a: (&str, &str), b: (&str, &str)| vec![q(&format!("{label} avant"), "brakes.ini", a.0, a.1, ""), q(&format!("{label} arrière"), "brakes.ini", b.0, b.1, "")];
    groups.push(("brakes", "Disques", [
        two("Chauffe", ("TEMPS_FRONT", "TORQUE_K"), ("TEMPS_REAR", "TORQUE_K")),
        two("Refroidissement", ("TEMPS_FRONT", "COOL_TRANSFER"), ("TEMPS_REAR", "COOL_TRANSFER")),
        two("Lueur rouge", ("DISCS_GRAPHICS", "FRONT_MAX_GLOW"), ("DISCS_GRAPHICS", "REAR_MAX_GLOW")),
    ].concat()));
    groups.push(("steer", "Volant", vec![
        q("Angle du volant", "car.ini", "CONTROLS", "STEER_LOCK", "°"),
        q("Démultiplication", "car.ini", "CONTROLS", "STEER_RATIO", ":1"),
        q("Retour de force", "car.ini", "CONTROLS", "FFMULT", "ratio"),
    ]));
    let mut air: Vec<Field> = vec![];
    for i in 0..10 {
        let sec = format!("WING_{i}");
        let Some(raw) = get_value(files, "aero.ini", &sec, "NAME") else { continue };
        let up = raw.trim().to_uppercase();
        let name = match up.as_str() { "BODY" => "Carrosserie".to_string(), "FRONT" => "Avant".into(), "REAR" => "Arrière".into(), "REAR AEROFOIL" | "REAR WING" | "WING" | "REAR SPOILER" => "Aileron arrière".into(), "DIFFUSER" => "Diffuseur".into(), "FRONT SPLITTER" | "SPLITTER" => "Lame avant".into(), "" => format!("Élément {}", i + 1), _ => { let l = up.to_lowercase(); l[..1].to_uppercase() + &l[1..] } };
        let on = |k: &str| get_value(files, "aero.ini", &sec, k).and_then(|v| num(&v)).map_or(false, |v| v > 0.0);
        if up != "BODY" {
            air.push(q(&format!("{name} · angle"), "aero.ini", &sec, "ANGLE", "°"));
        }
        // un gain a zero n'a pas de courbe derriere : le montrer ne servirait a rien
        // sans appui a cet endroit (ou si l'air y souleve la voiture), le gain n'a pas l'effet attendu : on ne le propose pas
        if on("CL_GAIN") && crate::sim::wing_lift(files, &sec).map_or(false, |v| v > 0.001) {
            air.push(q(&format!("{name} · appui"), "aero.ini", &sec, "CL_GAIN", ""));
        }
        if on("CD_GAIN") {
            air.push(q(&format!("{name} · traînée"), "aero.ini", &sec, "CD_GAIN", ""));
        }
    }
    // deux elements du meme nom : on les numerote
    let names: Vec<String> = air.iter().map(|f| f.label.clone()).collect();
    for (i, f) in air.iter_mut().enumerate() {
        if names.iter().filter(|n| **n == f.label).count() > 1 {
            let k = names[..=i].iter().filter(|n| **n == names[i]).count();
            f.label = f.label.replacen(" · ", &format!(" {k} · "), 1);
        }
    }
    groups.push(("aero", "Ailerons et carrosserie", air));
    groups.push(("mass", "Poids", vec![q("Masse totale", "car.ini", "BASIC", "TOTALMASS", "kg"), q("Poids sur l'avant", "suspensions.ini", "BASIC", "CG_LOCATION", "ratio")]));
    groups.push(("mass", "Essence", vec![q("Au départ", "car.ini", "FUEL", "FUEL", "L"), q("Réservoir", "car.ini", "FUEL", "MAX_FUEL", "L"), q("Consommation", "car.ini", "FUEL", "CONSUMPTION", "")]));
    let mut out = vec![];
    for (zone, gname, fields) in groups {
        let mut rows = vec![];
        for f in fields {
            if let Some(v) = get_value(files, &f.file, &f.sec, &f.key) {
                let mut f2 = f.clone();
                f2.file = resolve(files, &f.file).unwrap_or(f.file.clone());
                rows.push((f2, v));
            }
        }
        if !rows.is_empty() {
            out.push(Group { zone, name: gname.into(), help: group_help(gname).into(), fields: rows });
        }
    }
    out
}

fn friendly_labels(files: &Files) -> IndexMap<(String, String, String), String> {
    let mut out = IndexMap::new();
    for g in quick_schema(files) {
        for (f, _) in g.fields {
            out.insert((f.file.clone(), f.sec.to_uppercase(), f.key.to_uppercase()), format!("{} · {}", g.name, f.label));
        }
    }
    // les autres gommes et la chauffe, pour une liste de changements lisible
    if let Some(tf) = resolve(files, "tyres.ini") {
        for (ax, an) in [("FRONT", "Pneus avant"), ("REAR", "Pneus arrière")] {
            for (sec, name) in compounds(files, ax, "NAME") {
                let pre = if name.trim().is_empty() { String::new() } else { format!("{} · ", cut(name.trim(), 30)) };
                for (k, l) in [("DY_REF", "grip en virage"), ("DX_REF", "grip en ligne droite"), ("DY0", "grip en virage (ancien format)"), ("DX0", "grip en ligne droite (ancien format)"), ("WIDTH", "largeur"), ("RADIUS", "rayon"), ("RATE", "raideur"), ("PRESSURE_STATIC", "pression"), ("FRICTION_K", "chauffe en glisse")] {
                    let s = if k == "FRICTION_K" { format!("THERMAL_{sec}") } else { sec.clone() };
                    out.entry((tf.clone(), s, k.to_string())).or_insert_with(|| format!("{an} · {pre}{l}"));
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Change {
    pub label: String,
    pub before: String,
    pub after: String,
}

/// Libelles des reglages ajoutes par l'app (turbo, rupteur, boost par rapport).
fn engine_label(sec: &str, key: &str) -> Option<String> {
    let (s, k) = (sec.to_uppercase(), key.to_uppercase());
    if s == BOOST_SEC {
        return gear_of(&k).map(|g| format!("Boost par rapport · {} (% de la pression)", if g == 1 { "1re".into() } else { format!("{g}e") }));
    }
    if s == "ENGINE_DATA" && k == "LIMITER_HZ" {
        return Some("Moteur · Fréquence du rupteur (Hz)".into());
    }
    let i: usize = s.strip_prefix("TURBO_")?.parse().ok()?;
    let l = match k.as_str() {
        "LAG_DN" => "retombée de pression",
        "LAG_UP" => "montée en pression",
        "DISPLAY_MAX_BOOST" => "pression affichée",
        "REFERENCE_RPM" => "régime de pleine pression",
        "GAMMA" => "progressivité",
        "COCKPIT_ADJUSTABLE" => "réglable en conduite",
        "MAX_BOOST" => "pression max",
        "WASTEGATE" => "wastegate",
        _ => return None,
    };
    Some(format!("Turbo {} · {l}", i + 1))
}

fn drive_label(sec: &str, key: &str) -> Option<&'static str> {
    Some(match (sec.to_uppercase().replace("AWD2", "AWD").as_str(), key.to_uppercase().as_str()) {
        ("TRACTION", "TYPE") => "roues motrices",
        ("AWD", "FRONT_SHARE") => "4x4 · part du couple à l'avant (%)",
        ("AWD", "FRONT_DIFF_POWER") => "4x4 · diff. avant, accélération",
        ("AWD", "FRONT_DIFF_COAST") => "4x4 · diff. avant, décélération",
        ("AWD", "FRONT_DIFF_PRELOAD") => "4x4 · diff. avant, précharge",
        ("AWD", "CENTRE_DIFF_POWER") => "4x4 · diff. central, accélération",
        ("AWD", "CENTRE_DIFF_COAST") => "4x4 · diff. central, décélération",
        ("AWD", "CENTRE_DIFF_PRELOAD") => "4x4 · diff. central, précharge",
        ("AWD", "REAR_DIFF_POWER") => "4x4 · diff. arrière, accélération",
        ("AWD", "REAR_DIFF_COAST") => "4x4 · diff. arrière, décélération",
        ("AWD", "REAR_DIFF_PRELOAD") => "4x4 · diff. arrière, précharge",
        _ => return None,
    })
}

/// Unite du fichier du jeu -> facteur et unite affichee, pour des chiffres courts. La meme table est dans index.html (UNITS)
pub fn unit_show(u: &str) -> Option<(f64, &'static str)> {
    Some(match u {
        "ratio" => (100.0, "%"),
        "m" => (1000.0, "mm"),
        "N/m" => (1e-3, "N/mm"),
        "N/m²" => (1e-5, "N/mm/cm"),
        "Ns/m" => (1e-3, "kN·s/m"),
        "Nm/k" => (1e-3, "kNm"),
        _ => return None,
    })
}
/// Temps de reponse du turbo, en secondes, pour arriver a 90 % de la pression. Le jeu garde `v` de l'ecart a chaque pas de 3 ms. Meme calcul dans l'interface (lagS).
pub fn lag_s(v: f64) -> f64 {
    if v < 1.0 { 0.003 * std::f64::consts::LN_10 / (1.0 - v) } else { 99.0 }
}
/// 4 chiffres utiles, sans zeros en trop
pub fn short(x: f64) -> String {
    let d = if x == 0.0 { 0 } else { (3 - x.abs().log10().floor() as i32).clamp(0, 6) };
    let p = 10f64.powi(d);
    ((x * p).round() / p).to_string().replace('.', ",")
}

pub fn describe_changes(base: &Files, edits: &Edits) -> R<Vec<Change>> {
    let labels = friendly_labels(base);
    // memes unites que dans l'interface
    let shown: std::collections::HashMap<(String, String, String), _> = quick_schema(base).into_iter().flat_map(|g| g.fields).filter(|(f, _)| !f.unit.is_empty() && f.unit != "bool").map(|(f, _)| ((f.file, f.sec.to_uppercase(), f.key.to_uppercase()), f.unit)).collect();
    let show = |v: String, u: &str| num(&v).map(|x| if u == "lag" { format!("{:.2} s", lag_s(x)).replace('.', ",") } else { match unit_show(u) { Some((k, l)) => format!("{} {l}", short(x * k)), None => format!("{} {u}", v.trim().replace('.', ",")) } }).unwrap_or(v);
    let mut out = vec![];
    let only_ini = Edits { ini: edits.ini.clone(), ..Default::default() };
    let (files, _) = build_files(base, &only_ini)?;
    for (fname, secs) in &edits.ini {
        let real = resolve(base, fname).unwrap_or_else(|| fname.clone());
        for (sec, kv) in secs {
            for k in kv.keys() {
                let Some(after) = get_value(&files, &real, sec, k) else { continue };
                let before = get_value(base, &real, sec, k).unwrap_or_else(|| if sec.eq_ignore_ascii_case(BOOST_SEC) { "100".into() } else { "(absent)".into() });
                let label = labels
                    .get(&(real.clone(), sec.to_uppercase(), k.to_uppercase()))
                    .cloned()
                    .or_else(|| drive_label(sec, k).map(|l| format!("Transmission · {l}")))
                    .or_else(|| engine_label(sec, k))
                    .or_else(|| pop_label(sec, k).filter(|_| real.eq_ignore_ascii_case("sounds.ini")))
                    .unwrap_or_else(|| format!("{real} · [{sec}] {k}"));
                let (before, after) = match shown.get(&(real.clone(), sec.to_uppercase(), k.to_uppercase())) {
                    Some(u) => (show(before, u), show(after, u)),
                    None => (before, after),
                };
                out.push(Change { label, before, after });
            }
        }
    }
    for (f, factor) in &edits.ops {
        out.push(Change { label: format!("Puissance · courbe de couple ({f})"), before: "100 %".into(), after: format!("{} %", fmt0(factor * 100.0)) });
    }
    let lv: Vec<(String, &str)> = [(true, "Niveaux d'antipatinage"), (false, "Niveaux d'ABS")].into_iter().filter_map(|(t, n)| Some((levels(base, t)?.file.to_lowercase(), n))).collect();
    for (fname, text) in &edits.lut {
        if let Some((_, n)) = lv.iter().find(|x| x.0 == fname.to_lowercase()) {
            let show = |r: &[(f64, f64)]| match r {
                [] => "un seul".to_string(),
                r => format!("{} : {} à {} %", r.len(), fmt0(r[0].1 * 100.0), fmt0(r[r.len() - 1].1 * 100.0)),
            };
            let was = levels(base, n.ends_with("age")).map(|l| l.rows).unwrap_or_default();
            out.push(Change { label: n.to_string(), before: show(&was), after: show(&parse_lut(text)) });
            continue;
        }
        out.push(Change { label: format!("Fichier {fname}"), before: "origine".into(), after: "modifié à la main".into() });
    }
    Ok(out)
}

pub fn changes_json(c: &[Change]) -> Value {
    Value::Array(c.iter().map(|x| json!({"label": x.label, "before": x.before, "after": x.after})).collect())
}

// --------------------------------------------------------------------------- //
//  Operations (presets et reglages guides)
// --------------------------------------------------------------------------- //
#[derive(Clone, Debug, PartialEq)]
pub enum SetVal {
    Text(String),
    Num(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Ini { kind: String, file: String, sec: String, key: String, factor: f64, delta: f64, value: Option<SetVal>, min: Option<f64>, max: Option<f64> },
    ScaleLut { file: Option<String>, factor: f64 },
    LutText { file: String, text: String },
}

fn ini_op(kind: &str, file: &str, sec: &str, key: &str) -> Op {
    Op::Ini { kind: kind.into(), file: file.into(), sec: sec.into(), key: key.into(), factor: 1.0, delta: 0.0, value: None, min: None, max: None }
}
fn scale(file: &str, sec: &str, key: &str, f: f64) -> Op {
    let mut o = ini_op("scale", file, sec, key);
    if let Op::Ini { factor, .. } = &mut o {
        *factor = f;
    }
    o
}
fn add(file: &str, sec: &str, key: &str, d: f64, mx: Option<f64>) -> Op {
    let mut o = ini_op("add", file, sec, key);
    if let Op::Ini { delta, max, .. } = &mut o {
        *delta = d;
        *max = mx;
    }
    o
}
fn set_num(file: &str, sec: &str, key: &str, v: f64) -> Op {
    let mut o = ini_op("set", file, sec, key);
    if let Op::Ini { value, .. } = &mut o {
        *value = Some(SetVal::Num(v));
    }
    o
}
fn both_scale(file: &str, key: &str, f: f64) -> Vec<Op> {
    ["FRONT", "REAR"].iter().map(|s| scale(file, s, key, f)).collect()
}
fn both_add(file: &str, key: &str, d: f64) -> Vec<Op> {
    ["FRONT", "REAR"].iter().map(|s| add(file, s, key, d, None)).collect()
}

impl Op {
    pub fn to_json(&self) -> Value {
        match self {
            Op::ScaleLut { file, factor } => {
                let mut m = Map::new();
                m.insert("type".into(), "scale_lut".into());
                m.insert("factor".into(), json!(factor));
                if let Some(f) = file {
                    m.insert("file".into(), f.clone().into());
                }
                Value::Object(m)
            }
            Op::LutText { file, text } => json!({"type": "lut_text", "file": file, "text": text}),
            Op::Ini { kind, file, sec, key, factor, delta, value, min, max } => {
                let mut m = Map::new();
                m.insert("type".into(), kind.clone().into());
                m.insert("file".into(), file.clone().into());
                m.insert("sec".into(), sec.clone().into());
                m.insert("key".into(), key.clone().into());
                match kind.as_str() {
                    "scale" => {
                        m.insert("factor".into(), json!(factor));
                    }
                    "add" => {
                        m.insert("delta".into(), json!(delta));
                    }
                    _ => {
                        m.insert(
                            "value".into(),
                            match value {
                                Some(SetVal::Text(t)) => Value::String(t.clone()),
                                Some(SetVal::Num(x)) => json!(x),
                                None => Value::Null,
                            },
                        );
                    }
                }
                if let Some(x) = min {
                    m.insert("min".into(), json!(x));
                }
                if let Some(x) = max {
                    m.insert("max".into(), json!(x));
                }
                Value::Object(m)
            }
        }
    }
}

pub fn ops_json(ops: &[Op]) -> Value {
    Value::Array(ops.iter().map(|o| o.to_json()).collect())
}

pub struct Guided {
    pub id: &'static str,
    pub name: &'static str,
    pub tag: &'static str,
    pub tagline: &'static str,
    pub effects: &'static [&'static str],
    pub note: &'static str,
    pub ops: Vec<Op>,
}

pub fn guided() -> &'static Vec<Guided> {
    static G: OnceLock<Vec<Guided>> = OnceLock::new();
    G.get_or_init(|| {
        let s = "suspensions.ini";
        let arb = |f: f64| -> Vec<Op> { ["FRONT", "REAR"].iter().map(|k| scale(s, "ARB", k, f)).collect() };
        let wings = |k: &str, f: f64| -> Vec<Op> { (0..10).map(|i| scale("aero.ini", &format!("WING_{i}"), k, f)).collect() };
        let turbos_all = |k: &str, f: f64| -> Vec<Op> { (0..4).map(|i| scale("engine.ini", &format!("TURBO_{i}"), k, f)).collect() };
        let brakes_cool = |f: f64| -> Vec<Op> { ["TEMPS_FRONT", "TEMPS_REAR"].iter().map(|k| scale("brakes.ini", k, "COOL_TRANSFER", f)).collect() };
        let cat = |v: Vec<Vec<Op>>| -> Vec<Op> { v.into_iter().flatten().collect() };
        vec![
            Guided {
                id: "lower", name: "Rabaisser la voiture", tag: "Suspensions",
                tagline: "Caisse plus basse, moins de roulis en virage.",
                effects: &["Jusqu'à 2 cm plus bas, selon la place sous cette voiture", "Ressorts et amortisseurs un peu plus durs pour ne pas taper", "Moins de roulis"],
                note: "Trop bas, la voiture touche le sol sur les bosses. Commence doucement.",
                ops: cat(vec![both_add(s, "ROD_LENGTH", -0.02), both_scale(s, "SPRING_RATE", 1.20), both_scale(s, "DAMP_BUMP", 1.15),
                    both_scale(s, "DAMP_REBOUND", 1.15), both_scale(s, "DAMP_FAST_BUMP", 1.10), both_scale(s, "DAMP_FAST_REBOUND", 1.10), arb(1.2)]),
            },
            Guided {
                id: "antiroll", name: "Moins de roulis", tag: "Suspensions",
                tagline: "La caisse penche moins en virage, sans changer la hauteur.",
                effects: &["Barres antiroulis et ressorts plus durs", "Direction plus directe", "Un peu moins à l'aise sur les bosses"],
                note: "Pour une route bosselée, prends plutôt « Plus souple ».",
                ops: cat(vec![arb(1.5), both_scale(s, "SPRING_RATE", 1.15), both_scale(s, "DAMP_BUMP", 1.10), both_scale(s, "DAMP_REBOUND", 1.15)]),
            },
            Guided {
                id: "soft", name: "Plus souple", tag: "Suspensions",
                tagline: "Encaisse mieux les bosses et les vibreurs.",
                effects: &["Ressorts et amortisseurs plus souples", "Caisse 1 cm plus haute", "Meilleure adhérence sur sol bosselé", "La voiture penche plus en virage"],
                note: "Bien pour les routes de montagne et les vibreurs.",
                ops: cat(vec![both_scale(s, "SPRING_RATE", 0.80), both_scale(s, "DAMP_BUMP", 0.85), both_scale(s, "DAMP_REBOUND", 0.85),
                    both_scale(s, "DAMP_FAST_BUMP", 0.9), both_scale(s, "DAMP_FAST_REBOUND", 0.9), arb(0.75), both_add(s, "ROD_LENGTH", 0.01)]),
            },
            Guided {
                id: "camber", name: "Plus de carrossage", tag: "Suspensions",
                tagline: "Roues plus inclinées : plus de grip en virage, look plus « stance ».",
                effects: &["Environ 1° de carrossage négatif en plus, avant et arrière", "Plage réglable en jeu élargie d'autant"],
                note: "Au-delà de -4°, la voiture perd du freinage et de la motricité.",
                ops: {
                    let mut v = both_add(s, "STATIC_CAMBER", -1.0);
                    for k in ["CAMBER_LF", "CAMBER_RF", "CAMBER_LR", "CAMBER_RR"] {
                        v.push(add("setup.ini", k, "MIN", -1.0, None));
                    }
                    v
                },
            },
            Guided {
                id: "stable", name: "Plus stable", tag: "Suspensions",
                tagline: "L'arrière décroche moins. Utile si la voiture part en tête-à-queue.",
                effects: &["Arrière plus planté", "Freinage plus stable", "Un peu plus de sous-virage"],
                note: "Le résultat dépend de chaque voiture. Elle tournera un peu moins : c'est le prix de la stabilité.",
                ops: vec![scale(s, "ARB", "REAR", 0.80), scale(s, "ARB", "FRONT", 1.10), add("brakes.ini", "DATA", "FRONT_SHARE", 0.02, Some(0.85))],
            },
            Guided {
                id: "grip", name: "Plus de grip", tag: "Pneus",
                tagline: "Plus d'adhérence en virage, à l'accélération et au freinage.",
                effects: &["Plus d'adhérence partout", "Plus facile à conduire"],
                note: "On s'éloigne du comportement d'origine : la voiture devient plus facile qu'en vrai.",
                ops: cat(vec![both_scale("tyres.ini", "DY0", 1.08), both_scale("tyres.ini", "DX0", 1.08)]),
            },
            Guided {
                id: "heat", name: "Pneus qui chauffent moins", tag: "Pneus",
                tagline: "Les pneus tiennent plus longtemps avant de surchauffer et de glisser.",
                effects: &["Environ 25 % de chauffe en moins quand ça glisse", "Le grip à la bonne température ne change pas"],
                note: "À utiliser quand tu as ajouté de la puissance. Trop fort, les pneus restent froids et accrochent moins au départ.",
                ops: cat(vec![vec![scale("tyres.ini", "THERMAL_FRONT", "FRICTION_K", 0.75), scale("tyres.ini", "THERMAL_REAR", "FRICTION_K", 0.75)]]),
            },
            Guided {
                id: "power", name: "Plus de puissance", tag: "Moteur",
                tagline: "Le moteur pousse plus fort sur toute la plage.",
                effects: &["Environ 15 % de puissance en plus"],
                note: "Pas besoin de turbo : c'est comme une préparation moteur. Pour poser un turbo ou changer sa pression : Réglages › Moteur, carte « Turbo ». Avec beaucoup de puissance en plus, ajoute aussi « Pneus qui chauffent moins ».",
                ops: vec![Op::ScaleLut { file: None, factor: 1.15 }],
            },
            Guided {
                id: "light", name: "Plus légère", tag: "Poids et aéro",
                tagline: "Moins de kilos : accélère, freine et tourne mieux.",
                effects: &["Environ 10 % de poids en moins"],
                note: "Si elle se met à sauter sur les bosses, ajoute un peu de « Plus souple ».",
                ops: vec![scale("car.ini", "BASIC", "TOTALMASS", 0.90)],
            },
            Guided {
                id: "brakes", name: "Freinage plus fort", tag: "Freins",
                tagline: "Distances de freinage plus courtes.",
                effects: &["Environ 25 % de freinage en plus"],
                note: "Trop de freinage bloque les roues.",
                ops: vec![scale("brakes.ini", "DATA", "MAX_TORQUE", 1.25)],
            },
            Guided {
                id: "drift", name: "Drift", tag: "Styles",
                tagline: "L'arrière glisse plus facilement, avec un peu plus de puissance.",
                effects: &["Moins de grip à l'arrière", "Différentiel plus bloqué : les deux roues arrière poussent ensemble", "Environ 20 % de puissance en plus"],
                note: "À ajuster selon la voiture. Peu d'effet sur une traction.",
                ops: vec![
                    scale("tyres.ini", "REAR", "DY0", 0.88), scale("tyres.ini", "REAR", "DX0", 0.95), scale(s, "ARB", "REAR", 1.40),
                    set_num("drivetrain.ini", "DIFFERENTIAL", "POWER", 0.85), set_num("drivetrain.ini", "DIFFERENTIAL", "COAST", 0.60),
                    Op::ScaleLut { file: None, factor: 1.20 },
                ],
            },
            Guided {
                id: "circuit", name: "Circuit", tag: "Styles",
                tagline: "Plus basse, plus ferme, freine plus fort. Pour tourner vite sur piste.",
                effects: &["Environ 1 cm plus bas, suspension plus ferme", "Un peu plus de carrossage", "Freins plus forts et plus d'appui si la voiture a de l'aéro"],
                note: "Sur une route bosselée, prends plutôt « Route de montagne ».",
                ops: cat(vec![both_add(s, "ROD_LENGTH", -0.01), both_scale(s, "SPRING_RATE", 1.15), both_scale(s, "DAMP_BUMP", 1.10), both_scale(s, "DAMP_REBOUND", 1.12), arb(1.2),
                    both_add(s, "STATIC_CAMBER", -0.6), vec![scale("brakes.ini", "DATA", "MAX_TORQUE", 1.15)], wings("CL_GAIN", 1.15)]),
            },
            Guided {
                id: "touge", name: "Route de montagne", tag: "Styles",
                tagline: "Souple sur les bosses, vive dans les virages serrés.",
                effects: &["Ressorts un peu plus souples", "L'avant tourne mieux", "Rapports un peu plus courts pour relancer en sortie", "Pneus qui chauffent moins"],
                note: "Pour une montée ou une descente avec beaucoup de virages.",
                ops: cat(vec![both_scale(s, "SPRING_RATE", 0.92), both_scale(s, "DAMP_FAST_BUMP", 0.92), vec![scale(s, "ARB", "FRONT", 0.90), scale(s, "ARB", "REAR", 1.10), scale("drivetrain.ini", "GEARS", "FINAL", 1.07),
                    scale("tyres.ini", "THERMAL_FRONT", "FRICTION_K", 0.85), scale("tyres.ini", "THERMAL_REAR", "FRICTION_K", 0.85)]]),
            },
            Guided {
                id: "drag", name: "Départ arrêté", tag: "Styles",
                tagline: "Pour le 400 m : elle part fort et passe les vitesses vite.",
                effects: &["Plus de grip à l'accélération", "Passages de vitesse environ 35 % plus rapides", "Rapports un peu plus courts", "Embrayage plus solide"],
                note: "Compare avant et après dans l'onglet « Test 400 m ».",
                ops: cat(vec![both_scale("tyres.ini", "DX0", 1.08), vec![scale("drivetrain.ini", "GEARBOX", "CHANGE_UP_TIME", 0.65), scale("drivetrain.ini", "GEARS", "FINAL", 1.05), scale("drivetrain.ini", "CLUTCH", "MAX_TORQUE", 1.3)]]),
            },
            Guided {
                id: "easy", name: "Facile à conduire", tag: "Styles",
                tagline: "Elle pardonne les erreurs. Pour débuter, ou jouer à la manette.",
                effects: &["ABS et antipatinage activés, si la voiture les a dans ses fichiers", "Arrière plus stable", "Un peu plus de grip"],
                note: "Dans les aides du jeu, mets l'ABS et l'antipatinage sur « Usine ».",
                ops: cat(vec![vec![set_num("electronics.ini", "ABS", "PRESENT", 1.0), set_num("electronics.ini", "TRACTION_CONTROL", "PRESENT", 1.0), scale(s, "ARB", "REAR", 0.85), scale("engine.ini", "COAST_REF", "TORQUE", 0.85)],
                    both_scale("tyres.ini", "DY0", 1.05), both_scale("tyres.ini", "DX0", 1.05)]),
            },
            Guided {
                id: "endurance", name: "Endurance", tag: "Styles",
                tagline: "Pour les longues courses : elle use moins et chauffe moins.",
                effects: &["Environ 20 % d'essence en moins", "Pneus qui chauffent moins", "Freins mieux refroidis, si le mod gère leur température"],
                note: "La puissance ne change pas.",
                ops: cat(vec![vec![scale("car.ini", "FUEL", "CONSUMPTION", 0.80), scale("tyres.ini", "THERMAL_FRONT", "FRICTION_K", 0.80), scale("tyres.ini", "THERMAL_REAR", "FRICTION_K", 0.80)], brakes_cool(1.4)]),
            },
            Guided {
                id: "stance", name: "Stance", tag: "Styles",
                tagline: "Très basse, roues inclinées et écartées. Pour le look.",
                effects: &["Jusqu'à 3 cm plus bas, selon la place sous la voiture", "Environ 1,5° de carrossage en plus", "Roues écartées de 1 cm de chaque côté"],
                note: "C'est surtout pour les photos : elle tape sur les bosses et freine moins bien.",
                ops: cat(vec![both_add(s, "ROD_LENGTH", -0.03), both_scale(s, "SPRING_RATE", 1.30), both_scale(s, "DAMP_REBOUND", 1.15), both_scale(s, "DAMP_BUMP", 1.15), both_add(s, "STATIC_CAMBER", -1.5), both_add(s, "TRACK", 0.02)]),
            },
            Guided {
                id: "boost", name: "Plus de turbo", tag: "Moteur",
                tagline: "Plus de pression, avec un moteur renforcé pour la supporter.",
                effects: &["Environ 20 % de pression en plus", "Seuil de casse et embrayage relevés"],
                note: "Seulement si la voiture a déjà un turbo. Pour en poser un : Réglages › Moteur, carte « Turbo ».",
                ops: cat(vec![turbos_all("MAX_BOOST", 1.2), turbos_all("WASTEGATE", 1.2), vec![scale("engine.ini", "DAMAGE", "TURBO_BOOST_THRESHOLD", 1.3), scale("drivetrain.ini", "CLUTCH", "MAX_TORQUE", 1.25)]]),
            },
            Guided {
                id: "revs", name: "Moteur plus vif", tag: "Moteur",
                tagline: "Il monte dans les tours plus vite et le turbo souffle plus tôt.",
                effects: &["Moteur plus léger à lancer", "Turbo à pleine pression environ 15 % plus tôt"],
                note: "La puissance maximum ne change pas.",
                ops: cat(vec![vec![scale("engine.ini", "ENGINE_DATA", "INERTIA", 0.75)], turbos_all("REFERENCE_RPM", 0.85)]),
            },
            Guided {
                id: "solid", name: "Moteur solide", tag: "Moteur",
                tagline: "Il supporte plus de régime, de pression et de couple avant de casser.",
                effects: &["Seuils de casse relevés", "Embrayage environ 40 % plus solide"],
                note: "À ajouter quand tu as monté la puissance ou le turbo.",
                ops: vec![scale("engine.ini", "DAMAGE", "RPM_THRESHOLD", 1.10), scale("engine.ini", "DAMAGE", "TURBO_BOOST_THRESHOLD", 1.30), scale("drivetrain.ini", "CLUTCH", "MAX_TORQUE", 1.40)],
            },
            Guided {
                id: "shift", name: "Boîte plus rapide", tag: "Transmission",
                tagline: "Les vitesses passent plus vite, à la montée comme à la descente.",
                effects: &["Changements environ 35 % plus courts"],
                note: "Un passage au levier dure environ 250 ms, une boîte à palettes 50 à 100 ms.",
                ops: vec![scale("drivetrain.ini", "GEARBOX", "CHANGE_UP_TIME", 0.65), scale("drivetrain.ini", "GEARBOX", "CHANGE_DN_TIME", 0.65)],
            },
            Guided {
                id: "short", name: "Rapports plus courts", tag: "Transmission",
                tagline: "Meilleures relances, mais vitesse max plus basse.",
                effects: &["Rapport final environ 10 % plus court", "Le moteur tourne plus haut à la même vitesse"],
                note: "En négatif, c'est l'inverse : plus de vitesse max, relances plus molles.",
                ops: vec![scale("drivetrain.ini", "GEARS", "FINAL", 1.10)],
            },
            Guided {
                id: "lock", name: "Meilleure motricité", tag: "Transmission",
                tagline: "Les roues motrices poussent ensemble, une seule ne patine plus dans son coin.",
                effects: &["Différentiel plus bloqué à l'accélération"],
                note: "Trop bloqué, une propulsion part plus facilement en glisse et une traction tire dans le volant.",
                ops: vec![add("drivetrain.ini", "DIFFERENTIAL", "POWER", 0.20, Some(0.95))],
            },
            Guided {
                id: "turnin", name: "Tourne mieux", tag: "Suspensions",
                tagline: "Si la voiture va tout droit quand tu braques.",
                effects: &["Avant plus souple en roulis, arrière plus ferme", "Un peu plus de carrossage à l'avant", "L'arrière aide à tourner"],
                note: "Le contraire de « Plus stable ». Vas-y doucement sur une propulsion puissante.",
                ops: vec![scale(s, "ARB", "FRONT", 0.80), scale(s, "ARB", "REAR", 1.20), add(s, "FRONT", "STATIC_CAMBER", -0.5, None)],
            },
            Guided {
                id: "steer", name: "Direction plus directe", tag: "Suspensions",
                tagline: "Tu tournes moins le volant pour le même virage.",
                effects: &["Environ 15 % de volant en moins", "Les roues braquent un peu plus : utile en drift"],
                note: "Trop directe, la voiture devient nerveuse à haute vitesse.",
                ops: vec![scale("car.ini", "CONTROLS", "STEER_RATIO", 0.85)],
            },
            Guided {
                id: "wide", name: "Pneus plus larges", tag: "Pneus",
                tagline: "Plus de gomme au sol, à l'avant et à l'arrière.",
                effects: &["Environ 10 % plus larges", "Un peu plus de grip", "La voiture 3D des réglages montre la nouvelle largeur"],
                note: "Dans le jeu, le modèle de la roue ne change pas : seule la physique change.",
                ops: cat(vec![both_scale("tyres.ini", "WIDTH", 1.10), both_scale("tyres.ini", "DY0", 1.03), both_scale("tyres.ini", "DX0", 1.03)]),
            },
            Guided {
                id: "slide", name: "Pneus qui glissent", tag: "Pneus",
                tagline: "Moins de grip à l'arrière, pour s'amuser à basse vitesse.",
                effects: &["Environ 10 % de grip en moins à l'arrière", "L'avant garde son grip pour diriger"],
                note: "Pour le drift complet, prends plutôt « Drift ».",
                ops: vec![scale("tyres.ini", "REAR", "DY0", 0.90), scale("tyres.ini", "REAR", "DX0", 0.90)],
            },
            Guided {
                id: "bias", name: "Freinage plus stable", tag: "Freins",
                tagline: "Si l'arrière part quand tu freines fort.",
                effects: &["Environ 4 % de freinage en plus à l'avant", "Moins de frein moteur"],
                note: "Trop à l'avant, les roues avant bloquent et la voiture va tout droit.",
                ops: vec![add("brakes.ini", "DATA", "FRONT_SHARE", 0.04, Some(0.85)), scale("engine.ini", "COAST_REF", "TORQUE", 0.85)],
            },
            Guided {
                id: "aero", name: "Plus d'appui", tag: "Poids et aéro",
                tagline: "L'air plaque la voiture au sol dans les virages rapides.",
                effects: &["Environ 25 % d'appui en plus", "Un peu plus de résistance à l'air"],
                note: "Presque aucun effet sous 80 km/h.",
                ops: cat(vec![wings("CL_GAIN", 1.25), wings("CD_GAIN", 1.05)]),
            },
            Guided {
                id: "vmax", name: "Vitesse de pointe", tag: "Poids et aéro",
                tagline: "Elle va plus vite en ligne droite.",
                effects: &["Environ 15 % de résistance à l'air en moins", "Rapports environ 5 % plus longs"],
                note: "Elle relance un peu moins fort. Il faut assez de puissance pour en profiter.",
                ops: cat(vec![wings("CD_GAIN", 0.85), vec![scale("drivetrain.ini", "GEARS", "FINAL", 0.95)]]),
            },
        ]
    })
}

pub fn guided_list() -> Value {
    Value::Array(
        guided()
            .iter()
            .map(|g| json!({"id": g.id, "name": g.name, "tag": g.tag, "tagline": g.tagline, "effects": g.effects, "note": g.note}))
            .collect(),
    )
}

pub const LEVELS: [(&str, f64); 3] = [("leger", 0.5), ("normal", 1.0), ("fort", 1.6)];
pub fn level_mult(l: &str) -> Option<f64> {
    LEVELS.iter().find(|(k, _)| *k == l).map(|(_, v)| *v)
}

pub struct OpsResult {
    pub edits: Edits,
    pub changes: Vec<Value>,
    pub skipped: Vec<String>,
    /// reglages arretes a la limite de la voiture (objectifs)
    pub limited: Vec<String>,
}

/// stack=false : calcule depuis l'origine (resultat identique si on recommence).
/// stack=true : s'ajoute aux modifs actuelles.
pub fn apply_ops(base: &Files, cur: &Edits, ops: &[Op], mult: f64, stack: bool) -> R<OpsResult> {
    let cur_edits = cur.clone();
    let mut new = cur_edits.clone();
    let (files_now, _) = build_files(base, &new)?;
    let mut skipped = vec![];
    for op in ops {
        match op {
            Op::ScaleLut { file, factor } => {
                let pf = match file {
                    Some(f) => resolve(base, f),
                    None => power_file(base),
                };
                let Some(pf) = pf else {
                    skipped.push("Courbe de couple introuvable".into());
                    continue;
                };
                let curf = if stack { new.get_scale(&pf) } else { 1.0 };
                new.set_scale(&pf, (curf * (1.0 + (factor - 1.0) * mult)).clamp(0.5, 3.0));
            }
            Op::LutText { file, text } => {
                let Some(pf) = resolve(base, file) else {
                    skipped.push(format!("{file} (fichier absent)"));
                    continue;
                };
                new.lut.insert(pf.clone(), text.clone());
                new.ops.retain(|(f, _)| f != &pf);
            }
            Op::Ini { kind, file, sec, key, factor, delta, value, min, max } => {
                let fname = resolve(base, file);
                let v0 = fname.as_ref().and_then(|f| get_value(base, f, sec, key));
                let v = if stack && v0.is_some() { get_value(&files_now, fname.as_ref().unwrap(), sec, key) } else { v0.clone() };
                let Some(v) = v else {
                    if kind == "set" && v0.is_none() && addable(file, sec, key) {
                        if let (Some(f), Some(val)) = (resolve(base, file), value) {
                            let txt = match val {
                                SetVal::Num(n) => format!("{n}"),
                                SetVal::Text(t) => t.clone(),
                            };
                            new.set(&f, &sec.to_uppercase(), &key.to_uppercase(), if txt.is_empty() { "0" } else { &txt });
                            continue;
                        }
                    }
                    skipped.push(format!("{file} [{sec}] {key}"));
                    continue;
                };
                let fname = fname.unwrap();
                let x = num(&v);
                let newv = if kind == "set" && matches!(value, Some(SetVal::Text(t)) if num(t).is_none()) {
                    match value {
                        Some(SetVal::Text(t)) => t.clone(),
                        _ => unreachable!(),
                    }
                } else if let Some(x) = x {
                    let mut nx = match kind.as_str() {
                        "scale" => x * (1.0 + (factor - 1.0) * mult),
                        "add" => x + delta * mult,
                        _ => {
                            let target = match value {
                                Some(SetVal::Num(n)) => *n,
                                Some(SetVal::Text(t)) => num(t).unwrap_or(0.0),
                                None => return Err("valeur manquante".into()),
                            };
                            if SWITCHES.contains(&key.to_uppercase().as_str()) { if mult > 0.0 { target } else { x } } else { x + (target - x) * mult.clamp(0.0, 1.0) }
                        }
                    };
                    if let Some(m) = max {
                        nx = nx.min(*m);
                    }
                    if let Some(m) = min {
                        nx = nx.max(*m);
                    }
                    if kind == "set" { fmt_like(&v, nx) } else { fmt_scaled(&v, nx) }
                } else {
                    skipped.push(format!("{file} [{sec}] {key}"));
                    continue;
                };
                let v0s = v0.clone().unwrap_or_default();
                let same = py_strip(&v0s) == py_strip(&newv)
                    || matches!((num(&v0s), num(&newv)), (Some(a), Some(b)) if (a - b).abs() <= 1e-12 + a.abs() * 1e-6);
                if same {
                    new.remove(&fname, &sec.to_uppercase(), &key.to_uppercase());
                } else {
                    new.set(&fname, &sec.to_uppercase(), &key.to_uppercase(), &newv);
                }
            }
        }
    }
    let changes = diff_changes(base, &cur_edits, &new)?;
    Ok(OpsResult { edits: new, changes, skipped, limited: vec![] })
}

fn diff_changes(base: &Files, cur_edits: &Edits, new: &Edits) -> R<Vec<Value>> {
    let cur_l = describe_changes(base, cur_edits)?;
    let new_l = describe_changes(base, new)?;
    let cur_after: IndexMap<String, String> = cur_l.iter().map(|c| (c.label.clone(), c.after.clone())).collect();
    let cur_origin: IndexMap<String, String> = cur_l.iter().map(|c| (c.label.clone(), c.before.clone())).collect();
    let new_map: IndexMap<String, Change> = new_l.iter().map(|c| (c.label.clone(), c.clone())).collect();
    let mut labels: Vec<String> = new_map.keys().cloned().collect();
    labels.extend(cur_after.keys().filter(|l| !new_map.contains_key(*l)).cloned());
    let mut changes = vec![];
    for label in labels {
        let (origin, after) = match new_map.get(&label) {
            Some(c) => (c.before.clone(), c.after.clone()),
            None => (cur_origin[&label].clone(), cur_origin[&label].clone()),
        };
        let prev = cur_after.get(&label).cloned().unwrap_or_else(|| origin.clone());
        if prev != after {
            changes.push(json!({"label": label, "origin": origin, "before": prev, "after": after}));
        }
    }
    Ok(changes)
}

// --------------------------------------------------------------------------- //
//  Changement de transmission (RWD / FWD / AWD) avec reglages adaptes
// --------------------------------------------------------------------------- //
pub fn traction_of(files: &Files) -> String {
    let t = get_value(files, "drivetrain.ini", "TRACTION", "TYPE").map(|v| py_strip(&v).to_uppercase()).unwrap_or_default();
    if t.starts_with("AWD") { "AWD".into() } else { t }
}

/// Calcule toujours depuis l'origine : refaire la meme demande donne le meme resultat.
pub fn drive_swap(base: &Files, cur: &Edits, target: &str, front: f64) -> R<OpsResult> {
    let target = target.to_uppercase();
    if !matches!(target.as_str(), "RWD" | "FWD" | "AWD") {
        return Err("transmission inconnue".into());
    }
    let real = resolve(base, "drivetrain.ini").ok_or("cette voiture n'a pas de drivetrain.ini")?;
    let orig = traction_of(base);
    if orig.is_empty() {
        return Err("type de transmission introuvable dans drivetrain.ini".into());
    }
    let front = front.clamp(0.10, 0.70);
    let susp = resolve(base, "suspensions.ini");
    let mut new = cur.clone();
    // on repart de l'origine pour tout ce que gere ce reglage
    let du = |s: &str| s.to_uppercase();
    new.remove(&real, "TRACTION", "TYPE");
    for k in ["POWER", "COAST", "PRELOAD"] {
        new.remove(&real, "DIFFERENTIAL", k);
    }
    let awd_keys: Vec<String> = cur.ini.get(&real).and_then(|s| s.get("AWD")).map(|kv| kv.keys().cloned().collect()).unwrap_or_default();
    for k in awd_keys {
        new.remove(&real, "AWD", &k);
    }
    if let Some(sf) = &susp {
        for k in ["FRONT", "REAR"] {
            new.remove(sf, "ARB", k);
        }
    }
    let gv = |sec: &str, k: &str| get_value(base, &real, sec, k).and_then(|v| num(&v));
    let set_num = |e: &mut Edits, f: &str, sec: &str, k: &str, x: f64| {
        if let Some(v0) = get_value(base, f, sec, k) {
            if num(&v0).map_or(true, |a| (a - x).abs() > 1e-9) {
                e.set(f, &du(sec), &du(k), &fmt_like(&v0, x));
            }
        }
    };
    let mut skipped = vec![];
    if target != orig {
        new.set(&real, "TRACTION", "TYPE", &target);
    }
    // differentiel (RWD/FWD) et barres antiroulis pour garder un equilibre correct
    let (mut arb_f, mut arb_r): (f64, f64) = (1.0, 1.0);
    match (orig.as_str(), target.as_str()) {
        (o, t) if o == t => {
            if t == "AWD" {
                if gv("AWD", "FRONT_SHARE").is_some() {
                    let x = (front * 100.0).round();
                    set_num(&mut new, &real, "AWD", "FRONT_SHARE", x);
                } else {
                    skipped.push("section [AWD] introuvable".into());
                }
            }
        }
        (_, "FWD") => {
            let (p, c, l) = if orig == "AWD" {
                (gv("AWD", "FRONT_DIFF_POWER").unwrap_or(0.2).max(0.15), gv("AWD", "FRONT_DIFF_COAST").unwrap_or(0.1).max(0.05), gv("AWD", "FRONT_DIFF_PRELOAD").unwrap_or(0.0))
            } else {
                (0.25, 0.10, 0.0)
            };
            set_num(&mut new, &real, "DIFFERENTIAL", "POWER", p.min(1.0));
            set_num(&mut new, &real, "DIFFERENTIAL", "COAST", c.min(1.0));
            set_num(&mut new, &real, "DIFFERENTIAL", "PRELOAD", l.max(0.0));
            if orig == "RWD" { (arb_f, arb_r) = (0.85, 1.35) } else { (arb_f, arb_r) = (0.90, 1.20) }
        }
        (_, "RWD") => {
            let (p, c, l) = if orig == "AWD" {
                (gv("AWD", "REAR_DIFF_POWER").unwrap_or(0.4), gv("AWD", "REAR_DIFF_COAST").unwrap_or(0.25), gv("AWD", "REAR_DIFF_PRELOAD").unwrap_or(20.0))
            } else {
                (0.45, 0.25, 30.0)
            };
            set_num(&mut new, &real, "DIFFERENTIAL", "POWER", p.clamp(0.0, 1.0));
            set_num(&mut new, &real, "DIFFERENTIAL", "COAST", c.clamp(0.0, 1.0));
            set_num(&mut new, &real, "DIFFERENTIAL", "PRELOAD", l.max(0.0));
            if orig == "FWD" { (arb_f, arb_r) = (1.15, 0.75) }
        }
        (_, _) => {
            // vers AWD : section [AWD] complete (ajoutee si absente)
            for (k, v) in awd_defaults(base, &real, front) {
                match get_value(base, &real, "AWD", &k) {
                    Some(v0) if num(&v0).zip(num(&v)).map_or(false, |(a, b)| (a - b).abs() < 1e-9) => {}
                    Some(v0) => new.set(&real, "AWD", &k, &fmt_like(&v0, num(&v).unwrap_or(0.0))),
                    None => new.set(&real, "AWD", &k, &v),
                }
            }
            if orig == "FWD" { (arb_f, arb_r) = (1.10, 0.85) } else { (arb_f, arb_r) = (1.0, 1.10) }
        }
    }
    if let Some(sf) = &susp {
        for (k, f) in [("FRONT", arb_f), ("REAR", arb_r)] {
            if (f - 1.0).abs() > 1e-9 {
                if let Some(x) = get_value(base, sf, "ARB", k).and_then(|v| num(&v)) {
                    set_num(&mut new, sf, "ARB", k, (x * f).round());
                }
            }
        }
    }
    let changes = diff_changes(base, cur, &new)?;
    Ok(OpsResult { edits: new, changes, skipped, limited: vec![] })
}

/// Valeurs d'un turbo ajoute sur un moteur atmo (meme format que les voitures Kunos).
const TURBO_KEYS: [&str; 8] = ["LAG_DN", "LAG_UP", "MAX_BOOST", "WASTEGATE", "DISPLAY_MAX_BOOST", "REFERENCE_RPM", "GAMMA", "COCKPIT_ADJUSTABLE"];

/// Suralimentation : « add » pose un turbo sur un atmo, « boost » change la pression d'un turbo,
/// « remove » retire le turbo ajoute (ou coupe celui d'origine). Repart toujours de l'origine pour ces cles.
pub fn turbo_edit(base: &Files, cur: &Edits, mode: &str, boost: f64, ref_rpm: f64) -> R<OpsResult> {
    let real = resolve(base, "engine.ini").ok_or("cette voiture n'a pas de engine.ini")?;
    let orig = turbos(base);
    let mut new = cur.clone();
    // on repart de l'origine : toutes nos cles sur un turbo ajoute, seulement les pressions sur un turbo d'origine
    let stock = orig.iter().any(|t| t.max > 0.0);
    for i in 0..4 {
        let sec = format!("TURBO_{i}");
        let keys: Vec<String> = cur.ini.get(&real).and_then(|s| s.get(&sec)).map(|kv| kv.keys().cloned().collect()).unwrap_or_default();
        for k in keys {
            if !stock || ["MAX_BOOST", "WASTEGATE", "DISPLAY_MAX_BOOST"].contains(&k.to_uppercase().as_str()) {
                new.remove(&real, &sec, &k);
            }
        }
    }
    if mode == "remove" {
        for g in 1..=10 {
            new.remove(&real, BOOST_SEC, &format!("G{g}"));
        }
    }
    let boost = boost.clamp(0.0, 5.0);
    let limiter = get_value(base, &real, "ENGINE_DATA", "LIMITER").and_then(|v| num(&v)).unwrap_or(7000.0);
    let mut skipped = vec![];
    match mode {
        "add" => {
            // certains mods atmo ont une section [TURBO_0] a 0 bar : on la reutilise
            if orig.iter().any(|t| t.max > 0.0) {
                return Err("cette voiture a déjà un turbo : règle plutôt sa pression".into());
            }
            // le turbo commence a souffler vers la moitie du regime (ou la valeur choisie)
            let rr = if ref_rpm > 500.0 { ref_rpm } else { (limiter * 0.45 / 100.0).round() * 100.0 };
            let vals = [("LAG_DN", "0.99".to_string()), ("LAG_UP", "0.965".to_string()), ("MAX_BOOST", short_num(boost)), ("WASTEGATE", short_num(boost)),
                        ("DISPLAY_MAX_BOOST", short_num(boost)), ("REFERENCE_RPM", format!("{}", rr.clamp(1000.0, limiter.max(1500.0)) as i64)), ("GAMMA", "2.5".to_string()), ("COCKPIT_ADJUSTABLE", "0".to_string())];
            for (k, v) in vals {
                debug_assert!(TURBO_KEYS.contains(&k));
                new.set(&real, "TURBO_0", k, &v);
            }
        }
        "boost" => {
            if !orig.iter().any(|t| t.max > 0.0) {
                return Err("cette voiture n'a pas de turbo".into());
            }
            // pression totale reelle (wastegate comprise, tous les turbos) : chacun suit dans la meme proportion
            let first = turbo_total(&orig).max(0.01);
            for i in 0..4 {
                let sec = format!("TURBO_{i}");
                for k in ["MAX_BOOST", "WASTEGATE", "DISPLAY_MAX_BOOST"] {
                    if let Some(v0) = get_value(base, &real, &sec, k) {
                        if let Some(x) = num(&v0) {
                            let nx = if k == "MAX_BOOST" || x > 0.0 { x * boost / first } else { x };
                            if (nx - x).abs() > 1e-9 {
                                new.set(&real, &sec, k, &fmt_scaled(&v0, nx));
                            }
                        }
                    }
                }
            }
        }
        "remove" => {
            if !orig.iter().any(|t| t.max > 0.0) {
                // rien d'autre a faire : les cles ajoutees ont ete retirees au-dessus
            } else {
                for i in 0..4 {
                    let sec = format!("TURBO_{i}");
                    for k in ["MAX_BOOST", "WASTEGATE", "DISPLAY_MAX_BOOST"] {
                        if let Some(v0) = get_value(base, &real, &sec, k) {
                            if num(&v0).map_or(false, |x| x != 0.0) {
                                new.set(&real, &sec, k, &fmt_like(&v0, 0.0));
                            }
                        }
                    }
                }
                skipped.push("turbo d'origine coupé (pression à 0) : la voiture perd beaucoup de couple".into());
            }
        }
        _ => return Err("action turbo inconnue".into()),
    }
    let changes = diff_changes(base, cur, &new)?;
    Ok(OpsResult { edits: new, changes, skipped, limited: vec![] })
}

/// Sorties d'echappement lues dans flames.ini (position, direction) : sert a placer la fumee.
pub fn exhausts(base: &Files) -> Vec<(String, String)> {
    let Some(f) = resolve(base, "flames.ini") else { return vec![] };
    let mut out = vec![];
    for i in 0..8 {
        let sec = format!("FLAME_{i}");
        let Some(p) = get_value(base, &f, &sec, "POSITION") else { continue };
        let d = get_value(base, &f, &sec, "DIRECTION").unwrap_or_else(|| "0,0,-1".into());
        let clean = |s: &str| -> Option<String> {
            let v: Vec<f64> = s.split(',').filter_map(|x| x.trim().split_whitespace().next().and_then(|n| n.parse().ok())).collect();
            (v.len() == 3 && v.iter().all(|x| x.is_finite() && x.abs() < 20.0)).then(|| v.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join(", "))
        };
        if let (Some(p), Some(d)) = (clean(&p), clean(&d)) {
            out.push((p, d));
        }
    }
    out
}

/// Position estimee d'une sortie quand le mod n'en declare aucune. `side` : -1, 0 ou 1
pub fn exhaust_guess(base: &Files, side: f64) -> Option<String> {
    let g = |f: &str, s: &str, k: &str| get_value(base, f, s, k);
    let wb = num(&g("suspensions.ini", "BASIC", "WHEELBASE")?)?;
    let cg = num(&g("suspensions.ini", "BASIC", "CG_LOCATION")?)?;
    let tr = g("suspensions.ini", "REAR", "TRACK").and_then(|v| num(&v)).unwrap_or(1.5);
    let oz = g("car.ini", "BASIC", "GRAPHICS_OFFSET").and_then(|v| v.split(',').nth(2).and_then(|x| x.trim().parse::<f64>().ok())).unwrap_or(0.0);
    let z = -wb * cg - oz - 0.78;
    (z.is_finite() && (-6.0..0.0).contains(&z)).then(|| format!("{:.3}, 0.280, {z:.3}", side * tr * 0.32))
}

pub fn apply_guided(base: &Files, edits: &Edits, id: &str, level: &Value) -> R<OpsResult> {
    let g = guided().iter().find(|g| g.id == id).ok_or("réglage guidé inconnu")?;
    let mult = match level {
        Value::String(s) if level_mult(s).is_some() => level_mult(s).unwrap(),
        other => {
            let m = py_float(other).map_err(|_| "intensité invalide".to_string())?;
            if m.is_nan() || !(-1.0..=3.0).contains(&m) {
                return Err("intensité hors limites".into());
            }
            m
        }
    };
    let mut ops = expand_tyres(base, &g.ops);
    if guided_ranges(base)[g.id].is_null() {
        ops.clear();
    }
    let mut r = apply_ops(base, edits, &ops, mult, false)?;
    hold_limits(base, edits, &ops, mult, &mut r)?;
    fit_menu(base, &mut r)?;
    Ok(r)
}

/// Valeur visee par une operation a une intensite donnee, sans limite
fn op_target(b: f64, o: &Op, m: f64) -> Option<f64> {
    let Op::Ini { kind, factor, delta, value, min, max, .. } = o else { return None };
    let x = match (kind.as_str(), value) {
        ("scale", _) => b * (1.0 + (factor - 1.0) * m),
        ("add", _) => b + delta * m,
        ("set", Some(SetVal::Num(n))) if matches!(o, Op::Ini { key, .. } if SWITCHES.contains(&key.as_str())) => if m > 0.0 { *n } else { b },
        ("set", Some(SetVal::Num(n))) => b + (n - b) * m.clamp(0.0, 1.0),
        _ => return None,
    };
    Some(x.min(max.unwrap_or(f64::MAX)).max(min.unwrap_or(f64::MIN)))
}

const GRIP_CURVE: (f64, f64, f64, f64) = (0.7, 0.85, 1.15, 1.35);

/// Un objectif ne sort jamais de ce que la voiture supporte : zone conseillee jusqu'a 100 %, limite absolue au-dela.
fn hold_limits(base: &Files, cur: &Edits, ops: &[Op], mult: f64, r: &mut OpsResult) -> R<()> {
    let soft = mult.abs() <= 1.0 + 1e-9;
    let labels = friendly_labels(base);
    let mut told: Vec<String> = vec![];
    for o in ops {
        match o {
            Op::Ini { kind, file, sec, key, .. } => {
                let soft = soft && kind != "set"; // valeur voulue (blocage du drift) : seule la limite absolue compte
                let Some(f) = resolve(base, file) else { continue };
                let (su, ku) = (sec.to_uppercase(), key.to_uppercase());
                let Some(v0) = get_value(base, &f, &su, &ku) else { continue };
                let Some(b) = num(&v0) else { continue };
                // le menu de carrossage du jeu suit le carrossage pose, pas plus
                let camber = f.eq_ignore_ascii_case("setup.ini").then(|| match su.as_str() { "CAMBER_LF" | "CAMBER_RF" => Some("FRONT"), "CAMBER_LR" | "CAMBER_RR" => Some("REAR"), _ => None }).flatten();
                let l = match camber {
                    Some(ax) => crate::limits::limits(base, ax, "STATIC_CAMBER").zip(get_value(base, "suspensions.ini", ax, "STATIC_CAMBER").and_then(|v| num(&v))).map(|(l, c)| crate::limits::Lim { min: b + l.min - c, lo: b + l.lo - c, hi: b + l.hi - c, max: b + l.max - c }),
                    None => crate::limits::field_limits(base, &f, &su, &ku),
                };
                let (Some(l), Some(x)) = (l, op_target(b, o, mult)) else { continue };
                let (a, z) = if soft { (l.lo, l.hi) } else { (l.min, l.max) };
                let n = x.clamp(a.min(b), z.max(b));
                if (n - x).abs() <= x.abs() * 1e-6 + 1e-9 {
                    continue;
                }
                r.edits.set(&f, &su, &ku, &fmt_scaled(&v0, n));
                // pneus : une seule ligne par essieu, pas une par gomme
                let tyre = if f.eq_ignore_ascii_case("tyres.ini") { tyre_kind(&su) } else { None };
                if let Some(t) = tyre {
                    let what = match ku.as_str() { "FRICTION_K" => "chauffe", "DX0" | "DX_REF" => "grip en ligne droite", _ => "grip en virage" };
                    told.push(format!("Pneus {} · {what} : arrêté à {} % de l'origine, plus loin {}", if t.ends_with("FRONT") { "avant" } else { "arrière" }, fmt0(n / b * 100.0), crate::limits::effect(&ku, x > n)));
                } else if camber.is_none() {
                    if let Some(name) = labels.get(&(f.clone(), su.clone(), ku.clone())) {
                        told.push(format!("{name} : arrêté à {}, plus loin {}", fmt_scaled(&v0, n).replace('.', ","), crate::limits::effect(crate::limits::effect_key(&su, &ku), (x > n) != (ku == "STEER_RATIO" && b < 0.0))));
                    }
                }
            }
            Op::ScaleLut { file: Some(c), factor } => {
                let (a, z) = if soft { (GRIP_CURVE.1, GRIP_CURVE.2) } else { (GRIP_CURVE.0, GRIP_CURVE.3) };
                let x = 1.0 + (factor - 1.0) * mult;
                if let Some(c) = resolve(base, c).filter(|_| x < a || x > z) {
                    r.edits.set_scale(&c, x.clamp(a, z));
                    told.push("Courbe de grip des pneus : arrêtée à la limite".into());
                }
            }
            _ => {}
        }
    }
    let mut seen = std::collections::HashSet::new();
    told.retain(|t| seen.insert(t.clone()));
    if !told.is_empty() {
        r.changes = diff_changes(base, cur, &r.edits)?;
    }
    r.limited = told;
    Ok(())
}

/// Pour chaque objectif, l'intensite (en %) qui reste dans la zone conseillee de cette voiture. null : rien a regler dessus.
pub fn guided_ranges(base: &Files) -> Value {
    let mut out = serde_json::Map::new();
    for g in guided() {
        let ops = expand_tyres(base, &g.ops);
        // l'objectif n'a de sens que si la voiture a la piece visee
        let need = match g.id { "boost" => "MAX_BOOST", "aero" => "CL_GAIN", _ => "" };
        if !need.is_empty() && !ops.iter().any(|o| matches!(o, Op::Ini { file, sec, key, .. } if key == need && resolve(base, file).and_then(|f| get_value(base, &f, sec, key)).and_then(|v| num(&v)).map_or(false, |v| v > 0.0))) {
            out.insert(g.id.into(), Value::Null);
            continue;
        }
        let mut any = false;
        let mut tests: Vec<Box<dyn Fn(f64) -> bool>> = vec![];
        for o in &ops {
            match o {
                Op::Ini { kind, file, sec, key, .. } => {
                    let Some(b) = resolve(base, file).and_then(|f| get_value(base, &f, sec, key)).and_then(|v| num(&v)) else { continue };
                    if file == "setup.ini" {
                        continue;
                    }
                    // 0 multiplie par ce qu'on veut reste 0
                    any |= op_target(b, o, 1.0).map_or(false, |x| (x - b).abs() > 1e-12);
                    if let Some(l) = crate::limits::field_limits(base, file, sec, key).filter(|_| kind != "set") {
                        let (a, z, o) = (l.lo.min(b), l.hi.max(b), o.clone());
                        let e = (z - a).abs() * 1e-6;
                        tests.push(Box::new(move |m| op_target(b, &o, m).map_or(true, |x| x >= a - e && x <= z + e)));
                    }
                }
                Op::ScaleLut { file, factor } => {
                    if file.as_ref().map_or_else(|| power_file(base), |f| resolve(base, f)).is_none() {
                        continue;
                    }
                    any = true;
                    let (f, (a, z)) = (*factor, if file.is_some() { (GRIP_CURVE.1, GRIP_CURVE.2) } else { (0.7, 1.3) });
                    tests.push(Box::new(move |m| (a - 1e-9..=z + 1e-9).contains(&(1.0 + (f - 1.0) * m))));
                }
                _ => {}
            }
        }
        let reach = |dir: f64, max: i32| (1..=max / 5).take_while(|k| tests.iter().all(|t| t(dir * *k as f64 * 0.05))).last().unwrap_or(0) * 5;
        out.insert(g.id.into(), if any { json!([-reach(-1.0, 100), reach(1.0, 300)]) } else { Value::Null });
    }
    Value::Object(out)
}

/// Le menu de reglages du jeu suit les valeurs posees par l'app
pub fn fit_menu(base: &Files, r: &mut OpsResult) -> R<()> {
    let (files, _) = build_files(base, &r.edits)?;
    for (label, before, after) in crate::limits::fit_out(base, &files, &mut r.edits) {
        r.changes.push(json!({"label": label, "origin": before, "before": before, "after": after}));
    }
    Ok(())
}

// --------------------------------------------------------------------------- //
//  Presets
// --------------------------------------------------------------------------- //
const DELTA_KEYS: [&str; 6] = ["ROD_LENGTH", "TOE_OUT", "STATIC_CAMBER", "CG_LOCATION", "FRONT_SHARE", "ANGLE"];
/// Interrupteurs et valeurs absolues : un pourcentage n'aurait pas de sens sur une autre voiture
/// Oui ou non : jamais de valeur entre les deux
const SWITCHES: [&str; 4] = ["PRESENT", "ACTIVE", "ELECTRONIC", "COCKPIT_ADJUSTABLE"];
const SET_KEYS: [&str; 8] = ["PRESENT", "ACTIVE", "ELECTRONIC", "COCKPIT_ADJUSTABLE", "LAG_UP", "LAG_DN", "FRONT_MAX_GLOW", "REAR_MAX_GLOW"];

fn round10(x: f64) -> f64 {
    format!("{:.10}", x).parse().unwrap_or(x)
}

pub fn edits_to_ops(base: &Files, edits: &Edits, mode: &str) -> (Vec<Op>, Vec<String>) {
    let (mut ops, mut notes) = (vec![], vec![]);
    for (fname, secs) in &edits.ini {
        let real = resolve(base, fname).unwrap_or_else(|| fname.clone());
        for (sec, kv) in secs {
            for (k, v) in kv {
                let b = get_value(base, &real, sec, k);
                let nb = b.as_deref().and_then(num);
                let nv = num(v);
                let (su, ku) = (sec.to_uppercase(), k.to_uppercase());
                // nomme un fichier de niveaux qui ne part pas avec un preset adaptable
                if mode != "exact" && ku == "CURVE" {
                    continue;
                }
                let mut op = ini_op("set", &real, &su, &ku);
                if mode == "exact" || nb.is_none() || nv.is_none() || SET_KEYS.contains(&ku.as_str()) {
                    if let Op::Ini { value, .. } = &mut op {
                        *value = Some(match nv {
                            Some(n) => SetVal::Num(n),
                            None => SetVal::Text(v.clone()),
                        });
                    }
                } else {
                    let (nb, nv) = (nb.unwrap(), nv.unwrap());
                    if DELTA_KEYS.contains(&ku.as_str()) || (su == "DIFFERENTIAL" && (ku == "POWER" || ku == "COAST")) || nb.abs() < 1e-12 || !(0.02..=20.0).contains(&(nv / nb)) {
                        op = add(&real, &su, &ku, round10(nv - nb), None);
                    } else {
                        op = scale(&real, &su, &ku, round10(nv / nb));
                    }
                }
                ops.push(op);
            }
        }
    }
    for (f, factor) in &edits.ops {
        ops.push(Op::ScaleLut { file: if mode == "relative" { None } else { Some(f.clone()) }, factor: *factor });
    }
    for (fname, text) in &edits.lut {
        if mode == "exact" {
            ops.push(Op::LutText { file: fname.clone(), text: text.clone() });
        } else {
            notes.push(format!("{fname} (modifié à la main) n'est pas inclus : seul le mode « exact » le garde."));
        }
    }
    (ops, notes)
}

fn safe_str(x: &Value, n: usize) -> R<String> {
    let s = py_str(x);
    if s.chars().count() > n || s.contains(['\r', '\n', '\0']) {
        return Err("texte invalide".into());
    }
    Ok(s)
}

/// Valide des operations venant d'un fichier partage.
pub fn sanitize_ops(ops: &Value) -> R<Vec<Op>> {
    let arr = ops.as_array().filter(|a| a.len() <= 600).ok_or("liste d'opérations invalide")?;
    let mut out = vec![];
    for op in arr {
        let o = op.as_object().ok_or("opération invalide")?;
        let t = o.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let file = o.get("file").map(py_str).unwrap_or_default();
        match t {
            "scale_lut" => {
                let f = py_float(o.get("factor").ok_or("'factor'")?)?;
                if !(0.05..=10.0).contains(&f) {
                    return Err("facteur hors limites".into());
                }
                let file = if truthy(o.get("file")) {
                    if !safe_name(&file) {
                        return Err("fichier invalide".into());
                    }
                    Some(file)
                } else {
                    None
                };
                out.push(Op::ScaleLut { file, factor: f });
            }
            "lut_text" => {
                let text = o.get("text").and_then(|v| v.as_str());
                match text {
                    Some(tx) if safe_name(&file) && tx.chars().count() <= 500_000 => out.push(Op::LutText { file, text: tx.to_string() }),
                    _ => return Err("fichier invalide".into()),
                }
            }
            "scale" | "add" | "set" => {
                if !safe_name(&file) {
                    return Err("fichier invalide".into());
                }
                let sec = safe_str(o.get("sec").ok_or("'sec'")?, 80)?;
                let key = safe_str(o.get("key").ok_or("'key'")?, 80)?;
                if format!("{sec}{key}").contains(['=', '[', ']']) {
                    return Err("clé invalide".into());
                }
                let mut op = ini_op(t, &file, &sec, &key);
                if let Op::Ini { factor, delta, value, min, max, .. } = &mut op {
                    match t {
                        "scale" => {
                            let f = py_float(o.get("factor").ok_or("'factor'")?)?;
                            if !(0.02..=20.0).contains(&f) {
                                return Err("facteur hors limites".into());
                            }
                            *factor = f;
                        }
                        "add" => {
                            let d = py_float(o.get("delta").ok_or("'delta'")?)?;
                            if d.is_nan() || d.abs() > 1e7 {
                                return Err("delta hors limites".into());
                            }
                            *delta = d;
                        }
                        _ => {
                            let v = o.get("value").ok_or("'value'")?;
                            *value = Some(match v {
                                Value::String(_) => SetVal::Text(safe_str(v, 200)?),
                                other => SetVal::Num(py_float(other)?),
                            });
                        }
                    }
                    if let Some(x) = o.get("min") {
                        *min = Some(py_float(x)?);
                    }
                    if let Some(x) = o.get("max") {
                        *max = Some(py_float(x)?);
                    }
                }
                out.push(op);
            }
            _ => return Err("opération inconnue".into()),
        }
    }
    Ok(out)
}

pub const CODE_PREFIX: &str = "ACT1:";

pub fn preset_to_code(data: &Value) -> String {
    use base64::Engine;
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;
    let raw = serde_json::to_vec(data).unwrap_or_default();
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::new(9));
    let _ = enc.write_all(&raw);
    let z = enc.finish().unwrap_or_default();
    format!("{CODE_PREFIX}{}", base64::engine::general_purpose::URL_SAFE.encode(z))
}

/// Taille maximale acceptee par le serveur d'amis pour un preset (300 000), avec un peu de marge
pub const SHARE_MAX: usize = 290_000;

/// Preset pret a envoyer a un ami : le data.acd joint est compresse, et retire s'il reste trop gros
/// (les reglages exacts suffisent a refaire la meme voiture chez quelqu'un qui a le meme mod).
pub fn shrink_for_share(p: &mut Value) {
    use base64::Engine;
    use std::io::Write;
    let Some(o) = p.as_object_mut() else { return };
    let Some(a) = o.get("acd").and_then(|v| v.as_str()).filter(|a| !a.is_empty()).map(String::from) else { return };
    o.insert("acd".into(), json!(""));
    if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(a) {
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
        if z.write_all(&raw).is_ok() {
            if let Ok(z) = z.finish() {
                o.insert("acdz".into(), json!(base64::engine::general_purpose::STANDARD.encode(z)));
            }
        }
    }
    if p.to_string().len() > SHARE_MAX {
        p.as_object_mut().unwrap().remove("acdz");
    }
}

/// Accepte un code ACT1:..., un fichier de preset ou un fichier groupe.
pub fn parse_shared(text: &str) -> R<Vec<Value>> {
    use base64::Engine;
    use std::io::Read;
    let mut text = py_strip(text).to_string();
    if text.chars().count() > 12_000_000 {
        return Err("fichier trop volumineux".into());
    }
    if let Some(rest) = text.strip_prefix(CODE_PREFIX) {
        let bad = || "code invalide ou abîmé".to_string();
        let b64: String = py_strip(rest).chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
        let eng = base64::engine::GeneralPurpose::new(
            &base64::alphabet::URL_SAFE,
            base64::engine::GeneralPurposeConfig::new()
                .with_decode_allow_trailing_bits(true)
                .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
        );
        let b64 = b64.trim_end_matches('=');
        let b64 = if b64.len() % 4 == 1 { &b64[..b64.len() - 1] } else { b64 };
        let raw = eng.decode(b64).map_err(|_| bad())?;
        let mut d = flate2::read::ZlibDecoder::new(&raw[..]).take(12_000_001);
        let mut out = Vec::new();
        d.read_to_end(&mut out).map_err(|_| bad())?;
        if out.len() > 12_000_000 {
            return Err("code trop volumineux".into());
        }
        text = String::from_utf8(out).map_err(|_| bad())?;
    }
    let obj: Value = serde_json::from_str(&text).map_err(|_| "ce n'est ni un code ni un fichier de preset".to_string())?;
    let items: Vec<Value> = match &obj {
        Value::Object(o) if o.contains_key("presets") => match &o["presets"] {
            Value::Array(a) => a.clone(),
            _ => return Err("aucun preset trouvé".into()),
        },
        other => vec![other.clone()],
    };
    if items.is_empty() || items.len() > 200 {
        return Err("aucun preset trouvé".into());
    }
    let mut out = vec![];
    for it in &items {
        if it.get("app").and_then(|v| v.as_str()) != Some("ACCarTuner") {
            return Err("fichier non reconnu (pas un preset AC Car Tuner)".into());
        }
        out.push(clean_preset(it)?);
    }
    Ok(out)
}

fn hexn(v: Option<&Value>, n: usize, lower: bool) -> String {
    let s = v.map(py_str).unwrap_or_default();
    let s = if lower { s.to_lowercase() } else { s };
    if s.len() == n && s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)) { s } else { String::new() }
}

fn clean_line(v: Option<&Value>, default: &str) -> String {
    v.map(py_str).unwrap_or_else(|| default.into()).replace(['\r', '\n', '\0'], " ")
}

/// Nettoie un preset (format v2) venant d'un fichier ou du disque.
pub fn clean_preset(it: &Value) -> R<Value> {
    use base64::Engine;
    let o = it.as_object().ok_or("preset invalide")?;
    let name = cut(py_strip(&clean_line(o.get("name"), "Preset importé")), 60);
    let name = if name.is_empty() { "Preset importé".to_string() } else { name };
    let (ops, mode) = if o.contains_key("ops") {
        (sanitize_ops(&o["ops"])?, if o.get("mode").and_then(|v| v.as_str()) == Some("exact") { "exact" } else { "relative" })
    } else {
        let e = sanitize_edits(o.get("edits").unwrap_or(&Value::Null))?;
        (edits_to_ops(&Files::new(), &e, "exact").0, "exact")
    };
    let fp = hexn(o.get("fingerprint"), 40, false);
    let rm = hexn(o.get("result_md5"), 32, true);
    let ffp = hexn(o.get("full_fp"), 40, true);
    let (mut acd_b64, mut acd_md5) = (String::new(), String::new());
    if let Some(Value::String(a)) = o.get("acd") {
        if !a.is_empty() {
            if let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(a) {
                if (12..=6_000_000).contains(&raw.len()) {
                    acd_md5 = md5_hex(&raw);
                    acd_b64 = a.clone();
                }
            }
        }
    }
    // version compressee, utilisee pour les envois entre amis
    if acd_b64.is_empty() {
        if let Some(z) = o.get("acdz").and_then(|v| v.as_str()).filter(|z| !z.is_empty() && z.len() <= 4_000_000) {
            use std::io::Read;
            let mut raw = vec![];
            if let Ok(z) = base64::engine::general_purpose::STANDARD.decode(z) {
                let ok = flate2::read::ZlibDecoder::new(&z[..]).take(6_000_001).read_to_end(&mut raw).is_ok();
                if ok && (12..=6_000_000).contains(&raw.len()) {
                    acd_md5 = md5_hex(&raw);
                    acd_b64 = base64::engine::general_purpose::STANDARD.encode(&raw);
                }
            }
        }
    }
    let om = hexn(o.get("orig_md5"), 32, true);
    let exact = match o.get("exact") {
        Some(v @ Value::Object(_)) => match sanitize_edits(v) {
            // sans reglage mais avec le fichier de l'auteur : une voiture « telle quelle »
            Ok(e) if !e.is_empty() || !acd_b64.is_empty() && ops.is_empty() => e.to_json(),
            _ => Value::Null,
        },
        _ => Value::Null,
    };
    let desc: String = cut(&o.get("description").map(py_str).unwrap_or_default(), 300).replace('\0', "");
    Ok(json!({
        "app": "ACCarTuner", "v": 2, "name": name, "fingerprint": fp,
        "result_md5": if acd_md5.is_empty() { rm } else { acd_md5 },
        "full_fp": ffp, "exact": exact, "acd": acd_b64, "orig_md5": om,
        "source_name": cut(&clean_line(o.get("source_name"), ""), 80),
        "description": desc, "mode": mode,
        "created": cut(&o.get("created").map(py_str).unwrap_or_default(), 20),
        "source_car": cut(&o.get("source_car").map(py_str).unwrap_or_default(), 80),
        "ops": ops_json(&ops),
        "auto": o.get("auto").and_then(|v| v.as_bool()).unwrap_or(false),
    }))
}

// --------------------------------------------------------------------------- //
//  Avertissements, empreintes, compatibilite, turbo
// --------------------------------------------------------------------------- //
pub fn warnings(base: &Files, edits: &Edits) -> R<Vec<String>> {
    // Seulement pour les valeurs vraiment extremes : passer de 300 a 500 ch est un choix, pas une erreur.
    let mut out: Vec<String> = vec![];
    let (files, _) = build_files(base, edits)?;
    let ratio = |f: &str, sec: &str, key: &str| -> Option<f64> {
        let b = num(&get_value(base, f, sec, key)?)?;
        let a = num(&get_value(&files, f, sec, key)?)?;
        if b == 0.0 { None } else { Some(a / b) }
    };
    let chk = |f: &str, sec: &str, key: &str, lo: f64, hi: f64, msg: &str, out: &mut Vec<String>| {
        if let Some(r) = ratio(f, sec, key) {
            if r > hi || r < lo {
                out.push(msg.into());
            }
        }
    };
    chk("car.ini", "BASIC", "TOTALMASS", 0.45, 2.2, "Poids très loin de l'original : la voiture risque de devenir instable.", &mut out);
    for ax in ["FRONT", "REAR"] {
        chk("tyres.ini", ax, grip_key(base, ax, true), 0.6, 1.6, "Grip des pneus très loin de l'original : la voiture ne glissera presque plus, ou plus du tout d'adhérence.", &mut out);
        chk("tyres.ini", ax, grip_key(base, ax, false), 0.6, 1.6, "Grip des pneus très loin de l'original.", &mut out);
    }
    out.extend(crate::limits::warnings(base, &files));
    out.extend(crate::limits::menu_warnings(base, &files, edits));
    chk("brakes.ini", "DATA", "MAX_TORQUE", 0.3, 3.0, "Freinage très loin de l'original : roues qui bloquent tout de suite ou presque plus de freins.", &mut out);
    chk("engine.ini", "ENGINE_DATA", "LIMITER", 0.5, 1.7, "Régime max très loin de l'original : le moteur peut ne plus avoir de couple à ces régimes.", &mut out);
    chk("drivetrain.ini", "GEARS", "FINAL", 0.5, 2.0, "Rapport final très loin de l'original.", &mut out);
    for (_, f) in &edits.ops {
        if *f > 2.6 || *f < 0.4 {
            out.push(format!("Puissance à {} % de l'original : la voiture sera difficile à garder droite.", fmt0(f * 100.0)));
        }
    }
    // ce qui lache dans le jeu quand on monte la puissance, le regime ou la pression
    let n = |f: &Files, file: &str, s: &str, k: &str| get_value(f, file, s, k).and_then(|v| num(&v)).filter(|v| *v > 0.0);
    if let (Some(t0), Some(t1), Some(c)) = (crate::sim::peak_torque(base), crate::sim::peak_torque(&files), n(&files, "drivetrain.ini", "CLUTCH", "MAX_TORQUE")) {
        if t1 > c * 1.02 && t0 <= n(base, "drivetrain.ini", "CLUTCH", "MAX_TORQUE").unwrap_or(c) * 1.02 {
            out.push(format!("L'embrayage va patiner : il supporte {} Nm, le moteur en donne {}. Monte-le dans Réglages › Transmission.", fmt0(c), fmt0(t1)));
        }
    }
    let over = |f: &Files, a: Option<f64>, k: &str| a.zip(n(f, "engine.ini", "DAMAGE", k)).map_or(false, |(a, t)| a > t * 1.001);
    if over(&files, n(&files, "engine.ini", "ENGINE_DATA", "LIMITER"), "RPM_THRESHOLD") && !over(base, n(base, "engine.ini", "ENGINE_DATA", "LIMITER"), "RPM_THRESHOLD") {
        out.push("Le limiteur dépasse le régime de casse : le moteur va s'abîmer. Monte « Régime de casse » dans Réglages › Moteur.".into());
    }
    let boost = |f: &Files| (0..4).filter_map(|i| { let s = format!("TURBO_{i}"); let m = n(f, "engine.ini", &s, "MAX_BOOST")?; Some(n(f, "engine.ini", &s, "WASTEGATE").map_or(m, |w| w.min(m))) }).reduce(f64::max);
    if over(&files, boost(&files), "TURBO_BOOST_THRESHOLD") && !over(base, boost(base), "TURBO_BOOST_THRESHOLD") {
        out.push("Le turbo souffle plus fort que ce que le moteur supporte : il va s'abîmer. Monte « Pression de casse » dans Réglages › Moteur.".into());
    }
    // filet de securite : faute de frappe probable (valeur multipliee ou divisee par plus de 10)
    let mut extreme = 0;
    for (fname, secs) in &edits.ini {
        let real = resolve(base, fname).unwrap_or_else(|| fname.clone());
        if real.eq_ignore_ascii_case("setup.ini") {
            continue;
        }
        for (sec, kv) in secs {
            for k in kv.keys() {
                if DELTA_KEYS.contains(&k.to_uppercase().as_str()) || SET_KEYS.contains(&k.to_uppercase().as_str()) || matches!(sec.to_uppercase().as_str(), "DIFFERENTIAL" | "AWD" | "AWD2" | "TRACTION" | "DISCS_GRAPHICS" | "FUEL") {
                    continue;
                }
                if let Some(r) = ratio(&real, sec, k) {
                    if r > 10.0 || r < 0.1 {
                        extreme += 1;
                    }
                }
            }
        }
    }
    if extreme > 0 {
        out.push(format!("{extreme} valeur(s) multipliées ou divisées par plus de 10 : faute de frappe ?"));
    }
    let mut seen = std::collections::HashSet::new();
    Ok(out.into_iter().filter(|m| seen.insert(m.clone())).collect())
}

const FP_FILES: [&str; 6] = ["car.ini", "engine.ini", "suspensions.ini", "tyres.ini", "drivetrain.ini", "brakes.ini"];

pub fn fingerprint(base: &Files) -> String {
    let mut h = sha1_smol::Sha1::new();
    for f in FP_FILES {
        let content = resolve(base, f).and_then(|r| base.get(&r).cloned()).unwrap_or_default();
        h.update(f.as_bytes());
        h.update(b"\0");
        h.update(&content);
        h.update(b"\0");
    }
    h.digest().to_string()
}

pub fn full_fingerprint(base: &Files) -> String {
    let mut names: Vec<&String> = base.keys().collect();
    names.sort_by_key(|n| n.to_lowercase());
    let mut h = sha1_smol::Sha1::new();
    for n in names {
        h.update(n.to_lowercase().as_bytes());
        h.update(b"\0");
        h.update(&base[n]);
        h.update(b"\0");
    }
    h.digest().to_string()
}

pub fn check_compat(preset: &Value, car_id: &str, car_name: &str, base: &Files) -> Value {
    let src = preset["source_car"].as_str().unwrap_or("");
    let fp = preset["fingerprint"].as_str().unwrap_or("");
    let sn = preset["source_name"].as_str().unwrap_or("");
    let who = if !sn.is_empty() { sn } else if !src.is_empty() { src } else { "une autre voiture" };
    let same_id = !src.is_empty() && src.to_lowercase() == car_id.to_lowercase();
    let same_fp = !fp.is_empty() && fp == fingerprint(base);
    let r = |l: &str, m: String| json!({"level": l, "msg": m});
    // le meme mod range sous un autre nom de dossier : c'est la meme voiture
    if same_fp {
        return r("ok", String::new());
    }
    if preset["mode"].as_str() == Some("exact") {
        if !src.is_empty() && !same_id {
            return r("block", format!("Ce preset en valeurs exactes a été fait pour « {who} », pas pour « {car_name} ». Les chiffres d'une autre voiture n'ont pas de sens ici. Exporte-le en mode « Adaptable » pour le partager entre voitures."));
        }
        if !fp.is_empty() && !same_fp {
            return r("block", format!("Ce preset exact a été fait sur une autre version de « {car_name} » (fichiers différents). Il est bloqué pour ne pas casser la voiture. Demande-le en mode « Adaptable »."));
        }
        return r("ok", String::new());
    }
    if !src.is_empty() && !same_id {
        return r("info", format!("Preset créé sur « {who} ». Les pourcentages sont appliqués à ta voiture : vérifie la liste avant de valider."));
    }
    if !fp.is_empty() && !same_fp {
        return r("info", "Preset créé sur une autre version de cette voiture : vérifie la liste avant de valider.".into());
    }
    r("ok", String::new())
}

#[derive(Clone)]
pub struct Turbo {
    pub max: f64,
    pub wg: f64,
    pub refr: f64,
    pub gamma: f64,
    pub adj: f64,
}

pub fn turbos(files: &Files) -> Vec<Turbo> {
    let g = |s: &str, k: &str| get_value(files, "engine.ini", s, k);
    let adj = num(&g("ENGINE_DATA", "DEFAULT_TURBO_ADJUSTMENT").unwrap_or_else(|| "1".into()));
    let mut out = vec![];
    for i in 0..4 {
        let sec = format!("TURBO_{i}");
        let Some(mx) = num(&g(&sec, "MAX_BOOST").unwrap_or_default()) else { continue };
        let nz = |x: Option<f64>, d: f64| match x {
            Some(v) if v != 0.0 => v,
            _ => d,
        };
        let wg = nz(num(&g(&sec, "WASTEGATE").unwrap_or_else(|| "0".into())), 0.0);
        let rf = nz(num(&g(&sec, "REFERENCE_RPM").unwrap_or_default()), 3000.0);
        let gam = nz(num(&g(&sec, "GAMMA").unwrap_or_default()), 1.0);
        let cock = nz(num(&g(&sec, "COCKPIT_ADJUSTABLE").unwrap_or_else(|| "0".into())), 0.0) > 0.0;
        out.push(Turbo { max: mx, wg, refr: rf.max(1.0), gamma: gam, adj: if cock { adj.unwrap_or(1.0) } else { 1.0 } });
    }
    out
}

/// Pression maximale reelle : plafonnee par la wastegate, additionnee sur tous les turbos.
pub fn turbo_total(t: &[Turbo]) -> f64 {
    t.iter().map(|x| if x.wg > 0.0 { x.max.min(x.wg) } else { x.max }).sum()
}

pub fn turbos_json(t: &[Turbo]) -> Value {
    Value::Array(t.iter().map(|x| json!({"max": x.max, "wg": x.wg, "ref": x.refr, "gamma": x.gamma, "adj": x.adj})).collect())
}

pub fn turbo_factor(tb: &[Turbo], rpm: f64) -> f64 {
    let mut f = 1.0;
    for t in tb {
        let cap = if t.wg > 0.0 { t.max.min(t.wg) } else { t.max };
        let b = cap.min(t.max * (rpm.max(0.0) / t.refr).powf(t.gamma)) * t.adj;
        f += b.max(0.0);
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupteurs_dans_un_preset_adaptable() {
        let mut f = Files::new();
        f.insert("electronics.ini".into(), b"[ABS]\nPRESENT=1\nSLIP_RATIO_LIMIT=0.1\n".to_vec());
        f.insert("brakes.ini".into(), b"[DISCS_GRAPHICS]\nFRONT_MAX_GLOW=2\n".to_vec());
        f.insert("drivetrain.ini".into(), b"[TRACTION]\nTYPE=AWD2\n[AWD2]\nREAR_DIFF_POWER=0.2\n".to_vec());
        let e = sanitize_edits(&serde_json::json!({"ini": {"electronics.ini": {"ABS": {"PRESENT": "0", "SLIP_RATIO_LIMIT": "0.001"}}, "brakes.ini": {"DISCS_GRAPHICS": {"FRONT_MAX_GLOW": "90"}}}, "lut": {}, "ops": []})).unwrap();
        let (ops, _) = edits_to_ops(&f, &e, "relative");
        let ops = sanitize_ops(&ops_json(&ops)).expect("relu chez un ami");
        let e2 = apply_ops(&f, &Edits::default(), &ops, 1.0, false).unwrap().edits;
        let (g, _) = build_files(&f, &e2).unwrap();
        assert_eq!(get_value(&g, "electronics.ini", "ABS", "PRESENT").as_deref(), Some("0"));
        assert_eq!(get_value(&g, "brakes.ini", "DISCS_GRAPHICS", "FRONT_MAX_GLOW").as_deref(), Some("90"));
        // 4 roues motrices : un objectif sur le differentiel agit sur celui de l'arriere
        let x = expand_tyres(&f, &[add("drivetrain.ini", "DIFFERENTIAL", "POWER", 0.3, None)]);
        assert!(matches!(&x[0], Op::Ini { sec, key, .. } if sec == "AWD2" && key == "REAR_DIFF_POWER"));
    }
    #[test]
    fn objectives_stay_inside_the_car_limits() {
        let mut f = Files::new();
        f.insert("suspensions.ini".into(), b"[ARB]\r\nFRONT=20000\r\nREAR=10000\r\n[FRONT]\r\nSPRING_RATE=50000\r\nROD_LENGTH=0.080\r\nPACKER_RANGE=0.05\r\n[REAR]\r\nSPRING_RATE=40000\r\nROD_LENGTH=0.080\r\nPACKER_RANGE=0.05\r\n".to_vec());
        let v = |r: &OpsResult| num(&r.edits.ini["suspensions.ini"]["FRONT"]["ROD_LENGTH"]).unwrap();
        let r = apply_guided(&f, &Edits::default(), "lower", &json!(1.0)).unwrap();
        assert!((v(&r) - 0.0675).abs() < 1e-6 && r.limited.len() == 2, "{:?}", r.limited);
        let r = apply_guided(&f, &Edits::default(), "lower", &json!(3.0)).unwrap();
        assert!((v(&r) - 0.0613).abs() < 1e-3, "{}", v(&r));
        assert!(apply_guided(&f, &Edits::default(), "lower", &json!(0.5)).unwrap().limited.is_empty());
        let g = guided_ranges(&f);
        assert_eq!(g["lower"], json!([-100, 60]));
        assert!(g["heat"].is_null());
    }

    #[test]
    fn ini_roundtrip() {
        let t = "[DATA]\r\nMAX_TORQUE=3000 ; nm\r\nFRONT_SHARE = 0.6\r\n";
        let (n, ok) = set_ini_value(t, "data", "max_torque", "3333").unwrap();
        assert!(ok);
        assert_eq!(n, "[DATA]\r\nMAX_TORQUE=3333 ; nm\r\nFRONT_SHARE = 0.6\r\n");
        let rows = parse_ini(t);
        assert_eq!(rows[1].value, "0.6");
    }
    #[test]
    fn lut() {
        let t = "0|50\n1000|98.6.6\n2000|120 ; x\n.5|-.5\n";
        assert_eq!(parse_lut(t), vec![(0.0, 50.0), (2000.0, 120.0), (0.5, -0.5)]);
        assert_eq!(scale_lut(t, 1.1), "0|55\n1000|98.6.6\n2000|132 ; x\n.5|-0.55\n");
    }
}

#[cfg(test)]
mod drive_tests {
    use super::*;
    fn car(dt: &str) -> Files {
        let mut f = Files::new();
        f.insert("drivetrain.ini".into(), dt.as_bytes().to_vec());
        f.insert("suspensions.ini".into(), b"[ARB]\r\nFRONT=20000\r\nREAR=10000\r\n".to_vec());
        f
    }
    const RWD: &str = "[HEADER]\r\nVERSION=3\r\n\r\n[TRACTION]\r\nTYPE=RWD\t\t; comment\r\n\r\n[GEARS]\r\nCOUNT=5\r\n\r\n[DIFFERENTIAL]\r\nPOWER=0.25\r\nCOAST=0.25\r\nPRELOAD=5\r\n\r\n[GEARBOX]\r\nINERTIA=0.02\r\n";
    #[test]
    fn rwd_to_awd_and_back() {
        let b = car(RWD);
        let r = drive_swap(&b, &Edits::default(), "AWD", 0.35).unwrap();
        let (f, sk) = build_files(&b, &r.edits).unwrap();
        assert!(sk.is_empty(), "{sk:?}");
        assert_eq!(traction_of(&f), "AWD");
        assert_eq!(get_value(&f, "drivetrain.ini", "AWD", "FRONT_SHARE").as_deref(), Some("35"));
        assert_eq!(get_value(&f, "drivetrain.ini", "AWD", "REAR_DIFF_POWER").as_deref(), Some("0.25"));
        assert_eq!(get_value(&f, "drivetrain.ini", "GEARBOX", "INERTIA").as_deref(), Some("0.02"));
        let t = latin1_decode(&f["drivetrain.ini"]);
        assert!(t.contains("TYPE=AWD\t\t; comment"));
        assert!(r.changes.iter().any(|c| c["label"].as_str().unwrap().contains("part du couple")));
        // preset adaptable : la section [AWD] doit suivre
        let (ops, _) = edits_to_ops(&b, &r.edits, "relative");
        let r2 = apply_ops(&b, &Edits::default(), &ops, 1.0, false).unwrap();
        let (f2, _) = build_files(&b, &r2.edits).unwrap();
        assert_eq!(get_value(&f2, "drivetrain.ini", "AWD", "FRONT_SHARE").as_deref(), Some("35"));
        // retour a l'origine
        let back = drive_swap(&b, &r.edits, "RWD", 0.4).unwrap();
        assert!(back.edits.is_empty(), "{:?}", back.edits);
        // FWD : diff et barres adaptes
        let fw = drive_swap(&b, &Edits::default(), "FWD", 0.4).unwrap();
        let (f3, _) = build_files(&b, &fw.edits).unwrap();
        assert_eq!(traction_of(&f3), "FWD");
        assert_eq!(get_value(&f3, "suspensions.ini", "ARB", "REAR").as_deref(), Some("13500"));
    }
    #[test]
    fn awd_safety_net() {
        let b = car(RWD);
        let mut e = Edits::default();
        e.set("drivetrain.ini", "TRACTION", "TYPE", "AWD");
        let (f, _) = build_files(&b, &e).unwrap();
        assert!(get_value(&f, "drivetrain.ini", "AWD", "FRONT_SHARE").is_some());
    }
}

#[cfg(test)]
mod turbo_tests {
    use super::*;
    fn files(engine: &str) -> Files {
        let mut f = Files::new();
        f.insert("engine.ini".into(), engine.as_bytes().to_vec());
        f.insert("power.lut".into(), b"1000|100\n4000|200\n7000|180\n".to_vec());
        f
    }
    #[test]
    fn add_turbo_to_na() {
        let base = files("[ENGINE_DATA]\nLIMITER=7500\nMINIMUM=900\n");
        assert!(turbos(&base).is_empty());
        let r = turbo_edit(&base, &Edits::default(), "add", 0.8, 0.0).unwrap();
        let (built, skipped) = build_files(&base, &r.edits).unwrap();
        assert!(skipped.is_empty(), "{skipped:?}");
        let t = turbos(&built);
        assert_eq!(t.len(), 1);
        assert!((t[0].max - 0.8).abs() < 1e-9);
        assert!(turbo_factor(&t, 7000.0) > 1.7);
        let txt = String::from_utf8(built["engine.ini"].clone()).unwrap();
        assert!(txt.contains("[TURBO_0]") && txt.contains("REFERENCE_RPM=3400"), "{txt}");
        // retirer = revenir a l'origine
        let r2 = turbo_edit(&base, &r.edits, "remove", 0.0, 0.0).unwrap();
        assert!(turbos(&build_files(&base, &r2.edits).unwrap().0).is_empty());
    }
    #[test]
    fn boost_existing() {
        let base = files("[ENGINE_DATA]\nLIMITER=7000\n[TURBO_0]\nMAX_BOOST=1.0\nWASTEGATE=1.0\nREFERENCE_RPM=4000\nGAMMA=2\n");
        let r = turbo_edit(&base, &Edits::default(), "boost", 1.4, 0.0).unwrap();
        let t = turbos(&build_files(&base, &r.edits).unwrap().0);
        assert!((t[0].max - 1.4).abs() < 1e-9 && (t[0].wg - 1.4).abs() < 1e-9);
        assert!(turbo_edit(&base, &Edits::default(), "add", 1.0, 0.0).is_err());
    }
}

#[cfg(test)]
mod gear_boost_tests {
    use super::*;
    fn files(ctrl: Option<&str>) -> Files {
        let mut f = Files::new();
        f.insert("engine.ini".into(), b"[ENGINE_DATA]\r\nLIMITER=7000\r\n[TURBO_0]\r\nMAX_BOOST=1.2\r\nWASTEGATE=1.0\r\nREFERENCE_RPM=3000\r\nGAMMA=2\r\n".to_vec());
        f.insert("drivetrain.ini".into(), b"[GEARS]\nCOUNT=5\n".to_vec());
        if let Some(c) = ctrl {
            f.insert("ctrl_turbo0.ini".into(), c.as_bytes().to_vec());
        }
        f
    }
    fn txt(f: &Files, n: &str) -> String {
        latin1_decode(&f[n])
    }
    #[test]
    fn new_controller() {
        let mut e = Edits::default();
        e.set("engine.ini", BOOST_SEC, "G1", "50");
        e.set("engine.ini", BOOST_SEC, "G2", "80");
        let (b, sk) = build_files(&files(None), &e).unwrap();
        assert!(sk.is_empty(), "{sk:?}");
        let t = txt(&b, "ctrl_turbo0.ini");
        assert!(t.contains("[CONTROLLER_0]") && t.contains("INPUT=GEAR") && t.contains("COMBINATOR=ADD"), "{t}");
        assert!(t.contains("LUT=(|0=0.5|1=0.5|2=0.8|3=1.2|4=1.2|5=1.2|)"), "{t}");
        // rebatir sur une voiture deja preparee ne cumule pas
        let (b2, _) = build_files(&b, &Edits::default()).unwrap();
        assert_eq!(b2, b);
        // passer par un preset adaptable garde les memes valeurs
        let (ops, _) = edits_to_ops(&files(None), &e, "relative");
        let r = apply_ops(&files(None), &Edits::default(), &ops, 1.0, false).unwrap();
        assert_eq!(build_files(&files(None), &r.edits).unwrap().0, b);
    }
    #[test]
    fn existing_controller() {
        let mod_ctrl = "[CONTROLLER_0]\r\nINPUT=RPMS\r\nCOMBINATOR=ADD\r\nLUT=(|0=1.2|7000=1|)\r\n";
        let base = files(Some(mod_ctrl));
        assert_eq!(build_files(&base, &Edits::default()).unwrap().0, base);
        let r = turbo_edit(&base, &Edits::default(), "boost", 1.5, 0.0).unwrap();
        let t = txt(&build_files(&base, &r.edits).unwrap().0, "ctrl_turbo0.ini");
        assert!(t.starts_with(mod_ctrl) && t.contains("[CONTROLLER_1]\r\nINPUT=RPMS\r\nCOMBINATOR=MULT\r\nLUT=(|0=1.5|20000=1.5|)"), "{t}");
        let mut e = r.edits.clone();
        e.set("engine.ini", BOOST_SEC, "G1", "40");
        let t = txt(&build_files(&base, &e).unwrap().0, "ctrl_turbo0.ini");
        assert!(t.contains("[CONTROLLER_2]\r\nINPUT=GEAR\r\nCOMBINATOR=MULT\r\nLUT=(|0=0.4|1=0.4|2=1|"), "{t}");
        let r = turbo_edit(&base, &e, "remove", 0.0, 0.0).unwrap();
        let t = txt(&build_files(&base, &r.edits).unwrap().0, "ctrl_turbo0.ini");
        assert!(t.contains("|0=0|") || t.contains("|0=0.0"), "{t}");
        assert!(!t.contains("GEAR"));
    }
    #[test]
    fn added_turbo_preset_keeps_precision() {
        let mut base = Files::new();
        base.insert("engine.ini".into(), b"[ENGINE_DATA]\nLIMITER=7000\n".to_vec());
        let r = turbo_edit(&base, &Edits::default(), "add", 0.8, 0.0).unwrap();
        let (ops, _) = edits_to_ops(&base, &r.edits, "relative");
        let p = apply_ops(&base, &Edits::default(), &ops, 1.0, false).unwrap();
        assert_eq!(build_files(&base, &p.edits).unwrap().0, build_files(&base, &r.edits).unwrap().0);
    }

    #[test]
    fn niveaux_tc() {
        let mut f = Files::new();
        f.insert("electronics.ini".into(), b"[ABS]\r\nSLIP_RATIO_LIMIT=0.12\r\nCURVE=\r\nPRESENT=1\r\n\r\n[TRACTION_CONTROL]\r\nSLIP_RATIO_LIMIT=0.10\r\nCURVE=TC.lut ; niveaux\r\nPRESENT=1\r\n".to_vec());
        let t: String = (0..12).map(|i| format!("{i}|{:.2}\r\n", 0.08 + i as f64 * 0.01)).collect();
        f.insert("tc.lut".into(), t.into_bytes());
        let l = levels(&f, true).unwrap();
        assert_eq!((l.file.as_str(), l.rows.len(), l.used, l.sec.as_str()), ("tc.lut", 12, true, "TRACTION_CONTROL"));
        // l'ABS n'en a pas : on lui en ajoute
        let a = levels(&f, false).unwrap();
        assert!(!a.used && a.rows.is_empty() && a.file == "abs_control.lut");
        let e = sanitize_edits(&json!({"ini": {"electronics.ini": {"ABS": {"CURVE": "abs_control.lut"}}}, "lut": {"abs_control.lut": "0|0.07\r\n1|0.2\r\n", "tc.lut": "0|0.05\r\n1|0.3\r\n"}, "ops": []})).unwrap();
        let (g, sk) = build_files(&f, &e).unwrap();
        assert!(sk.is_empty(), "{sk:?}");
        assert!(String::from_utf8_lossy(&g["electronics.ini"]).contains("CURVE=abs_control.lut\r\nPRESENT=1"));
        let a = levels(&g, false).unwrap();
        assert_eq!((a.used, a.rows), (true, vec![(0.0, 0.07), (1.0, 0.2)]));
        assert_eq!(levels(&g, true).unwrap().rows.len(), 2);
        let d = describe_changes(&f, &e).unwrap();
        assert!(d.iter().any(|c| c.label == "Niveaux d'antipatinage" && c.before.starts_with("12") && c.after.starts_with("2 ")), "{:?}", changes_json(&d));
        // un preset adaptable n'emporte pas un nom de fichier qui n'existerait pas ailleurs
        assert!(!ops_json(&edits_to_ops(&f, &e, "relative").0).to_string().contains("CURVE") && ops_json(&edits_to_ops(&f, &e, "exact").0).to_string().contains("CURVE"));
        f.insert("electronics.ini".into(), b"[TRACTION_CONTROL]\r\nCURVE=(|0=0.1|)\r\nPRESENT=1\r\n".to_vec());
        assert!(levels(&f, true).is_none() && levels(&f, false).is_none());
    }
    #[test]
    fn temps_du_turbo_en_secondes() {
        // 0,99475 : environ 1,3 s pour 90 % ; aller-retour sans perte
        assert!((lag_s(0.99475) - 1.3158).abs() < 1e-3);
        let mut f = Files::new();
        f.insert("engine.ini".into(), b"[TURBO_0]\r\nLAG_DN=0.9895\r\nLAG_UP=0.99475\r\nMAX_BOOST=0.9\r\nWASTEGATE=0.9\r\nREFERENCE_RPM=3500\r\nGAMMA=2\r\n".to_vec());
        let mut e = Edits::default();
        e.ini.entry("engine.ini".into()).or_default().entry("TURBO_0".into()).or_default().insert("LAG_UP".into(), "0.99".into());
        let d = describe_changes(&f, &e).unwrap();
        assert_eq!((d[0].before.as_str(), d[0].after.as_str()), ("1,32 s", "0,69 s"));
    }
}

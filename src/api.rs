//! Logique appelee par l'interface (meme contrat JSON que la version d'origine).

use crate::car::*;
use crate::core::*;
use crate::util::*;
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub struct ApiError(pub String);
impl From<String> for ApiError {
    fn from(s: String) -> Self {
        ApiError(format!("Données invalides : {s}"))
    }
}
impl From<&str> for ApiError {
    fn from(s: &str) -> Self {
        ApiError(format!("Données invalides : {s}"))
    }
}
pub type AR = Result<Value, ApiError>;
fn err<T>(m: impl Into<String>) -> Result<T, ApiError> {
    Err(ApiError(m.into()))
}

#[derive(Clone)]
struct Info {
    name: String,
    brand: String,
    cls: String,
    year: String,
    /// auteur ecrit dans la fiche de la voiture
    author: String,
}

pub struct Service {
    pub store: Store,
    pub ac_path: PathBuf,
    pub cars: Vec<Car>,
    cache: Option<((String, bool), Files)>,
    infos: HashMap<String, Info>,
    /// voitures livrees avec le jeu
    game: Option<std::collections::HashSet<String>>,
}

fn s(b: &Value, k: &str) -> String {
    b.get(k).map(py_str).unwrap_or_default()
}

/// Fiche d'une voiture (ui_car.json, souvent mal ecrit)
fn read_info(dir: &Path, id: &str) -> Info {
    let mut info = Info { name: id.to_string(), brand: String::new(), cls: String::new(), year: String::new(), author: String::new() };
    if let Ok(raw) = fs::read(dir.join("ui").join("ui_car.json")) {
        let txt = String::from_utf8_lossy(&raw).trim_start_matches('\u{feff}').to_string();
        let j: Map<String, Value> = match serde_json::from_str::<Value>(&txt)
            .or_else(|_| serde_json::from_str::<Value>(&txt.replace(['\t', '\r', '\n'], " ")))
        {
            Ok(Value::Object(m)) => m,
            _ => {
                let mut m = Map::new();
                for k in ["name", "brand", "class", "year", "author"] {
                    let re = regex::Regex::new(&format!(r#""{k}"\s*:\s*"?([^",}}\r\n]*)"#)).unwrap();
                    if let Some(c) = re.captures(&txt) {
                        m.insert(k.into(), Value::String(py_strip(&c[1]).into()));
                    }
                }
                m
            }
        };
        let g = |k: &str| -> String {
            match j.get(k) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(x)) if x.is_empty() => String::new(),
                Some(Value::Bool(false)) => String::new(),
                Some(v) => py_strip(&py_str(v)).to_string(),
            }
        };
        let n = g("name");
        info.name = if n.is_empty() { id.to_string() } else { n };
        info.brand = g("brand");
        info.cls = g("class");
        info.year = g("year");
        info.author = g("author");
    }
    info
}
/// Voiture hors du jeu (zip ouvert) : nom, fiche, et si elle est protegee
pub fn car_facts(dir: &Path, id: &str) -> (String, Value, bool) {
    let inf = read_info(dir, id);
    let mut c = Car::new(dir.to_path_buf());
    let bad = !c.check_readable();
    (inf.name, json!({"brand": inf.brand, "year": inf.year, "author": inf.author}), bad)
}
/// Badge ou apercu d'une voiture, depuis son dossier
pub fn image_in(car: &Path, kind: &str) -> Option<PathBuf> {
    let p = if kind == "badge" { Some(car.join("ui").join("badge.png")) } else { preview_in(car) }?;
    p.metadata().map_or(false, |m| m.is_file() && m.len() < 8_000_000).then_some(p)
}
/// Image d'une voiture : celle de sa premiere livree
pub fn preview_in(dir: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(dir.join("skins")).ok()?.flatten().map(|e| e.path()).collect();
    dirs.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
    dirs.into_iter().map(|d| d.join("preview.jpg")).find(|p| p.is_file())
}

const LIST: &str = "liste.json";

/// Theme fait par le joueur : un nom et des couleurs #rrggbb, rien d'autre (ces valeurs finissent dans la page)
fn theme_ok(t: &Value) -> Option<Value> {
    let id = t["id"].as_str().filter(|i| (1..=10).contains(&i.len()) && i.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))?;
    let name: String = t["name"].as_str()?.chars().filter(|c| !c.is_control()).take(30).collect();
    let hex = |v: &Value| v.as_str().filter(|x| x.len() == 7 && x.starts_with('#') && x[1..].bytes().all(|c| c.is_ascii_hexdigit())).map(|x| x.to_lowercase());
    let cols = |v: &Value| -> Map<String, Value> { v.as_object().into_iter().flatten().filter(|(k, _)| k.len() <= 12 && k.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')).filter_map(|(k, x)| Some((k.clone(), json!(hex(x)?)))).take(40).collect() };
    let s = cols(&t["s"]);
    if name.trim().is_empty() || !["bg", "text", "accent"].iter().all(|k| s.contains_key(*k)) {
        return None;
    }
    Some(json!({"id": id, "name": name.trim(), "s": s, "c": cols(&t["c"])}))
}

impl Service {
    pub fn new(store: Store, ac_path: PathBuf) -> Service {
        let mut sv = Service::empty(store, ac_path);
        sv.scan();
        sv
    }
    /// Sans lire les voitures : la fenetre s'ouvre tout de suite, `scan` suit en arriere-plan
    pub fn empty(store: Store, ac_path: PathBuf) -> Service {
        Service { store, ac_path, cars: vec![], cache: None, infos: HashMap::new(), game: None }
    }
    pub fn scan(&mut self) {
        self.cars = if is_ac(&self.ac_path) { scan_cars(&self.ac_path) } else { vec![] };
        self.cache = None;
        self.infos = crate::util::par_map(&self.cars, |c| (c.id.clone(), read_info(&c.path, &c.id))).into_iter().collect();
        self.game = crate::sound::game_cars(&self.ac_path);
        self.upgrade_smoke();
    }
    /// Les blocs de fumee ecrits avant la 2.11.3 s'eteignaient a 140 km/h : on les reecrit. Rien d'autre n'est touche.
    fn upgrade_smoke(&mut self) {
        for i in 0..self.cars.len() {
            // la copie n'existe que pour les voitures ou la fumee a deja ete reglee
            if self.cars[i].unreadable || !self.store.backups.join(&self.cars[i].id).join("ext_config.ini.orig").exists() {
                continue;
            }
            let ext = fs::read(self.cars[i].path.join("extension").join("ext_config.ini")).map(|b| latin1_decode(&b)).unwrap_or_default();
            let Some(o) = smoke_block(&ext).filter(|_| !ext.contains("cote=")) else { continue };
            let id = self.cars[i].id.clone();
            let _ = self.api_smoke(&json!({"id": id, "on": true, "intensity": o.k, "tone": o.tone, "long": o.long, "side": o.side}));
        }
    }
    fn idx(&self, cid: &str) -> Result<usize, ApiError> {
        self.cars.iter().position(|c| c.id == cid).ok_or_else(|| ApiError("Voiture inconnue (actualise la liste).".into()))
    }
    fn info(&mut self, i: usize) -> Info {
        let id = self.cars[i].id.clone();
        if let Some(x) = self.infos.get(&id) {
            return x.clone();
        }
        let info = read_info(&self.cars[i].path, &id);
        self.infos.insert(id, info.clone());
        info
    }
    fn base(&mut self, i: usize) -> Result<Files, ApiError> {
        let key = (self.cars[i].id.clone(), self.cars[i].marked());
        if let Some((k, f)) = &self.cache {
            if *k == key {
                return Ok(f.clone());
            }
        }
        let f = self.cars[i].base_files(&self.store).map_err(ApiError)?;
        self.cache = Some((key, f.clone()));
        Ok(f)
    }
    pub fn invalidate(&mut self) {
        self.cache = None;
    }

    pub fn prefs(&self) -> Value {
        Service::prefs_of(&self.store)
    }
    pub fn prefs_of(store: &Store) -> Value {
        let cfg = store.load_config();
        let raw = cfg.get("prefs").and_then(|v| v.as_object()).cloned().unwrap_or_default();
        let mut out = Map::new();
        let one_of = |k: &str, opts: &[&str], out: &mut Map<String, Value>| {
            if let Some(Value::String(v)) = raw.get(k) {
                if opts.contains(&v.as_str()) {
                    out.insert(k.into(), Value::String(v.clone()));
                }
            }
        };
        // « auto », un theme de l'app, ou « u:xxxx » pour un theme a soi. Inconnu : l'interface reprend celui d'origine
        for k in ["theme", "tdark", "tlight"] {
            if let Some(Value::String(v)) = raw.get(k) {
                let id = v.strip_prefix("u:").unwrap_or(v);
                if (1..=12).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) {
                    out.insert(k.into(), Value::String(v.clone()));
                }
            }
        }
        if let Some(Value::Array(l)) = raw.get("themes") {
            out.insert("themes".into(), Value::Array(l.iter().filter_map(theme_ok).take(30).collect()));
        }
        one_of("tab", &["guided", "tune"], &mut out);
        one_of("level", &["leger", "normal", "fort"], &mut out);
        one_of("carSize", &["l", "s", "off"], &mut out);
        one_of("sort", &["name", "brand", "mod", "fav"], &mut out);
        if let Some(Value::Number(z)) = raw.get("zoom") {
            if let Some(z) = z.as_f64() {
                if (80.0..=130.0).contains(&z) {
                    out.insert("zoom".into(), json!(z as i64));
                }
            }
        }
        if let Some(Value::String(v)) = raw.get("seenVersion") {
            if !v.is_empty() && v.len() <= 20 && v.chars().all(|c| c.is_ascii_digit() || c == '.') {
                out.insert("seenVersion".into(), Value::String(v.clone()));
            }
        }
        for k in ["confirmApply", "autoUpdate", "v2", "intro", "v3", "xmas", "sideOff", "presetsOthersOpen", "notifs", "hello"] {
            if let Some(Value::Bool(b)) = raw.get(k) {
                out.insert(k.into(), Value::Bool(*b));
            }
        }
        if let Some(Value::String(m)) = raw.get("recvMode") {
            if ["ask", "install", "folder"].contains(&m.as_str()) {
                out.insert("recvMode".into(), Value::String(m.clone()));
            }
        }
        if let Some(Value::String(d)) = raw.get("annSeen") {
            let d: String = d.chars().filter(|c| c.is_ascii_digit()).take(20).collect();
            out.insert("annSeen".into(), Value::String(d));
        }
        if let Some(Value::String(d)) = raw.get("srvHost") {
            let d: String = d.trim().chars().filter(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(*c)).take(100).collect();
            out.insert("srvHost".into(), Value::String(d));
        }
        if let Some(Value::String(d)) = raw.get("recvFolder") {
            let d: String = d.chars().filter(|c| (*c as u32) >= 0x20).collect();
            out.insert("recvFolder".into(), Value::String(cut(py_strip(&d), 400)));
        }
        if let Some(Value::String(d)) = raw.get("serverDir") {
            let d: String = d.chars().filter(|c| (*c as u32) >= 0x20).collect();
            out.insert("serverDir".into(), Value::String(cut(py_strip(&d), 400)));
        }
        if let Some(Value::Array(f)) = raw.get("favs") {
            let v: Vec<Value> = f.iter().filter(|x| matches!(x, Value::String(s) if !s.is_empty() && s.chars().count() <= 200)).take(5000).cloned().collect();
            out.insert("favs".into(), Value::Array(v));
        }
        if let Some(Value::String(v)) = raw.get("skipUpdate") {
            if !v.is_empty() && v.len() <= 20 && v.chars().all(|c| c.is_ascii_digit() || c == '.') {
                out.insert("skipUpdate".into(), Value::String(v.clone()));
            }
        }
        if let Some(Value::String(v)) = raw.get("updTry") {
            if !v.is_empty() && v.len() <= 20 && v.chars().all(|c| c.is_ascii_digit() || c == '.') {
                out.insert("updTry".into(), Value::String(v.clone()));
            }
        }
        if let Some(Value::String(v)) = raw.get("lastCar") {
            if !v.is_empty() && v.len() <= 300 {
                out.insert("lastCar".into(), Value::String(v.clone()));
            }
        }
        for key in ["lastPreset", "skin"] {
            let Some(Value::Object(m)) = raw.get(key) else { continue };
            let m: Map<String, Value> = m.iter().filter(|(k, v)| k.len() <= 300 && v.as_str().map_or(false, |s| !s.is_empty() && s.len() <= 300)).take(5000).map(|(k, v)| (k.clone(), v.clone())).collect();
            out.insert(key.into(), Value::Object(m));
        }
        // derniers mods vus par groupe, et groupes qui voient mon serveur de jeu
        if let Some(Value::Object(m)) = raw.get("driveSeen") {
            let m: Map<String, Value> = m.iter().filter(|(k, v)| k.len() <= 20 && k.chars().all(|c| c.is_ascii_digit()) && v.is_i64()).take(500).map(|(k, v)| (k.clone(), v.clone())).collect();
            out.insert("driveSeen".into(), Value::Object(m));
        }
        // « J'ai deja la bonne version » : mod -> version du groupe et la mienne
        if let Some(Value::Object(m)) = raw.get("modOk") {
            let m: Map<String, Value> = m.iter().filter(|(k, v)| k.len() <= 130 && v.as_str().map_or(false, |x| x.len() <= 60)).take(500).map(|(k, v)| (k.clone(), v.clone())).collect();
            out.insert("modOk".into(), Value::Object(m));
        }
        // version du groupe et la mienne la derniere fois qu'elles etaient pareilles : dit laquelle des deux a change depuis
        if let Some(Value::Object(m)) = raw.get("modSync") {
            let m: Map<String, Value> = m.iter().filter(|(k, v)| k.len() <= 150 && v.as_str().map_or(false, |x| x.len() <= 60)).take(2000).map(|(k, v)| (k.clone(), v.clone())).collect();
            out.insert("modSync".into(), Value::Object(m));
        }
        if let Some(Value::Array(l)) = raw.get("liveShow") {
            out.insert("liveShow".into(), Value::Array(l.iter().filter(|x| x.is_i64()).take(50).cloned().collect()));
        }
        if let Some(Value::String(a)) = raw.get("accent") {
            if a.len() == 7 && a.starts_with('#') && a[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                out.insert("accent".into(), Value::String(a.to_lowercase()));
            }
        }
        Value::Object(out)
    }

    pub fn api_prefs(&mut self, b: &Value) -> AR {
        let mut cfg = self.store.load_config();
        let mut p = Map::new();
        for k in ["theme", "tdark", "tlight", "themes", "tab", "level", "zoom", "confirmApply", "accent", "sort", "favs", "serverDir", "skipUpdate", "autoUpdate", "v2", "intro", "seenVersion", "v3", "xmas", "sideOff", "presetsOthersOpen", "recvMode", "recvFolder", "notifs", "srvHost", "annSeen", "lastPreset", "skin", "lastCar", "updTry", "carSize", "hello", "driveSeen", "liveShow", "modOk", "modSync"] {
            if let Some(v) = b.get(k) {
                p.insert(k.into(), v.clone());
            }
        }
        cfg.insert("prefs".into(), Value::Object(p));
        self.store.save_config(&cfg).map_err(|e| ApiError(e.to_string()))?;
        Ok(json!({"prefs": self.prefs()}))
    }

    /// Etat utile pour comprendre un bug : jeu, CSP, voiture ouverte et ses reglages. Aucun compte, aucun ami.
    pub fn report_state(&mut self, h: &Value) -> String {
        let csp = fs::read(self.ac_path.join("extension").join("config").join("data_manifest.ini")).map(|b| latin1_decode(&b)).unwrap_or_default();
        let csp = csp.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == "SHADERS_PATCH").map(|(_, v)| v.trim().to_string()).unwrap_or_else(|| "non trouvé".into());
        let mut t = format!("Dossier du jeu : {}\nCustom Shaders Patch : {csp}\nVoitures : {}\n", self.ac_path.display(), self.cars.len());
        let Ok(i) = self.idx(&s(h, "car")) else { return t };
        t += &format!("Voiture : {} ({})\nÉtat : {}\n", self.info(i).name, self.cars[i].id, self.cars[i].status());
        let ext = fs::read(self.cars[i].path.join("extension").join("ext_config.ini")).map(|b| latin1_decode(&b)).unwrap_or_default();
        if let Some(l) = ext.lines().find(|l| l.starts_with(SMOKE_START)) {
            t += &format!("Fumée :{}\n", &l[SMOKE_START.len()..]);
        }
        let so = crate::sound::info(&self.store.root, &self.ac_path, &self.cars[i].path);
        t += &format!("Son : {} · cockpit : {} · volumes : {}\n", if so["custom"].is_null() { "origine".into() } else { so["custom"].to_string() }, so["cabin"], json!(volumes(&ext)));
        if let Some(e) = h.get("edits").and_then(|e| sanitize_edits(e).ok()) {
            if let Ok(l) = self.base(i).and_then(|b| Ok(describe_changes(&b, &e)?)) {
                t += &format!("Réglages modifiés : {}\n", l.len());
                for c in l.iter().take(200) {
                    t += &format!("  {} : {} > {}\n", c.label, cut(&c.before, 40), cut(&c.after, 40));
                }
            }
        }
        t
    }

    /// Ce que l'app a change hors du data : son, volumes, fumee
    fn extras(&self, i: usize) -> Vec<&'static str> {
        let id = &self.cars[i].id;
        let mut o = vec![];
        if crate::sound::changed(&self.store.root, id) {
            o.push("son");
        }
        // sans copie de l'original, l'app n'a jamais ecrit dans ce fichier : pas la peine de le lire
        if self.store.backups.join(id).join("ext_config.ini.orig").is_file() {
            let t = self.ext_text(i);
            if t.contains(SOUND_START) {
                o.push("volumes");
            }
            if t.contains(SMOKE_START) {
                o.push("fumée");
            }
        }
        o
    }
    /// Voitures qu'on peut mettre dans un drive : (dossier, nom, data.acd d'origine, chemin, fiche). Ni celles du jeu, ni les protegees.
    pub fn drive_cars(&mut self) -> Vec<(String, String, PathBuf, PathBuf, Value)> {
        let mut o = vec![];
        for i in 0..self.cars.len() {
            let inf = self.info(i);
            let c = &self.cars[i];
            if c.unreadable || self.is_kunos(&c.id, &inf.author) {
                continue;
            }
            o.push((c.id.clone(), inf.name, c.acd_path(), c.path.clone(), json!({"brand": inf.brand, "year": inf.year, "author": inf.author})));
        }
        o
    }
    /// Voiture du jeu (Kunos) ou mod ? Un mod qui se fait passer pour une « ks_ » n'est pas dans la liste du jeu.
    pub fn is_kunos(&self, id: &str, author: &str) -> bool {
        let id = id.to_lowercase();
        let author = author.to_lowercase();
        (author.is_empty() || author.contains("kunos")) && self.game.as_ref().map_or(id.starts_with("ks_"), |g| g.contains(&id))
    }
    fn car_row(&mut self, i: usize) -> Value {
        let inf = self.info(i);
        self.row_of(i, &inf)
    }
    fn row_of(&self, i: usize, inf: &Info) -> Value {
        let kunos = self.is_kunos(&self.cars[i].id, &inf.author);
        let c = &self.cars[i];
        json!({"id": c.id, "name": inf.name, "brand": inf.brand, "kunos": kunos, "status": c.status(), "extra": self.extras(i), "nosnd": crate::sound::none_of_its_own(&self.store.root, &c.path),
               "reason": if c.unreadable { c.unreadable_reason.clone() } else { String::new() },
               "badge": c.path.join("ui").join("badge.png").is_file()})
    }
    fn rows(&mut self) -> Value {
        let l: Vec<(usize, Info)> = (0..self.cars.len()).map(|i| (i, self.info(i))).collect();
        let me = &*self;
        Value::Array(crate::util::par_map(&l, |(i, inf)| me.row_of(*i, inf)))
    }

    /// (dossier, nom affiche, data.acd) de chaque voiture lisible, pour la collection des amis.
    pub fn collection_list(&mut self) -> Vec<(String, String, PathBuf, PathBuf)> {
        let mut out = vec![];
        for i in 0..self.cars.len() {
            // une voiture protegee ne se regle pas, mais le serveur la compare quand meme
            let n = self.info(i).name;
            // empreinte du data.acd D'ORIGINE (les reglages appliques ne changent pas la « version »)
            out.push((self.cars[i].id.clone(), n, self.cars[i].acd_path(), self.cars[i].live()));
        }
        out
    }

    pub fn api_init(&mut self, _b: &Value) -> AR {
        let found = !self.ac_path.as_os_str().is_empty() && is_ac(&self.ac_path);
        let rows = self.rows();
        self.keep_list(&rows);
        Ok(json!({
            "ac_path": self.ac_path.to_string_lossy(),
            "found": found,
            "detected": find_ac_paths(),
            "cars": rows,
            "presets": self.presets_detail(),
            "guided": guided_list(),
            "levels": ["leger", "normal", "fort"],
            "online": is_online(&self.store), "stash": stash(&self.store).len(),
            "prefs": self.prefs(), "version": crate::VERSION,
            "update_repo": crate::update::repo(),
        }))
    }

    /// La liste affichee, gardee pour l'ouverture suivante : elle s'affiche avant meme d'avoir relu les voitures
    fn keep_list(&self, rows: &Value) {
        let t = json!({"ac_path": self.ac_path.to_string_lossy(), "cars": rows, "online": is_online(&self.store), "stash": stash(&self.store).len()}).to_string();
        let f = self.store.root.join(LIST);
        if fs::read(&f).map_or(true, |b| b != t.as_bytes()) {
            let tmp = f.with_extension("tmp");
            if fs::write(&tmp, t).is_ok() {
                let _ = fs::rename(&tmp, &f);
            }
        }
    }
    pub fn kept_list(store: &Store, ac: &Path) -> Value {
        let v: Value = fs::read(store.root.join(LIST)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let ok = v["ac_path"].as_str() == Some(&*ac.to_string_lossy()) && v["cars"].as_array().map_or(false, |a| !a.is_empty() && a.iter().all(|c| c["id"].is_string() && c["name"].is_string() && c["brand"].is_string()));
        if ok { v } else { Value::Null }
    }

    pub fn api_set_path(&mut self, b: &Value) -> AR {
        let p = PathBuf::from(py_strip(&s(b, "path")).trim_matches('"'));
        if !is_ac(&p) {
            return err("Ce n'est pas le dossier du jeu : il doit contenir « content » puis « cars ». Dans Content Manager : Paramètres → Général, le chemin est affiché en haut.");
        }
        self.ac_path = p.clone();
        let mut cfg = self.store.load_config();
        cfg.insert("ac_path".into(), Value::String(p.to_string_lossy().into()));
        let _ = self.store.save_config(&cfg);
        self.scan();
        self.api_init(&Value::Null)
    }

    pub fn api_rescan(&mut self, _b: &Value) -> AR {
        self.scan();
        self.api_init(&Value::Null)
    }

    fn curve(&self, base: &Files, files: &Files) -> Value {
        let Some(pf) = power_file(base) else { return Value::Null };
        let raw = parse_lut(&latin1_decode(&base[&pf]));
        let rc = files.get(&pf).map(|f| parse_lut(&latin1_decode(f))).unwrap_or_else(|| raw.clone());
        let (tb, tc) = (turbos(base), turbos(files));
        json!({"file": pf, "raw": raw.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(), "turbos": turbos_json(&tc),
               "has_turbo": !tb.is_empty() || !tc.is_empty(), "orig_turbo": tb.iter().any(|t| t.max > 0.0), "orig_turbos": turbos_json(&tb),
               "base": raw.iter().map(|(r, t)| json!([r, t * turbo_factor(&tb, *r)])).collect::<Vec<_>>(),
               "cur": rc.iter().map(|(r, t)| json!([r, t * turbo_factor(&tc, *r)])).collect::<Vec<_>>()})
    }

    fn saved_edits(&self, i: usize) -> (Option<Value>, bool) {
        let c = &self.cars[i];
        let mut saved = if c.marked() { self.store.load_applied(&c.id) } else { None };
        let mut paused = false;
        let empty = |v: &Option<Value>| match v {
            None => true,
            Some(Value::Object(m)) => m.is_empty(),
            Some(Value::Null) => true,
            _ => false,
        };
        if empty(&saved) && is_online(&self.store) {
            if let Some(v @ Value::Object(_)) = stash(&self.store).get(&c.id) {
                saved = Some(v.clone());
                paused = true;
            }
        }
        (if empty(&saved) { None } else { saved }, paused)
    }

    pub fn api_open(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let inf = self.info(i);
        let c = &self.cars[i];
        let mut head = json!({"id": c.id, "name": inf.name, "brand": inf.brand, "cls": inf.cls, "year": inf.year,
            "status": c.status(), "damaged": c.damaged(), "code": server_code(c), "preview": preview_in(&c.path).is_some(), "tied": !c.unreadable && c.tied(), "broken": self.broken().contains(&c.id)});
        if c.unreadable {
            head["unreadable"] = json!(true);
            head["reason"] = json!(c.unreadable_reason);
            return Ok(head);
        }
        let base = self.base(i)?;
        let (saved, paused) = self.saved_edits(i);
        let edits = saved.and_then(|v| sanitize_edits(&v).ok()).unwrap_or_default();
        let (files, _) = build_files(&base, &edits)?;
        let groups: Vec<Value> = quick_schema(&base)
            .into_iter()
            .map(|g| {
                let lv = match g.name.as_str() {
                    "Antipatinage" => crate::core::levels(&base, true),
                    "ABS" => crate::core::levels(&base, false),
                    _ => None,
                }.map(|l| json!({"sec": l.sec, "file": l.file, "used": l.used, "base": l.rows, "one": get_value(&base, "electronics.ini", &l.sec, "SLIP_RATIO_LIMIT")}));
                json!({"levels": lv, "name": g.name, "zone": g.zone, "help": g.help, "fields": g.fields.iter().filter(|(f, v)| f.unit == "bool" || num(v).is_some()).map(|(f, v)| { // valeur vide ou illisible dans le mod : on n'y touche pas
                    let cur = get_value(&files, &f.file, &f.sec, &f.key).filter(|x| !x.is_empty()).unwrap_or_else(|| v.clone());
                    let lim = crate::limits::field_limits(&base, &f.file, &f.sec, &f.key);
                    let mut j = json!({"label": f.label, "file": f.file, "sec": f.sec, "key": f.key, "unit": f.unit, "help": f.help, "base": v, "value": cur});
                    if let Some(l) = lim {
                        j["lim"] = json!([l.min, l.lo, l.hi, l.max]);
                        let k = crate::limits::effect_key(&f.sec, &f.key);
                        let neg = k == "STEER_RATIO" && l.max < 0.0; // certains mods l'ecrivent en negatif
                        j["low"] = json!(crate::limits::effect(k, neg));
                        j["high"] = json!(crate::limits::effect(k, !neg));
                    }
                    let tw = tyre_twins(&base, f);
                    if !tw.is_empty() {
                        j["twins"] = json!(tw);
                    }
                    j
                }).collect::<Vec<_>>()})
            })
            .collect();
        let c = &self.cars[i];
        let mut source = if c.has_acd() { "data.acd" } else { "dossier data/" }.to_string();
        if c.marked() && self.store.car_state(&c.id).get("had_data_dir").map(|v| v.as_bool().unwrap_or(true)).unwrap_or(false) {
            source = "copie de sécurité du dossier data/ d'origine".into();
        }
        let mut names: Vec<&String> = base.keys().collect();
        names.sort_by_key(|n| n.to_lowercase());
        let o = head.as_object_mut().unwrap();
        o.insert("unreadable".into(), json!(false));
        o.insert("fp".into(), json!(crate::core::fingerprint(&base)));
        o.insert("source".into(), json!(source));
        o.insert("groups".into(), Value::Array(groups));
        o.insert("edits".into(), edits.to_json());
        o.insert("paused".into(), json!(paused));
        o.insert("files".into(), json!(names));
        o.insert("curve".into(), self.curve(&base, &files));
        o.insert("turbo".into(), json!(get_value(&base, "engine.ini", "TURBO_0", "MAX_BOOST").is_some()));
        // chauffe des pneus en glisse, pour chaque gomme
        let heat: Vec<Value> = resolve(&base, "tyres.ini").map(|tf| ["THERMAL_FRONT", "THERMAL_REAR"].iter().flat_map(|k| compounds(&base, k, "FRICTION_K")).filter(|(_, v)| num(v).map_or(false, |x| x > 0.0)).map(|(s, v)| json!({"file": tf, "sec": s, "base": v})).collect()).unwrap_or_default();
        o.insert("heat".into(), json!(heat));
        // pour le choix de la gomme
        let gv = |f: &str, sc: &str, k: &str| get_value(&base, f, sc, k).and_then(|v| num(&v)).unwrap_or(0.0);
        o.insert("no3d".into(), json!(self.studio_paths(&s(b, "id")).map_or(true, |(_, p)| crate::kn5::locked(&p))));
        o.insert("guided".into(), guided_ranges(&base));
        // moteur derriere : peu de poids devant et des roues arriere motrices
        let cg = gv("suspensions.ini", "BASIC", "CG_LOCATION");
        let fwd = get_value(&base, "drivetrain.ini", "TRACTION", "TYPE").map_or(false, |t| t.trim().to_uppercase().starts_with("FWD"));
        o.insert("rear_engine".into(), json!(cg > 0.0 && cg < 0.465 && !fwd));
        let comp: Vec<Value> = std::iter::once(String::new()).chain((1..=9).map(|n| format!("_{n}"))).filter_map(|sx| get_value(&base, "tyres.ini", &format!("FRONT{sx}"), "RADIUS").map(|_|
            json!({"name": get_value(&base, "tyres.ini", &format!("FRONT{sx}"), "NAME").unwrap_or_default().trim(), "short": get_value(&base, "tyres.ini", &format!("FRONT{sx}"), "SHORT_NAME").unwrap_or_default().trim(),
                "fr": gv("tyres.ini", &format!("FRONT{sx}"), "RADIUS"), "rr": gv("tyres.ini", &format!("REAR{sx}"), "RADIUS"), "fw": gv("tyres.ini", &format!("FRONT{sx}"), "WIDTH"), "rw": gv("tyres.ini", &format!("REAR{sx}"), "WIDTH"),
                "grip": gv("tyres.ini", &format!("REAR{sx}"), grip_key(&base, &format!("REAR{sx}"), true))}))).collect();
        o.insert("compounds".into(), json!({"file": resolve(&base, "tyres.ini"), "list": comp, "index": get_value(&base, "tyres.ini", "COMPOUND_DEFAULT", "INDEX")}));
        o.insert("traction".into(), json!(get_value(&base, "drivetrain.ini", "TRACTION", "TYPE").unwrap_or_default()));
        Ok(head)
    }

    fn edits_arg(b: &Value, k: &str) -> Result<Edits, ApiError> {
        Ok(sanitize_edits(b.get(k).unwrap_or(&Value::Null))?)
    }

    pub fn api_curve(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let base = self.base(i)?;
        let e = Service::edits_arg(b, "edits")?;
        let (files, skipped) = build_files(&base, &e)?;
        Ok(json!({"curve": self.curve(&base, &files), "skipped": skipped}))
    }

    pub fn api_file(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let base = self.base(i)?;
        let name = s(b, "name");
        if !base.contains_key(&name) {
            return err("Fichier inconnu.");
        }
        let (files, _) = build_files(&base, &Service::edits_arg(b, "edits")?)?;
        let low = name.to_lowercase();
        if low.ends_with(".ini") {
            let mut bm: HashMap<(String, String), String> = HashMap::new();
            for r in parse_ini(&latin1_decode(&base[&name])) {
                bm.entry((r.section.to_uppercase(), r.key.to_uppercase())).or_insert(r.value);
            }
            let rows: Vec<Value> = parse_ini(&latin1_decode(&files[&name]))
                .into_iter()
                .take(6000)
                .map(|r| {
                    let bv = bm.get(&(r.section.to_uppercase(), r.key.to_uppercase())).cloned();
                    json!({"sec": r.section, "key": r.key, "value": r.value, "base": bv})
                })
                .collect();
            return Ok(json!({"kind": "ini", "name": name, "rows": rows}));
        }
        let f = &files[&name];
        let textual = [".lut", ".rto", ".txt", ".csv"].iter().any(|e| low.ends_with(e)) || (f.len() < 200_000 && !f[..f.len().min(2000)].contains(&0));
        if textual {
            return Ok(json!({"kind": "text", "name": name, "text": latin1_decode(f), "base": latin1_decode(&base[&name])}));
        }
        Ok(json!({"kind": "binary", "name": name, "size": f.len()}))
    }

    fn need_writable(&self, i: usize) -> Result<(), ApiError> {
        if self.cars[i].unreadable {
            return err("Cette voiture est illisible : impossible de la modifier.");
        }
        Ok(())
    }
    /// Voitures que le joueur a vues cassees en jeu apres un reglage
    fn broken(&self) -> Vec<String> {
        self.store.load_config().get("broken").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect()
    }
    pub fn api_car_broken(&mut self, b: &Value) -> AR {
        let id = self.cars[self.idx(&s(b, "id"))?].id.clone();
        let on = b.get("on").map(truthy_v).unwrap_or(false);
        let mut l = self.broken();
        l.retain(|x| *x != id);
        if on {
            l.push(id);
        }
        let mut cfg = self.store.load_config();
        cfg.insert("broken".into(), json!(l));
        self.store.save_config(&cfg).map_err(|e| ApiError(e.to_string()))?;
        Ok(json!({"broken": on}))
    }
    fn need_tunes_on(&self) -> Result<(), ApiError> {
        if is_online(&self.store) {
            return err("Tes tunes sont désactivés : réactive-les (bouton en haut) avant de modifier une voiture.");
        }
        Ok(())
    }

    pub fn api_apply(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        self.need_tunes_on()?;
        let e = Service::edits_arg(b, "edits")?;
        if e.is_empty() {
            return err("Aucune modification à appliquer.");
        }
        let skipped = apply_car(&mut self.cars[i], &e, &self.store).map_err(|m| ApiError(format!("Écriture impossible : {m}")))?;
        self.invalidate();
        let live = self.cars[i].live();
        let md5 = if live.is_file() { file_md5(&live) } else { String::new() };
        // le preset a creer ou a mettre a jour est choisi dans la fenetre : ici, on note juste que ces reglages ont ete vus
        self.auto_seen(i, &e);
        let row = self.car_row(i);
        let presets = self.presets_detail();
        let c = &self.cars[i];
        Ok(json!({"presets": presets, "skipped": skipped, "status": c.status(), "row": row, "sync": c.sync_note, "md5": md5, "code": code_of_md5(&md5)}))
    }

    pub fn api_reset(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        if b.get("all").map(truthy_v).unwrap_or(false) {
            self.clean_car(i).map_err(ApiError)?;
            if !self.cars[i].marked() {
                let row = self.car_row(i);
                return Ok(json!({"row": row, "sync": "", "status": self.cars[i].status()}));
            }
        }
        let res = reset_car(&mut self.cars[i], &self.store).map_err(|m| ApiError(format!("Suppression impossible : {m}")))?;
        self.invalidate();
        let row = self.car_row(i);
        let c = &self.cars[i];
        Ok(json!({"result": res, "status": c.status(), "row": row, "sync": c.sync_note, "code": server_code(c)}))
    }

    /// Refait le data.acd manquant a partir du dossier data, comme « Pack data » de Content Manager
    pub fn api_pack_data(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        self.need_tunes_on()?;
        let done = crate::car::pack_data(&mut self.cars[i], &self.store).map_err(|m| ApiError(if m.contains("dossier") { m } else { format!("Écriture impossible (ferme le jeu et Content Manager) : {m}") }))?;
        self.invalidate();
        let row = self.car_row(i);
        Ok(json!({"done": done, "row": row, "sync": self.cars[i].sync_note}))
    }

    /// Mes voitures pour l'outil « Checksum failed »
    pub fn checksum_cars(&mut self) -> Vec<crate::checksum::Mine> {
        (0..self.cars.len()).map(|i| { let name = self.info(i).name; let c = &self.cars[i]; crate::checksum::Mine { id: c.id.clone(), name, orig: c.acd_path(), marked: c.marked() } }).collect()
    }
    pub fn api_server_status(&mut self, _b: &Value) -> AR {
        let cd = server_cars_dir(&self.store);
        let mut rows = vec![];
        for i in 0..self.cars.len() {
            let c = &self.cars[i];
            if !(c.marked() && c.server_mode()) {
                continue;
            }
            let mine = file_md5(&c.live());
            let (mut theirs, mut state) = (String::new(), "inconnu");
            if let Some(cd) = &cd {
                let f = cd.join(&c.id).join("data.acd");
                if !cd.join(&c.id).is_dir() {
                    state = "absent";
                } else if !f.is_file() {
                    state = "sans data.acd";
                } else {
                    theirs = file_md5(&f);
                    state = if theirs == mine { "identique" } else { "différent" };
                }
            }
            let id = c.id.clone();
            let name = self.info(i).name;
            rows.push(json!({"id": id, "name": name, "mine": cut(&mine, 8), "server": cut(&theirs, 8), "state": state}));
        }
        Ok(json!({"dir": cd.as_ref().map(|d| d.to_string_lossy().to_string()).unwrap_or_default(), "rows": rows, "configured": cd.is_some()}))
    }

    pub fn api_server_pack(&mut self, _b: &Value) -> AR {
        let home = home_dir();
        let mut base = home.join("Desktop");
        for env in ["OneDrive", "OneDriveConsumer"] {
            if let Some(od) = std::env::var_os(env) {
                let d = PathBuf::from(od).join("Desktop");
                if d.is_dir() && !base.is_dir() {
                    base = d;
                }
            }
        }
        if !base.is_dir() {
            base = home;
        }
        let out_dir = base.join("AC Car Tuner - fichiers serveur");
        let mut done = vec![];
        for c in &self.cars {
            if c.marked() && c.server_mode() && c.live().is_file() {
                let d = out_dir.join(&c.id);
                fs::create_dir_all(&d).map_err(|e| ApiError(e.to_string()))?;
                fs::copy(c.live(), d.join("data.acd")).map_err(|e| ApiError(e.to_string()))?;
                done.push(c.id.clone());
            }
        }
        if done.is_empty() {
            return err("Aucune voiture tunée. Applique d'abord des réglages à une voiture (avec tes tunes activés).");
        }
        crate::platform::open_folder(&out_dir);
        Ok(json!({"folder": out_dir.to_string_lossy(), "cars": done}))
    }

    pub fn api_online(&mut self, _b: &Value) -> AR {
        let (done, errors) = go_online(&mut self.cars, &self.store);
        self.invalidate();
        Ok(json!({"done": done, "errors": errors, "cars": self.rows(), "online": is_online(&self.store), "stash": stash(&self.store).len()}))
    }
    /// Sons, volumes et fumee : tout ce que l'app a mis hors du data revient d'origine
    pub fn clean_extras(&mut self) -> Vec<String> {
        (0..self.cars.len()).filter_map(|i| self.clean_car(i).err().map(|e| format!("{} : {e}", self.cars[i].id))).collect()
    }
    fn clean_car(&self, i: usize) -> Result<(), String> {
        crate::sound::restore(&self.store.root, &self.cars[i].path)?;
        let t = self.ext_text(i);
        if strip_our_blocks(&t) != t {
            self.write_ext(i, strip_our_blocks, |_| String::new()).map_err(|e| e.0)?;
        }
        Ok(())
    }
    pub fn api_forget(&mut self, _b: &Value) -> AR {
        let (done, mut errors) = forget_all(&mut self.cars, &self.store);
        errors.extend(self.clean_extras());
        self.invalidate();
        Ok(json!({"done": done, "errors": errors, "cars": self.rows(), "online": false, "stash": 0}))
    }
    pub fn api_solo(&mut self, _b: &Value) -> AR {
        let (done, errors, missing) = go_solo(&mut self.cars, &self.store);
        self.invalidate();
        Ok(json!({"done": done, "errors": errors, "missing": missing, "cars": self.rows(), "online": is_online(&self.store), "stash": stash(&self.store).len()}))
    }

    pub fn api_guided(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        let base = self.base(i)?;
        let lvl = match b.get("mult") {
            Some(v @ Value::Number(_)) => v.clone(),
            _ => Value::String(b.get("level").map(py_str).unwrap_or_else(|| "normal".into())),
        };
        let cur = match b.get("edits") {
            Some(v) if truthy_v(v) => sanitize_edits(v).map_err(ApiError)?,
            _ => Edits::default(),
        };
        let r = apply_guided(&base, &cur, &s(b, "preset"), &lvl).map_err(ApiError)?;
        let w = warnings(&base, &r.edits)?;
        Ok(json!({"edits": r.edits.to_json(), "changes": r.changes, "skipped": r.skipped, "limited": r.limited, "warnings": w}))
    }

    pub fn api_drive(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        let base = self.base(i)?;
        let cur = match b.get("edits") {
            Some(v) if truthy_v(v) => sanitize_edits(v).map_err(ApiError)?,
            _ => Edits::default(),
        };
        let front = b.get("front").map(|v| py_float(v).unwrap_or(0.4)).unwrap_or(0.4);
        let r = drive_swap(&base, &cur, &s(b, "target"), front).map_err(ApiError)?;
        let w = warnings(&base, &r.edits)?;
        Ok(json!({"edits": r.edits.to_json(), "changes": r.changes, "skipped": r.skipped, "warnings": w}))
    }

    pub fn api_turbo(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        let base = self.base(i)?;
        let cur = match b.get("edits") {
            Some(v) if truthy_v(v) => sanitize_edits(v).map_err(ApiError)?,
            _ => Edits::default(),
        };
        let f = |k: &str, d: f64| b.get(k).map(|v| py_float(v).unwrap_or(d)).unwrap_or(d);
        let r = turbo_edit(&base, &cur, &s(b, "mode"), f("boost", 0.8), f("ref_rpm", 0.0)).map_err(ApiError)?;
        let w = warnings(&base, &r.edits)?;
        Ok(json!({"edits": r.edits.to_json(), "changes": r.changes, "skipped": r.skipped, "warnings": w}))
    }

    /// Experimental : style de rupteur et fumee diesel.
    /// Menu de reglages du jeu (setup.ini) : plages actuelles et plages adaptees a la voiture
    pub fn api_menu_fit(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let base = self.base(i)?;
        let e = sanitize_edits(&b["edits"])?;
        let (files, _) = build_files(&base, &e)?;
        // « auto » : en appliquant, le menu du jeu s'elargit juste assez pour tes valeurs (et revient quand ce n'est plus utile)
        if b.get("auto").map_or(false, truthy_v) {
            let mut e2 = e.clone();
            let n = crate::limits::fit_out(&base, &files, &mut e2).len();
            return Ok(json!({"n": n, "edits": e2.to_json()}));
        }
        Ok(json!({"rows": crate::limits::menu(&base, &files)}))
    }
    pub fn api_fx_info(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let base = self.base(i)?;
        let eng = resolve(&base, "engine.ini");
        let hz = eng.as_ref().and_then(|f| get_value(&base, f, "ENGINE_DATA", "LIMITER_HZ")).and_then(|v| num(&v));
        let path = self.cars[i].path.clone();
        let ext = fs::read(path.join("extension").join("ext_config.ini")).map(|b| latin1_decode(&b)).unwrap_or_default();
        let ui = fs::read(path.join("ui").join("ui_car.json")).map(|b| String::from_utf8_lossy(&b).to_lowercase()).unwrap_or_default();
        let re = regex::Regex::new(r"(?i)\b(diesel|tdi|tdci|hdi|bluehdi|dci|cdi|crdi|jtd|jtdm|multijet|d-4d|d4d|sdi|tdv6|tdv8|duramax|cummins|powerstroke)\b").unwrap();
        let mine = smoke_block(&ext);
        let diesel = re.is_match(&ui) || re.is_match(&self.cars[i].id.replace('_', " ")) || regex::Regex::new(r"(?im)^\s*DIESEL_ENGINE\s*=\s*1").unwrap().is_match(&ext);
        Ok(json!({"limiter_hz": hz, "diesel": diesel, "exhausts": exhausts(&base).len(), "smoke": mine.map(|x| json!({"intensity": x.k, "tone": x.tone, "long": x.long, "side": x.side})), "ext_exists": !ext.is_empty(),
                  "engine": eng, "gears": gear_count(&base), "turbo_ctrl": has_turbo_ctrl(&base)}))
    }

    /// Fumee noire diesel (visuel CSP) : un bloc a nous dans extension/ext_config.ini, rien d'autre n'est touche.
    pub fn api_smoke(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        let base = self.base(i)?;
        let on = b.get("on").map(truthy_v).unwrap_or(false);
        let k = b.get("intensity").map(|v| py_float(v).unwrap_or(0.5)).unwrap_or(0.5).clamp(0.05, 1.0);
        let o = Smoke { k, tone: s(b, "tone"), long: b.get("long").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.5, 2.5), side: s(b, "side") }.clean();
        self.write_ext(i, strip_smoke_block, |nl| if on { smoke_text(&base, &o, nl) } else { String::new() })?;
        Ok(json!({"ok": true, "extra": self.extras(i)}))
    }
    /// Remplace un de nos blocs dans extension/ext_config.ini. Le texte du mod ressort identique.
    fn write_ext(&self, i: usize, strip: fn(&str) -> String, block: impl Fn(&str) -> String) -> AR {
        write_ext_at(&self.store.backups, &self.cars[i].path, strip, block)
    }

    // ---------- son ----------
    fn ext_text(&self, i: usize) -> String {
        fs::read(self.cars[i].path.join("extension").join("ext_config.ini")).map(|b| latin1_decode(&b)).unwrap_or_default()
    }
    /// Marche aussi sur les voitures protegees : le son n'est pas dans leurs fichiers chiffres
    pub fn api_sound(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let ext = self.ext_text(i);
        let mut o = crate::sound::info(&self.store.root, &self.ac_path, &self.cars[i].path);
        o["vol"] = json!(volumes(&ext));
        o["extra"] = json!(self.extras(i));
        o["csp"] = json!(self.ac_path.join("extension").join("config").is_dir());
        o["lib"] = crate::sound::library(&self.store.root);
        if !self.cars[i].unreadable {
            if let Ok(base) = self.base(i) {
                if let Some(f) = resolve(&base, "sounds.ini") {
                    let v: serde_json::Map<String, Value> = POPS.iter().filter_map(|(k, _)| Some((k.to_string(), json!(get_value(&base, &f, "BACKFIRE", k).and_then(|v| num(&v))?)))).collect();
                    o["pops"] = json!({"file": f, "base": v});
                }
                o["limiter"] = json!(get_value(&base, "engine.ini", "ENGINE_DATA", "LIMITER").and_then(|v| num(&v)));
            }
        }
        // regime du moteur d'ou vient le son : un son fait pour 9000 tr/min sonne mal sur un moteur qui coupe a 6500
        if let Some(j) = o["custom"]["car"].as_str().and_then(|c| self.idx(c).ok()).filter(|j| !self.cars[*j].unreadable) {
            if let Ok(base) = self.base(j) {
                o["from_limiter"] = json!(get_value(&base, "engine.ini", "ENGINE_DATA", "LIMITER").and_then(|v| num(&v)));
            }
        }
        Ok(o)
    }
    pub fn api_sound_set(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let (root, ac, car) = (self.store.root.clone(), self.ac_path.clone(), self.cars[i].path.clone());
        match s(b, "do").as_str() {
            "install" => crate::sound::install(&root, &ac, &car, &s(b, "key")),
            "car" => {
                let j = self.idx(&s(b, "from"))?;
                let n = self.info(j).name;
                crate::sound::install_from(&root, &ac, &car, &self.cars[j].path.clone(), &n)
            }
            "cabin" => crate::sound::set_cabin(&root, &ac, &car, &s(b, "mode")),
            "restore" => crate::sound::restore(&root, &car).and_then(|_| set_volumes(&self.store.backups, &car, &json!({})).map(|_| ()).map_err(|e| e.0)),
            "volume" => {
                return set_volumes(&self.store.backups, &car, &b["vol"]).and_then(|_| self.api_sound(b));
            }
            _ => Err("action inconnue".into()),
        }
        .map_err(ApiError)?;
        self.api_sound(b)
    }
    /// Voitures qui ont leur propre son
    pub fn api_sound_cars(&mut self, _b: &Value) -> AR {
        Ok(json!({"cars": self.cars.iter().filter(|c| crate::sound::live_bank(&c.path).is_some()).map(|c| c.id.clone()).collect::<Vec<_>>()}))
    }
    /// Page de recherche d'un son pour cette voiture, dans le navigateur
    pub fn api_sound_search(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let q = format!("site:overtake.gg/downloads Assetto Corsa sound mod {}", self.info(i).name);
        crate::platform::open_url(&format!("https://www.google.com/search?q={}", percent_encoding::utf8_percent_encode(&q, percent_encoding::NON_ALPHANUMERIC)));
        Ok(json!({}))
    }

    /// (dossier de la voiture, son .kn5 principal)
    pub fn studio_paths(&mut self, id: &str) -> Option<(PathBuf, PathBuf)> {
        let i = self.idx(id).ok()?;
        let dir = self.cars[i].path.clone();
        let lod = if self.cars[i].unreadable { None } else { self.base(i).ok().and_then(|b| get_value(&b, "lods.ini", "LOD_0", "FILE")) };
        let f = lod.and_then(|n| crate::kn5::find_ci(&dir, n.trim())).or_else(|| crate::kn5::find_ci(&dir, &format!("{}.kn5", self.cars[i].id))).or_else(|| {
            // sinon le plus gros modele du dossier
            fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x.eq_ignore_ascii_case("kn5"))).max_by_key(|p| p.metadata().map(|m| m.len()).unwrap_or(0))
        });
        Some((dir.clone(), f.unwrap_or_else(|| dir.join("absent.kn5"))))
    }

    pub fn api_studio(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let dir = self.cars[i].path.clone();
        // peintures declarees par le mod pour Content Manager (json tolerant : virgules en trop)
        let shop = fs::read(dir.join("ui").join("cm_paintshop.json")).map(|t| {
            let t = regex::Regex::new(r",(\s*[}\]])").unwrap().replace_all(&String::from_utf8_lossy(&t), "$1").into_owned();
            serde_json::from_str::<Value>(&t).unwrap_or(Value::Null)
        }).unwrap_or(Value::Null);
        Ok(json!({"skins": crate::kn5::skins(&dir), "shop": shop}))
    }

    pub fn api_livery_delete(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        crate::kn5::delete(&self.cars[i].path, &s(b, "skin"))?;
        Ok(json!({"skins": crate::kn5::skins(&self.cars[i].path)}))
    }

    /// Acceleration estimee : d'origine et avec les reglages donnes (ou ceux deja appliques)
    pub fn api_perf(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        let base = self.base(i)?;
        let e = match b.get("edits") {
            Some(v) if v.is_object() => Service::edits_arg(b, "edits")?,
            _ => self.saved_edits(i).0.and_then(|v| sanitize_edits(&v).ok()).unwrap_or_default(),
        };
        let (files, _) = build_files(&base, &e)?;
        Ok(json!({"base": crate::sim::run(&base), "cur": crate::sim::run(&files)}))
    }

    pub fn api_diff(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        let e = Service::edits_arg(b, "edits")?;
        let base = self.base(i)?;
        let (files, _) = build_files(&base, &e)?;
        // « preset » : celui qui contient deja exactement ces reglages
        let same = if b.get("find").map_or(false, truthy_v) { self.car_presets(i, &e).into_iter().filter(|x| x.1).map(|x| x.0).collect() } else { vec![] };
        Ok(json!({"changes": changes_json(&describe_changes(&base, &e)?), "warnings": warnings(&base, &e)?, "curve": self.curve(&base, &files), "same": same}))
    }

    pub fn presets_detail(&self) -> Value {
        let mut out = vec![];
        for n in self.store.list_presets() {
            match self.store.load_preset_data(&n) {
                Ok(d) => out.push(json!({"name": n, "created": d["created"], "source": d["source_car"], "count": d["ops"].as_array().map(|a| a.len()).unwrap_or(0),
                    "mode": d["mode"], "description": d["description"], "source_name": d["source_name"], "fp": d["fingerprint"], "same": preset_key(&d), "skey": preset_skey(&d), "back": self.store.has_back(&n), "auto": d["auto"].as_bool().unwrap_or(false), "result_md5": d["result_md5"],
                    "exact": !d["exact"].is_null(), "acd": d["acd"].as_str().map(|a| !a.is_empty()).unwrap_or(false)})),
                Err(_) => out.push(json!({"name": n, "created": "", "source": "", "count": 0, "mode": "relative", "description": "(fichier illisible)"})),
            }
        }
        Value::Array(out)
    }

    fn preset_data(&mut self, i: usize, e: &Edits, name: &str, desc: &str, mode: &str) -> Result<(Value, Vec<String>), ApiError> {
        let base = self.base(i)?;
        let (ops, notes) = edits_to_ops(&base, e, mode);
        let inf = self.info(i);
        let ops = sanitize_ops(&ops_json(&ops))?;
        let mut data = json!({"app": "ACCarTuner", "v": 2, "name": name, "description": cut(desc, 300), "mode": mode,
            "created": today(), "source_car": self.cars[i].id, "source_name": inf.name, "fingerprint": fingerprint(&base), "ops": ops_json(&ops)});
        data["exact"] = e.to_json();
        data["full_fp"] = json!(full_fingerprint(&base));
        data["result_md5"] = json!(tuned_acd_md5(&mut self.cars[i], &self.store, e));
        data["orig_md5"] = json!(original_acd_md5(&self.cars[i]));
        Ok((data, notes))
    }
    fn auto_sum(e: &Edits) -> String {
        sha1_smol::Sha1::from(serde_json::to_vec(&e.to_json()).unwrap_or_default()).digest().to_string()
    }
    fn auto_seen(&mut self, i: usize, e: &Edits) {
        let mut cfg = self.store.load_config();
        let mut seen = cfg.get("auto_presets").and_then(|v| v.as_object()).cloned().unwrap_or_default();
        seen.insert(self.cars[i].id.clone(), json!(Service::auto_sum(e)));
        cfg.insert("auto_presets".into(), Value::Object(seen));
        let _ = self.store.save_config(&cfg);
    }
    /// Presets de cette voiture : (nom, memes reglages que `e`)
    fn car_presets(&self, i: usize, e: &Edits) -> Vec<(String, bool)> {
        let (id, ex) = (&self.cars[i].id, e.to_json());
        self.store.list_presets().into_iter().filter_map(|n| {
            let d = self.store.load_preset_data(&n).ok()?;
            d["source_car"].as_str().unwrap_or("").eq_ignore_ascii_case(id).then(|| (n, d["exact"] == ex))
        }).collect()
    }
    /// Voiture reglee sans aucun preset : on en cree un, une seule fois. Un preset existant n'est jamais modifie ici.
    fn auto_preset(&mut self, i: usize, e: &Edits) -> Result<bool, ApiError> {
        let id = self.cars[i].id.clone();
        if e.is_empty() || self.store.load_config().get("auto_presets").and_then(|v| v.get(&id)).and_then(|v| v.as_str()) == Some(Service::auto_sum(e).as_str()) {
            return Ok(false);
        }
        let none = self.car_presets(i, e).is_empty();
        if none {
            let name = format!("{} - mes réglages", cut(&self.info(i).name, 42));
            let (mut d, _) = self.preset_data(i, e, &name, "", "relative")?;
            d["auto"] = json!(true);
            self.store.save_preset_data(&clean_preset(&d)?, false)?;
        }
        self.auto_seen(i, e);
        Ok(none)
    }
    /// Au demarrage : les voitures deja reglees avant cette version ont aussi leur preset
    pub fn api_presets_auto(&mut self, _b: &Value) -> AR {
        for i in 0..self.cars.len() {
            if self.cars[i].unreadable {
                continue;
            }
            if let Some(e) = self.saved_edits(i).0.and_then(|v| sanitize_edits(&v).ok()) {
                let _ = self.auto_preset(i, &e);
            }
        }
        Ok(json!({"presets": self.presets_detail()}))
    }
    pub fn api_preset_save(&mut self, b: &Value) -> AR {
        let name = py_strip(&s(b, "name")).to_string();
        if name.is_empty() {
            return err("Donne un nom au preset.");
        }
        let i = self.idx(&s(b, "id"))?;
        let e = Service::edits_arg(b, "edits")?;
        // « telle quelle » : le preset emporte le data.acd du jeu, meme sans reglage fait dans l'app
        let whole = b.get("whole").map_or(false, truthy_v);
        if e.is_empty() && !whole {
            return err("Aucune modification à sauvegarder.");
        }
        let mut packed = false;
        if whole {
            self.need_writable(i)?;
            if !self.cars[i].has_acd() {
                self.need_tunes_on()?;
                packed = crate::car::pack_data(&mut self.cars[i], &self.store).map_err(|m| ApiError(if m.contains("dossier") { m } else { format!("Écriture impossible (ferme le jeu et Content Manager) : {m}") }))?;
                self.invalidate();
            }
        }
        let mode = if e.is_empty() { "exact" } else if b.get("mode").and_then(|v| v.as_str()) == Some("exact") { "exact" } else { "relative" };
        let (mut data, notes) = self.preset_data(i, &e, &name, &s(b, "description"), mode)?;
        let mut rm = data["result_md5"].as_str().unwrap_or("").to_string();
        let c = &self.cars[i];
        let live = c.live();
        if e.is_empty() {
            let raw = fs::read(&live).map_err(|x| ApiError(format!("data.acd illisible : {x}")))?;
            rm = md5_hex(&raw);
            data["result_md5"] = json!(rm);
            data["acd"] = json!(base64::engine::general_purpose::STANDARD.encode(raw));
        }
        if c.marked() && live.is_file() && !rm.is_empty() && file_md5(&live) == rm {
            if let Ok(raw) = fs::read(&live) {
                data["acd"] = json!(base64::engine::general_purpose::STANDARD.encode(raw));
            }
        }
        let overwrite = b.get("overwrite").map(truthy_v).unwrap_or(true);
        let saved = self.store.save_preset_data(&clean_preset(&data)?, overwrite)?;
        let applied = if c.marked() && live.is_file() { file_md5(&live) } else { String::new() };
        let m = if applied.is_empty() || rm.is_empty() { Value::Null } else { json!(applied == rm) };
        Ok(json!({"saved": saved, "notes": notes, "presets": self.presets_detail(), "matches_applied": m, "packed": packed, "row": self.car_row(i)}))
    }

    pub fn api_preset_load(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        let data = self.store.load_preset_data(&s(b, "name")).map_err(|e| ApiError(format!("Preset illisible : {e}")))?;
        let inf = self.info(i);
        let base = self.base(i)?;
        let cid = self.cars[i].id.clone();
        let compat = check_compat(&data, &cid, &inf.name, &base);
        let cur_edits = || -> Result<Edits, ApiError> {
            match b.get("edits") {
                Some(v) if truthy_v(v) => Ok(sanitize_edits(v)?),
                _ => Ok(Edits::default()),
            }
        };
        // le fichier de l'auteur est dedans : il remplace tout, la version du mod n'a plus d'importance
        let src = data["source_car"].as_str().unwrap_or("");
        let whole = data["acd"].as_str().map_or(false, |a| !a.is_empty()) && !data["exact"].is_null() && !src.is_empty() && src.eq_ignore_ascii_case(&cid);
        if compat["level"] == "block" && !whole {
            return Ok(json!({"blocked": true, "compat": compat, "edits": cur_edits()?.to_json(), "changes": [], "skipped": [], "warnings": []}));
        }
        let src = data["source_car"].as_str().unwrap_or("");
        let same_car = !src.is_empty() && src.to_lowercase() == cid.to_lowercase();
        let ffp = data["full_fp"].as_str().unwrap_or("");
        let same_ver = !ffp.is_empty() && ffp == full_fingerprint(&base);
        let level = b.get("level").map(py_str).unwrap_or_else(|| "normal".into());
        let has_exact = !data["exact"].is_null();
        let has_acd = data["acd"].as_str().map(|a| !a.is_empty()).unwrap_or(false);
        let rcode = code_of_md5(data["result_md5"].as_str().unwrap_or(""));
        if has_acd && has_exact && same_car {
            let new = sanitize_edits(&data["exact"])?;
            return Ok(json!({"edits": new.to_json(), "changes": changes_json(&describe_changes(&base, &new)?), "skipped": [], "mode": data["mode"],
                "compat": {"level": "ok", "msg": ""}, "blocked": false, "exact": true, "acd": true, "same_version": same_ver, "code": rcode,
                "my_orig": code_of_md5(&original_acd_md5(&self.cars[i])), "their_orig": code_of_md5(data["orig_md5"].as_str().unwrap_or("")),
                "warnings": warnings(&base, &new)?}));
        }
        if has_exact && same_ver && level == "normal" {
            let new = sanitize_edits(&data["exact"])?;
            return Ok(json!({"edits": new.to_json(), "changes": changes_json(&describe_changes(&base, &new)?), "skipped": [], "mode": data["mode"],
                "compat": {"level": "ok", "msg": ""}, "blocked": false, "exact": true, "code": rcode, "warnings": warnings(&base, &new)?}));
        }
        let start = if b.get("replace").map(truthy_v).unwrap_or(false) { Edits::default() } else { cur_edits()? };
        let mult = if data["mode"] == "relative" { level_mult(&level).unwrap_or(1.0) } else { 1.0 };
        let ops = sanitize_ops(&data["ops"])?;
        let ops = if same_car { ops } else { expand_tyres(&base, &ops) };
        let mut r = apply_ops(&base, &start, &ops, mult, false)?;
        fit_menu(&base, &mut r)?;
        let diff_ver = same_car && !ffp.is_empty() && !same_ver;
        Ok(json!({"edits": r.edits.to_json(), "changes": r.changes, "skipped": r.skipped, "mode": data["mode"], "compat": compat, "blocked": false,
            "exact": false, "diff_version": diff_ver, "same_car": same_car, "code": rcode,
            "my_orig": code_of_md5(&original_acd_md5(&self.cars[i])), "their_orig": code_of_md5(data["orig_md5"].as_str().unwrap_or("")),
            "warnings": warnings(&base, &r.edits)?}))
    }

    pub fn api_preset_install_acd(&mut self, b: &Value) -> AR {
        let i = self.idx(&s(b, "id"))?;
        self.need_writable(i)?;
        self.need_tunes_on()?;
        let data = self.store.load_preset_data(&s(b, "name")).map_err(|e| ApiError(format!("Preset illisible : {e}")))?;
        let acd = data["acd"].as_str().unwrap_or("");
        if acd.is_empty() || data["exact"].is_null() {
            return err("Ce preset ne contient pas le fichier de l'auteur.");
        }
        let src = data["source_car"].as_str().unwrap_or("");
        if src.is_empty() || src.to_lowercase() != self.cars[i].id.to_lowercase() {
            return err("Ce fichier est pour une autre voiture.");
        }
        let blob = base64::engine::general_purpose::STANDARD.decode(acd).map_err(|e| ApiError(e.to_string()))?;
        let e = sanitize_edits(&data["exact"])?;
        let skipped = install_author_acd(&mut self.cars[i], &self.store, &e, &blob)
            .map_err(|m| ApiError(if m.contains("dossier") { m } else { format!("Écriture impossible (ferme le jeu et Content Manager) : {m}") }))?;
        self.invalidate();
        let md5 = file_md5(&self.cars[i].live());
        let row = self.car_row(i);
        let c = &self.cars[i];
        Ok(json!({"skipped": skipped, "status": c.status(), "row": row, "sync": c.sync_note, "md5": md5, "code": code_of_md5(&md5),
                  "same": Some(md5.as_str()) == data["result_md5"].as_str()}))
    }

    pub fn api_preset_delete(&mut self, b: &Value) -> AR {
        self.store.delete_preset(&s(b, "name"));
        Ok(json!({"presets": self.presets_detail()}))
    }

    /// Revient a la version d'avant la derniere mise a jour (et l'inverse si on recommence)
    pub fn api_preset_back(&mut self, b: &Value) -> AR {
        self.store.preset_back(&s(b, "name"))?;
        Ok(json!({"presets": self.presets_detail()}))
    }
    pub fn api_preset_rename(&mut self, b: &Value) -> AR {
        let (old, new) = (s(b, "name"), s(b, "to").trim().to_string());
        if new.is_empty() {
            return Err("donne un nom au preset".into());
        }
        let mut d = self.store.load_preset_data(&old)?;
        d["name"] = json!(new);
        d["auto"] = json!(false); // renomme : il est a toi, l'app n'y touche plus
        // changer seulement les majuscules vise le meme fichier sous Windows
        let same = old.to_lowercase() == new.to_lowercase();
        if same {
            self.store.delete_preset(&old); // sinon Windows garde l'ancienne ecriture du nom
        }
        let saved = self.store.save_preset_data(&d, same)?;
        if !same {
            self.store.move_back(&old, &saved);
            self.store.delete_preset(&old);
        }
        Ok(json!({"presets": self.presets_detail(), "saved": saved}))
    }

    pub fn api_preset_export(&mut self, b: &Value) -> AR {
        let names: Vec<String> = match b.get("names") {
            Some(Value::Array(a)) if !a.is_empty() => a.iter().map(py_str).collect(),
            _ => match b.get("name") {
                Some(v) if truthy_v(v) => vec![py_str(v)],
                _ => vec![],
            },
        };
        let mut items: Vec<Value> = names.iter().map(|n| self.store.load_preset_data(n)).collect::<Result<_, _>>()?;
        items.iter_mut().for_each(|p| p["auto"] = json!(false));
        if b["share"].as_bool() == Some(true) {
            items.iter_mut().for_each(shrink_for_share);
            if items.iter().any(|p| p.to_string().len() > SHARE_MAX) {
                return err("Ce preset est trop gros pour être envoyé à un ami. Exporte-le en fichier.");
            }
        }
        if items.is_empty() {
            return err("Rien à exporter.");
        }
        let (payload, fname) = if items.len() == 1 {
            (items[0].clone(), format!("{}.actuner.json", Store::safe(items[0]["name"].as_str().unwrap_or("preset"))))
        } else {
            (json!({"app": "ACCarTuner", "presets": items}), "AC Car Tuner presets.actuner.json".to_string())
        };
        let text = {
            use serde::Serialize;
            let mut buf = Vec::new();
            let mut ser = serde_json::Serializer::with_formatter(&mut buf, serde_json::ser::PrettyFormatter::with_indent(b" "));
            payload.serialize(&mut ser).map_err(|e| ApiError(e.to_string()))?;
            String::from_utf8(buf).unwrap_or_default()
        };
        Ok(json!({"code": preset_to_code(&payload), "count": items.len(), "text": text, "filename": fname}))
    }

    pub fn api_preset_import(&mut self, b: &Value) -> AR {
        let mut items = parse_shared(&s(b, "text")).map_err(ApiError)?;
        items.iter_mut().for_each(|p| p["auto"] = json!(false)); // seul un preset cree ici est automatique
        let mut names = vec![];
        let mut known = 0;
        for it in &items {
            let (n, old) = keep_preset(&self.store, it).map_err(ApiError)?;
            known += old as i32;
            names.push(n);
        }
        Ok(json!({"imported": names, "known": known, "presets": self.presets_detail()}))
    }
}

/// Range un preset recu. Deja la a l'identique (vrai) : pas de copie « 2 », « 3 »…
fn keep_preset(store: &Store, it: &Value) -> Result<(String, bool), String> {
    let k = preset_key(it);
    match store.list_presets().into_iter().find(|n| store.load_preset_data(n).map_or(false, |d| preset_key(&d) == k)) {
        Some(n) => Ok((n, true)),
        None => store.save_preset_data(it, false).map(|n| (n, false)),
    }
}
/// Preset joint a une voiture d'un groupe : (nom, contenu a mettre dans l'archive)
pub fn preset_to_join(store: &Store, name: &str, car: &str) -> Result<(String, Vec<u8>), String> {
    let mut p = store.load_preset_data(name).map_err(|_| "ce preset n'existe plus".to_string())?;
    if !p["source_car"].as_str().unwrap_or("").eq_ignore_ascii_case(car) {
        return Err("ce preset est pour une autre voiture".into());
    }
    p["auto"] = json!(false);
    shrink_for_share(&mut p);
    Ok((p["name"].as_str().unwrap_or("Preset").to_string(), serde_json::to_vec(&p).map_err(|e| e.to_string())?))
}
/// Preset arrive avec une voiture : revérifie, puis range dans la liste. Rien n'est applique.
pub fn preset_joined(root: &std::path::Path, raw: &[u8], car: &str) -> Result<String, String> {
    let it = parse_shared(&String::from_utf8_lossy(raw))?.into_iter().next().ok_or("preset illisible")?;
    let mut it = clean_preset(&it)?;
    if !it["source_car"].as_str().unwrap_or("").eq_ignore_ascii_case(car) {
        return Err("ce preset est pour une autre voiture".into());
    }
    it["auto"] = json!(false);
    keep_preset(&Store::new(Some(root.to_path_buf())), &it).map(|x| x.0)
}

/// Empreinte du contenu d'un preset : ni son nom ni sa date ne comptent
fn preset_key(d: &Value) -> String {
    let mut d = d.clone();
    if let Some(o) = d.as_object_mut() {
        for k in ["name", "created", "description", "auto"] {
            o.remove(k);
        }
    }
    sha1_smol::Sha1::from(serde_json::to_vec(&d).unwrap_or_default()).digest().to_string()
}

/// La meme empreinte sans le fichier de l'auteur, qui peut etre retire a l'envoi : identique chez celui qui envoie et celui qui recoit
pub fn preset_skey(d: &Value) -> String {
    let mut d = d.clone();
    if let Some(o) = d.as_object_mut() {
        for k in ["acd", "acdz", "acd_md5"] {
            o.remove(k);
        }
    }
    preset_key(&d)
}
/// Preset a mettre seul dans les mods d'un groupe : (nom, fiche, contenu)
pub fn preset_alone(store: &Store, name: &str, key: &str) -> Result<(String, Value, Vec<u8>), String> {
    let mut p = store.load_preset_data(name).map_err(|_| "ce preset n'existe plus".to_string())?;
    if preset_skey(&p) != key {
        return Err("ce preset a changé entre-temps : recommence".into());
    }
    p["auto"] = json!(false);
    shrink_for_share(&mut p);
    // « telle quelle » : sans le fichier de la voiture, il ne reste rien a charger
    if p["ops"].as_array().map_or(true, |o| o.is_empty()) && p["acdz"].as_str().unwrap_or("").is_empty() {
        return Err("ce preset est trop gros pour être partagé".into());
    }
    let info = json!({"place": p["source_car"], "car": p["source_name"]});
    Ok((p["name"].as_str().unwrap_or("Preset").to_string(), info, serde_json::to_vec(&p).map_err(|e| e.to_string())?))
}
/// Preset recu des mods d'un groupe : reverifie, puis range dans la liste. Rien n'est applique.
pub fn preset_from_group(root: &std::path::Path, raw: &[u8], key: &str) -> Result<String, String> {
    let it = parse_shared(&String::from_utf8_lossy(raw))?.into_iter().next().ok_or("preset illisible")?;
    let mut it = clean_preset(&it)?;
    if preset_skey(&it) != key {
        return Err("ce preset ne correspond pas à celui du groupe".into());
    }
    it["auto"] = json!(false);
    let store = Store::new(Some(root.to_path_buf()));
    // deja la, meme sous un autre nom : pas de copie
    if let Some(n) = store.list_presets().into_iter().find(|n| store.load_preset_data(n).map_or(false, |d| preset_skey(&d) == key)) {
        return Ok(n);
    }
    keep_preset(&store, &it).map(|x| x.0)
}

fn truthy_v(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map_or(true, |x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn resolve_ac_path(store: &Store, arg: Option<&Path>) -> PathBuf {
    let mut cfg = store.load_config();
    let mut ac = arg.map(|p| p.to_path_buf()).or_else(|| cfg.get("ac_path").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(PathBuf::from)).unwrap_or_default();
    if ac.as_os_str().is_empty() || !is_ac(&ac) {
        let found = find_ac_paths();
        if let Some(f) = found.first() {
            ac = PathBuf::from(f);
            cfg.insert("ac_path".into(), Value::String(f.clone()));
            let _ = store.save_config(&cfg);
        }
    }
    if !ac.as_os_str().is_empty() {
        if let Ok(a) = std::path::absolute(&ac) {
            ac = a;
        }
    }
    ac
}


const SMOKE_START: &str = "; --- AC Car Tuner : fumee diesel (ne pas modifier ce bloc) ---";
const SMOKE_END: &str = "; --- AC Car Tuner : fin fumee diesel ---";
/// Reglages de notre bloc de fumee, gardes sur sa premiere ligne.
#[derive(Clone, Debug, PartialEq)]
struct Smoke {
    k: f64,
    tone: String,
    long: f64,
    side: String,
}
impl Smoke {
    fn clean(mut self) -> Smoke {
        if !["noir", "gris", "blanc"].contains(&self.tone.as_str()) {
            self.tone = "noir".into();
        }
        if !["gauche", "droite", "deux", "centre"].contains(&self.side.as_str()) {
            self.side = "gauche".into();
        }
        self
    }
}
fn smoke_block(ext: &str) -> Option<Smoke> {
    let l = ext.lines().find(|l| l.starts_with(SMOKE_START))?;
    let mut w = l[SMOKE_START.len()..].split_whitespace();
    let k = w.next().and_then(|x| x.parse().ok()).unwrap_or(0.5);
    let mut o = Smoke { k, tone: String::new(), long: 1.0, side: String::new() };
    for x in w {
        match x.split_once('=') {
            Some(("ton", v)) => o.tone = v.into(),
            Some(("duree", v)) => o.long = v.parse().ok().filter(|x: &f64| (0.5..=2.5).contains(x)).unwrap_or(1.0),
            Some(("cote", v)) => o.side = v.into(),
            _ => {}
        }
    }
    Some(o.clean())
}
/// Le bloc ecrit dans ext_config.ini. Dans chaque paire : pied leve, puis pied au plancher.
fn smoke_text(base: &Files, o: &Smoke, nl: &str) -> String {
    let mut ex = exhausts(base);
    if ex.is_empty() {
        let sides: &[f64] = match o.side.as_str() { "droite" => &[-1.0], "deux" => &[-1.0, 1.0], "centre" => &[0.0], _ => &[1.0] };
        ex = sides.iter().filter_map(|x| exhaust_guess(base, *x)).map(|p| (p, "0, 0.05, -1".to_string())).collect();
    }
    let c = match o.tone.as_str() { "gris" => "0.32, 0.32, 0.33", "blanc" => "0.85, 0.87, 0.9", _ => "0.03, 0.03, 0.03" };
    let mut t = format!("{SMOKE_START} {:.2} ton={} duree={:.2} cote={}{nl}[BASIC]{nl}DIESEL_ENGINE = 1{nl}", o.k, o.tone, o.long, o.side);
    for (n, (p, d)) in ex.iter().enumerate() {
        // SPEED_THRESHOLD : vitesse ou la fumee disparait. Pied au plancher, elle doit rester a n'importe quelle vitesse.
        // TEMPERATURE_LAG = 1 : sinon elle s'arrete quand le moteur est chaud.
        t += &format!(
            "[PARTICLES_FX_EXHAUST_ACTUNER_{n}]{nl}POSITION = {p}{nl}DIRECTION = {d}{nl}COLOR = {c}{nl}LIFE = {:.2}, {:.2}{nl}SPEED = 0.6, 1.8{nl}SPREAD = 0.3{nl}STARTING_SIZE = 0.06{nl}INTENSITY = {:.2}, {:.2}{nl}TEMPERATURE_LAG = 1{nl}SPEED_THRESHOLD = 60, 1000{nl}",
            1.5 * o.long, 3.5 * o.long, o.k * 0.2, o.k
        );
    }
    t + &format!("{SMOKE_END}{nl}")
}
pub fn strip_smoke_block(ext: &str) -> String {
    strip_block(ext, SMOKE_START, SMOKE_END)
}
fn strip_sound_block(ext: &str) -> String {
    strip_block(ext, SOUND_START, SOUND_END)
}
/// Le fichier tel que le mod l'a livre
pub fn strip_our_blocks(ext: &str) -> String {
    strip_sound_block(&strip_smoke_block(ext))
}

/// Remplace un de nos blocs dans extension/ext_config.ini. Le texte du mod ressort identique.
pub fn write_ext_at(backups: &Path, car: &Path, strip: fn(&str) -> String, block: impl Fn(&str) -> String) -> AR {
    let dir = car.join("extension");
    let f = dir.join("ext_config.ini");
    // lecture octet par octet (latin1) : le texte du mod ressort identique, quel que soit son encodage
    let raw = fs::read(&f).unwrap_or_default();
    let old = latin1_decode(&raw);
    // copie de l'original une seule fois, hors du dossier du jeu, sans aucun de nos blocs
    let bk = backups.join(car.file_name().unwrap_or_default()).join("ext_config.ini.orig");
    if !bk.exists() {
        let _ = fs::create_dir_all(bk.parent().unwrap());
        let _ = fs::write(&bk, latin1_encode(&strip_our_blocks(&old)).unwrap_or(raw));
    }
    let mut txt = strip(&old);
    let nl = if txt.contains("\r\n") { "\r\n" } else { "\n" };
    let add = block(nl);
    if !add.is_empty() && !txt.is_empty() && !txt.ends_with('\n') {
        txt.push_str(nl);
    }
    txt.push_str(&add);
    if txt.trim().is_empty() {
        // le fichier n'existait pas avant nous : on le retire (et le dossier s'il est vide)
        if f.exists() && fs::read(&bk).map(|b| b.iter().all(|c| c.is_ascii_whitespace())).unwrap_or(false) {
            let _ = fs::remove_file(&f);
            let _ = fs::remove_dir(&dir);
            return Ok(json!({"ok": true}));
        }
        if !f.exists() {
            return Ok(json!({"ok": true}));
        }
    }
    fs::create_dir_all(&dir).map_err(|e| ApiError(e.to_string()))?;
    let tmp = dir.join("ext_config.ini.actuner_tmp");
    fs::write(&tmp, latin1_encode(&txt).map_err(ApiError)?).map_err(|e| ApiError(e.to_string()))?;
    fs::rename(&tmp, &f).map_err(|e| ApiError(e.to_string()))?;
    Ok(json!({"ok": true}))
}
/// Volumes de la voiture (bloc de l'app dans ext_config)
pub fn volumes_of(car: &Path) -> Value {
    json!(volumes(&fs::read(car.join("extension").join("ext_config.ini")).map(|b| latin1_decode(&b)).unwrap_or_default()))
}
/// Ecrit les volumes choisis ; tout ce qui n'est pas connu est ignore
pub fn set_volumes(backups: &Path, car: &Path, vol: &Value) -> AR {
    let v: Vec<(usize, f64)> = VOLS.iter().enumerate().filter_map(|(n, (k, _))| Some((n, vol.get(k)?.as_f64()?.clamp(0.0, 3.0)))).filter(|(_, x)| (x - 1.0).abs() > 0.001).collect();
    let mods = strip_our_blocks(&fs::read(car.join("extension").join("ext_config.ini")).map(|b| latin1_decode(&b)).unwrap_or_default());
    write_ext_at(backups, car, strip_sound_block, |nl| sound_text(&mods, &v, nl))
}

const SOUND_START: &str = "; --- AC Car Tuner : volumes du son (ne pas modifier ce bloc) ---";
const SOUND_END: &str = "; --- AC Car Tuner : fin volumes du son ---";
/// Volumes que CSP sait regler sur une voiture : nom dans l'app, cles [AUDIO_VOLUME]
const VOLS: [(&str, &[&str]); 13] = [
    ("engine_ext", &["ENGINE_EXT"]),
    ("engine_int", &["ENGINE_INT"]),
    ("turbo", &["TURBO"]),
    ("backfire", &["BACKFIRE_EXT", "BACKFIRE_INT"]),
    ("trans", &["TRANSMISSION"]),
    ("gear", &["GEAR_EXT", "GEAR_INT", "UP_SHIFT", "DOWN_SHIFT", "GEAR_GRIND"]),
    ("limiter", &["LIMITER"]),
    ("tc", &["TRACTION_CONTROL_EXT", "TRACTION_CONTROL_INT"]),
    ("skid", &["SKID_EXT", "SKID_INT"]),
    ("wheel", &["WHEEL", "DIRT"]),
    ("wind", &["WIND"]),
    ("body", &["BODYWORK", "HIT", "SCRAPE"]),
    ("horn", &["HORN"]),
];
/// Volumes choisis, relus dans l'en-tete du bloc
fn volumes(ext: &str) -> serde_json::Map<String, Value> {
    let Some(l) = ext.lines().find(|l| l.starts_with(SOUND_START)) else { return Default::default() };
    l[SOUND_START.len()..].split_whitespace().filter_map(|w| w.split_once('=')).filter(|(k, _)| VOLS.iter().any(|v| v.0 == *k)).filter_map(|(k, v)| Some((k.to_string(), json!(num(v)?)))).collect()
}
/// `ext` : le fichier du mod. S'il regle deja un volume, le notre part de sa valeur.
fn sound_text(ext: &str, v: &[(usize, f64)], nl: &str) -> String {
    if v.is_empty() {
        return String::new();
    }
    let (mut sec, mut own) = (String::new(), HashMap::new());
    for l in ext.lines() {
        let l = l.split(';').next().unwrap_or("").trim();
        if l.starts_with('[') {
            sec = l.trim_matches(['[', ']']).trim().to_uppercase();
        } else if sec == "AUDIO_VOLUME" {
            if let Some((k, x)) = l.split_once('=').and_then(|(k, x)| Some((k.trim().to_uppercase(), num(x.trim())?))) {
                own.insert(k, x);
            }
        }
    }
    let mut t = SOUND_START.to_string();
    for (n, x) in v {
        t += &format!(" {}={x:.2}", VOLS[*n].0);
    }
    t += &format!("{nl}[AUDIO_VOLUME]{nl}");
    for (n, x) in v {
        for k in VOLS[*n].1 {
            t += &format!("{k} = {:.3}{nl}", x * own.get(*k).copied().unwrap_or(1.0));
        }
    }
    t + &format!("{SOUND_END}{nl}")
}
fn strip_block(ext: &str, start: &str, end: &str) -> String {
    let mut out = String::with_capacity(ext.len());
    let mut skip = false;
    for line in ext.split_inclusive('\n') {
        if line.starts_with(start) {
            skip = true;
            continue;
        }
        if skip {
            if line.starts_with(end) {
                skip = false;
            }
            continue;
        }
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod smoke_tests {
    use super::*;
    #[test]
    fn block_roundtrip() {
        let orig = "[SHADER_REPLACEMENT_0]\r\nMATERIALS = Body\r\n";
        let blk = format!("{SMOKE_START} 0.70\r\n[BASIC]\r\nDIESEL_ENGINE = 1\r\n{SMOKE_END}\r\n");
        let with = format!("{orig}{blk}");
        let o = smoke_block(&with).unwrap();
        assert_eq!((o.k, o.tone.as_str(), o.long), (0.7, "noir", 1.0)); // ancien bloc : relu avec les valeurs par defaut
        let n = Smoke { k: 0.4, tone: "gris".into(), long: 1.5, side: "deux".into() };
        let mut f = Files::new();
        f.insert("suspensions.ini".into(), b"[BASIC]\nWHEELBASE=2.6\nCG_LOCATION=0.5\n".to_vec());
        let t = smoke_text(&f, &n, "\n");
        assert_eq!(smoke_block(&t), Some(n));
        assert!(t.matches("SPEED_THRESHOLD = 60, 1000").count() == 2 && t.contains("POSITION = -0.480, 0.280, -2.080"), "{t}");
        assert_eq!(strip_smoke_block(&format!("{orig}{t}")), orig);
        assert_eq!(strip_smoke_block(&with), orig);
        assert_eq!(smoke_block(orig), None);
        // les deux blocs vivent ensemble, et le volume du mod sert de depart
        let m = "[AUDIO_VOLUME]\nENGINE_EXT = 0.5 ; bas\n[X]\nTURBO = 9\n";
        let v = sound_text(m, &[(0, 1.5), (2, 0.0)], "\n");
        assert!(v.contains("ENGINE_EXT = 0.750\n") && v.contains("TURBO = 0.000\n"), "{v}");
        let all = format!("{m}{t}{v}");
        assert_eq!((volumes(&all)["engine_ext"].as_f64(), volumes(&all)["turbo"].as_f64()), (Some(1.5), Some(0.0)));
        assert_eq!(strip_our_blocks(&all), m);
        assert_eq!(strip_smoke_block(&all), format!("{m}{v}"));
    }
}

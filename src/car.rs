//! Voitures, dossier de l'app (presets, sauvegardes), appliquer / remettre d'origine, serveur.
//!
//! Regles de securite :
//!  * le data.acd d'origine n'est jamais supprime : il est mis de cote (data.acd.accartuner)
//!    et copie dans %APPDATA%\ACCarTuner\backups\<voiture>\original_data.acd ;
//!  * "Appliquer" ecrit car/data/ (avec un fichier marqueur) et un data.acd tune (meme format que le jeu),
//!    pour que le checksum d'un serveur prive puisse etre identique ;
//!  * "Remettre d'origine" retire nos fichiers et remet l'original.

use crate::core::*;
use crate::util::*;
use regex::Regex;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const MARKER: &str = ".accartuner";
pub const PARKED: &str = "data.acd.accartuner";

// --------------------------------------------------------------------------- //
//  Dossier de l'app
// --------------------------------------------------------------------------- //
pub fn default_app_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home_dir().join(".config"));
    base.join("ACCarTuner")
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

fn read_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}

fn write_json(p: &Path, v: &Value, indent: &[u8]) -> std::io::Result<()> {
    use serde::Serialize;
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(indent);
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    v.serialize(&mut ser).map_err(std::io::Error::other)?;
    let tmp = p.with_extension("json.__tmp");
    fs::write(&tmp, &buf)?;
    fs::rename(&tmp, p)
}

pub struct Store {
    pub root: PathBuf,
    pub presets: PathBuf,
    pub backups: PathBuf,
    pub applied: PathBuf,
}

impl Store {
    pub fn new(root: Option<PathBuf>) -> Store {
        let root = root.unwrap_or_else(default_app_dir);
        let s = Store { presets: root.join("presets"), backups: root.join("backups"), applied: root.join("applied"), root };
        for d in [&s.root, &s.presets, &s.backups, &s.applied] {
            let _ = fs::create_dir_all(d);
        }
        s
    }
    pub fn load_config(&self) -> Map<String, Value> {
        match read_json(&self.root.join("config.json")) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        }
    }
    pub fn save_config(&self, cfg: &Map<String, Value>) -> std::io::Result<()> {
        write_json(&self.root.join("config.json"), &Value::Object(cfg.clone()), b"  ")
    }
    fn state_path(&self, id: &str) -> PathBuf {
        self.root.join("state").join(format!("{id}.json"))
    }
    pub fn car_state(&self, id: &str) -> Map<String, Value> {
        match read_json(&self.state_path(id)) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        }
    }
    pub fn save_car_state(&self, id: &str, st: &Map<String, Value>) -> std::io::Result<()> {
        let p = self.state_path(id);
        fs::create_dir_all(p.parent().unwrap())?;
        write_json(&p, &Value::Object(st.clone()), b"  ")
    }
    pub fn clear_car_state(&self, id: &str) {
        let _ = fs::remove_file(self.state_path(id));
    }
    pub fn save_applied(&self, id: &str, e: &Edits) -> std::io::Result<()> {
        write_json(&self.applied.join(format!("{id}.json")), &e.to_json(), b"  ")
    }
    pub fn load_applied(&self, id: &str) -> Option<Value> {
        read_json(&self.applied.join(format!("{id}.json"))).filter(|v| !v.is_null())
    }
    pub fn clear_applied(&self, id: &str) {
        let _ = fs::remove_file(self.applied.join(format!("{id}.json")));
    }

    pub fn safe(name: &str) -> String {
        static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"[^\w \-]").unwrap());
        let s = re.replace_all(name, "");
        let s = py_strip(&s);
        if s.is_empty() { "preset".into() } else { s.into() }
    }
    fn preset_path(&self, name: &str) -> PathBuf {
        self.presets.join(format!("{}.json", Store::safe(name)))
    }
    pub fn list_presets(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.presets)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|e| {
                        let n = e.file_name().to_string_lossy().to_string();
                        n.strip_suffix(".json").map(|s| s.to_string()).filter(|_| e.path().is_file())
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
    pub fn unique_name(&self, name: &str) -> String {
        let base = py_strip(name);
        let base = if base.is_empty() { "Preset" } else { base };
        let mut cand = base.to_string();
        let mut n = 2;
        while self.preset_path(&cand).exists() {
            cand = format!("{base} ({n})");
            n += 1;
        }
        cand
    }
    pub fn save_preset_data(&self, data: &Value, overwrite: bool) -> R<String> {
        let mut d = data.as_object().cloned().ok_or("preset invalide")?;
        let mut name = d.get("name").and_then(|v| v.as_str()).unwrap_or("Preset").to_string();
        if !overwrite {
            name = self.unique_name(&name);
        }
        let path = self.preset_path(&name);
        if Store::safe(&name) != name {
            name = path.file_stem().unwrap().to_string_lossy().to_string();
        }
        d.insert("name".into(), Value::String(name.clone()));
        // mise a jour d'un preset : la version d'avant reste de cote
        if let (true, Ok(old)) = (overwrite, fs::read(&path)) {
            let same = serde_json::from_slice::<Value>(&old).map_or(false, |o| o["ops"] == Value::Object(d.clone())["ops"] && o["exact"] == Value::Object(d.clone())["exact"]);
            if !same {
                let b = self.back_path(&name);
                let _ = fs::create_dir_all(b.parent().unwrap());
                let _ = fs::write(b, old);
            }
        }
        write_json(&path, &Value::Object(d), b" ").map_err(|e| e.to_string())?;
        Ok(name)
    }
    pub fn load_preset_data(&self, name: &str) -> R<Value> {
        let raw = fs::read(self.preset_path(name)).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { format!("le preset « {name} » est introuvable") } else { e.to_string() })?;
        let mut v: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        if let Some(o) = v.as_object_mut() {
            if o.get("app").and_then(|x| x.as_str()) != Some("ACCarTuner") {
                o.insert("app".into(), "ACCarTuner".into());
            }
        }
        let mut data = clean_preset(&v)?;
        data["name"] = Value::String(name.to_string());
        Ok(data)
    }
    pub fn delete_preset(&self, name: &str) {
        let _ = fs::remove_file(self.preset_path(name));
        let _ = fs::remove_file(self.back_path(name));
    }
    fn back_path(&self, name: &str) -> PathBuf {
        self.root.join("presets_avant").join(format!("{}.json", Store::safe(name)))
    }
    pub fn has_back(&self, name: &str) -> bool {
        self.back_path(name).is_file()
    }
    /// Echange le preset et sa version d'avant : on peut aller et revenir
    pub fn preset_back(&self, name: &str) -> R<()> {
        let (p, b) = (self.preset_path(name), self.back_path(name));
        let (now, old) = (fs::read(&p).map_err(|e| e.to_string())?, fs::read(&b).map_err(|_| "pas de version d'avant pour ce preset")?);
        let v: Value = serde_json::from_slice(&old).map_err(|_| "la version d'avant est illisible")?;
        write_json(&p, &v, b" ").map_err(|e| e.to_string())?;
        fs::write(&b, now).map_err(|e| e.to_string())
    }
    /// Nouveau nom : la version d'avant suit
    pub fn move_back(&self, old: &str, new: &str) {
        let _ = fs::rename(self.back_path(old), self.back_path(new));
    }
}

// --------------------------------------------------------------------------- //
//  Recherche du jeu
// --------------------------------------------------------------------------- //
pub fn is_ac(p: &Path) -> bool {
    p.join("content").join("cars").is_dir()
}

pub fn find_ac_paths() -> Vec<String> {
    let mut roots: Vec<PathBuf> = vec![];
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;
        for (hive, sub, val) in [
            (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
            (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
        ] {
            if let Ok(k) = RegKey::predef(hive).open_subkey(sub) {
                if let Ok(v) = k.get_value::<String, _>(val) {
                    roots.push(PathBuf::from(v));
                }
            }
        }
    }
    for env in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(v) = std::env::var_os(env) {
            roots.push(PathBuf::from(v).join("Steam"));
        }
    }
    let mut libs: Vec<PathBuf> = vec![];
    let re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
    for r in &roots {
        libs.push(r.clone());
        if let Ok(b) = fs::read(r.join("steamapps").join("libraryfolders.vdf")) {
            let txt = String::from_utf8_lossy(&b);
            for m in re.captures_iter(&txt) {
                libs.push(PathBuf::from(m[1].replace("\\\\", "\\")));
            }
        }
    }
    let mut cands: Vec<PathBuf> = libs.iter().map(|l| l.join("steamapps").join("common").join("assettocorsa")).collect();
    if cfg!(windows) {
        for d in "CDEFGH".chars() {
            for sub in ["SteamLibrary", "Steam", "Games\\Steam", "Program Files (x86)\\Steam", "Program Files\\Steam"] {
                cands.push(PathBuf::from(format!("{d}:\\")).join(sub).join("steamapps").join("common").join("assettocorsa"));
            }
        }
    }
    let mut out: Vec<String> = vec![];
    let mut seen = std::collections::HashSet::new();
    for c in cands {
        let k = c.to_string_lossy().to_lowercase();
        if !seen.contains(&k) && is_ac(&c) {
            seen.insert(k);
            out.push(c.to_string_lossy().to_string());
        }
    }
    out
}

// --------------------------------------------------------------------------- //
//  Voiture
// --------------------------------------------------------------------------- //
pub struct Car {
    pub path: PathBuf,
    pub id: String,
    pub unreadable: bool,
    pub unreadable_reason: String,
    pub key_name: Option<String>,
    pub sync_note: String,
}

impl Car {
    pub fn new(path: PathBuf) -> Car {
        let id = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        Car { path, id, unreadable: false, unreadable_reason: String::new(), key_name: None, sync_note: String::new() }
    }
    pub fn parked_path(&self) -> PathBuf {
        self.path.join(PARKED)
    }
    pub fn live(&self) -> PathBuf {
        self.path.join("data.acd")
    }
    pub fn data_dir(&self) -> PathBuf {
        self.path.join("data")
    }
    pub fn marked(&self) -> bool {
        self.data_dir().join(MARKER).is_file()
    }
    pub fn server_mode(&self) -> bool {
        fs::read(self.data_dir().join(MARKER)).map(|b| String::from_utf8_lossy(&b).contains("acd=1")).unwrap_or(false)
    }
    /// Le data.acd D'ORIGINE (mis de cote si la voiture est modifiee)
    pub fn acd_path(&self) -> PathBuf {
        let a = self.live();
        if self.parked_path().is_file() && (self.marked() || !a.is_file()) {
            return self.parked_path();
        }
        if a.is_file() { a } else { self.parked_path() }
    }
    pub fn has_acd(&self) -> bool {
        self.acd_path().is_file()
    }
    pub fn has_data_dir(&self) -> bool {
        self.data_dir().is_dir()
    }
    pub fn damaged(&self) -> bool {
        self.marked() && self.server_mode() && self.parked_path().is_file() && !self.live().is_file()
    }
    pub fn status(&self) -> &'static str {
        if self.damaged() {
            "arepare"
        } else if self.marked() {
            "modifiee"
        } else if self.has_acd() {
            if self.unreadable { "illisible" } else { "origine" }
        } else if self.has_data_dir() {
            "data ouvert"
        } else if self.unreadable {
            "illisible"
        } else {
            "origine"
        }
    }
    /// Modele 3D lie au data.acd d'origine par l'auteur : aucun reglage possible (un .kn5 du dossier le dit)
    pub fn tied(&self) -> bool {
        fs::read_dir(&self.path).map_or(false, |d| d.flatten().map(|e| e.path()).any(|p| p.extension().map_or(false, |x| x.eq_ignore_ascii_case("kn5")) && crate::kn5::tied(&p)))
    }
    pub fn usable(&self) -> bool {
        self.has_acd() || self.has_data_dir()
    }
    pub fn key_candidates(&self) -> Vec<String> {
        let mut names = vec![self.id.clone()];
        let re = Regex::new(r"(?i)[_\-]?(lod[_\-]?[a-d]|[bcd])$").unwrap();
        if let Ok(rd) = fs::read_dir(&self.path) {
            for e in rd.flatten() {
                let p = e.path();
                let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
                let stem = p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                if ext == "kn5" && stem.to_lowercase() != "collider" && !stem.is_empty() {
                    names.push(stem.clone());
                    names.push(re.replace(&stem, "").to_string());
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        names.into_iter().filter(|n| !n.is_empty() && seen.insert(n.to_lowercase())).collect()
    }
    pub fn read_acd_auto(&mut self, only: Option<&[&str]>) -> R<Files> {
        let data = fs::read(self.acd_path()).map_err(|e| e.to_string())?;
        let mut names: Vec<String> = self.key_name.iter().cloned().collect();
        names.extend(self.key_candidates());
        let mut first_err = None;
        for n in names {
            match read_acd(&data, &n, only) {
                Ok(r) => {
                    self.key_name = Some(n);
                    return Ok(r);
                }
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        Err(first_err.unwrap_or_else(|| "illisible".into()))
    }
    pub fn check_readable(&mut self) -> bool {
        self.unreadable = false;
        self.unreadable_reason.clear();
        if !self.has_acd() {
            if !self.has_data_dir() {
                self.unreadable = true;
                self.unreadable_reason = "ni data.acd ni dossier data".into();
            }
            return !self.unreadable;
        }
        if let Err(e) = self.read_acd_auto(Some(&["car.ini"])) {
            self.unreadable = true;
            self.unreadable_reason = e;
        }
        !self.unreadable
    }
    /// Etat d'origine de la voiture (jamais ce que l'app a ecrit)
    pub fn base_files(&mut self, store: &Store) -> R<Files> {
        if self.has_acd() {
            return self.read_acd_auto(None);
        }
        if self.marked() {
            let backup = store.backups.join(&self.id).join("orig_data");
            if truthy_state(&store.car_state(&self.id), "had_data_dir") && backup.is_dir() {
                return read_dir(&backup);
            }
        }
        if self.has_data_dir() && !self.marked() {
            return read_dir(&self.data_dir());
        }
        Err(format!("{}: état d'origine introuvable (ni data.acd ni sauvegarde)", self.id))
    }
    fn ensure_key(&mut self) -> R<()> {
        if self.key_name.is_none() {
            self.read_acd_auto(Some(&["car.ini"]))?;
        }
        Ok(())
    }
}

fn truthy_state(st: &Map<String, Value>, k: &str) -> bool {
    match st.get(k) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Null) | None => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().map_or(true, |x| x != 0.0),
        Some(_) => true,
    }
}

pub fn read_dir(d: &Path) -> R<Files> {
    let mut entries: Vec<PathBuf> = fs::read_dir(d).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
    if cfg!(windows) {
        entries.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    } else {
        entries.sort();
    }
    let mut out = Files::new();
    for p in entries {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if p.is_file() && name != MARKER {
            out.insert(name, fs::read(&p).map_err(|e| e.to_string())?);
        }
    }
    Ok(out)
}

pub fn scan_cars(ac: &Path) -> Vec<Car> {
    let root = ac.join("content").join("cars");
    let mut cars = vec![];
    let Ok(rd) = fs::read_dir(&root) else { return cars };
    // le type est deja donne par la lecture du dossier ; un lien (jonction) se suit
    let mut dirs: Vec<PathBuf> = rd.flatten().filter(|e| e.file_type().map_or(false, |t| t.is_dir() || t.is_symlink() && e.path().is_dir())).map(|e| e.path()).collect();
    dirs.sort_by_key(|p| p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default());
    // chaque voiture ne touche qu'a son dossier : plusieurs a la fois
    cars.extend(crate::util::par_map(&dirs, |p| {
        let mut c = Car::new(p.clone());
        repair_orphans(std::slice::from_ref(&c));
        if c.marked() && !c.server_mode() && c.live().is_file() {
            let _ = park_acd(&c);
        }
        c.usable().then(|| {
            c.check_readable();
            c
        })
    }).into_iter().flatten());
    cars
}

// --------------------------------------------------------------------------- //
//  Appliquer / remettre d'origine
// --------------------------------------------------------------------------- //
fn io(e: std::io::Error) -> String {
    e.to_string()
}

pub fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        let to = dst.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir_all(&e.path(), &to)?;
        } else {
            fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

fn inside(child: &Path, parent: &Path) -> bool {
    match (child.canonicalize(), parent.canonicalize()) {
        (Ok(c), Ok(p)) => c.starts_with(p),
        _ => false,
    }
}

pub fn park_acd(car: &Car) -> R<()> {
    let acd = car.live();
    if !acd.is_file() {
        return Ok(());
    }
    if car.server_mode() && car.parked_path().is_file() {
        return Ok(());
    }
    fs::rename(&acd, car.parked_path()).map_err(|e| format!("impossible de mettre data.acd de côté (ferme le jeu et Content Manager) : {e}"))
}

pub fn unpark_acd(car: &Car) -> R<()> {
    if car.parked_path().is_file() {
        if car.live().is_file() {
            return Ok(());
        }
        fs::rename(car.parked_path(), car.live()).map_err(io)?;
    }
    Ok(())
}

pub fn repair_orphans(cars: &[Car]) -> Vec<String> {
    let mut fixed = vec![];
    for c in cars {
        if c.parked_path().is_file() && !c.marked() && !c.live().is_file() && unpark_acd(c).is_ok() {
            fixed.push(c.id.clone());
        }
    }
    fixed
}

pub fn server_cars_dir(store: &Store) -> Option<PathBuf> {
    let cfg = store.load_config();
    let d = cfg.get("prefs").and_then(|p| p.get("serverDir")).and_then(|v| v.as_str()).unwrap_or("");
    let d = py_strip(d).trim_matches('"');
    if d.is_empty() || d == "." {
        return None;
    }
    let d = PathBuf::from(d);
    if d.join("content").join("cars").is_dir() {
        return Some(d.join("content").join("cars"));
    }
    if d.file_name().map(|n| n.to_string_lossy().to_lowercase()) == Some("cars".into()) && d.is_dir() {
        return Some(d);
    }
    None
}

/// Met le data.acd du serveur local au meme contenu que celui de la voiture. Ne leve jamais d'erreur.
pub fn sync_server(car: &Car, store: &Store) -> String {
    let Some(cd) = server_cars_dir(store) else { return String::new() };
    let sd = cd.join(&car.id);
    if !sd.is_dir() {
        return format!("Serveur : {} absente du dossier du serveur", car.id);
    }
    let live = car.live();
    if !live.is_file() {
        return String::new();
    }
    let dest = sd.join("data.acd");
    let run = || -> std::io::Result<String> {
        if dest.is_file() && file_md5(&dest) == file_md5(&live) {
            return Ok("Serveur : déjà à jour".into());
        }
        if dest.is_file() {
            let bk = store.backups.join(&car.id).join("server_data.acd.bak");
            if !bk.exists() {
                fs::create_dir_all(bk.parent().unwrap())?;
                fs::copy(&dest, &bk)?;
            }
        }
        let tmp = sd.join("data.acd.__tmp");
        fs::copy(&live, &tmp)?;
        fs::rename(&tmp, &dest)?;
        Ok("Serveur : data.acd mis à jour (redémarre le serveur)".into())
    };
    run().unwrap_or_else(|e| format!("Serveur : copie impossible ({e})"))
}

pub fn original_backup_path(store: &Store, car: &Car) -> PathBuf {
    store.backups.join(&car.id).join("original_data.acd")
}

/// Copie de securite du vrai data.acd d'origine, hors du dossier du jeu.
pub fn backup_original(store: &Store, car: &Car) {
    let dest = original_backup_path(store, car);
    let live = car.live();
    let src = if !car.marked() && live.is_file() {
        Some(live)
    } else if car.marked() && !car.server_mode() && car.parked_path().is_file() && !dest.exists() {
        Some(car.parked_path())
    } else {
        None
    };
    if let Some(src) = src {
        let _ = fs::create_dir_all(dest.parent().unwrap());
        if !dest.exists() || file_md5(&dest) != file_md5(&src) {
            let _ = fs::copy(&src, &dest);
        }
    }
}

fn header_of(car: &Car) -> Vec<u8> {
    let raw = if car.parked_path().is_file() { fs::read(car.parked_path()).unwrap_or_default() } else { vec![] };
    acd_header(&raw)
}

pub const TIED: &str = "L'auteur de cette voiture a lié son modèle 3D à ses réglages d'origine : si on en change un seul, elle ne s'affiche plus dans le jeu.";

pub fn apply_car(car: &mut Car, edits: &Edits, store: &Store) -> R<Vec<String>> {
    if car.tied() {
        return Err(TIED.into());
    }
    backup_original(store, car);
    let was_srv = car.server_mode();
    let server = car.live().is_file() || car.parked_path().is_file();
    let base = car.base_files(store)?;
    let (files, skipped) = build_files(&base, edits)?;
    for name in files.keys() {
        if !safe_name(name) {
            return Err(format!("nom de fichier suspect dans les données : {name}"));
        }
    }
    let data = car.data_dir();
    let tmp = car.path.join("data.__tmp");
    let mut state = store.car_state(&car.id);
    let backup = store.backups.join(&car.id).join("orig_data");
    if data.is_dir() && !car.marked() {
        if backup.exists() {
            fs::remove_dir_all(&backup).map_err(io)?;
        }
        fs::create_dir_all(backup.parent().unwrap()).map_err(io)?;
        copy_dir_all(&data, &backup).map_err(io)?;
        state.insert("had_data_dir".into(), Value::Bool(true));
        store.save_car_state(&car.id, &state).map_err(io)?;
    }
    if tmp.exists() {
        fs::remove_dir_all(&tmp).map_err(io)?;
    }
    fs::create_dir(&tmp).map_err(io)?;
    let write = || -> std::io::Result<()> {
        for (name, content) in &files {
            fs::write(tmp.join(name), content)?;
        }
        fs::write(
            tmp.join(MARKER),
            format!("Cree par AC Car Tuner. Supprimer ce dossier = retour a data.acd / backup.\n{}", if server { "acd=1\n" } else { "" }),
        )?;
        if data.is_dir() {
            fs::remove_dir_all(&data)?;
        }
        fs::rename(&tmp, &data)
    };
    if let Err(e) = write() {
        let _ = fs::remove_dir_all(&tmp);
        if !data.exists() && backup.exists() {
            let _ = copy_dir_all(&backup, &data);
        }
        return Err(e.to_string());
    }
    store.save_applied(&car.id, edits).map_err(io)?;
    if !(was_srv && car.parked_path().is_file()) {
        park_acd(car)?;
    }
    let live = car.live();
    if server {
        let header = header_of(car);
        car.ensure_key()?;
        let blob = pack_acd(&files, car.key_name.as_deref().unwrap_or(&car.id), &header)?;
        let t = car.path.join("data.acd.__tmp");
        fs::write(&t, &blob).map_err(io)?;
        fs::rename(&t, &live).map_err(io)?;
        let mut st2 = store.car_state(&car.id);
        st2.insert("tuned_md5".into(), Value::String(md5_hex(&blob)));
        store.save_car_state(&car.id, &st2).map_err(io)?;
    } else if was_srv && live.is_file() && car.parked_path().is_file() {
        fs::remove_file(&live).map_err(io)?;
    }
    car.sync_note = if server { sync_server(car, store) } else { String::new() };
    Ok(skipped)
}

/// md5 du data.acd que apply_car ecrirait pour ces reglages, sans rien ecrire.
pub fn tuned_acd_md5(car: &mut Car, store: &Store, edits: &Edits) -> String {
    let run = |car: &mut Car| -> R<String> {
        if !(car.live().is_file() || car.parked_path().is_file()) {
            return Ok(String::new());
        }
        let base = car.base_files(store)?;
        let (files, _) = build_files(&base, edits)?;
        let raw = if car.parked_path().is_file() { fs::read(car.parked_path()) } else { fs::read(car.live()) }.map_err(io)?;
        let header = acd_header(&raw);
        car.ensure_key()?;
        Ok(md5_hex(&pack_acd(&files, car.key_name.as_deref().unwrap_or(&car.id), &header)?))
    };
    run(car).unwrap_or_default()
}

pub fn original_acd_md5(car: &Car) -> String {
    let p = car.acd_path();
    if p.is_file() { file_md5(&p) } else { String::new() }
}

/// Cree le data.acd d'une voiture livree avec un dossier data ouvert, comme « Pack data » de Content Manager.
/// Sans lui, un serveur qui en a un refuse la voiture. Le dossier data n'est pas touche ; les reglages en cours sont remis.
pub fn pack_data(car: &mut Car, store: &Store) -> R<bool> {
    if car.has_acd() {
        return Ok(false);
    }
    let base = car.base_files(store)?;
    if !base.keys().any(|k| k.eq_ignore_ascii_case("car.ini")) || base.keys().any(|k| !safe_name(k)) {
        return Err("le dossier data de cette voiture est incomplet : impossible de créer son data.acd".into());
    }
    let blob = pack_acd(&base, &car.id, &[])?;
    let edits = if car.marked() { Some(store.load_applied(&car.id).map(|v| sanitize_edits(&v)).transpose()?.unwrap_or_default()) } else { None };
    if edits.is_some() {
        reset_car(car, store)?;
    }
    let t = car.path.join("data.acd.__tmp");
    fs::write(&t, &blob).map_err(io)?;
    fs::rename(&t, car.live()).map_err(io)?;
    car.key_name = Some(car.id.clone());
    match edits {
        Some(e) => {
            apply_car(car, &e, store)?;
        }
        None => car.sync_note = sync_server(car, store),
    }
    Ok(true)
}

/// Installe le data.acd exact de l'auteur d'un preset (meme checksum que lui).
pub fn install_author_acd(car: &mut Car, store: &Store, edits: &Edits, blob: &[u8]) -> R<Vec<String>> {
    let mut names: Vec<String> = car.key_name.iter().cloned().collect();
    names.extend(car.key_candidates());
    let files = names
        .iter()
        .find_map(|n| read_acd(blob, n, None).ok().filter(|f| f.keys().any(|k| k.to_lowercase() == "car.ini")))
        .ok_or("ce fichier ne correspond pas à cette voiture (le dossier n'a pas le même nom que chez l'auteur)")?;
    // voiture au dossier data ouvert : sans data.acd d'origine, celui de l'auteur serait mis de cote au prochain demarrage
    pack_data(car, store)?;
    let skipped = apply_car(car, edits, store)?;
    for (name, content) in &files {
        if safe_name(name) {
            fs::write(car.data_dir().join(name), content).map_err(io)?;
        }
    }
    let t = car.path.join("data.acd.__tmp");
    fs::write(&t, blob).map_err(io)?;
    fs::rename(&t, car.live()).map_err(io)?;
    let mut st = store.car_state(&car.id);
    st.insert("tuned_md5".into(), Value::String(md5_hex(blob)));
    store.save_car_state(&car.id, &st).map_err(io)?;
    car.sync_note = sync_server(car, store);
    Ok(skipped)
}

pub fn reset_car(car: &mut Car, store: &Store) -> R<&'static str> {
    if !car.marked() {
        return Ok("rien");
    }
    let data = car.data_dir();
    if data.file_name().map(|n| n != "data").unwrap_or(true) || !inside(&data, &car.path) {
        return Err("chemin inattendu, annulation".into());
    }
    let srv = car.server_mode();
    fs::remove_dir_all(&data).map_err(io)?;
    let state = store.car_state(&car.id);
    let backup = store.backups.join(&car.id).join("orig_data");
    if truthy_state(&state, "had_data_dir") && backup.exists() {
        copy_dir_all(&backup, &data).map_err(io)?;
    }
    let live = car.live();
    if srv && live.is_file() && car.parked_path().is_file() {
        let ours = state.get("tuned_md5").and_then(|v| v.as_str()).map(|s| s.to_string());
        if ours.is_none() || Some(file_md5(&live)) == ours {
            fs::remove_file(&live).map_err(io)?;
        } else {
            let keep = store.backups.join(&car.id).join("parked_replaced.acd");
            fs::create_dir_all(keep.parent().unwrap()).map_err(io)?;
            fs::rename(car.parked_path(), keep).map_err(io)?;
        }
    }
    unpark_acd(car)?;
    let bk = original_backup_path(store, car);
    let live2 = car.live();
    if srv && bk.is_file() && live2.is_file() && file_md5(&live2) != file_md5(&bk) {
        fs::copy(&bk, &live2).map_err(io)?;
    }
    store.clear_car_state(&car.id);
    store.clear_applied(&car.id);
    car.sync_note = if srv { sync_server(car, store) } else { String::new() };
    Ok("reset")
}

pub fn reset_all(cars: &mut [Car], store: &Store) -> (Vec<String>, Vec<String>) {
    let (mut done, mut errors) = (vec![], vec![]);
    for c in cars.iter_mut() {
        if c.marked() {
            match reset_car(c, store) {
                Ok(_) => done.push(c.id.clone()),
                Err(e) => errors.push(format!("{}: {e}", c.id)),
            }
        }
    }
    (done, errors)
}

// --------------------------------------------------------------------------- //
//  Tunes desactives (serveurs publics) / reactives
// --------------------------------------------------------------------------- //
pub fn is_online(store: &Store) -> bool {
    match store.load_config().get("online") {
        Some(Value::Bool(b)) => *b,
        Some(Value::Null) | None => false,
        Some(_) => true,
    }
}

pub fn stash(store: &Store) -> Map<String, Value> {
    match store.load_config().get("online_stash") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    }
}

pub fn go_online(cars: &mut [Car], store: &Store) -> (Vec<String>, Vec<String>) {
    let mut cfg = store.load_config();
    let mut st = stash(store);
    let (mut done, mut errors) = (vec![], vec![]);
    for c in cars.iter_mut() {
        if !c.marked() {
            continue;
        }
        let edits = store.load_applied(&c.id);
        match reset_car(c, store) {
            Ok(_) => {
                if let Some(e) = edits {
                    if !matches!(&e, Value::Object(m) if m.is_empty()) {
                        st.insert(c.id.clone(), e);
                    }
                }
                done.push(c.id.clone());
            }
            Err(e) => errors.push(format!("{}: {e}", c.id)),
        }
    }
    cfg.insert("online".into(), Value::Bool(true));
    cfg.insert("online_stash".into(), Value::Object(st));
    let _ = store.save_config(&cfg);
    (done, errors)
}

pub fn go_solo(cars: &mut [Car], store: &Store) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut cfg = store.load_config();
    let mut st = stash(store);
    let (mut done, mut errors, mut missing) = (vec![], vec![], vec![]);
    let ids: Vec<String> = st.keys().cloned().collect();
    for cid in ids {
        let Some(car) = cars.iter_mut().find(|c| c.id == cid) else {
            missing.push(cid);
            continue;
        };
        // reglee avant que l'app sache la reconnaitre : elle reste d'origine, sinon elle ne s'affiche plus
        if car.tied() {
            st.shift_remove(&cid);
            continue;
        }
        let r = sanitize_edits(&st[&cid]).and_then(|e| apply_car(car, &e, store));
        match r {
            Ok(_) => {
                done.push(cid.clone());
                st.shift_remove(&cid);
            }
            Err(e) => errors.push(format!("{cid}: {e}")),
        }
    }
    cfg.insert("online".into(), Value::Bool(!errors.is_empty()));
    cfg.insert("online_stash".into(), if errors.is_empty() { json!({}) } else { Value::Object(st) });
    let _ = store.save_config(&cfg);
    (done, errors, missing)
}

pub fn forget_all(cars: &mut [Car], store: &Store) -> (Vec<String>, Vec<String>) {
    let r = reset_all(cars, store);
    let mut cfg = store.load_config();
    cfg.insert("online".into(), Value::Bool(false));
    cfg.insert("online_stash".into(), json!({}));
    let _ = store.save_config(&cfg);
    r
}

pub fn server_code(car: &Car) -> String {
    let p = car.live();
    if p.is_file() { code_of_md5(&file_md5(&p)) } else { String::new() }
}

#[cfg(test)]
mod pack_tests {
    use super::*;
    /// Dossier data ouvert : data.acd cree, reglages gardes, preset d'un pote qui tient apres un redemarrage
    #[test]
    fn open_data() {
        let d = std::env::temp_dir().join(format!("act_pack_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let ac = d.join("ac");
        let cd = ac.join("content/cars/Ma_Polo");
        fs::create_dir_all(cd.join("data")).unwrap();
        fs::write(cd.join("data/car.ini"), "[HEADER]\nVERSION=2\n[BASIC]\nTOTALMASS=1200\n").unwrap();
        fs::write(cd.join("data/power.lut"), "0|10\n1000|20\n").unwrap();
        let store = Store::new(Some(d.join("app")));
        let get = || scan_cars(&ac).into_iter().next().unwrap();
        let mut c = get();
        assert_eq!(c.status(), "data ouvert");
        let e = sanitize_edits(&serde_json::json!({"ini": {"car.ini": {"BASIC": {"TOTALMASS": "1100"}}}})).unwrap();
        // deja reglee : le reglage reste, l'origine aussi
        apply_car(&mut c, &e, &store).unwrap();
        assert!(c.marked() && !c.live().is_file());
        assert!(pack_data(&mut c, &store).unwrap() && !pack_data(&mut c, &store).unwrap());
        let mass = |b: &[u8]| String::from_utf8_lossy(&read_acd(b, "ma_polo", None).unwrap()["car.ini"]).contains("1100");
        let mut c = get();
        assert!(c.marked() && mass(&fs::read(c.live()).unwrap()) && !mass(&fs::read(c.parked_path()).unwrap()));
        reset_car(&mut c, &store).unwrap();
        assert!(!mass(&fs::read(cd.join("data.acd")).unwrap()) && cd.join("data/power.lut").is_file());
        // le fichier d'un pote sur une voiture encore ouverte
        let mut files = c.base_files(&store).unwrap();
        files.insert("car.ini".into(), b"[HEADER]\nVERSION=2\n[BASIC]\nTOTALMASS=1100\n".to_vec());
        let blob = pack_acd(&files, "Ma_Polo", &[]).unwrap();
        fs::remove_file(cd.join("data.acd")).unwrap();
        let mut c = get();
        assert_eq!(c.status(), "data ouvert");
        install_author_acd(&mut c, &store, &Edits::default(), &blob).unwrap();
        let mut c = get();
        assert!(c.marked() && fs::read(c.live()).unwrap() == blob);
        reset_car(&mut c, &store).unwrap();
        assert!(!mass(&fs::read(cd.join("data.acd")).unwrap()));
        let _ = fs::remove_dir_all(&d);
    }
}

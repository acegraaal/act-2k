//! Mods donnes en zip, 7z ou rar : on trouve les voitures et les maps dedans, on les range dans un dossier temporaire,
//! puis elles partent sur le serveur comme les autres. Rien n'est ajoute au jeu.

use crate::friends;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

type R<T> = Result<T, String>;

/// taille max de l'archive, et de tout ce qu'elle contient une fois ouverte
pub const MAX_UP: u64 = 4 << 30;
const MAX_ALL: u64 = 12 << 30;
const MAX_FILES: usize = 60_000;
const PRE: &str = "actuner-mods-";

#[derive(Clone)]
pub struct Found {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
    pub fp: String,
    pub info: Value,
}
/// archives ouvertes, en attente d'un choix : jeton -> (dossier temporaire, mods)
fn open_list() -> &'static Mutex<HashMap<String, (PathBuf, Vec<Found>)>> {
    static L: OnceLock<Mutex<HashMap<String, (PathBuf, Vec<Found>)>>> = OnceLock::new();
    L.get_or_init(Default::default)
}
fn e2s(e: std::io::Error) -> String {
    match e.raw_os_error() {
        Some(112) if cfg!(windows) => "plus assez de place sur le disque".into(),
        Some(28) if !cfg!(windows) => "plus assez de place sur le disque".into(),
        _ => e.to_string(),
    }
}
fn hex() -> String {
    let mut b = [0u8; 12];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
/// Restes d'une ancienne ouverture (app fermee en plein milieu)
pub fn clean_old() {
    for e in fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(false, |d| d.as_secs() > 86400);
        if old && n.starts_with(PRE) && e.file_type().map_or(false, |t| t.is_dir()) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

// --------------------------------------------------------------------------- //
//  Ou sont les mods
// --------------------------------------------------------------------------- //
/// Chemin propre, avec des / ; None si dangereux ou inutile
fn tidy(n: &str) -> Option<String> {
    let n = n.replace('\\', "/");
    if n.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = n.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
    let bad = |p: &&str| *p == ".." || p.ends_with(['.', ' ']) || p.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c));
    if parts.is_empty() || parts.len() > 24 || parts.iter().any(bad) || parts[0] == "__MACOSX" {
        return None;
    }
    let o = parts.join("/");
    (o.len() < 400).then_some(o)
}
/// Dossiers qui sont une voiture ou une map : (chemin dans l'archive, "car" ou "track")
fn roots(names: &[String]) -> Vec<(String, &'static str)> {
    let (mut kn5, mut car, mut track) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let up = |s: &str, k: usize| {
        let mut p: Vec<&str> = s.split('/').collect();
        p.truncate(p.len().checked_sub(k)?);
        Some(p.join("/"))
    };
    for n in names {
        let l = n.to_lowercase();
        let at = |t: &str| l == t || l.ends_with(&format!("/{t}"));
        if l.ends_with(".kn5") {
            kn5.extend(up(n, 1));
        }
        if at("data.acd") {
            car.extend(up(n, 1));
        } else if at("data/car.ini") || at("ui/ui_car.json") {
            car.extend(up(n, 2));
        } else if at("ui_track.json") {
            // ui/ui_track.json ou ui/<trace>/ui_track.json
            if at("ui/ui_track.json") { track.extend(up(n, 2)) } else { track.extend(up(n, 3)) }
        } else if at("data/surfaces.ini") {
            // data/ ou <trace>/data/
            track.extend(up(n, 2));
            track.extend(up(n, 3));
        }
    }
    let mut o: Vec<(String, &'static str)> = car.iter().filter(|r| kn5.contains(*r)).map(|r| (r.clone(), "car")).collect();
    o.extend(track.iter().filter(|r| kn5.contains(*r) && !car.contains(*r)).map(|r| (r.clone(), "track")));
    // un mod range dans un autre n'en est pas un
    let all: Vec<String> = o.iter().map(|x| x.0.clone()).collect();
    o.retain(|(r, _)| !all.iter().any(|a| a != r && (a.is_empty() || r.starts_with(&format!("{a}/")))));
    o
}
/// Nom de dossier d'un mod dont les fichiers sont a la racine de l'archive : celui de l'archive
fn stem_id(file: &str) -> String {
    let b = file.rsplit(['/', '\\']).next().unwrap_or("");
    let b = b.rsplit_once('.').map_or(b, |x| x.0);
    let b = regex::Regex::new(r"\s*\(\d+\)$").unwrap().replace(b, "").to_string();
    let s: String = b.chars().map(|c| if c.is_ascii_alphanumeric() || "_-.".contains(c) { c } else { '_' }).collect();
    let s = s.trim_matches(['.', '_']).to_string();
    s.chars().take(80).collect()
}

/// Ni voiture ni map : l'app regarde alors si c'est un son
pub const NOTHING: &str = "aucune voiture, map ni son trouvé dedans";
/// Ce qu'on garde, decide avant d'ecrire quoi que ce soit
struct Plan {
    /// taille compressee de chaque mod, quand l'archive la donne
    packed: HashMap<(String, String), u64>,
    roots: Vec<(String, &'static str, String)>,
}
impl Plan {
    fn new(file: &str, raw: &[String]) -> R<Plan> {
        if raw.len() > MAX_FILES {
            return Err("cette archive a trop de fichiers".into());
        }
        let names: Vec<String> = raw.iter().filter_map(|n| tidy(n)).collect();
        let (mut out, mut seen): (Vec<(String, &'static str, String)>, BTreeSet<String>) = (vec![], BTreeSet::new());
        for (r, kind) in roots(&names) {
            let id = if r.is_empty() { stem_id(file) } else { r.rsplit('/').next().unwrap_or("").to_string() };
            if seen.insert(format!("{kind}:{}", id.to_lowercase())) {
                out.push((r, kind, id));
            }
        }
        if out.is_empty() {
            let inner = names.iter().any(|n| [".zip", ".7z", ".rar"].iter().any(|x| n.to_lowercase().ends_with(x)));
            return Err(if inner { "ce fichier contient d'autres archives : ouvre-le et dépose celles qui sont dedans".into() } else { NOTHING.into() });
        }
        if out.len() > 200 {
            return Err("trop de mods d'un coup (200 maximum)".into());
        }
        Ok(Plan { roots: out, packed: HashMap::new() })
    }
    /// Ou ranger ce fichier, ou None s'il ne sert pas
    fn place(&self, raw: &str) -> Option<PathBuf> {
        let n = tidy(raw)?;
        let (r, kind, id) = self.roots.iter().find(|(r, _, _)| r.is_empty() || n.strip_prefix(r.as_str()).map_or(false, |x| x.starts_with('/')))?;
        let rel = if r.is_empty() { n.as_str() } else { &n[r.len() + 1..] };
        friends::accept(kind)(Path::new(rel)).then(|| {
            let mut p = PathBuf::from(kind).join(id);
            p.extend(rel.split('/'));
            p
        })
    }
}

// --------------------------------------------------------------------------- //
//  Ouvrir l'archive
// --------------------------------------------------------------------------- //
/// Ecrit un fichier en comptant la vraie taille sortie, pas celle annoncee par l'archive
fn put(to: &Path, r: &mut dyn Read, total: &mut u64) -> std::io::Result<()> {
    if let Some(d) = to.parent() {
        fs::create_dir_all(d)?;
    }
    let mut w = fs::File::create(to)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            return w.flush();
        }
        *total += n as u64;
        if *total > MAX_ALL {
            return Err(std::io::Error::new(std::io::ErrorKind::Other, "archive trop grosse une fois ouverte"));
        }
        w.write_all(&buf[..n])?;
    }
}
fn from_zip(f: &Path, name: &str, to: &Path) -> R<Plan> {
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(fs::File::open(f).map_err(e2s)?)).map_err(|_| "ce zip est abîmé : retélécharge-le")?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.name_for_index(i).and_then(|n| n.ok()).map(|n| n.to_string())).filter(|n| !n.ends_with(['/', '\\'])).collect();
    let mut plan = Plan::new(name, &names)?;
    let mut total = 0;
    for i in 0..z.len() {
        let Some(p) = z.name_for_index(i).and_then(|n| n.ok()).and_then(|n| if n.ends_with(['/', '\\']) { None } else { plan.place(&n) }) else { continue };
        let mut e = z.by_index(i).map_err(|e| if e.to_string().to_lowercase().contains("password") { "ce zip est protégé par un mot de passe".to_string() } else { "ce zip utilise un format spécial : ouvre-le et refais un zip normal".into() })?;
        let mut c = p.components().map(|c| c.as_os_str().to_string_lossy().to_string());
        *plan.packed.entry((c.next().unwrap_or_default(), c.next().unwrap_or_default())).or_insert(0) += e.compressed_size();
        put(&to.join(p), &mut e, &mut total).map_err(|e| if e.raw_os_error().is_some() || e.kind() == std::io::ErrorKind::Other { e2s(e) } else { "ce zip est abîmé : retélécharge-le".into() })?;
    }
    Ok(plan)
}
fn from_7z(f: &Path, name: &str, to: &Path) -> R<Plan> {
    let bad = || "ce 7z ne s'ouvre pas (abîmé, protégé ou format spécial) : ouvre-le et refais un zip".to_string();
    let mut z = sevenz_rust2::ArchiveReader::new(std::io::BufReader::new(fs::File::open(f).map_err(e2s)?), sevenz_rust2::Password::empty()).map_err(|_| bad())?;
    let names: Vec<String> = z.archive().files.iter().filter(|f| !f.is_directory()).map(|f| f.name().to_string()).collect();
    let plan = Plan::new(name, &names)?;
    let (mut total, mut err) = (0u64, None);
    let r = z.for_each_entries(|f, rd| {
        match plan.place(f.name()).filter(|_| !f.is_directory()) {
            Some(p) => {
                if let Err(e) = put(&to.join(p), rd, &mut total) {
                    if e.raw_os_error().is_some() || e.kind() == std::io::ErrorKind::Other {
                        err = Some(e2s(e));
                    }
                    return Ok(false);
                }
            }
            // archive d'un seul bloc : il faut derouler ce qu'on saute
            None => {
                std::io::copy(rd, &mut std::io::sink())?;
            }
        }
        Ok(true)
    });
    if let Some(e) = err {
        return Err(e);
    }
    r.map_err(|_| bad())?;
    Ok(plan)
}
fn unpack(f: &Path, name: &str, to: &Path) -> R<Plan> {
    let mut m = [0u8; 6];
    let n = fs::File::open(f).and_then(|mut x| x.read(&mut m)).map_err(e2s)?;
    if m[..n].starts_with(b"PK") {
        from_zip(f, name, to)
    } else if m[..n].starts_with(b"7z\xBC\xAF\x27\x1C") {
        from_7z(f, name, to)
    } else if m[..n].starts_with(b"Rar!") {
        Err("les .rar ne passent pas ici : ouvre-le et refais un zip".into())
    } else {
        Err("ce n'est ni un zip ni un 7z".into())
    }
}

/// Ouvre une archive deja posee dans un fichier temporaire. `kunos` : cette voiture (dossier, auteur) est-elle celle du jeu ?
pub fn open(f: &Path, name: &str, kunos: impl Fn(&str, &str) -> bool) -> R<Value> {
    use base64::Engine;
    let tok = hex();
    let base = std::env::temp_dir().join(format!("{PRE}{tok}"));
    fs::create_dir_all(&base).map_err(e2s)?;
    let fail = |e: String| {
        let _ = fs::remove_dir_all(&base);
        Err(e)
    };
    let plan = match unpack(f, name, &base) {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let (mut ok, mut out, mut no) = (vec![], vec![], vec![]);
    for (_, kind, id) in &plan.roots {
        let dir = base.join(kind).join(id);
        let (title, mut info, fp, img, why): (_, Value, _, _, _);
        // voiture protegee : on peut l'installer ici, pas la partager
        let mut lock = false;
        if *kind == "track" {
            title = friends::track_name(&dir, id);
            info = friends::track_info(&dir);
            fp = friends::track_sig(&dir);
            img = friends::track_image(&dir);
            why = if friends::kunos_track(id) { "map du jeu" } else { "" };
        } else {
            let (n, i, unreadable) = crate::api::car_facts(&dir, id);
            let acd = dir.join("data.acd");
            fp = friends::car_sig(if acd.is_file() { crate::util::code_of_md5(&crate::util::file_md5(&acd)) } else { String::new() }, &dir);
            why = if kunos(id, i["author"].as_str().unwrap_or("")) { "voiture du jeu" } else { "" };
            lock = unreadable;
            (title, info, img) = (n, i, crate::api::preview_in(&dir));
            info["version"] = json!(friends::car_version(&dir));
        }
        // ce qui partira une fois compresse ; un 7z ne le dit pas
        let size = plan.packed.get(&(kind.to_string(), id.clone())).copied().unwrap_or(0);
        let why = if !why.is_empty() { why } else if !friends::safe_item(id) { "nom de dossier avec des accents ou des caractères spéciaux" } else if size > friends::MAX_ZIP { "trop lourd, 2 Go maximum" } else { "" };
        if !why.is_empty() {
            no.push(json!({"name": title, "why": why}));
            let _ = fs::remove_dir_all(&dir);
            continue;
        }
        let pic = img.filter(|p| p.metadata().map_or(false, |m| m.len() < 8_000_000)).and_then(|p| fs::read(p).ok())
            .map(|b| format!("data:image/{};base64,{}", if b.starts_with(b"\x89PNG") { "png" } else { "jpeg" }, base64::engine::general_purpose::STANDARD.encode(b))).unwrap_or_default();
        let ver = info["version"].as_str().unwrap_or("").to_string();
        out.push(json!({"kind": kind, "id": id, "name": title, "size": size, "img": pic, "sig": fp, "zip": tok, "lock": lock, "version": ver}));
        ok.push(Found { kind: kind.to_string(), id: id.clone(), name: title, dir, fp, info });
    }
    if ok.is_empty() {
        let l: Vec<String> = no.iter().map(|x| format!("« {} » : {}", x["name"].as_str().unwrap_or(""), x["why"].as_str().unwrap_or(""))).collect();
        return fail(format!("rien à ajouter dedans ({})", l.join(", ")));
    }
    open_list().lock().unwrap_or_else(|p| p.into_inner()).insert(tok, (base, ok));
    Ok(json!({"mods": out, "no": no}))
}
/// Prend un mod d'une archive ouverte pour l'envoyer ; son dossier sera efface apres l'envoi
pub fn take(tok: &str, kind: &str, id: &str) -> Option<Found> {
    let mut l = open_list().lock().unwrap_or_else(|p| p.into_inner());
    let v = &mut l.get_mut(tok)?.1;
    let i = v.iter().position(|m| m.kind == kind && m.id == id)?;
    Some(v.remove(i))
}
/// Ferme une archive : ce qui n'a pas ete choisi est efface
pub fn close(tok: &str) {
    let Some((base, left)) = open_list().lock().unwrap_or_else(|p| p.into_inner()).remove(tok) else { return };
    for m in left {
        let _ = fs::remove_dir_all(&m.dir);
    }
    tidy_up(&base);
}
fn tidy_up(base: &Path) {
    // remove_dir n'efface qu'un dossier vide : un envoi en cours garde le sien
    for k in ["car", "track"] {
        let _ = fs::remove_dir(base.join(k));
    }
    let _ = fs::remove_dir(base);
}
/// Apres l'envoi
pub fn done(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
    if let Some(b) = dir.parent().and_then(|p| p.parent()).filter(|b| b.file_name().map_or(false, |n| n.to_string_lossy().starts_with(PRE))) {
        tidy_up(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn zip_of(p: &Path, l: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(fs::File::create(p).unwrap());
        for (n, b) in l {
            z.start_file(n.to_string(), zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
    }
    fn v(l: &[&str]) -> Vec<String> {
        l.iter().map(|x| x.to_string()).collect()
    }
    #[test]
    fn trouve_les_mods() {
        let r = roots(&v(&["Pack/content/cars/gt/gt.kn5", "Pack/content/cars/gt/data.acd", "Pack/content/cars/gt/ui/ui_car.json", "Pack/content/tracks/col/col.kn5", "Pack/content/tracks/col/ui/up/ui_track.json", "Pack/content/tracks/col/up/data/surfaces.ini", "Pack/content/fonts/a.png", "lisez.txt"]));
        assert_eq!(r, vec![("Pack/content/cars/gt".to_string(), "car"), ("Pack/content/tracks/col".to_string(), "track")]);
        assert_eq!(roots(&v(&["a.kn5", "data/car.ini"])), vec![(String::new(), "car")]);
        assert_eq!(roots(&v(&["m/m.kn5", "m/data/surfaces.ini"])), vec![("m".to_string(), "track")]);
        assert!(roots(&v(&["x/photo.jpg", "x/data.acd"])).is_empty());
        assert_eq!(stem_id("C:\\dl\\Ma voiture v1.2 (3).zip"), "Ma_voiture_v1.2");
        assert!(tidy("../x").is_none() && tidy("/etc/x").is_none() && tidy("a/c:x").is_none() && tidy("__MACOSX/a").is_none() && tidy("a\\b.ini").as_deref() == Some("a/b.ini"));
    }
    #[test]
    fn ouvre_prend_et_nettoie() {
        let t = std::env::temp_dir().join(format!("actmz-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        fs::create_dir_all(&t).unwrap();
        let z = t.join("a.zip");
        zip_of(&z, &[("content/tracks/col/col.kn5", b"x"), ("content/tracks/col/ui/ui_track.json", br#"{"name":"Le col"}"#), ("content/tracks/col/virus.exe", b"non"), ("content/tracks/col/../../evil.ini", b"non"), ("content/cars/ks_x/x.kn5", b"x"), ("content/cars/ks_x/data/car.ini", b"[HEADER]")]);
        let r = open(&z, "a.zip", |i, _| i == "ks_x").unwrap();
        assert!(r["mods"][0]["size"].as_u64().unwrap() > 0);
        assert_eq!((r["mods"].as_array().unwrap().len(), r["mods"][0]["name"].as_str(), r["no"].as_array().unwrap().len()), (1, Some("Le col"), 1));
        let tok = r["mods"][0]["zip"].as_str().unwrap().to_string();
        let m = take(&tok, "track", "col").unwrap();
        assert!(m.dir.join("col.kn5").is_file() && !m.dir.join("virus.exe").exists() && take(&tok, "track", "col").is_none());
        close(&tok);
        assert!(m.dir.is_dir(), "un envoi en cours garde son dossier");
        done(&m.dir);
        assert!(!std::env::temp_dir().join(format!("{PRE}{tok}")).exists());
        zip_of(&z, &[("a/photo.jpg", b"x")]);
        assert!(open(&z, "a.zip", |_, _| false).unwrap_err().contains("aucune voiture"));
        zip_of(&z, &[("a/b.7z", b"x")]);
        assert!(open(&z, "a.zip", |_, _| false).unwrap_err().contains("archives"));
        let _ = fs::remove_dir_all(&t);
    }
}

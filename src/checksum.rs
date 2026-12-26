//! « Checksum failed » : compare les fichiers du jeu avec ceux que le serveur verifie, et dit lequel bloque.
//!
//! A la connexion, le serveur demande l'empreinte MD5 de quelques fichiers : data.acd de la voiture,
//! collider.kn5, surfaces.ini et models*.ini de la map, system/data/surfaces.ini, et les .kn5 de la map
//! s'il les possede. Un seul fichier different suffit pour etre renvoye.

use base64::Engine;
use serde_json::{json, Value};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Une voiture de ma collection
pub struct Mine {
    pub id: String,
    pub name: String,
    pub orig: PathBuf,
    pub marked: bool,
}

const PREFIX: &str = "ACTCHK1.";
const SHORT: usize = 12;

/// Les gros fichiers (map en .kn5) ne sont relus que s'ils ont change : la verification tourne en continu
fn md5_of(p: &Path) -> String {
    static SEEN: OnceLock<std::sync::Mutex<std::collections::HashMap<PathBuf, (u64, std::time::SystemTime, String)>>> = OnceLock::new();
    let big = std::fs::metadata(p).ok().filter(|m| m.len() > 4 << 20).and_then(|m| Some((m.len(), m.modified().ok()?)));
    let Some((len, at)) = big else { return md5_read(p) };
    let seen = SEEN.get_or_init(Default::default);
    if let Some(x) = seen.lock().unwrap_or_else(|e| e.into_inner()).get(p).filter(|x| x.0 == len && x.1 == at) {
        return x.2.clone();
    }
    let h = md5_read(p);
    if !h.is_empty() {
        seen.lock().unwrap_or_else(|e| e.into_inner()).insert(p.to_path_buf(), (len, at, h.clone()));
    }
    h
}
fn md5_read(p: &Path) -> String {
    let Ok(mut f) = std::fs::File::open(p) else { return String::new() };
    let mut c = md5::Context::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => c.consume(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return String::new(),
        }
    }
    format!("{:x}", c.compute())
}

/// Nom de dossier simple : jamais de chemin, de « .. » ni de lecteur
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 120 && s != "." && s != ".." && !s.contains(['/', '\\', ':', '\0', '*', '?', '"', '<', '>', '|'])
}

/// Chemin relatif d'un fichier que les serveurs verifient, et rien d'autre
fn allowed(rel: &str) -> bool {
    let p: Vec<&str> = rel.split('/').collect();
    if !p.iter().all(|x| plain(x)) {
        return false;
    }
    let map_file = |f: &str| (f.starts_with("models") && f.ends_with(".ini")) || f.to_lowercase().ends_with(".kn5") || f == "surfaces.ini";
    match p.as_slice() {
        ["system", "data", "surfaces.ini"] => true,
        ["content", "cars", _, "data.acd" | "collider.kn5"] => true,
        ["content", "tracks", _, f] => map_file(f),
        ["content", "tracks", _, "data", "surfaces.ini"] => true,
        ["content", "tracks", _, _, "data", "surfaces.ini"] => true,
        _ => false,
    }
}

/// « csp/2144/../H/../ma_map » (version minimum de CSP) designe le dossier « ma_map »
fn track_dir(t: &str) -> String {
    t.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string()
}

fn join(root: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(root.to_path_buf(), |p, x| p.join(x))
}

/// Fichiers verifies par ce serveur ; les .kn5 de la map seulement s'ils existent dans `root`
fn files_for(root: &Path, track: &str, layout: &str, cars: &[String]) -> Vec<String> {
    let mut v = vec!["system/data/surfaces.ini".to_string()];
    let t = track_dir(track);
    if plain(&t) {
        let b = format!("content/tracks/{t}");
        if layout.is_empty() {
            v.push(format!("{b}/data/surfaces.ini"));
            v.push(format!("{b}/models.ini"));
        } else if plain(layout) {
            v.push(format!("{b}/{layout}/data/surfaces.ini"));
            v.push(format!("{b}/models_{layout}.ini"));
        }
        if let Ok(rd) = std::fs::read_dir(join(root, &b)) {
            let mut k: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| {
                // le serveur verifie les models*.ini de TOUS les traces de la map, pas seulement celui qui est joue
                let l = n.to_lowercase();
                l.ends_with(".kn5") || n == "surfaces.ini" || l.starts_with("models") && l.ends_with(".ini")
            }).filter(|n| !v.iter().any(|x| x.rsplit('/').next() == Some(n.as_str()) && x.starts_with(&b) && x.matches('/').count() == 3)).collect();
            k.sort();
            v.extend(k.into_iter().map(|n| format!("{b}/{n}")));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for c in cars {
        if plain(c) && seen.insert(c.to_lowercase()) {
            v.push(format!("content/cars/{c}/data.acd"));
            v.push(format!("content/cars/{c}/collider.kn5"));
        }
    }
    v.retain(|r| allowed(r));
    v
}

fn find<'a>(cars: &'a [Mine], rel: &str) -> Option<&'a Mine> {
    let id = rel.strip_prefix("content/cars/")?.split('/').next()?;
    cars.iter().find(|c| c.id.eq_ignore_ascii_case(id))
}

/// Une ligne du resultat. `srv` = empreinte attendue (complete ou courte), `their_orig` = data.acd d'origine de l'hote
fn row(ac: &Path, cars: &[Mine], rel: &str, srv: &str, their_orig: &str) -> Value {
    let mine_p = join(ac, rel);
    let parts: Vec<&str> = rel.split('/').collect();
    let car = find(cars, rel);
    let (kind, id) = match parts[0] {
        "system" => ("system", ""),
        _ if parts[1] == "cars" => (if rel.ends_with("data.acd") { "car" } else { "collider" }, parts[2]),
        _ => ("track", parts[2]),
    };
    let name = car.map(|c| c.name.clone()).unwrap_or_else(|| id.to_string());
    let same = |a: &str, b: &str| !a.is_empty() && !b.is_empty() && { let n = a.len().min(b.len()); n >= SHORT && a[..n] == b[..n] };
    let (state, why) = if srv.is_empty() {
        ("unchecked", "")
    } else if !mine_p.is_file() {
        let dir = parts.len() > 3 && !join(ac, &parts[..3].join("/")).is_dir();
        // voiture livree avec un dossier data ouvert : elle n'a jamais eu de data.acd, la reinstaller ne changerait rien
        let open = kind == "car" && join(ac, &parts[..3].join("/")).join("data").join("car.ini").is_file();
        ("missing", if dir && parts[0] == "content" { "folder" } else if open { if their_orig.is_empty() { "open" } else { "packed" } } else { "file" })
    } else if same(&md5_of(&mine_p), srv) {
        ("ok", "")
    } else if kind == "car" {
        let mo = car.map(|c| md5_of(&c.orig)).unwrap_or_default();
        let marked = car.map_or(false, |c| c.marked);
        ("diff", if marked && same(&mo, srv) { "tuned_me" } else if same(&mo, their_orig) || (their_orig.is_empty() && marked) { "tune" } else { "mod" })
    } else {
        ("diff", "")
    };
    json!({"file": rel, "kind": kind, "id": id, "name": name, "state": state, "why": why, "tuned": car.map_or(false, |c| c.marked)})
}

fn g<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn cars_of(srv: &Value) -> Vec<String> {
    srv["cars"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Ce que le bouton « Corriger » remplace : jamais une voiture avec des reglages, sinon tous les autres seraient refuses
fn plain_fix(x: &Value) -> bool {
    !matches!(g(x, "why"), "tuned_me" | "tune") && (x["state"] == "diff" || x["state"] == "missing" && (x["kind"] == "track" && g(x, "why") == "file" || g(x, "why") == "open"))
}
/// J'heberge : mes fichiers du jeu contre ceux du dossier du serveur
pub fn check_host(ac: &Path, srv: &Value, cars: &[Mine]) -> Value {
    let root = PathBuf::from(g(srv, "root"));
    let list = files_for(&root, g(srv, "track"), g(srv, "layout"), &cars_of(srv));
    let sums: Vec<String> = list.iter().map(|r| md5_of(&join(&root, r))).collect();
    let rows: Vec<Value> = list.iter().zip(&sums).map(|(r, s)| row(ac, cars, r, s, "")).collect();
    let on_server = sums.iter().any(|s| !s.is_empty());
    json!({"rows": rows, "on_server": on_server, "root": root.to_string_lossy(), "code": make_code(ac, &root, on_server, srv, cars, &list, &sums)})
}

fn make_code(ac: &Path, root: &Path, on_server: bool, srv: &Value, cars: &[Mine], list: &[String], sums: &[String]) -> String {
    // serveur sans fichiers a comparer : on prend ceux du jeu de l'hote
    let list2;
    let (list, sums): (&[String], Vec<String>) = if on_server {
        // voiture absente du dossier du serveur (Content Manager l'y met au lancement) : on compare celle du jeu de l'hote
        let s = list.iter().zip(sums).map(|(r, s)| if s.is_empty() && r.ends_with("/data.acd") { md5_of(&join(ac, r)) } else { s.clone() }).collect();
        (list, s)
    } else {
        list2 = files_for(ac, g(srv, "track"), g(srv, "layout"), &cars_of(srv));
        let s = list2.iter().map(|r| md5_of(&join(ac, r))).collect();
        (&list2, s)
    };
    let f: Vec<Value> = list
        .iter()
        .zip(&sums)
        .filter(|(_, s)| s.len() >= SHORT)
        .take(400)
        .map(|(r, s)| {
            let o = if r.ends_with("/data.acd") { find(cars, r).map(|c| md5_of(&c.orig)).unwrap_or_default() } else { String::new() };
            if o.len() >= SHORT { json!([r, &s[..SHORT], &o[..SHORT]]) } else { json!([r, &s[..SHORT]]) }
        })
        .collect();
    if f.is_empty() {
        return String::new();
    }
    // voitures sans data.acd, ni sur le serveur ni dans le jeu : impossible a comparer, il faut le dire
    let u: Vec<&String> = list.iter().zip(&sums).filter(|(r, s)| s.is_empty() && r.ends_with("/data.acd")).map(|(r, _)| r).take(100).collect();
    let _ = root;
    let j = serde_json::to_vec(&json!({"n": g(srv, "name"), "f": f, "u": u})).unwrap_or_default();
    let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::best());
    if z.write_all(&j).is_err() {
        return String::new();
    }
    z.finish().map(|b| format!("{PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b))).unwrap_or_default()
}

/// Je rejoins un pote : son code contre mes fichiers. Accepte aussi la ligne du log du serveur.
pub fn check_text(ac: &Path, text: &str, cars: &[Mine]) -> Result<Value, String> {
    if text.len() > 200_000 {
        return Err("texte trop long".into());
    }
    if let Some(i) = text.find(PREFIX) {
        let code: String = text[i + PREFIX.len()..].chars().filter(|c| !c.is_whitespace()).take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        let bad = || "code incomplet ou abîmé : recopie-le en entier".to_string();
        let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(code).map_err(|_| bad())?;
        let mut j = vec![];
        flate2::read::DeflateDecoder::new(&raw[..]).take(500_000).read_to_end(&mut j).map_err(|_| bad())?;
        let v: Value = serde_json::from_slice(&j).map_err(|_| bad())?;
        let hex = |s: &str| s.len() == SHORT && s.bytes().all(|b| b.is_ascii_hexdigit());
        let mut rows: Vec<Value> = v["f"]
            .as_array()
            .ok_or_else(bad)?
            .iter()
            .take(400)
            .filter_map(|x| {
                let (r, s, o) = (x[0].as_str()?, x[1].as_str()?, x[2].as_str().unwrap_or(""));
                (allowed(r) && hex(s)).then(|| row(ac, cars, r, s, if hex(o) { o } else { "" }))
            })
            .collect();
        if rows.is_empty() {
            return Err(bad());
        }
        rows.extend(v["u"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|r| r.ends_with("/data.acd") && allowed(r)).take(100).map(|r| row(ac, cars, r, "", "")));
        return Ok(json!({"rows": rows, "name": g(&v, "n").chars().take(80).collect::<String>(), "on_server": true}));
    }
    match last_failure(text) {
        Some((who, file)) => Ok(json!({"log": {"who": who, "file": file, "row": log_row(ac, cars, &file)}})),
        None => Err("ni un code de vérification, ni un message de checksum du serveur".into()),
    }
}

fn log_row(ac: &Path, cars: &[Mine], file: &str) -> Value {
    if !allowed(file) {
        return Value::Null;
    }
    // sans l'empreinte du serveur, on sait seulement quel fichier bloque
    let mut r = row(ac, cars, file, "refuse-par-le-serveur", "");
    if r["state"] == "diff" {
        r["why"] = json!(if r["kind"] == "car" && find(cars, file).map_or(false, |c| c.marked) { "tune" } else if r["kind"] == "car" { "mod" } else { "" });
    }
    r
}

/// Dernier refus ecrit dans un log : (joueur, fichier)
fn last_failure(t: &str) -> Option<(String, String)> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#"(?im)^(.*?)failed checksum (?:for|on) file:?\s*['"]?((?:content|system)[/\\][^'"\r\n]*?\.(?:acd|ini|kn5))"#).unwrap());
    re.captures_iter(t).last().map(|c| {
        let who = c[1].trim().rsplit(']').next().unwrap_or("").trim().chars().take(60).collect();
        (who, c[2].replace('\\', "/"))
    })
}

/// Cherche le dernier refus dans les logs recents (serveur et jeu)
pub fn from_logs(ac: &Path, roots: &[PathBuf], cars: &[Mine]) -> Value {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = vec![];
    let docs = crate::car::home_dir().join("Documents").join("Assetto Corsa").join("logs");
    for d in roots.iter().flat_map(|r| [r.join("logs"), r.clone()]).chain([docs]) {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten().take(2000) {
            let p = e.path();
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if ext != "txt" && ext != "log" {
                continue;
            }
            if let Ok(t) = e.metadata().and_then(|m| if m.is_file() { m.modified() } else { Err(std::io::ErrorKind::Other.into()) }) {
                if t.elapsed().map_or(true, |x| x.as_secs() < 3 * 86400) {
                    files.push((t, p));
                }
            }
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (t, p) in files.into_iter().take(12) {
        let Ok(mut f) = std::fs::File::open(&p) else { continue };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let _ = f.seek(std::io::SeekFrom::Start(len.saturating_sub(1_000_000)));
        let mut b = vec![];
        if f.take(1_100_000).read_to_end(&mut b).is_err() {
            continue;
        }
        if let Some((who, file)) = last_failure(&String::from_utf8_lossy(&b)) {
            let at = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let r = log_row(ac, cars, &file);
            return json!({"who": who, "file": file, "at": at, "row": r});
        }
    }
    Value::Null
}

/// Met mes fichiers sur le serveur (uniquement ceux qui different), l'ancien est garde dans `keep`
pub fn push(ac: &Path, srv: &Value, cars: &[Mine], keep: &Path, tunes: bool) -> Result<Vec<String>, String> {
    let root = PathBuf::from(g(srv, "root"));
    let r = check_host(ac, srv, cars);
    let mut done = vec![];
    for x in r["rows"].as_array().into_iter().flatten().filter(|x| plain_fix(x) || tunes && x["state"] == "diff") {
        let rel = g(x, "file");
        let (src, dst) = (join(ac, rel), join(&root, rel));
        if let (Ok(a), Ok(b)) = (src.canonicalize(), dst.canonicalize()) {
            if a == b {
                continue;
            }
        }
        let bak = join(keep, rel);
        let e = |e: std::io::Error| format!("{rel} : {e} (le serveur est peut-être ouvert, ferme-le et réessaie)");
        if let Some(d) = bak.parent() {
            std::fs::create_dir_all(d).map_err(e)?;
        }
        std::fs::copy(&dst, &bak).map_err(e)?;
        if x["state"] == "missing" {
            // reste d'une ancienne version de la map ou de la voiture : plus personne ne l'a, il bloquerait tout le monde
            std::fs::remove_file(&dst).map_err(e)?;
            done.push(rel.to_string());
            continue;
        }
        // copie a cote puis remplacement : jamais un fichier a moitie ecrit
        let tmp = dst.with_extension("acttmp");
        if let Err(er) = std::fs::copy(&src, &tmp).and_then(|_| std::fs::rename(&tmp, &dst)) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e(er));
        }
        done.push(rel.to_string());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn w(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }
    fn states(v: &Value) -> Vec<String> {
        v["rows"].as_array().unwrap().iter().filter(|r| r["state"] != "ok" && r["state"] != "unchecked").map(|r| format!("{} {} {}", g(r, "file"), g(r, "state"), g(r, "why"))).collect()
    }

    #[test]
    fn finds_the_blocking_file_and_fixes_it() {
        let d = std::env::temp_dir().join(format!("actchk{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (ac, sv, pote) = (d.join("ac"), d.join("ac").join("server"), d.join("pote"));
        for r in [&ac, &sv, &pote] {
            w(&r.join("system/data/surfaces.ini"), "sys");
            w(&r.join("content/tracks/map/fwd/data/surfaces.ini"), "S");
            w(&r.join("content/tracks/map/models_fwd.ini"), "M");
            w(&r.join("content/cars/a/data.acd"), "orig-a");
            w(&r.join("content/cars/b/data.acd"), "orig-b");
        }
        w(&ac.join("content/tracks/map/map.kn5"), "gros");
        w(&ac.join("content/cars/a/data.acd"), "tune-a");
        w(&d.join("orig/a"), "orig-a");
        let srv = json!({"name": "Test", "root": sv.to_string_lossy(), "track": "csp/2144/../map", "layout": "fwd", "cars": ["a", "b", "../x"]});
        let me = |ac: &Path, orig: PathBuf, marked: bool| vec![Mine { id: "a".into(), name: "A".into(), orig, marked }, Mine { id: "b".into(), name: "B".into(), orig: ac.join("content/cars/b/data.acd"), marked: false }];
        let mine = me(&ac, d.join("orig/a"), true);
        let r = check_host(&ac, &srv, &mine);
        assert_eq!(states(&r), ["content/cars/a/data.acd diff tuned_me"]);
        // les .kn5 ne comptent que si le serveur les a
        assert!(!r["rows"].as_array().unwrap().iter().any(|x| g(x, "file").ends_with("map.kn5")));
        assert_eq!(push(&ac, &srv, &mine, &d.join("keep"), true).unwrap(), ["content/cars/a/data.acd"]);
        assert_eq!(std::fs::read_to_string(d.join("keep/content/cars/a/data.acd")).unwrap(), "orig-a");
        let r = check_host(&ac, &srv, &mine);
        assert!(states(&r).is_empty());
        // le pote a le meme mod mais d'origine, et une map modifiee
        w(&pote.join("content/tracks/map/fwd/data/surfaces.ini"), "S+");
        std::fs::remove_dir_all(pote.join("content/cars/b")).unwrap();
        let his = me(&pote, pote.join("content/cars/a/data.acd"), false);
        let msg = format!("tiens : {} \n", g(&r, "code"));
        assert_eq!(states(&check_text(&pote, &msg, &his).unwrap()), ["content/tracks/map/fwd/data/surfaces.ini diff ", "content/cars/a/data.acd diff tune", "content/cars/b/data.acd missing folder"]);
        assert!(check_text(&pote, &g(&r, "code")[..60], &his).is_err());
        // vieux fichiers d'un AUTRE trace restes sur le serveur : vus, puis corriges
        w(&ac.join("content/tracks/map/models_rev.ini"), "neuf");
        w(&sv.join("content/tracks/map/models_rev.ini"), "vieux");
        w(&sv.join("content/tracks/map/models_parti.ini"), "reste");
        let r = check_host(&ac, &srv, &mine);
        assert_eq!(states(&r), ["content/tracks/map/models_parti.ini missing file", "content/tracks/map/models_rev.ini diff "]);
        assert_eq!(push(&ac, &srv, &mine, &d.join("keep2"), false).unwrap().len(), 2);
        assert!(states(&check_host(&ac, &srv, &mine)).is_empty() && d.join("keep2/content/tracks/map/models_parti.ini").is_file());
        // voiture remplacee par une version sans data.acd : celui de l'ancienne reste sur le serveur
        w(&ac.join("content/cars/p/data/car.ini"), "ouvert");
        w(&sv.join("content/cars/p/data.acd"), "ancienne");
        let mut sp = srv.clone();
        sp["cars"] = json!(["p"]);
        assert_eq!(states(&check_host(&ac, &sp, &mine)), ["content/cars/p/data.acd missing open"]);
        assert_eq!(push(&ac, &sp, &mine, &d.join("keep3"), false).unwrap(), ["content/cars/p/data.acd"]);
        assert!(states(&check_host(&ac, &sp, &mine)).is_empty() && !sv.join("content/cars/p/data.acd").exists() && d.join("keep3/content/cars/p/data.acd").is_file() && ac.join("content/cars/p/data/car.ini").is_file());
        // l'hote a fait « Pack data » : c'est au pote de prendre sa version
        w(&ac.join("content/cars/p/data.acd"), "emballe");
        w(&pote.join("content/cars/p/data/car.ini"), "ouvert");
        let mp = vec![Mine { id: "p".into(), name: "P".into(), orig: ac.join("content/cars/p/data.acd"), marked: false }];
        let v = check_host(&ac, &sp, &mp);
        assert!(states(&check_text(&pote, v["code"].as_str().unwrap(), &[]).unwrap()).contains(&"content/cars/p/data.acd missing packed".to_string()));
        std::fs::remove_file(ac.join("content/cars/p/data.acd")).unwrap();
        // voiture pas encore dans le dossier du serveur : comparee quand meme ; sans data.acd nulle part : nommee, pas « identique »
        let srv2 = json!({"name": "T2", "root": sv.to_string_lossy(), "track": "map", "layout": "fwd", "cars": ["c", "nue"]});
        w(&ac.join("content/cars/c/data.acd"), "hote");
        w(&pote.join("content/cars/c/data.acd"), "autre");
        w(&ac.join("content/cars/nue/data/car.ini"), "x");
        let v = check_text(&pote, g(&check_host(&ac, &srv2, &mine), "code"), &his).unwrap();
        assert!(states(&v).contains(&"content/cars/c/data.acd diff mod".to_string()));
        assert!(v["rows"].as_array().unwrap().iter().any(|x| g(x, "id") == "nue" && g(x, "state") == "unchecked"));
        // logs d'AssettoServer et d'Emperor
        for l in ["2026-12-24 10:00:00.000 +04:00 [INF] Brice failed checksum for file content/cars/a/data.acd", "level=warning msg=\"Car: 15 failed checksum on file 'content/cars/a/data.acd'. Kicking from server.\""] {
            assert_eq!(check_text(&ac, l, &mine).unwrap()["log"]["file"], "content/cars/a/data.acd");
        }
        assert!(!allowed("content/cars/../data.acd") && !allowed("content/cars/a/../../x") && !allowed("C:/x") && !allowed("content/cars/a/data.txt"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

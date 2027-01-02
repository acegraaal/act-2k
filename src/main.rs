#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! AC Car Tuner : reglages physiques des voitures d'Assetto Corsa.
//! Un serveur local (127.0.0.1 uniquement, jeton par lancement) sert l'interface,
//! affichee dans une fenetre native (WebView2 sous Windows).

mod api;
mod car;
mod checksum;
mod limits;
mod sim;
mod sound;
mod kn5;
mod live;
mod core;
mod friends;
mod modzip;
mod part;
mod place;
mod platform;
mod report;
mod update;
mod util;

use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const UI: &str = include_str!("../ui/index.html");
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const ICON_ICO: &[u8] = include_bytes!("../assets/icon.ico");

struct Args {
    no_window: bool,
    port: u16,
    ac_path: Option<PathBuf>,
    data_dir: Option<PathBuf>,
    reset_all: bool,
    portable: bool,
    updated: bool,
}

fn parse_args() -> Args {
    let mut a = Args { no_window: false, port: 0, ac_path: None, data_dir: None, reset_all: false, portable: false, updated: false };
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < v.len() {
        match v[i].as_str() {
            "--no-window" | "--no-browser" => a.no_window = true,
            "--reset-all" => a.reset_all = true,
            "--portable" => a.portable = true,
            "--updated" => a.updated = true,
            "--port" if i + 1 < v.len() => {
                a.port = v[i + 1].parse().unwrap_or(0);
                i += 1;
            }
            "--ac-path" if i + 1 < v.len() => {
                a.ac_path = Some(PathBuf::from(&v[i + 1]));
                i += 1;
            }
            "--data-dir" if i + 1 < v.len() => {
                a.data_dir = Some(PathBuf::from(&v[i + 1]));
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    a
}

struct Shared {
    svc: Mutex<api::Service>,
    /// dossier de donnees et dossier du jeu, lisibles sans attendre `svc` (occupe pendant la lecture des voitures)
    store: car::Store,
    ac: Mutex<PathBuf>,
    token: String,
    port: Mutex<u16>,
    last_ping: Mutex<Instant>,
    win: Mutex<Option<Box<dyn Fn(platform::WinMsg) + Send + Sync>>>,
    /// dernier modele 3D lu : (chemin, date, contenu)
    model: Mutex<Option<(PathBuf, Option<std::time::SystemTime>, Arc<kn5::Model>)>>,
}
impl Shared {
    fn ac(&self) -> PathBuf {
        self.ac.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
    fn model(&self, p: &std::path::Path) -> Result<Arc<kn5::Model>, String> {
        let t = std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let mut c = self.model.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((q, u, m)) = c.as_ref() {
            if q == p && *u == t {
                return Ok(m.clone());
            }
        }
        *c = None;
        let m = Arc::new(kn5::load(p)?);
        *c = Some((p.to_path_buf(), t, m.clone()));
        Ok(m)
    }
}

fn token() -> String {
    use rand::Rng;
    const C: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut r = rand::thread_rng();
    (0..32).map(|_| C[r.gen_range(0..C.len())] as char).collect()
}

fn header(req: &tiny_http::Request, name: &str) -> String {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string()).unwrap_or_default()
}

fn respond(req: tiny_http::Request, code: u16, body: Vec<u8>, ctype: &str, extra: &[(&str, &str)]) {
    let mut r = tiny_http::Response::from_data(body).with_status_code(code);
    let mut hs = vec![("Content-Type", ctype), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff")];
    for (k, v) in extra {
        if *k == "Cache-Control" {
            hs.retain(|(a, _)| *a != "Cache-Control");
        }
        hs.push((k, v));
    }
    for (k, v) in hs {
        if let Ok(h) = tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()) {
            r.add_header(h);
        }
    }
    let _ = req.respond(r);
}

fn json_resp(req: tiny_http::Request, code: u16, v: &Value) {
    respond(req, code, serde_json::to_vec(v).unwrap_or_default(), "application/json; charset=utf-8", &[]);
}

fn data_root(sh: &Arc<Shared>) -> PathBuf {
    sh.store.root.clone()
}

fn roots(sh: &Shared) -> (PathBuf, PathBuf) {
    (sh.store.root.clone(), sh.ac())
}

fn route(sh: &Arc<Shared>, name: &str, b: &Value) -> Result<Value, api::ApiError> {
    use api::ApiError as E;
    match name {
        "ping" => {
            *sh.last_ping.lock().unwrap() = Instant::now();
            return Ok(json!({}));
        }
        "quit" => {
            let sh2 = sh.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                if let Some(w) = sh2.win.lock().unwrap().as_ref() {
                    w(platform::WinMsg::Quit);
                }
                std::thread::sleep(Duration::from_millis(500));
                std::process::exit(0);
            });
            return Ok(json!({}));
        }
        "update_check" => return Ok(update::check()),
        "update_list" => {
            return update::releases()
                .map(|l| json!({"releases": l, "current": VERSION, "repo": update::repo()}))
                .map_err(E);
        }
        "win_theme" => {
            let c = |k: &str| b.get(k).and_then(|v| v.as_str()).and_then(platform::hex_rgb);
            if let (Some(bar), Some(text), Some(bg)) = (c("bar"), c("text"), c("bg")) {
                if let Some(w) = sh.win.lock().unwrap().as_ref() {
                    w(platform::WinMsg::Theme([bar, text, bg]));
                }
            }
            return Ok(json!({}));
        }
        "update_install" => {
            let tag = b.get("tag").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let v = update::install(&tag).map_err(|e| E(format!("Mise à jour impossible : {e}")))?;
            let sh2 = sh.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(600));
                update::spawn_new();
                if let Some(w) = sh2.win.lock().unwrap().as_ref() {
                    w(platform::WinMsg::Quit);
                }
                std::thread::sleep(Duration::from_millis(400));
                std::process::exit(0);
            });
            return Ok(json!({"version": v}));
        }
        // archives lues hors du verrou : l'app reste fluide
        "sound_downloads" => {
            let l: Vec<String> = sound::downloads(&platform::downloads_dir()).into_iter().map(|x| x.1).collect();
            return Ok(json!({"files": l}));
        }
        "sound_lib" => {
            let r = roots(sh).0;
            return Ok(json!({"lib": sound::library(&r), "on": sound::used(&r)}));
        },
        "sound_get" => {
            let (root, ac) = roots(sh);
            return sound::import_download(&root, &ac, &platform::downloads_dir(), b.get("name").and_then(|v| v.as_str()).unwrap_or("")).map_err(E);
        }
        "sound_delete" | "sound_rename" => {
            let (root, _) = roots(sh);
            let g = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("");
            if name == "sound_delete" { sound::remove(&root, g("key")) } else { sound::rename_sound(&root, g("key"), g("name")) }.map_err(E)?;
            return Ok(json!({"lib": sound::library(&root)}));
        }
        "fr_status" => return Ok(friends::status(&data_root(sh), b.get("cache").and_then(|v| v.as_bool()).unwrap_or(false))),
        "fr_health" => return Ok(friends::health(&data_root(sh))),
        "fr_server" => return friends::set_server(&data_root(sh), b.get("url").and_then(|v| v.as_str()).unwrap_or("")).map_err(E),
        "fr_auth" => {
            let g = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            return friends::auth(&data_root(sh), &g("mode"), g("name").trim(), &g("password"), &g("code")).map_err(E);
        }
        "fr_logout" => return Ok(friends::logout(&data_root(sh))),
        "fr_stats" => return Ok(friends::ac_stats()),
        "fr_jobs" => return Ok(json!({"jobs": friends::jobs_list()})),
        "fr_place" => {
            // range une voiture telechargee : dans AC, dans le dossier prefere, ou dans un dossier a choisir
            let (root, ac) = roots(sh);
            let key = b.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let mode = b.get("mode").and_then(|v| v.as_str()).unwrap_or("");
            let folder = match Some(mode) {
                Some("install") | Some("replace") | Some("sound") => None,
                Some("folder") => {
                    let d = PathBuf::from(b.get("folder").and_then(|v| v.as_str()).unwrap_or(""));
                    if !d.is_dir() {
                        return Err(E("ce dossier n'existe plus".into()));
                    }
                    Some(d)
                }
                _ => match platform::pick_folder("Où enregistrer la voiture ?") {
                    Some(d) => Some(d),
                    None => return Ok(json!({"cancelled": true})),
                },
            };
            return friends::place_received(&root, &ac, key, folder, mode).map_err(E);
        }
        "pick_dir" => {
            return Ok(match platform::pick_folder("Choisis un dossier") {
                Some(d) => json!({"path": d.to_string_lossy()}),
                None => json!({"cancelled": true}),
            });
        }
        "mod_version" => {
            // version ecrite dans la fiche du mod installe
            let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
            if !friends::safe_item(id) {
                return Ok(json!({"version": ""}));
            }
            let track = b.get("kind").and_then(|v| v.as_str()) == Some("track");
            let d = sh.ac().join("content").join(if track { "tracks" } else { "cars" }).join(id);
            return Ok(json!({"version": if track { friends::track_info(&d)["version"].clone() } else { json!(friends::car_version(&d)) }}));
        }
        "mod_dir" => {
            // dossier d'une voiture ou d'une map du jeu ; sans nom : celui qui les contient toutes
            let id = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let sub = if b.get("kind").and_then(|v| v.as_str()) == Some("track") { "tracks" } else { "cars" };
            let mut d = sh.ac().join("content").join(sub);
            if b.get("kind").and_then(|v| v.as_str()) == Some("old") {
                // copies des mods remplaces par une autre version
                let d = sh.svc.lock().unwrap_or_else(|p| p.into_inner()).store.root.join("backups").join("remplacees");
                if !d.is_dir() {
                    return Err(E("aucune ancienne version pour l'instant".into()));
                }
                platform::open_folder(&d);
                return Ok(json!({}));
            }
            if !id.is_empty() {
                // un simple nom de dossier, jamais un chemin
                if id == "." || id == ".." || id.contains(['/', '\\', ':', '\0']) {
                    return Err(E("dossier invalide".into()));
                }
                d = d.join(id);
            }
            if !d.is_dir() {
                return Err(E("dossier introuvable : actualise la liste".into()));
            }
            platform::open_folder(&d);
            return Ok(json!({}));
        }
        "cm_join" => {
            // ouvre Content Manager sur l'ecran « rejoindre ce serveur »
            let host = b.get("host").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            let port = b.get("port").and_then(|v| v.as_u64()).unwrap_or(0);
            let ok = !host.is_empty() && host.len() <= 100 && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c)) && (1..=65535).contains(&port);
            if !ok {
                return Err(E("adresse du serveur invalide".into()));
            }
            platform::open_cm(&format!("acmanager://race/online/join?ip={host}&httpPort={port}"));
            return Ok(json!({}));
        }
        // serveur de jeu qui tourne ici ; `tell` : le dire tout de suite aux groupes choisis
        "live_mine" => {
            let list = live_here(sh);
            if b.get("tell").and_then(|v| v.as_bool()) == Some(true) {
                live_tell(sh, &list, b.get("gone").and_then(|v| v.as_i64()));
            }
            let nets: Vec<Value> = live::nets().into_iter().map(|(n, ip, auto)| json!({"name": n, "ip": ip, "auto": auto})).collect();
            return Ok(json!({"servers": list, "nets": nets}));
        }
        "ac_servers" => {
            let (ac, extra) = {
                let s = sh.svc.lock().unwrap_or_else(|p| p.into_inner());
                let cfg = s.store.load_config();
                let d = cfg.get("prefs").and_then(|p| p.get("serverDir")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                (s.ac_path.clone(), if d.is_empty() { None } else { Some(PathBuf::from(d)) })
            };
            return Ok(json!({"servers": friends::ac_servers(&ac, extra.as_deref())}));
        }
        "chk" | "chk_push" => {
            let (ac, extra, root, cars) = {
                let mut s = sh.svc.lock().unwrap_or_else(|p| p.into_inner());
                let cfg = s.store.load_config();
                let d = cfg.get("prefs").and_then(|p| p.get("serverDir")).and_then(|v| v.as_str()).unwrap_or("").trim().trim_matches('"').to_string();
                (s.ac_path.clone(), if d.is_empty() { None } else { Some(PathBuf::from(d)) }, s.store.root.clone(), s.checksum_cars())
            };
            let g = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("");
            if !g("text").is_empty() {
                return checksum::check_text(&ac, g("text"), &cars).map_err(E);
            }
            let list = friends::ac_servers(&ac, extra.as_deref());
            // le serveur est toujours repris de la liste lue sur le disque, jamais d'un chemin envoye par la page
            let i = b.get("server").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let srv = list.get(i).filter(|s| g("folder").is_empty() || s["folder"].as_str() == Some(g("folder")));
            if name == "chk_push" {
                let srv = srv.ok_or_else(|| E("serveur introuvable".into()))?;
                let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                return checksum::push(&ac, srv, &cars, &root.join("backups_serveur").join(t.to_string()), b.get("safe").and_then(|v| v.as_bool()) != Some(true)).map(|d| json!({"done": d})).map_err(E);
            }
            let mut roots: Vec<PathBuf> = vec![ac.join("server")];
            roots.extend(extra);
            let mut out = srv.map(|s| checksum::check_host(&ac, s, &cars)).unwrap_or(json!({}));
            out["servers"] = json!(list);
            // verification continue : sans relire les logs a chaque fois
            if b.get("quick").and_then(|v| v.as_bool()) != Some(true) {
                out["log"] = checksum::from_logs(&ac, &roots, &cars);
            }
            return Ok(out);
        }
        "fr_cancel_all" => {
            let kinds: Vec<&str> = b.get("kinds").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()).collect();
            return Ok(json!({"count": friends::cancel_all(&roots(sh).0, &kinds)}));
        }
        "fr_cancel" => return Ok(json!({"ok": friends::cancel_job(&data_root(sh), b.get("key").and_then(|v| v.as_str()).unwrap_or(""))})),
        "fr_history" => return Ok(json!({"history": friends::history(&data_root(sh))})),
        "fr_history_clear" => {
            friends::history_clear(&data_root(sh));
            return Ok(json!({}));
        }
        "fr_open_place" => {
            // seulement un emplacement present dans l'historique
            let want = b.get("place").and_then(|v| v.as_str()).unwrap_or("");
            let h = friends::history(&data_root(sh));
            if !want.is_empty() && h.as_array().map_or(false, |a| a.iter().any(|x| x["place"].as_str() == Some(want))) {
                let p = PathBuf::from(want);
                let dir = if p.is_dir() { p } else { p.parent().map(|x| x.to_path_buf()).unwrap_or_default() };
                if dir.is_dir() {
                    platform::open_folder(&dir);
                    return Ok(json!({}));
                }
            }
            return Err(E("emplacement introuvable (déplacé ou supprimé ?)".into()));
        }
        "fr_send_car" => {
            let g = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let (root, dir, name) = {
                let mut s = sh.svc.lock().unwrap_or_else(|p| p.into_inner());
                let list = s.collection_list();
                let id = g("car_id");
                let Some((_, name, _, live)) = list.into_iter().find(|(cid, _, _, _)| *cid == id) else { return Err(E("voiture introuvable".into())) };
                (s.store.root.clone(), live.parent().map(|p| p.to_path_buf()).unwrap_or_default(), name)
            };
            let mut to: Vec<(String, i64)> = b.get("targets").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|t| Some((t["to"].as_str()?.to_string(), t["group"].as_i64().unwrap_or(0)))).take(60).collect();
            if to.is_empty() && !g("to").is_empty() {
                to.push((g("to"), 0));
            }
            if to.is_empty() {
                return Err(E("choisis au moins une personne".into()));
            }
            // son : "" = sans, "avec" = joint a la voiture, "seul" = juste le son
            let son = match g("sound").as_str() { "seul" => friends::Son::Seul, "avec" => friends::Son::Avec, _ => friends::Son::Sans };
            return Ok(friends::send_car(root, to, g("car_id"), name, dir, son));
        }
        "drive_add" => {
            let group = b.get("group").and_then(|v| v.as_i64()).unwrap_or(0);
            let want: Vec<(String, String, String, String, bool, bool, Option<String>)> = b.get("items").and_then(|v| v.as_array()).into_iter().flatten().take(500).map(|t| {
                let g = |k: &str| t[k].as_str().unwrap_or("").to_string();
                (g("kind"), g("id"), g("pic"), g("zip"), t["share"].as_bool() != Some(false), t["here"].as_bool() == Some(true), t["note"].as_str().map(String::from))
            }).collect();
            let tips: std::collections::HashMap<String, Value> = b.get("items").and_then(|v| v.as_array()).into_iter().flatten().filter(|t| t["kind"] == "sound" || t["kind"] == "preset").filter_map(|t| Some((t["id"].as_str()?.to_string(), t["tips"].clone()))).collect();
            let mut alone = std::collections::HashMap::new();
            let (root, ac, cars, joined) = {
                let mut s = sh.svc.lock().unwrap_or_else(|p| p.into_inner());
                // presets choisis pour partir avec leur voiture
                let mut j = std::collections::HashMap::new();
                for t in b.get("items").and_then(|v| v.as_array()).into_iter().flatten().filter(|t| t["kind"] == "car") {
                    if let (Some(id), Some(p)) = (t["id"].as_str(), t["preset"].as_str().filter(|p| !p.is_empty())) {
                        j.insert(id.to_string(), api::preset_to_join(&s.store, p, id).map_err(E)?);
                    }
                }
                for t in b.get("items").and_then(|v| v.as_array()).into_iter().flatten().filter(|t| t["kind"] == "preset") {
                    if let (Some(k), Some(n)) = (t["id"].as_str(), t["preset"].as_str()) {
                        alone.insert(k.to_string(), api::preset_alone(&s.store, n, k).map_err(E)?);
                    }
                }
                (s.store.root.clone(), s.ac_path.clone(), s.drive_cars(), j)
            };
            let maps = if want.iter().any(|w| w.0 == "track" && w.3.is_empty()) { friends::tracks(&ac) } else { vec![] };
            let items: Vec<friends::DriveItem> = want.into_iter().filter_map(|(kind, id, pic, zip, share, here, note)| {
                if !zip.is_empty() {
                    let m = modzip::take(&zip, &kind, &id)?;
                    return Some(friends::DriveItem { kind, id, name: m.name, dir: m.dir, fp: m.fp, info: m.info, pic, tmp: true, share, here: here || !share, preset: None, note, tips: Value::Null, base: Value::Null });
                }
                if kind == "preset" {
                    let (name, info, raw) = alone.remove(&id)?;
                    let tip = tips.get(&id).cloned().unwrap_or(Value::Null);
                    return Some(friends::DriveItem { name, fp: id.clone(), info, kind, id, dir: Default::default(), pic, tmp: false, share: true, here: false, preset: Some(raw), note, tips: tip, base: Value::Null });
                }
                if kind == "sound" {
                    let (name, from, dir) = sound::shared(&root, &id)?;
                    let tip = tips.get(&id).cloned().unwrap_or(Value::Null);
                    // « place » : la voiture prevue par le mod, pour conseiller les bonnes chez les potes
                    return Some(friends::DriveItem { name, fp: id.clone(), info: if from.is_empty() { json!({}) } else { json!({"place": from}) }, kind, id, dir, pic: String::new(), tmp: false, share: true, here: false, preset: None, note, tips: tip, base: Value::Null });
                }
                if kind == "track" {
                    let t = maps.iter().find(|t| t["id"].as_str() == Some(&id) && t["kunos"].as_bool() != Some(true))?;
                    let dir = ac.join("content").join("tracks").join(&id);
                    return Some(friends::DriveItem { name: t["name"].as_str().unwrap_or(&id).into(), fp: t["sig"].as_str().unwrap_or("").into(), info: friends::track_info(&dir), kind, id, dir, pic, tmp: false, share: true, here: false, preset: None, note, tips: Value::Null, base: Value::Null });
                }
                let (_, name, orig, dir, mut info) = cars.iter().find(|c| c.0 == id)?.clone();
                info["version"] = json!(friends::car_version(&dir));
                let fp = friends::car_sig(if orig.is_file() { util::code_of_md5(&util::file_md5(&orig)) } else { String::new() }, &dir);
                let preset = joined.get(&id).map(|(n, p)| { info["preset"] = json!(n); p.clone() });
                Some(friends::DriveItem { kind: "car".into(), id, name, dir, fp, info, pic, tmp: false, share: true, here: false, preset, note, tips: Value::Null, base: Value::Null })
            }).collect();
            let mut items = items;
            for t in b.get("items").and_then(|v| v.as_array()).into_iter().flatten().filter(|t| t["base"].is_object()) {
                if let Some(i) = items.iter_mut().find(|i| t["kind"] == i.kind.as_str() && t["id"] == i.id.as_str()) {
                    i.base = t["base"].clone();
                }
            }
            if items.is_empty() {
                return Err(E("rien à ajouter".into()));
            }
            return Ok(friends::drive_add(root, ac, group, items));
        }
        "mod_zip_close" => {
            for t in b.get("zips").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|t| t.as_str()) {
                modzip::close(t);
            }
            return Ok(json!({"ok": true}));
        }
        // ce qui change entre ce PC et le groupe, sans rien telecharger : pour envoyer (« put ») ou pour installer
        "drive_diff" => {
            let (root, ac) = roots(sh);
            let it = b.get("item").cloned().unwrap_or(Value::Null);
            return friends::drive_diff(&root, &ac, &it, b.get("put").and_then(|v| v.as_bool()).unwrap_or(false)).map_err(E);
        }
        "drive_get" => {
            let (root, ac) = roots(sh);
            let items = b.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            return Ok(friends::drive_get(root, ac, items, b.get("replace").and_then(|v| v.as_bool()).unwrap_or(false)));
        }
        "fr_receive" => {
            let t = b.get("transfer").cloned().unwrap_or(json!({}));
            let (root, ac) = roots(sh);
            let dest = match b.get("mode").and_then(|v| v.as_str()) {
                Some("save") => match platform::pick_folder("Où enregistrer la voiture ?") {
                    Some(d) => friends::Dest::Folder(d),
                    None => return Ok(json!({"cancelled": true})),
                },
                Some("folder") => {
                    let d = PathBuf::from(b.get("folder").and_then(|v| v.as_str()).unwrap_or(""));
                    if !d.is_dir() {
                        return Err(E("le dossier choisi pour les voitures reçues n'existe plus : change-le dans Paramètres".into()));
                    }
                    friends::Dest::Folder(d)
                }
                Some("ask") => friends::Dest::Ask,
                Some("sound") => friends::Dest::Sound,
                _ => friends::Dest::Install,
            };
            let r = friends::receive_car(root, ac, t, dest);
            if let Some(e) = r.get("error").and_then(|v| v.as_str()) {
                return Err(E(e.to_string()));
            }
            return Ok(r);
        }
        "fr" => {
            let g = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            let body = b.get("body").cloned().filter(|v| v.is_object()).unwrap_or(json!({}));
            return friends::call(&data_root(sh), &g("method"), &g("path"), &body).map_err(E);
        }
        "fr_sync" => {
            // liste locale (sous verrou), codes de version calcules ensuite sans bloquer l'app
            let (root, ac, list) = {
                let mut s = sh.svc.lock().unwrap_or_else(|p| p.into_inner());
                let list = s.collection_list();
                (s.store.root.clone(), s.ac_path.clone(), list)
            };
            let known = util::Md5Cache::open(root.join("empreintes.json"));
            let cars: Vec<Value> = util::par_map(&list, |(id, name, orig, live)| {
                    let code = |p: &PathBuf| util::code_of_md5(&known.md5(p));
                    let (fp, lv) = (code(&orig), if live != orig { code(&live) } else { String::new() });
                    let sig = friends::car_sig(fp.clone(), &ac.join("content").join("cars").join(&id));
                    let set = friends::mod_set("car", &fp, &ac.join("content").join("cars").join(&id));
                    let mut e = json!({"id": id, "name": name, "fp": fp, "sig": sig, "set": set, "mt": friends::mod_time(&ac.join("content").join("cars").join(&id))});
                    if !lv.is_empty() && lv != fp {
                        e["lv"] = json!(lv);
                    }
                    e
                });
            known.save();
            let coll = json!({"cars": cars, "tracks": friends::tracks(&ac)});
            let up = if b.get("upload").and_then(|v| v.as_bool()).unwrap_or(true) { {
                // la liste envoyee n'a pas besoin du detail des fichiers
                let mut c = coll.clone();
                for k in ["cars", "tracks"] {
                    for e in c[k].as_array_mut().into_iter().flatten() {
                        if let Some(o) = e.as_object_mut() {
                            o.remove("set");
                            o.remove("mt");
                        }
                    }
                }
                friends::sync_collection(&root, &c)
            } } else { json!({}) };
            return Ok(json!({"local": coll, "upload": up}));
        }
        "open_url" => {
            platform::open_url(b.get("url").and_then(|v| v.as_str()).unwrap_or(""));
            return Ok(json!({}));
        }
        "bug_folder" => {
            let d = data_root(sh).join("rapports");
            let _ = std::fs::create_dir_all(&d);
            match b.get("file").and_then(|v| v.as_str()).filter(|f| report::ours(f)).map(|f| d.join(f)).filter(|p| p.is_file()) {
                Some(p) => platform::reveal(&p),
                None => platform::open_folder(&d),
            }
            return Ok(json!({}));
        }
        "bug_send" => {
            let root = data_root(sh);
            let f = b.get("file").and_then(|v| v.as_str()).filter(|f| report::ours(f)).ok_or_else(|| E("rapport introuvable".into()))?;
            friends::send_report(&root, &root.join("rapports").join(f), b).map_err(E)?;
            return Ok(json!({}));
        }
        "bug_progress" => return Ok(json!({"pct": friends::REPORT_PCT.load(std::sync::atomic::Ordering::Relaxed)})),
        "fr_report_get" => {
            let g = |k: &str| b.get(k).and_then(|v| v.as_str()).unwrap_or("");
            let p = friends::get_report(&data_root(sh), b.get("id").and_then(|v| v.as_i64()).unwrap_or(0), g("from"), g("sha")).map_err(E)?;
            platform::reveal(&p);
            return Ok(json!({"file": p.file_name().map(|n| n.to_string_lossy().to_string())}));
        }
        "open_data" => {
            platform::open_folder(&sh.svc.lock().unwrap().store.root);
            return Ok(json!({}));
        }
        "shortcuts" => {
            let exe = std::env::current_exe().map_err(|e| E(e.to_string()))?;
            return Ok(json!({"paths": platform::make_shortcuts(&exe)}));
        }
        "uninstall" => {
            {
                let mut s = sh.svc.lock().unwrap();
                if b.get("reset").and_then(|v| v.as_bool()).unwrap_or(false) {
                    let api::Service { cars, store, .. } = &mut *s;
                    car::forget_all(cars, store);
                }
            }
            platform::uninstall();
            let sh2 = sh.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(600));
                if let Some(w) = sh2.win.lock().unwrap().as_ref() {
                    w(platform::WinMsg::Quit);
                }
                std::process::exit(0);
            });
            return Ok(json!({}));
        }
        _ => {}
    }
    let mut s = sh.svc.lock().unwrap_or_else(|p| p.into_inner());
    match name {
        "init" => s.api_init(b),
        "set_path" => {
            let r = s.api_set_path(b);
            *sh.ac.lock().unwrap_or_else(|p| p.into_inner()) = s.ac_path.clone();
            r
        }
        "rescan" => s.api_rescan(b),
        "open" => s.api_open(b),
        "curve" => s.api_curve(b),
        "file" => s.api_file(b),
        "apply" => s.api_apply(b),
        "preset_install_acd" => s.api_preset_install_acd(b),
        "reset" => s.api_reset(b),
        "pack_data" => s.api_pack_data(b),
        "online" => s.api_online(b),
        "solo" => s.api_solo(b),
        "forget" => s.api_forget(b),
        "preset_save" => s.api_preset_save(b),
        "preset_load" => s.api_preset_load(b),
        "preset_delete" => s.api_preset_delete(b),
        "preset_rename" => s.api_preset_rename(b),
        "preset_export" => s.api_preset_export(b),
        "preset_import" => s.api_preset_import(b),
        "guided" => s.api_guided(b),
        "drive" => s.api_drive(b),
        "turbo" => s.api_turbo(b),
        "fx_info" => s.api_fx_info(b),
        "car_broken" => s.api_car_broken(b),
        "menu_fit" => s.api_menu_fit(b),
        "smoke" => s.api_smoke(b),
        "presets_auto" => s.api_presets_auto(b),
        "preset_back" => s.api_preset_back(b),
        "sound" => s.api_sound(b),
        "sound_set" => s.api_sound_set(b),
        "sound_cars" => s.api_sound_cars(b),
        "sound_search" => s.api_sound_search(b),
        "diff" => s.api_diff(b),
        "perf" => s.api_perf(b),
        "studio" => s.api_studio(b),
        "livery_delete" => s.api_livery_delete(b),
        "prefs" => s.api_prefs(b),
        "server_pack" => s.api_server_pack(b),
        "server_status" => s.api_server_status(b),
        _ => Err(E("__404".into())),
    }
}

/// Archive de mods envoyee par la fenetre : ecrite sur le disque au fil de l'eau (jamais en memoire), puis ouverte
fn mod_zip(sh: &Shared, req: &mut tiny_http::Request) -> Result<Value, String> {
    let n: u64 = header(req, "Content-Length").parse().unwrap_or(0);
    if n == 0 {
        return Err("fichier vide".into());
    }
    if n > modzip::MAX_UP {
        return Err("fichier trop lourd (4 Go maximum)".into());
    }
    let name = percent_encoding::percent_decode_str(&header(req, "X-Name")).decode_utf8_lossy().to_string();
    let ac = sh.ac();
    if !ac.join("content").is_dir() {
        return Err("dossier du jeu introuvable".into());
    }
    let mut id = [0u8; 8];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut id);
    struct Tmp(std::path::PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let f = Tmp(std::env::temp_dir().join(format!("actuner-recv-m{}.zip", id.iter().map(|x| format!("{x:02x}")).collect::<String>())));
    let mut w = std::fs::File::create(&f.0).map_err(|e| e.to_string())?;
    let got = std::io::copy(&mut req.as_reader().take(n), &mut w).map_err(|e| if matches!(e.raw_os_error(), Some(112) | Some(28)) { "plus assez de place sur le disque".to_string() } else { e.to_string() })?;
    drop(w);
    if got != n {
        return Err("lecture du fichier interrompue : réessaie".into());
    }
    let r = modzip::open(&f.0, &name, |id, author| sh.svc.lock().unwrap_or_else(|p| p.into_inner()).is_kunos(id, author));
    if r.as_ref().err().map_or(false, |e| e == modzip::NOTHING || e.starts_with("les .rar")) {
        // ni voiture ni map : c'est peut-etre un son
        let (root, ac) = roots(sh);
        if let Some(l) = sound::from_archive(&root, &ac, &f.0, &name) {
            return Ok(json!({"mods": [], "no": [], "sounds": l?}));
        }
    }
    r
}

fn handle(sh: &Arc<Shared>, mut req: tiny_http::Request) {
    let port = *sh.port.lock().unwrap();
    let host = header(&req, "Host");
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return respond(req, 403, b"forbidden".to_vec(), "text/plain", &[]);
    }
    let url = req.url().split('?').next().unwrap_or("").to_string();
    if *req.method() == tiny_http::Method::Get {
        match url.as_str() {
            "/" => {
                let prefs = api::Service::prefs_of(&sh.store).to_string().replace('<', "\\u003c");
                let list = api::Service::kept_list(&sh.store, &sh.ac()).to_string().replace('<', "\\u003c");
                let html = UI.replace("/*__REPORT__*/", include_str!("../ui/report.js")).replace("/*__SHOW__*/", include_str!("../ui/show.js")).replace("/*__STUDIO__*/", include_str!("../ui/studio.js")).replace("/*__RACE__*/", include_str!("../ui/race.js")).replace("/*__DRIVE__*/", include_str!("../ui/drive.js")).replace("/*__THEME__*/", include_str!("../ui/theme.js")).replace("/*__ADMIN__*/", include_str!("../ui/admin.js")).replace("/*__CTX__*/", include_str!("../ui/ctx.js")).replace("/*__SOUND__*/", include_str!("../ui/sound.js")).replace("__TOKEN__", &sh.token).replace("__PREFS__", &prefs).replace("\"__LIST__\"", &list).replace("__VERSION__", VERSION);
                return respond(req, 200, html.into_bytes(), "text/html; charset=utf-8", &[(
                    "Content-Security-Policy",
                    "default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src 'self'",
                )]);
            }
            "/alive" => return respond(req, 200, b"ACCarTuner".to_vec(), "text/plain", &[]),
            "/focus" => {
                if let Some(w) = sh.win.lock().unwrap().as_ref() {
                    w(platform::WinMsg::Focus);
                }
                return respond(req, 200, b"ok".to_vec(), "text/plain", &[]);
            }
            "/icon.png" => return respond(req, 200, ICON_PNG.to_vec(), "image/png", &[("Cache-Control", "max-age=3600")]),
            "/favicon.ico" => return respond(req, 200, ICON_ICO.to_vec(), "image/x-icon", &[("Cache-Control", "max-age=3600")]),
            _ => {}
        }
        let parts: Vec<&str> = url.splitn(5, '/').collect(); // "", "img", token, kind, id
        if parts.len() == 5 && parts[1] == "img" && parts[2] == sh.token && (parts[3] == "badge" || parts[3] == "preview") {
            let id = percent_encoding::percent_decode_str(parts[4]).decode_utf8_lossy().to_string();
            let p = if kn5::safe_name(&id) { api::image_in(&sh.ac().join("content").join("cars").join(&id), parts[3]) } else { None };
            if let Some(p) = p {
                if let Ok(b) = std::fs::read(&p) {
                    let ct = if p.extension().map(|e| e.eq_ignore_ascii_case("png")).unwrap_or(false) { "image/png" } else { "image/jpeg" };
                    return respond(req, 200, b, ct, &[("Cache-Control", "max-age=300")]);
                }
            }
        }
        if parts.len() == 5 && parts[1] == "img" && parts[2] == sh.token && parts[3] == "track" {
            let id = percent_encoding::percent_decode_str(parts[4]).decode_utf8_lossy().to_string();
            let ac = sh.ac();
            if kn5::safe_name(&id) {
                if let Some((p, b)) = friends::track_image(&ac.join("content").join("tracks").join(&id)).and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))) {
                    let ct = if p.extension().map_or(false, |e| e == "png") { "image/png" } else { "image/jpeg" };
                    return respond(req, 200, b, ct, &[("Cache-Control", "max-age=300")]);
                }
            }
        }
        // studio 3D : le modele, ses textures (celles de la livree d'abord) et les apercus des livrees
        if parts.len() == 5 && parts[1] == "studio" && parts[2] == sh.token {
            let a: Vec<String> = parts[4].split('/').map(|x| percent_encoding::percent_decode_str(x).decode_utf8_lossy().to_string()).collect();
            let car = sh.svc.lock().unwrap_or_else(|p| p.into_inner()).studio_paths(&a[0]);
            if let Some((dir, kn5)) = car {
                let got: Result<(Vec<u8>, &str), String> = match (parts[3], a.len()) {
                    ("model", 1) => sh.model(&kn5).map(|m| (m.blob.clone(), "application/octet-stream")),
                    ("tex", 3) => {
                        let skin = if kn5::safe_name(&a[1]) { kn5::find_ci(&dir.join("skins").join(&a[1]), &a[2]) } else { None };
                        match skin {
                            Some(p) => std::fs::read(p).map(|b| (b, "application/octet-stream")).map_err(|e| e.to_string()),
                            None => sh.model(&kn5).and_then(|m| m.textures.get(&a[2].to_lowercase()).and_then(|t| kn5::read_at(&kn5, *t)).map(|b| (b, "application/octet-stream")).ok_or("absente".into())),
                        }
                    }
                    ("skin", 3) if kn5::safe_name(&a[1]) && (a[2] == "preview.jpg" || a[2] == "livery.png") => {
                        std::fs::read(dir.join("skins").join(&a[1]).join(&a[2])).map(|b| (b, if a[2].ends_with("jpg") { "image/jpeg" } else { "image/png" })).map_err(|e| e.to_string())
                    }
                    _ => Err("not found".into()),
                };
                return match got {
                    Ok((b, ct)) => respond(req, 200, b, ct, &[("Cache-Control", "no-store")]),
                    Err(e) => respond(req, 404, e.into_bytes(), "text/plain; charset=utf-8", &[]),
                };
            }
        }
        return respond(req, 404, b"not found".to_vec(), "text/plain", &[]);
    }
    if *req.method() != tiny_http::Method::Post {
        return respond(req, 405, b"".to_vec(), "text/plain", &[]);
    }
    if header(&req, "X-Token") != sh.token {
        return json_resp(req, 403, &json!({"error": "Accès refusé."}));
    }
    let name = url.strip_prefix("/api/").unwrap_or("").to_string();
    if name == "mod_zip" {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| mod_zip(sh, &mut req))).unwrap_or_else(|_| Err("Erreur interne.".into()));
        return match r {
            Ok(v) => json_resp(req, 200, &v),
            Err(m) => json_resp(req, 400, &json!({"error": m})),
        };
    }
    let n: usize = header(&req, "Content-Length").parse().unwrap_or(0);
    let max = match name.as_str() { "livery_save" => 180_000_000, "bug_report" => report::MAX + 1_000_000, "sound_import" => sound::MAX_UP, _ => 20_000_000 };
    if n > max {
        return json_resp(req, 400, &json!({"error": "Requête trop grande."}));
    }
    let mut body = Vec::with_capacity(n);
    let _ = req.as_reader().take(max as u64 + 1).read_to_end(&mut body);
    if name == "livery_save" || name == "bug_report" || name == "sound_import" {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match name.as_str() {
            "bug_report" => bug_report(sh, &body),
            "sound_import" => {
                let (root, ac) = roots(sh);
                sound::import(&root, &ac, &body)
            }
            _ => livery_save(sh, &body),
        })).unwrap_or_else(|_| Err("Erreur interne.".into()));
        return match r {
            Ok(v) => json_resp(req, 200, &v),
            Err(m) => json_resp(req, 400, &json!({"error": m})),
        };
    }
    let b: Value = if body.is_empty() {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v @ Value::Object(_)) => v,
            _ => return json_resp(req, 400, &json!({"error": "Requête invalide."})),
        }
    };
    let sh2 = sh.clone();
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| route(&sh2, &name, &b)));
    match res {
        Ok(Ok(v)) => json_resp(req, 200, &v),
        Ok(Err(api::ApiError(m))) if m == "__404" => json_resp(req, 404, &json!({"error": "Route inconnue."})),
        Ok(Err(api::ApiError(m))) => json_resp(req, 400, &json!({"error": m})),
        Err(_) => json_resp(req, 500, &json!({"error": "Erreur interne (le détail est dans erreur.log)."})),
    }
}

fn bug_report(sh: &Arc<Shared>, body: &[u8]) -> Result<Value, String> {
    let root = data_root(sh);
    let p = report::create(&root, body, |h| {
        let mut s = sh.svc.lock().unwrap_or_else(|p| p.into_inner());
        format!("Version : {VERSION}\nWindows : {}\n{}", platform::os_version(), s.report_state(h))
    })?;
    Ok(json!({"file": p.file_name().map(|n| n.to_string_lossy().to_string()), "size": p.metadata().map(|m| m.len()).unwrap_or(0)}))
}

fn livery_save(sh: &Shared, body: &[u8]) -> Result<Value, String> {
    let n = body.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).ok_or("Requête invalide.")?;
    let h: Value = serde_json::from_slice(body.get(4..4usize.saturating_add(n)).ok_or("Requête invalide.")?).map_err(|_| "Requête invalide.")?;
    let (dir, kn5) = sh.svc.lock().unwrap_or_else(|p| p.into_inner()).studio_paths(h["id"].as_str().unwrap_or("")).ok_or("Voiture introuvable.")?;
    let m = sh.model(&kn5)?;
    let id = kn5::save(&dir, &m.textures, &h, &body[4 + n..])?;
    Ok(json!({"id": id, "skins": kn5::skins(&dir)}))
}

fn live_prefs(sh: &Shared) -> (PathBuf, PathBuf, Value) {
    (sh.store.root.clone(), sh.ac(), sh.store.load_config().get("prefs").cloned().unwrap_or(Value::Null))
}
fn live_here(sh: &Shared) -> Vec<Value> {
    let (_, ac, p) = live_prefs(sh);
    let d = p["serverDir"].as_str().unwrap_or("").trim().trim_matches('"').to_string();
    live::mine(&ac, if d.is_empty() { None } else { Some(PathBuf::from(d)) }, p["srvHost"].as_str().unwrap_or("").trim())
}
/// `gone` : groupe que l'utilisateur vient de decocher
fn live_tell(sh: &Shared, list: &[Value], gone: Option<i64>) {
    // (compte, ce que chaque groupe sait) : un autre compte repart de zero
    static SAID: Mutex<(String, std::collections::BTreeMap<i64, String>)> = Mutex::new((String::new(), std::collections::BTreeMap::new()));
    let (root, ac, p) = live_prefs(sh);
    let d = p["serverDir"].as_str().unwrap_or("").trim().trim_matches('"').to_string();
    let off = live::off(&ac, if d.is_empty() { None } else { Some(PathBuf::from(d)) }, list);
    let groups: Vec<i64> = p["liveShow"].as_array().into_iter().flatten().filter_map(|g| g.as_i64()).take(50).collect();
    let mut host = p["srvHost"].as_str().unwrap_or("").trim().to_string();
    if host.is_empty() {
        host = live::nets().into_iter().find(|n| n.2).map(|n| n.1).unwrap_or_default();
    }
    let me = friends::status(&root, false)["name"].as_str().unwrap_or("").to_string();
    let mut said = SAID.lock().unwrap_or_else(|p| p.into_inner());
    if said.0 != me {
        *said = (me, Default::default());
    }
    if let Some(g) = gone {
        said.1.entry(g).or_default();
    }
    live::tell(&root, &groups, list, &off, if live::host_ok(&host) { &host } else { "" }, &mut said.1);
}
/// Toutes les 30 s, seulement si l'utilisateur montre son serveur a un groupe
fn live_loop(sh: Arc<Shared>) {
    let mut first = true;
    loop {
        std::thread::sleep(std::time::Duration::from_secs(if first { 8 } else { 30 }));
        first = false;
        if live_prefs(&sh).2["liveShow"].as_array().map_or(true, |a| a.is_empty()) {
            continue;
        }
        let list = live_here(&sh);
        live_tell(&sh, &list, None);
    }
}

fn log_panics(root: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!("{} v{}\n{}\n", platform::APP_NAME, VERSION, info);
        let _ = std::fs::write(root.join("erreur.log"), msg);
    }));
}

/// Une seule instance : si l'app tourne deja, on la met au premier plan et on s'arrete.
fn other_instance(store: &car::Store) -> bool {
    let Ok(t) = std::fs::read_to_string(store.root.join("instance.port")) else { return false };
    let Ok(port) = t.trim().parse::<u16>() else { return false };
    use std::io::Write;
    let Ok(mut s) = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(400)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
    let _ = write!(s, "GET /alive HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    let mut r = String::new();
    let _ = s.read_to_string(&mut r);
    if !r.contains("ACCarTuner") {
        return false;
    }
    if let Ok(mut s) = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(400)) {
        platform::allow_front();
        let _ = write!(s, "GET /focus HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        let _ = s.read_to_string(&mut r);
    }
    true
}

fn main() {
    let a = parse_args();
    update::cleanup_old();
    std::thread::spawn(modzip::clean_old);
    let store = car::Store::new(a.data_dir.clone());
    log_panics(store.root.clone());
    if a.reset_all {
        let ac = api::resolve_ac_path(&store, a.ac_path.as_deref());
        let mut cars = if car::is_ac(&ac) { car::scan_cars(&ac) } else { vec![] };
        let (done, mut errors) = car::forget_all(&mut cars, &store);
        errors.extend(api::Service::new(store, ac).clean_extras());
        println!("{} voiture(s) remise(s) d'origine, {} erreur(s)", done.len(), errors.len());
        for e in errors {
            println!(" - {e}");
        }
        return;
    }
    if matches!(platform::ensure_installed(a.portable || a.no_window || a.data_dir.is_some(), &store), platform::Boot::Exit) {
        return;
    }
    if a.updated {
        std::thread::sleep(Duration::from_millis(1500)); // l'ancienne version se ferme
        if let Ok(exe) = update::exe_path() {
            platform::refresh_icons(&exe);
        }
    } else if !a.no_window && other_instance(&store) {
        return;
    }
    let ac = api::resolve_ac_path(&store, a.ac_path.as_deref());
    let mut server = None;
    for _ in 0..40 {
        match tiny_http::Server::http(("127.0.0.1", a.port)) {
            Ok(s) => {
                server = Some(s);
                break;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(250)),
        }
    }
    let server = server.expect("port local indisponible");
    let port = server.server_addr().to_ip().map(|s| s.port()).unwrap_or(0);
    let sh = Arc::new(Shared {
        model: Mutex::new(None),
        svc: Mutex::new(api::Service::empty(car::Store::new(a.data_dir.clone()), ac.clone())),
        store: car::Store::new(a.data_dir.clone()),
        ac: Mutex::new(ac),
        token: token(),
        port: Mutex::new(port),
        last_ping: Mutex::new(Instant::now()),
        win: Mutex::new(None),
    });
    let _ = std::fs::write(store.root.join("instance.port"), port.to_string());
    // les voitures se lisent pendant que la fenetre s'ouvre. Le verrou est pris avant la premiere requete : personne ne voit une liste vide
    let (held, ready) = std::sync::mpsc::channel();
    let sh4 = sh.clone();
    std::thread::spawn(move || {
        let mut s = sh4.svc.lock().unwrap_or_else(|p| p.into_inner());
        let _ = held.send(());
        s.scan();
    });
    let _ = ready.recv();
    let root = store.root.clone();
    std::thread::spawn(move || friends::warm_up(&root));
    let server = Arc::new(server);
    for _ in 0..16 {
        let (srv, sh) = (server.clone(), sh.clone());
        std::thread::spawn(move || {
            for req in srv.incoming_requests() {
                handle(&sh, req);
            }
        });
    }
    let sh3 = sh.clone();
    std::thread::spawn(move || live_loop(sh3));
    let url = format!("http://127.0.0.1:{port}/");
    println!("{} v{} : {url}", platform::APP_NAME, VERSION);
    if a.no_window {
        loop {
            std::thread::sleep(Duration::from_secs(3600));
        }
    }
    #[cfg(windows)]
    {
        let sh2 = sh.clone();
        let r = platform::run_window(url.clone(), store.root.join("webview"), move |send| {
            *sh2.win.lock().unwrap() = Some(send);
        });
        if r.is_ok() {
            return;
        }
    }
    // pas de WebView2 : fenetre Edge en mode application, et arret quand l'interface ne donne plus de nouvelles
    if platform::open_app_window(&url) {
        *sh.last_ping.lock().unwrap() = Instant::now() + Duration::from_secs(60);
        loop {
            std::thread::sleep(Duration::from_secs(5));
            if sh.last_ping.lock().unwrap().elapsed() > Duration::from_secs(90) {
                std::process::exit(0);
            }
        }
    }
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

//! Amis : client du serveur d'amis (act-server). Tout est facultatif : si le serveur ne repond pas,
//! l'app continue normalement et l'interface affiche « serveur en maintenance ».
//! Le jeton de connexion reste dans amis.json (dossier de donnees de l'app), jamais dans l'interface.

use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_SERVER: &str = "https://ra.tail0456e1.ts.net";

/// Routes autorisees vers le serveur (methode, chemin).
const ROUTES: [(&str, &str); 18] = [
    ("POST", "/v1/search"),
    ("POST", "/v1/profile"),
    ("POST", "/v1/friends/profile"),
    ("POST", "/v1/recovery/new"),
    ("GET", "/v1/me"),
    ("GET", "/v1/friends"),
    ("POST", "/v1/privacy"),
    ("POST", "/v1/friends/request"),
    ("POST", "/v1/friends/accept"),
    ("POST", "/v1/friends/remove"),
    ("POST", "/v1/friends/block"),
    ("POST", "/v1/friends/collection"),
    ("POST", "/v1/messages/send"),
    ("POST", "/v1/messages/list"),
    ("POST", "/v1/logout_all"),
    ("POST", "/v1/password"),
    ("POST", "/v1/delete_account"),
    ("POST", "/v1/collection"),
];

fn file(root: &Path) -> PathBuf {
    root.join("amis.json")
}
pub fn load(root: &Path) -> Value {
    std::fs::read(file(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(|v: &Value| v.is_object()).unwrap_or_else(|| json!({}))
}
fn save(root: &Path, v: &Value) {
    let p = file(root);
    let tmp = p.with_extension("tmp");
    if std::fs::write(&tmp, serde_json::to_vec_pretty(v).unwrap_or_default()).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}
pub fn server(st: &Value) -> String {
    st.get("server").and_then(|v| v.as_str()).filter(|s| valid_server(s)).unwrap_or(DEFAULT_SERVER).trim_end_matches('/').to_string()
}
fn valid_server(s: &str) -> bool {
    let ok_chars = s.chars().all(|c| c.is_ascii_alphanumeric() || "-._:/".contains(c));
    ok_chars && s.len() < 200 && (s.starts_with("https://") || (cfg!(debug_assertions) && s.starts_with("http://127.0.0.1:")))
}

pub enum Fail {
    Offline(String),
    Api(u16, String),
}

fn http(st: &Value, method: &str, path: &str, body: &Value) -> Result<Value, Fail> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(12))
        .timeout_write(Duration::from_secs(12))
        .user_agent(&format!("ACCarTuner/{}", crate::VERSION))
        .build();
    let url = format!("{}{}", server(st), path);
    let mut req = if method == "GET" { agent.get(&url) } else { agent.post(&url) };
    if let Some(t) = st.get("token").and_then(|v| v.as_str()) {
        req = req.set("Authorization", &format!("Bearer {t}"));
    }
    let res = if method == "GET" { req.call() } else { req.set("Content-Type", "application/json").send_string(&body.to_string()) };
    let read = |r: ureq::Response| -> Value {
        let mut buf = vec![];
        let _ = r.into_reader().take(4_000_000).read_to_end(&mut buf);
        serde_json::from_slice(&buf).unwrap_or(Value::Null)
    };
    match res {
        Ok(r) => Ok(read(r)),
        Err(ureq::Error::Status(code, r)) => {
            let v = read(r);
            let msg = v.get("error").and_then(|x| x.as_str()).map(|s| s.to_string());
            match msg {
                Some(m) => Err(Fail::Api(code, m)),
                // le proxy repond mais pas le serveur d'amis (service arrete)
                None => Err(Fail::Offline(format!("le serveur d'amis ne répond pas (code {code})"))),
            }
        }
        Err(ureq::Error::Transport(t)) => Err(Fail::Offline(format!("serveur injoignable ({})", t.kind()))),
    }
}

fn offline(st: &Value, why: &str) -> Value {
    json!({"offline": true, "why": why, "cache": st.get("cache").cloned().unwrap_or(json!({})), "name": st.get("name").cloned().unwrap_or(Value::Null)})
}

/// Etat local : connecte ou non, pseudo, adresse du serveur.
pub fn status(root: &Path) -> Value {
    let st = load(root);
    json!({"logged": st.get("token").is_some(), "name": st.get("name").cloned().unwrap_or(Value::Null),
           "server": server(&st), "default_server": DEFAULT_SERVER})
}

pub fn set_server(root: &Path, url: &str) -> Result<Value, String> {
    let url = url.trim().trim_end_matches('/');
    let mut st = load(root);
    if url.is_empty() {
        st.as_object_mut().unwrap().remove("server");
    } else if !valid_server(url) {
        return Err("adresse invalide : elle doit commencer par https://".into());
    } else {
        st["server"] = json!(url);
    }
    // nouveau serveur : ancienne session et cache inutilisables
    let o = st.as_object_mut().unwrap();
    o.remove("token");
    o.remove("cache");
    o.remove("sync");
    save(root, &st);
    Ok(status(root))
}

pub fn health(root: &Path) -> Value {
    let st = load(root);
    match http(&st, "GET", "/v1/health", &json!({})) {
        Ok(v) => json!({"online": true, "version": v.get("version").cloned().unwrap_or(Value::Null)}),
        Err(Fail::Offline(w)) | Err(Fail::Api(_, w)) => json!({"online": false, "why": w}),
    }
}

/// Inscription ou connexion : le jeton est garde ici, l'interface ne recoit que le pseudo.
pub fn auth(root: &Path, mode: &str, name: &str, password: &str, code: &str) -> Result<Value, String> {
    let mut st = load(root);
    let path = match mode {
        "register" => "/v1/register",
        "recover" => "/v1/recover",
        _ => "/v1/login",
    };
    st.as_object_mut().unwrap().remove("token");
    match http(&st, "POST", path, &json!({"name": name, "password": password, "code": code})) {
        Ok(v) => {
            let Some(tok) = v.get("token").and_then(|t| t.as_str()) else { return Err("réponse invalide du serveur".into()) };
            if st.get("name").and_then(|n| n.as_str()).map(|n| !n.eq_ignore_ascii_case(v["name"].as_str().unwrap_or(""))).unwrap_or(false) {
                st.as_object_mut().unwrap().remove("cache");
            }
            st["token"] = json!(tok);
            st["name"] = v["name"].clone();
            st.as_object_mut().unwrap().remove("sync");
            save(root, &st);
            let mut out = v.clone();
            out.as_object_mut().unwrap().remove("token");
            out["logged"] = json!(true);
            Ok(out)
        }
        Err(Fail::Api(_, m)) => Err(m),
        Err(Fail::Offline(w)) => Err(format!("Serveur d'amis en maintenance ou injoignable : {w}")),
    }
}

pub fn logout(root: &Path) -> Value {
    let mut st = load(root);
    if st.get("token").is_some() {
        let _ = http(&st, "POST", "/v1/logout", &json!({}));
    }
    let o = st.as_object_mut().unwrap();
    o.remove("token");
    o.remove("cache");
    o.remove("sync");
    save(root, &st);
    status(root)
}

/// Appel d'une route autorisee. Hors ligne : renvoie le cache pour afficher les dernieres infos connues.
pub fn call(root: &Path, method: &str, path: &str, body: &Value) -> Result<Value, String> {
    if !ROUTES.contains(&(method, path)) {
        return Err("action inconnue".into());
    }
    let mut st = load(root);
    if st.get("token").is_none() {
        return Err("non connecté".into());
    }
    match http(&st, method, path, body) {
        Ok(v) => {
            // cache pour le mode hors ligne
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let key = match path {
                "/v1/friends" => Some("friends".to_string()),
                "/v1/me" => Some("me".to_string()),
                "/v1/friends/collection" => body.get("name").and_then(|n| n.as_str()).map(|n| format!("col:{}", n.to_lowercase())),
                _ => None,
            };
            if let Some(k) = key {
                if st.get("cache").map_or(true, |c| !c.is_object()) {
                    st["cache"] = json!({});
                }
                st["cache"][k] = json!({"at": now, "data": v.clone()});
                save(root, &st);
            }
            if matches!(path, "/v1/password") {
                if let Some(t) = v.get("token").and_then(|t| t.as_str()) {
                    st["token"] = json!(t);
                    save(root, &st);
                }
                return Ok(json!({"ok": true}));
            }
            if matches!(path, "/v1/delete_account" | "/v1/logout_all") {
                logout(root);
            }
            Ok(v)
        }
        Err(Fail::Api(401, m)) if path != "/v1/password" && path != "/v1/delete_account" => {
            // session expiree ou revoquee
            let o = st.as_object_mut().unwrap();
            o.remove("token");
            save(root, &st);
            Err(format!("{m}"))
        }
        Err(Fail::Api(_, m)) => Err(m),
        Err(Fail::Offline(w)) => Ok(offline(&st, &w)),
    }
}

/// Envoie la collection (noms + codes de version) si elle a change ou toutes les 24 h.
pub fn sync_collection(root: &Path, coll: &Value) -> Value {
    let mut st = load(root);
    if st.get("token").is_none() {
        return json!({"sent": false});
    }
    let txt = coll.to_string();
    let digest = format!("{:x}", md5::compute(txt.as_bytes()));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let same = st["sync"]["digest"].as_str() == Some(digest.as_str()) && now.saturating_sub(st["sync"]["at"].as_u64().unwrap_or(0)) < 86400;
    if same {
        return json!({"sent": false, "unchanged": true});
    }
    match http(&st, "POST", "/v1/collection", coll) {
        Ok(_) => {
            st["sync"] = json!({"digest": digest, "at": now});
            save(root, &st);
            json!({"sent": true})
        }
        Err(Fail::Offline(w)) => json!({"sent": false, "offline": true, "why": w}),
        Err(Fail::Api(_, m)) => json!({"sent": false, "error": m}),
    }
}

/// Maps installees : dossier et nom affiche (ui_track.json, ou celui du premier layout).
pub fn tracks(ac: &Path) -> Vec<Value> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(ac.join("content").join("tracks")) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let id = e.file_name().to_string_lossy().to_string();
        let mut name = String::new();
        let mut cands = vec![p.join("ui").join("ui_track.json")];
        if let Ok(ui) = std::fs::read_dir(p.join("ui")) {
            for l in ui.flatten() {
                cands.push(l.path().join("ui_track.json"));
            }
        }
        for c in cands {
            if let Ok(b) = std::fs::read(&c) {
                let t = String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string();
                let re = regex::Regex::new(r#""name"\s*:\s*"([^"]*)""#).unwrap();
                if let Some(m) = re.captures(&t) {
                    name = m[1].trim().to_string();
                    // nom du layout en moins (« Piton Hyacinthe - montee » -> « Piton Hyacinthe »)
                    break;
                }
            }
        }
        if name.is_empty() {
            name = id.clone();
        }
        out.push(json!({"id": id, "name": name, "fp": ""}));
    }
    out.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
    out
}

/// Stats Assetto Corsa lues dans Documents\Assetto Corsa\personalbest.ini (meilleurs tours).
pub fn ac_stats() -> Value {
    let home = crate::car::home_dir();
    let mut cands = vec![home.join("Documents").join("Assetto Corsa").join("personalbest.ini")];
    for env in ["OneDrive", "OneDriveConsumer"] {
        if let Some(od) = std::env::var_os(env) {
            cands.push(PathBuf::from(od).join("Documents").join("Assetto Corsa").join("personalbest.ini"));
        }
    }
    let Some(p) = cands.into_iter().find(|p| p.is_file()) else { return json!({"found": false}) };
    let txt = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string();
    let mut laps: Vec<(String, String, i64, i64)> = vec![];
    let (mut cur, mut ms, mut date) = (String::new(), 0i64, 0i64);
    let flush = |cur: &str, ms: i64, date: i64, laps: &mut Vec<(String, String, i64, i64)>| {
        if let Some((car, track)) = cur.split_once('@') {
            if ms > 0 {
                laps.push((car.to_lowercase(), track.to_lowercase(), ms, date));
            }
        }
    };
    for line in txt.lines() {
        let l = line.trim();
        if l.starts_with('[') && l.ends_with(']') {
            flush(&cur, ms, date, &mut laps);
            cur = l[1..l.len() - 1].to_string();
            ms = 0;
            date = 0;
        } else if let Some((k, v)) = l.split_once('=') {
            let v: i64 = v.trim().parse().unwrap_or(0);
            match k.trim().to_uppercase().as_str() {
                "TIME" => ms = v,
                "DATE" => date = v,
                _ => {}
            }
        }
    }
    flush(&cur, ms, date, &mut laps);
    let tracks: std::collections::HashSet<&String> = laps.iter().map(|l| &l.1).collect();
    let cars: std::collections::HashSet<&String> = laps.iter().map(|l| &l.0).collect();
    let mut recent = laps.clone();
    recent.sort_by(|a, b| b.3.cmp(&a.3));
    json!({"found": true, "records": laps.len(), "driven_tracks": tracks.len(), "driven_cars": cars.len(),
           "laps": recent.iter().take(200).map(|(c, t, ms, d)| json!({"car": c, "track": t, "ms": ms, "date": d / 1000})).collect::<Vec<_>>()})
}

//! Amis : client du serveur d'amis (act-server). Tout est facultatif : si le serveur ne repond pas,
//! l'app continue normalement et l'interface affiche « serveur en maintenance ».
//! Le jeton de connexion reste dans amis.json (dossier de donnees de l'app), jamais dans l'interface.

use serde_json::{json, Map, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_SERVER: &str = "https://ra.tail0456e1.ts.net";

/// Routes autorisees vers le serveur (methode, chemin).
const ROUTES: &[(&str, &str)] = &[
    ("POST", "/v1/drive/list"),
    ("POST", "/v1/drive/pics"),
    ("POST", "/v1/drive/delete"),
    ("POST", "/v1/drive/note"),
    ("POST", "/v1/drive/tips"),
    ("POST", "/v1/drive/set"),
    ("POST", "/v1/drive/ready"),
    ("POST", "/v1/drive/chk"),
    ("POST", "/v1/drive/chk_set"),
    ("POST", "/v1/admin/drive"),
    ("POST", "/v1/admin/drive/access"),
    ("POST", "/v1/admin/drive/act"),
    ("POST", "/v1/wait"),
    ("POST", "/v1/rename"),
    ("POST", "/v1/admin/rename"),
    ("POST", "/v1/admin/role"),
    ("POST", "/v1/sync"),
    ("POST", "/v1/proposals"),
    ("POST", "/v1/proposals/add"),
    ("POST", "/v1/proposals/request"),
    ("POST", "/v1/proposals/ask"),
    ("POST", "/v1/proposals/answer"),
    ("POST", "/v1/proposals/remove"),
    ("POST", "/v1/groups"),
    ("POST", "/v1/groups/create"),
    ("POST", "/v1/groups/invite"),
    ("POST", "/v1/groups/accept"),
    ("POST", "/v1/groups/decline"),
    ("POST", "/v1/groups/leave"),
    ("POST", "/v1/groups/kick"),
    ("POST", "/v1/groups/rename"),
    ("POST", "/v1/groups/delete"),
    ("POST", "/v1/groups/messages"),
    ("POST", "/v1/groups/send"),
    ("POST", "/v1/admin/restrict"),
    ("POST", "/v1/transfers"),
    ("POST", "/v1/transfer/accept"),
    ("POST", "/v1/transfer/refuse"),
    ("POST", "/v1/transfer/done"),
    ("POST", "/v1/transfer/cancel"),
    ("POST", "/v1/admin/stats"),
    ("POST", "/v1/admin/users"),
    ("POST", "/v1/admin/user"),
    ("POST", "/v1/admin/ban"),
    ("POST", "/v1/admin/settings"),
    ("POST", "/v1/admin/push"),
    ("POST", "/v1/admin/transfers"),
    ("POST", "/v1/admin/transfer/delete"),
    ("POST", "/v1/admin/reports"),
    ("POST", "/v1/admin/report/delete"),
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
    ("POST", "/v1/messages/delete"),
    ("POST", "/v1/messages/clear"),
    ("POST", "/v1/groups/msgdelete"),
    ("POST", "/v1/groups/clear"),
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
/// Change amis.json en repartant toujours de ce qui est sur le disque : plusieurs reponses du serveur arrivent en meme temps,
/// et une vieille copie ne doit jamais remettre un ancien jeton (deconnexion) ni effacer le nouveau.
fn edit(root: &Path, f: impl FnOnce(&mut Map<String, Value>)) -> Value {
    static ONE: Mutex<()> = Mutex::new(());
    let _g = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let mut st = load(root);
    f(st.as_object_mut().unwrap());
    save(root, &st);
    st
}
/// Le compte est-il toujours celui de la demande ?
fn same_login(now: &Map<String, Value>, asked: &Value) -> bool {
    now.get("token").is_some() && now.get("token") == asked.get("token") && now.get("server") == asked.get("server")
}
/// Au lancement : adresse rapide cherchee et connexion ouverte pendant que la fenetre s'affiche
pub fn warm_up(root: &Path) {
    let st = load(root);
    if st.get("token").is_some() {
        let _ = http(&st, "GET", "/v1/health", &json!({}));
    }
}
/// IPv4 d'abord : avec une IPv6 annoncee mais coupee, chaque connexion perdait plusieurs secondes
fn resolve(a: &str) -> std::io::Result<Vec<std::net::SocketAddr>> {
    let mut l: Vec<_> = std::net::ToSocketAddrs::to_socket_addrs(a)?.collect();
    l.sort_by_key(|x| x.is_ipv6());
    Ok(l)
}
pub fn server(st: &Value) -> String {
    st.get("server").and_then(|v| v.as_str()).filter(|s| valid_server(s)).unwrap_or(DEFAULT_SERVER).trim_end_matches('/').to_string()
}
fn valid_server(s: &str) -> bool {
    let ok_chars = s.chars().all(|c| c.is_ascii_alphanumeric() || "-._:/".contains(c));
    ok_chars && s.len() < 200 && (s.starts_with("https://") || (cfg!(debug_assertions) && s.starts_with("http://127.0.0.1:")))
}

// --------------------------------------------------------------------------- //
//  Adresse rapide : le serveur annonce un tunnel Cloudflare (trycloudflare.com)
//  plus proche que Funnel. On le verifie, on l'utilise, et on revient sur Funnel
//  des qu'il ne repond plus.
// --------------------------------------------------------------------------- //
static FAST: Mutex<Option<(String, String)>> = Mutex::new(None); // (adresse d'origine, adresse rapide)
static DISCO: Mutex<Option<std::time::Instant>> = Mutex::new(None);

fn valid_fast(u: &str) -> bool {
    let Some(h) = u.strip_prefix("https://").and_then(|r| r.strip_suffix(".trycloudflare.com")) else { return false };
    !h.is_empty() && h.len() <= 80 && !h.starts_with('-') && h.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}
/// Adresse a utiliser maintenant : la rapide si elle est connue pour ce serveur, sinon la normale.
pub fn base_url(st: &Value) -> String {
    let origin = server(st);
    match FAST.lock().unwrap().as_ref() {
        Some((o, f)) if *o == origin => f.clone(),
        _ => origin,
    }
}
/// Apres une coupure sur l'adresse rapide : on l'oublie et on repasse par l'adresse normale.
fn fallback(st: &Value, used: &str) -> String {
    let mut g = FAST.lock().unwrap();
    if matches!(g.as_ref(), Some((_, f)) if f == used) {
        *g = None;
        *DISCO.lock().unwrap() = Some(std::time::Instant::now()); // on reessaiera dans une minute
    }
    server(st)
}
/// Cherche l'adresse rapide (une fois par minute au plus), en arriere-plan.
fn discover(st: &Value) {
    {
        let mut d = DISCO.lock().unwrap();
        if d.map_or(false, |t| t.elapsed() < Duration::from_secs(60)) {
            return;
        }
        *d = Some(std::time::Instant::now());
    }
    let origin = server(st);
    std::thread::spawn(move || {
        let get = |u: &str| -> Option<Value> { agent(8).get(&format!("{u}/v1/health")).timeout(Duration::from_secs(8)).call().ok()?.into_json().ok() };
        let found = (|| {
            let h = get(&origin)?;
            let fast = h.get("fast")?.as_str()?.to_string();
            let sid = h.get("sid")?.as_str()?.to_string();
            if !valid_fast(&fast) {
                return None;
            }
            // l'adresse rapide doit mener au meme serveur
            let h2 = get(&fast)?;
            (h2.get("sid")?.as_str()? == sid).then_some(fast)
        })();
        let mut g = FAST.lock().unwrap();
        match found {
            Some(f) => *g = Some((origin, f)),
            None => {
                if matches!(g.as_ref(), Some((o, _)) if *o == origin) {
                    *g = None;
                }
            }
        }
    });
}

pub enum Fail {
    Offline(String),
    Api(u16, String),
}

fn http(st: &Value, method: &str, path: &str, body: &Value) -> Result<Value, Fail> {
    // une seule connexion gardee ouverte (keep-alive) : plus de poignee de main TLS a chaque requete
    static API: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let agent = API.get_or_init(|| {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .resolver(resolve)
            .timeout_read(Duration::from_secs(45))
            .timeout_write(Duration::from_secs(15))
            .max_idle_connections_per_host(8)
            .user_agent(&format!("ACCarTuner/{}", crate::VERSION))
            .build()
    });
    let first = base_url(st);
    let send = |base: &str| {
        let url = format!("{base}{path}");
        let mut req = if method == "GET" { agent.get(&url) } else { agent.post(&url) };
        req = req.timeout(Duration::from_secs(if path == "/v1/wait" { 40 } else { 12 }));
        if let Some(t) = st.get("token").and_then(|v| v.as_str()) {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        if method == "GET" { req.call() } else { req.set("Content-Type", "application/json").send_string(&body.to_string()) }
    };
    // une connexion gardee ouverte peut avoir ete fermee par le relais : on retente une fois
    // un envoi reste sans reponse plusieurs secondes : il est peut-etre deja arrive, le refaire le doublerait
    let t0 = std::time::Instant::now();
    let again = || t0.elapsed() < Duration::from_secs(3) || !matches!(path, "/v1/messages/send" | "/v1/groups/send" | "/v1/proposals/add" | "/v1/groups/create" | "/v1/register");
    let mut res = match send(&first) {
        Err(ureq::Error::Transport(t)) if path != "/v1/wait" && again() && !matches!(t.kind(), ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed) => send(&first),
        r => r,
    };
    let normal = server(st);
    if first != normal {
        // adresse rapide coupee (ou le tunnel ne mene plus au serveur) : on repasse par l'adresse normale
        let dead = match &res {
            Err(ureq::Error::Transport(_)) => true,
            Err(ureq::Error::Status(code, _)) => *code >= 502 && *code != 503,
            _ => false,
        };
        if dead {
            fallback(st, &first);
            if again() {
                res = send(&normal);
            }
        }
    } else if st.get("token").is_some() || path == "/v1/health" {
        discover(st);
    }
    let read = |r: ureq::Response| -> Value {
        let mut buf = vec![];
        let _ = r.into_reader().take(4_000_000).read_to_end(&mut buf);
        serde_json::from_slice(&buf).unwrap_or(Value::Null)
    };
    match res {
        Ok(r) => Ok(read(r)),
        Err(ureq::Error::Status(code, r)) => {
            let v = read(r);
            let mut msg = v.get("error").and_then(|x| x.as_str()).map(|s| s.to_string());
            // arret du systeme : on garde le type (maintenance ou indisponible) devant le message
            if code == 503 && v.get("kind").and_then(|k| k.as_str()) == Some("down") {
                msg = msg.map(|m| format!("\u{1}down\u{1}{m}"));
            }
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
/// `cache` : aussi la derniere liste d'amis connue, pour l'afficher en attendant le serveur.
pub fn status(root: &Path, cache: bool) -> Value {
    let st = load(root);
    let mut o = json!({"logged": st.get("token").is_some(), "name": st.get("name").cloned().unwrap_or(Value::Null),
           "server": server(&st), "default_server": DEFAULT_SERVER});
    if cache && st.get("token").is_some() {
        o["sync"] = st["cache"]["sync"]["data"].clone();
    }
    o
}

pub fn set_server(root: &Path, url: &str) -> Result<Value, String> {
    let url = url.trim().trim_end_matches('/');
    if !url.is_empty() && !valid_server(url) {
        return Err("adresse invalide : elle doit commencer par https://".into());
    }
    edit(root, |o| {
        if url.is_empty() {
            o.remove("server");
        } else {
            o.insert("server".into(), json!(url));
        }
        // nouveau serveur : ancienne session et cache inutilisables
        o.remove("token");
        o.remove("cache");
        o.remove("sync");
    });
    Ok(status(root, false))
}

pub fn health(root: &Path) -> Value {
    let st = load(root);
    match http(&st, "GET", "/v1/health", &json!({})) {
        Ok(v) => json!({"online": true, "version": v.get("version").cloned().unwrap_or(Value::Null), "signup": v.get("signup").cloned().unwrap_or(Value::Null), "maintenance": v.get("maintenance").cloned().unwrap_or(json!(false)), "message": v.get("message").cloned().unwrap_or(json!(""))}),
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
            edit(root, |o| {
                if o.get("name").and_then(|n| n.as_str()).map_or(false, |n| !n.eq_ignore_ascii_case(v["name"].as_str().unwrap_or(""))) {
                    o.remove("cache");
                }
                o.insert("token".into(), json!(tok));
                o.insert("name".into(), v["name"].clone());
                o.remove("sync");
            });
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
    let st = load(root);
    edit(root, |o| {
        o.remove("token");
        o.remove("cache");
        o.remove("sync");
    });
    if st.get("token").is_some() {
        let _ = http(&st, "POST", "/v1/logout", &json!({}));
    }
    status(root, false)
}

/// Appel d'une route autorisee. Hors ligne : renvoie le cache pour afficher les dernieres infos connues.
pub fn call(root: &Path, method: &str, path: &str, body: &Value) -> Result<Value, String> {
    if !ROUTES.contains(&(method, path)) {
        return Err("action inconnue".into());
    }
    let st = load(root);
    if st.get("token").is_none() {
        return Err("non connecté".into());
    }
    match http(&st, method, path, body) {
        Ok(v) => {
            // cache pour le mode hors ligne
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let key = match path {
                "/v1/friends" => Some("friends".to_string()),
                "/v1/sync" => Some("sync".to_string()),
                "/v1/me" => Some("me".to_string()),
                "/v1/friends/collection" => body.get("name").and_then(|n| n.as_str()).map(|n| format!("col:{}", n.to_lowercase())),
                _ => None,
            };
            if let Some(k) = key {
                edit(root, |o| {
                    if same_login(o, &st) {
                        let c = o.entry("cache").or_insert(json!({}));
                        if !c.is_object() {
                            *c = json!({});
                        }
                        c[k] = json!({"at": now, "data": v.clone()});
                    }
                });
            }
            if path == "/v1/rename" {
                if let Some(n) = v.get("name").and_then(|n| n.as_str()) {
                    edit(root, |o| {
                        o.insert("name".into(), json!(n));
                    });
                }
            }
            if matches!(path, "/v1/password") {
                if let Some(t) = v.get("token").and_then(|t| t.as_str()) {
                    edit(root, |o| {
                        o.insert("token".into(), json!(t));
                    });
                }
                return Ok(json!({"ok": true}));
            }
            if matches!(path, "/v1/delete_account" | "/v1/logout_all") {
                logout(root);
            }
            Ok(v)
        }
        Err(Fail::Api(401, m)) if m.contains("session") || m.contains("non connecté") || m.contains("suspendu") => {
            // session expiree, revoquee ou compte suspendu (un mauvais mot de passe ne deconnecte pas)
            // ... sauf si on s'est reconnecte entre-temps : cette reponse parle de l'ancienne session
            let mut old = false;
            edit(root, |o| {
                if same_login(o, &st) {
                    o.remove("token");
                } else {
                    old = o.get("token").is_some();
                }
            });
            if old {
                return Ok(offline(&load(root), "nouvelle session en cours"));
            }
            Err(m)
        }
        Err(Fail::Api(426, m)) => Ok(json!({"update_required": true, "message": m})),
        Err(Fail::Api(503, m)) => {
            let (kind, m) = match m.strip_prefix("\u{1}down\u{1}") {
                Some(rest) => ("down", rest.to_string()),
                None => ("maintenance", m),
            };
            Ok(json!({"maintenance": true, "message": m, "kind": kind}))
        }
        Err(Fail::Api(_, m)) => Err(m),
        Err(Fail::Offline(w)) => Ok(offline(&st, &w)),
    }
}

/// Envoie la collection (noms + codes de version) si elle a change ou toutes les 24 h.
pub fn sync_collection(root: &Path, coll: &Value) -> Value {
    let st = load(root);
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
            edit(root, |o| {
                if same_login(o, &st) {
                    o.insert("sync".into(), json!({"digest": digest, "at": now}));
                }
            });
            json!({"sent": true})
        }
        Err(Fail::Offline(w)) => json!({"sent": false, "offline": true, "why": w}),
        Err(Fail::Api(_, m)) => json!({"sent": false, "error": m}),
    }
}

/// Maps installees : dossier et nom affiche (ui_track.json, ou celui du premier layout).
/// Places de depart annoncees par une map (0 : inconnu)
pub fn track_pits(p: &Path, layout: &str) -> usize {
    if layout.contains(['/', '\\']) || layout.contains("..") {
        return 0;
    }
    let ui = p.join("ui");
    let Ok(b) = std::fs::read(if layout.is_empty() { ui.join("ui_track.json") } else { ui.join(layout).join("ui_track.json") }) else { return 0 };
    let re = regex::Regex::new(r#""pitboxes"\s*:\s*"?\s*(\d{1,3})"#).unwrap();
    re.captures(&String::from_utf8_lossy(&b)).and_then(|m| m[1].parse().ok()).unwrap_or(0)
}
/// Voitures du serveur dont le numero depasse les places de la map : elles n'ont pas de point de depart
fn no_pit(entry: &Path, pits: usize) -> Vec<String> {
    let Some(b) = std::fs::read(entry).ok().filter(|b| pits > 0 && b.len() < 500_000) else { return vec![] };
    let (mut n, mut o) = (None::<usize>, vec![]);
    for l in String::from_utf8_lossy(&b).lines().map(|l| l.trim().trim_start_matches('\u{feff}')) {
        if l.starts_with('[') {
            n = l.to_uppercase().strip_prefix("[CAR_").and_then(|x| x.strip_suffix(']').and_then(|x| x.parse().ok()));
        } else if let Some((k, v)) = l.split_once('=') {
            if k.trim().eq_ignore_ascii_case("MODEL") && n.map_or(false, |n| n >= pits) {
                o.push(v.trim().chars().take(120).collect());
            }
        }
    }
    o
}
/// Serveurs Assetto Corsa trouves sur le PC : presets de Content Manager (server/presets/*)
/// et config du serveur (server/cfg), dans le dossier du jeu et dans le dossier serveur choisi.
pub fn ac_servers(ac: &Path, extra: Option<&Path>) -> Vec<Value> {
    let mut cfgs: Vec<(PathBuf, PathBuf)> = vec![];
    let mut roots = vec![ac.join("server")];
    if let Some(x) = extra {
        roots.push(x.to_path_buf());
    }
    for r in roots {
        cfgs.push((r.clone(), r.join("cfg").join("server_cfg.ini")));
        if let Ok(rd) = std::fs::read_dir(r.join("presets")) {
            for e in rd.flatten().take(200) {
                cfgs.push((r.clone(), e.path().join("server_cfg.ini")));
            }
        }
    }
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for (root, f) in cfgs {
        let Ok(b) = std::fs::read(&f) else { continue };
        if b.len() > 200_000 {
            continue;
        }
        let txt = String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string();
        let (mut sec, mut name, mut cars, mut track, mut layout, mut http) = (String::new(), String::new(), String::new(), String::new(), String::new(), 0u64);
        for line in txt.lines() {
            let l = line.trim();
            if l.starts_with('[') && l.ends_with(']') {
                sec = l[1..l.len() - 1].trim().to_uppercase();
                continue;
            }
            if sec != "SERVER" {
                continue;
            }
            let Some((k, v)) = l.split_once('=') else { continue };
            let v = v.split(';').collect::<Vec<_>>().join(";");
            match k.trim().to_uppercase().as_str() {
                "NAME" => name = v.trim().to_string(),
                "CARS" => cars = v.trim().to_string(),
                "TRACK" => track = v.trim().to_string(),
                "CONFIG_TRACK" => layout = v.trim().to_string(),
                "HTTP_PORT" => http = v.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
        let list: Vec<String> = cars.split(';').map(|c| c.trim().to_string()).filter(|c| !c.is_empty() && c.len() < 120).take(150).collect();
        if list.is_empty() && track.is_empty() {
            continue;
        }
        let key = format!("{name}|{cars}|{track}|{layout}");
        if !seen.insert(key) {
            continue;
        }
        let folder = f.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let pits = if track.contains(['/', '\\']) || track.contains("..") || track.is_empty() { 0 } else { track_pits(&ac.join("content").join("tracks").join(&track), &layout) };
        let late = no_pit(&f.with_file_name("entry_list.ini"), pits);
        out.push(json!({"pits": pits, "late": late, "name": if name.is_empty() { folder.clone() } else { name.chars().take(80).collect() }, "folder": folder, "root": root.to_string_lossy(),
                        "cars": list, "track": track.chars().take(120).collect::<String>(), "layout": layout.chars().take(120).collect::<String>(), "http_port": http}));
    }
    out
}

/// Texte d'un json lu sans l'analyser : \u00ef redevient ï
fn json_text(t: &str) -> String {
    serde_json::from_str::<String>(&format!("\"{t}\"")).unwrap_or_else(|_| t.to_string()).trim().to_string()
}
/// Version d'une map : ses modeles 3D (nom et taille). Rapide, et ne bouge pas quand le jeu y range ses fichiers.
pub fn track_sig(dir: &Path) -> String {
    let mut l: Vec<String> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.ends_with(".kn5").then(|| format!("{n}:{}", e.metadata().map(|m| m.len()).unwrap_or(0)))
    }).collect();
    if l.is_empty() {
        return String::new();
    }
    l.sort();
    let base = crate::util::code_of_md5(&format!("{:x}", md5::compute(l.join("|").as_bytes())));
    with_extra(base, "track", dir)
}
/// Version d'une voiture : ses reglages d'usine (`code`), et ses modeles 3D
pub fn car_sig(code: String, dir: &Path) -> String {
    if code.is_empty() { code } else { with_extra(code, "car", dir) }
}
/// Ajoute « .XXXX » : ce que le code de base ne voit pas. Map : fichiers de config du mod ; voiture : noms et tailles des modeles 3D.
/// Les anciens codes, sans cette partie, se comparent sur la premiere moitie seulement.
fn with_extra(base: String, kind: &str, dir: &Path) -> String {
    let mut l: Vec<String> = parts(kind, dir).into_iter().filter(|p| kind == "car" || p.2).map(|p| format!("{}:{}", p.0, p.1)).collect();
    l.sort();
    format!("{base}.{}", format!("{:x}", md5::compute(l.join("|").as_bytes()))[..4].to_uppercase())
}
/// Fichiers qui font la version d'un mod : (nom, empreinte, fichier de config ?)
fn parts(kind: &str, dir: &Path) -> Vec<(String, String, bool)> {
    let mut l = vec![];
    let mut todo: Vec<(PathBuf, String, u8)> = vec![(dir.to_path_buf(), String::new(), 0)];
    while let Some((d, rel, depth)) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                // data et extension, y compris ceux des autres traces de la map
                if kind == "track" && (n == "data" || n == "extension" || depth == 0 && !matches!(n.as_str(), "ui" | "ai" | "skins" | "texture" | "content") || rel.contains("extension") && depth < 4) {
                    todo.push((e.path(), format!("{rel}{n}/"), depth + 1));
                }
                continue;
            }
            let m = e.metadata().map(|m| m.len()).unwrap_or(0);
            if n.ends_with(".kn5") {
                if depth == 0 {
                    l.push((n, m.to_string(), false));
                }
            } else if kind == "track" && (n.ends_with(".ini") || n.ends_with(".lua")) && n != "desktop.ini" && track_ok(&e.path()) && m < 4 << 20 {
                l.push((format!("{rel}{n}"), format!("{:x}", md5::compute(std::fs::read(e.path()).unwrap_or_default())), true));
            }
        }
    }
    l
}
/// Date du fichier important change en dernier (reglages compris) : dit si ma version est plus recente que celle du groupe
pub fn mod_time(dir: &Path) -> i64 {
    let mut m = 0;
    for d in [dir.to_path_buf(), dir.join("data")] {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if [".kn5", ".ini", ".acd", ".lua"].iter().any(|x| n.ends_with(x)) && n != "desktop.ini" {
                let t = e.metadata().and_then(|x| x.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs() as i64);
                m = m.max(t);
            }
        }
    }
    m
}
/// Une petite empreinte par fichier important. Si tous ceux du groupe sont chez moi, j'ai cette version,
/// meme s'il reste dans mon dossier des fichiers d'une ancienne version (Content Manager installe par-dessus sans effacer).
pub fn mod_set(kind: &str, code: &str, dir: &Path) -> Vec<String> {
    let mut l: Vec<String> = parts(kind, dir).into_iter().map(|p| format!("{}:{}", p.0, p.1)).collect();
    if kind == "car" {
        if code.is_empty() {
            return vec![];
        }
        l.push(format!("acd:{}", code.split('.').next().unwrap_or("")));
    }
    if l.is_empty() || l.len() > 300 {
        return vec![];
    }
    let mut o: Vec<String> = l.iter().map(|x| format!("{:x}", md5::compute(x.as_bytes()))[..8].to_string()).collect();
    o.sort();
    o.dedup();
    o
}
/// Maps livrees avec le jeu ou ses DLC
pub fn kunos_track(id: &str) -> bool {
    let id = id.to_lowercase();
    id.starts_with("ks_") || ["drift", "imola", "magione", "monza", "mugello", "spa", "trento-bondone"].contains(&id.as_str())
}
/// Nom d'une map, lu dans sa fiche
pub fn track_name(p: &Path, id: &str) -> String {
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
            let re = regex::Regex::new(r#""name"\s*:\s*"((?:[^"\\\r\n]|\\.)*)""#).unwrap();
            if let Some(m) = re.captures(&t) {
                name = json_text(&m[1]);
                // nom du layout en moins (« Piton Hyacinthe - montee » -> « Piton Hyacinthe »)
                break;
            }
        }
    }
    if name.is_empty() {
        name = id.to_string();
    }
    name
}
pub fn tracks(ac: &Path) -> Vec<Value> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(ac.join("content").join("tracks")) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let id = e.file_name().to_string_lossy().to_string();
        let name = track_name(&p, &id);
        out.push(json!({"id": id, "name": name, "fp": "", "sig": track_sig(&p), "set": mod_set("track", "", &p), "mt": mod_time(&p), "kunos": kunos_track(&id)}));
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

// --------------------------------------------------------------------------- //
//  Envoi de voitures entre amis (zip temporaire, envoi par morceaux, reprise)
// --------------------------------------------------------------------------- //
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Extensions qu'une voiture AC peut contenir. Tout le reste (exe, dll, scripts...) est ignore.
const CAR_EXT: &[&str] = &["kn5", "ini", "acd", "lut", "rto", "json", "png", "jpg", "jpeg", "dds", "bmp", "bank", "txt", "lua", "ksanim", "csv", "vao-patch", "md", "wav", "ogg", "hdr"];
/// En plus pour une map : trajectoires, textures CSP groupees, herbe...
const TRACK_EXT: &[&str] = &["ai", "zip", "bin", "cfg", "grid", "grass", "tif", "tga", "webp", "gif", "ttf", "db"];
const CHUNK: usize = 4 * 1024 * 1024;
pub const MAX_ZIP: u64 = 2 * 1024 * 1024 * 1024;

fn jobs() -> &'static Mutex<HashMap<String, Value>> {
    static J: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    J.get_or_init(|| Mutex::new(HashMap::new()))
}
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
/// Met a jour un transfert (garde les champs deja connus : debut, vitesse...).
fn job_set(key: &str, v: Value) {
    let mut j = jobs().lock().unwrap();
    let e = j.entry(key.to_string()).or_insert_with(|| json!({"key": key, "started": now_s()}));
    let phase_changed = v.get("phase").is_some() && v.get("phase") != e.get("phase");
    if let Some(o) = v.as_object() {
        for (k, x) in o {
            e[k] = x.clone();
        }
    }
    if phase_changed {
        for k in ["speed", "eta", "pt", "pb", "t0", "b0"] {
            e.as_object_mut().unwrap().remove(k);
        }
    }
}
/// Avancement + vitesse lissee et temps restant estime.
/// Corps d'un morceau d'envoi qui met a jour la progression au fur et a mesure.
struct Counted<'a> {
    data: &'a [u8],
    pos: usize,
    key: &'a str,
    base: u64,
    total: u64,
}
impl std::io::Read for Counted<'_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if is_cancelled(self.key) {
            // surtout pas ErrorKind::Interrupted : la lecture serait relancee sans fin
            return Err(std::io::Error::new(std::io::ErrorKind::Other, CANCEL));
        }
        let n = (self.data.len() - self.pos).min(out.len()).min(64 * 1024);
        out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        progress(self.key, self.base + self.pos as u64, self.total);
        Ok(n)
    }
}
fn job_phase(key: &str) -> String {
    jobs().lock().unwrap().get(key).and_then(|j| j["phase"].as_str().map(|s| s.to_string())).unwrap_or_default()
}

fn progress(key: &str, done: u64, total: u64) {
    let mut j = jobs().lock().unwrap();
    let Some(e) = j.get_mut(key) else { return };
    let t = now_ms();
    e["done"] = json!(done);
    e["total"] = json!(total);
    match (e["pt"].as_u64(), e["pb"].as_u64()) {
        (Some(pt), Some(pb)) if t.saturating_sub(pt) >= 500 => {
            let dt = (t - pt) as f64 / 1000.0;
            let (t0, b0) = (e["t0"].as_u64().unwrap_or(pt), e["b0"].as_u64().unwrap_or(pb));
            let inst = done.saturating_sub(pb) as f64 / dt;
            // au debut : moyenne depuis le depart. Ensuite : moyenne glissante sur environ 5 s, le temps restant ne saute plus
            let sp = match e["speed"].as_f64() {
                Some(s) if t.saturating_sub(t0) > 5000 => {
                    let k = (-dt / 5.0).exp();
                    s * k + inst * (1.0 - k)
                }
                _ => done.saturating_sub(b0) as f64 * 1000.0 / t.saturating_sub(t0).max(1) as f64,
            };
            e["speed"] = json!(sp);
            e["eta"] = if sp > 1.0 { json!(((total.saturating_sub(done)) as f64 / sp).round()) } else { Value::Null };
            e["pt"] = json!(t);
            e["pb"] = json!(done);
        }
        (Some(_), Some(_)) => {}
        _ => {
            for (k, v) in [("pt", t), ("t0", t), ("pb", done), ("b0", done)] {
                e[k] = json!(v);
            }
        }
    }
}
fn cancels() -> &'static Mutex<std::collections::HashSet<String>> {
    static C: OnceLock<Mutex<std::collections::HashSet<String>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}
fn is_cancelled(key: &str) -> bool {
    cancels().lock().unwrap().contains(key)
}
/// Appel discret, sans rien afficher : vrai si le serveur a accepte
pub fn say(root: &Path, path: &str, body: &Value) -> bool {
    let st = load(root);
    st.get("token").is_some() && http(&st, "POST", path, body).is_ok()
}
/// Un telechargement de mod pas encore commence : retire tout de suite, sans attendre que son tour arrive
fn drop_waiting(key: &str) -> bool {
    let mut g = jobs().lock().unwrap();
    match g.get_mut(key) {
        Some(j) if j["kind"] == "dget" && j["phase"] == "wait" && j["n"].as_u64().map_or(false, |n| n > 0) => {
            j["n"] = json!(0);
            true
        }
        _ => false,
    }
}
pub fn cancel_job(root: &Path, key: &str) -> bool {
    // voiture deja telechargee qui attend un choix : plus aucun transfert ne tourne, on termine ici
    let waiting = jobs().lock().unwrap().get(key).filter(|j| j["phase"].as_str() == Some("choose")).map(|j| j["id"].as_i64().unwrap_or(0));
    if let Some(id) = waiting {
        let _ = std::fs::remove_file(ready_zip(id));
        finish(root, key, Err(CANCEL.into()));
        let st = load(root);
        std::thread::spawn(move || {
            if let Some(tok) = st.get("token").and_then(|t| t.as_str()) {
                let _ = agent(20).post(&format!("{}/v1/transfer/refuse", base_url(&st))).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id}));
            }
        });
        return true;
    }
    if drop_waiting(key) {
        finish(root, key, Err(CANCEL.into()));
        return true;
    }
    let active = jobs().lock().unwrap().get(key).map_or(false, |j| !matches!(j["phase"].as_str(), Some("done") | Some("error") | Some("cancelled")));
    if active {
        cancels().lock().unwrap().insert(key.to_string());
    }
    active
}
/// Annule d'un coup tout ce qui tourne ou attend (`kinds` vide : toutes les sortes). Une voiture recue qui attend un choix n'est pas touchee.
pub fn cancel_all(root: &Path, kinds: &[&str]) -> usize {
    let (mut n, mut gone) = (0, vec![]);
    {
        let mut j = jobs().lock().unwrap();
        let mut c = cancels().lock().unwrap();
        for (k, v) in j.iter_mut() {
            let kind = v["kind"].as_str().unwrap_or("").to_string();
            if matches!(v["phase"].as_str(), Some("done") | Some("error") | Some("cancelled") | Some("choose")) || !(kinds.is_empty() || kinds.contains(&kind.as_str())) {
                continue;
            }
            if kind == "dget" && v["phase"] == "wait" {
                if v["n"].as_u64() != Some(0) {
                    v["n"] = json!(0);
                    gone.push(k.clone());
                }
                continue;
            }
            n += c.insert(k.clone()) as usize;
        }
    }
    for k in &gone {
        finish(root, k, Err(CANCEL.into()));
    }
    n + gone.len()
}
const CANCEL: &str = "__annule__";
fn hist_file(root: &Path) -> PathBuf {
    root.join("transferts.json")
}
pub fn history(root: &Path) -> Value {
    std::fs::read(hist_file(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(|v: &Value| v.is_array()).unwrap_or(json!([]))
}
pub fn history_clear(root: &Path) {
    let _ = std::fs::remove_file(hist_file(root));
}
/// Fin d'un transfert : etat final + ligne d'historique.
fn finish(root: &Path, key: &str, res: Result<Value, String>) {
    cancels().lock().unwrap().remove(key);
    let (phase, extra) = match res {
        Ok(v) => ("done", v),
        Err(m) if m == CANCEL => ("cancelled", json!({})),
        Err(m) => ("error", json!({"msg": m})),
    };
    let mut p = extra.clone();
    p["phase"] = json!(phase);
    p["at"] = json!(now_s());
    job_set(key, p);
    let j = jobs().lock().unwrap().get(key).cloned().unwrap_or(json!({}));
    // deux transferts peuvent finir ensemble : l'historique s'ecrit l'un apres l'autre
    static H: Mutex<()> = Mutex::new(());
    let _h = H.lock().unwrap_or_else(|p| p.into_inner());
    let mut h = history(root).as_array().cloned().unwrap_or_default();
    h.insert(0, json!({"kind": j["kind"], "car": j["car"], "car_id": j["car_id"], "peer": j.get("to").or(j.get("from")).cloned().unwrap_or(Value::Null),
                       "size": j["total"], "status": phase, "msg": j.get("msg").cloned().unwrap_or(Value::Null), "place": j.get("place").cloned().unwrap_or(Value::Null),
                       "installed": j.get("installed").cloned().unwrap_or(Value::Null), "started": j["started"], "ended": now_s()}));
    h.truncate(200);
    let _ = std::fs::write(hist_file(root), serde_json::to_vec_pretty(&Value::Array(h)).unwrap_or_default());
}
pub fn jobs_list() -> Value {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut j = jobs().lock().unwrap();
    j.retain(|_, v| !matches!(v["phase"].as_str(), Some("done") | Some("error") | Some("cancelled")) || now.saturating_sub(v["at"].as_u64().unwrap_or(0)) < 120);
    // toujours dans l'ordre ou ils ont ete demandes : les lignes ne changent pas de place a l'ecran
    let mut l: Vec<Value> = j.values().cloned().collect();
    l.sort_by_key(|v| (v["started"].as_u64().unwrap_or(0), v["seq"].as_u64().unwrap_or(0)));
    Value::Array(l)
}
fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn ext_ok(p: &Path) -> bool {
    let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    CAR_EXT.iter().any(|e| n.ends_with(&format!(".{e}")))
}
fn track_ok(p: &Path) -> bool {
    let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
    ext_ok(p) || TRACK_EXT.iter().any(|e| n.ends_with(&format!(".{e}")))
}
/// Fichiers acceptes pour ce type de mod
pub type Accept = fn(&Path) -> bool;
pub fn accept(kind: &str) -> Accept {
    if kind == "track" { track_ok } else { ext_ok }
}
fn tmp_file(tag: &str) -> PathBuf {
    let mut b = [0u8; 8];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut b);
    std::env::temp_dir().join(format!("actuner-{tag}-{}.zip", b.iter().map(|x| format!("{x:02x}")).collect::<String>()))
}
fn sha_file(p: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut f = std::fs::File::open(p)?;
    std::io::copy(&mut f, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}

/// Son mis par l'app : laisse de cote, joint a la voiture, ou envoye tout seul
#[derive(Clone, Copy, PartialEq)]
pub enum Son {
    Sans,
    Avec,
    Seul,
}
/// Fin du nom d'un envoi qui ne contient que le son
pub const SON_SEUL: &str = " · son";
/// Zip d'une voiture : dossier <id>/ avec seulement les fichiers d'une voiture AC.
/// Zippe la voiture D'ORIGINE : si tes reglages sont appliques, on remet a leur place le data.acd
/// et le dossier data d'origine (mis de cote par l'app), jamais la version tunee.
fn zip_car(dir: &Path, id: &str, out: &Path, key: &str, root: &Path, avec: Son) -> Result<u64, String> {
    let (files, _tmp) = car_files(dir, id, root, avec)?;
    write_zip(files, id, out, key)
}
/// Fichiers effaces quand on n'en a plus besoin
struct Temps(Vec<PathBuf>);
impl Drop for Temps {
    fn drop(&mut self) {
        for t in &self.0 {
            let _ = std::fs::remove_file(t);
        }
    }
}
type Files = Vec<(String, PathBuf)>;
fn car_files(dir: &Path, id: &str, root: &Path, avec: Son) -> Result<(Files, Temps), String> {
    let backups = root.join("backups");
    let marked = dir.join("data").join(crate::car::MARKER).is_file();
    let parked = dir.join(crate::car::PARKED);
    let live = dir.join("data.acd");
    let orig_acd = if parked.is_file() && (marked || !live.is_file()) {
        Some(parked.clone())
    } else if live.is_file() && !marked {
        Some(live.clone())
    } else {
        let b = backups.join(id).join("original_data.acd");
        b.is_file().then_some(b)
    };
    let mut guard = Temps(vec![]);
    let temps = &mut guard.0;
    let mut files: Vec<(String, PathBuf)> = vec![];
    let mut stack = if avec == Son::Seul { vec![] } else { vec![dir.to_path_buf()] };
    let son = crate::sound::to_send(root, dir).filter(|_| avec != Son::Seul);
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let ft = e.file_type().map_err(|e| e.to_string())?;
            if ft.is_symlink() {
                continue;
            }
            let p = e.path();
            let rel = p.strip_prefix(dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
            let top = rel.split('/').next().unwrap_or("").to_lowercase();
            // fichiers de l'app et version tunee : jamais envoyes
            if top == "data.acd.accartuner" || top == "data.__tmp" || top == "data.acd" || (marked && top == "data") {
                continue;
            }
            // fumee et volumes sont a toi : le pote recoit le fichier du mod
            if rel.eq_ignore_ascii_case("extension/ext_config.ini") {
                let raw = std::fs::read(&p).map_err(|e| e.to_string())?;
                let txt = crate::util::latin1_decode(&raw);
                let clean = crate::api::strip_our_blocks(&txt);
                if clean != txt {
                    if !clean.trim().is_empty() {
                        let t = tmp_file("ext");
                        std::fs::write(&t, crate::util::latin1_encode(&clean)?).map_err(|e| e.to_string())?;
                        files.push((rel, t.clone()));
                        temps.push(t);
                    }
                    continue;
                }
            }
            if ft.is_dir() {
                stack.push(p);
            } else if ext_ok(&p) && !(son.is_some() && crate::sound::is_ours(id, &rel)) {
                files.push((rel, p));
            }
        }
    }
    // le son du mod, pas celui que tu as mis
    if let Some((b, g)) = son {
        files.extend(b.map(|p| (format!("sfx/{id}.bank"), p)));
        files.extend(g.map(|p| ("sfx/GUIDs.txt".to_string(), p)));
    }
    // ton son a part : l'original reste a sa place, et ton pote peut y revenir
    if avec != Son::Sans {
        let t = tmp_file("son");
        temps.push(t.clone());
        let l = crate::sound::pack(root, dir, crate::api::volumes_of(dir), &t)?;
        if l.is_empty() && avec == Son::Seul {
            return Err("cette voiture a le son du mod : rien à envoyer".into());
        }
        files.extend(l);
    }
    if let Some(a) = orig_acd.filter(|_| avec != Son::Seul) {
        files.push(("data.acd".into(), a));
    }
    if marked && avec != Son::Seul {
        let od = backups.join(id).join("orig_data");
        let st: Value = std::fs::read(root.join("state").join(format!("{id}.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
        let had = st.get("had_data_dir").and_then(|v| v.as_bool()).unwrap_or(od.is_dir());
        if had && od.is_dir() {
            let mut stack = vec![od.clone()];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
                    let ft = e.file_type().map_err(|e| e.to_string())?;
                    if ft.is_symlink() {
                        continue;
                    }
                    if ft.is_dir() {
                        stack.push(e.path());
                    } else if ext_ok(&e.path()) {
                        let rel = e.path().strip_prefix(&od).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                        files.push((format!("data/{rel}"), e.path()));
                    }
                }
            }
        }
    }
    if avec != Son::Seul && !files.iter().any(|(r, _)| r == "data.acd" || r.starts_with("data/")) {
        return Err("données d'origine de la voiture introuvables : remets-la d'origine avant de l'envoyer".into());
    }
    Ok((files, guard))
}
const PRESET: &str = "preset.json";
/// Ajoute le preset choisi dans l'archive d'une voiture : <voiture>/actuner/preset.json
fn join_preset(zp: &Path, id: &str, p: &[u8]) -> Result<u64, String> {
    use std::io::Write;
    let e = |e: String| format!("preset impossible à joindre : {e}");
    let f = std::fs::OpenOptions::new().read(true).write(true).open(zp).map_err(|x| e(x.to_string()))?;
    let mut z = zip::ZipWriter::new_append(f).map_err(|x| e(x.to_string()))?;
    z.start_file(format!("{id}/{}/{PRESET}", crate::sound::PACK), zip::write::SimpleFileOptions::default()).map_err(|x| e(x.to_string()))?;
    z.write_all(p).map_err(|x| e(x.to_string()))?;
    z.finish().map_err(|x| e(x.to_string()))?;
    zp.metadata().map(|m| m.len()).map_err(|x| e(x.to_string()))
}
/// Un preset seul, dans sa petite archive : <empreinte>/preset.json
fn zip_preset(zp: &Path, id: &str, p: &[u8]) -> Result<u64, String> {
    use std::io::Write;
    let e = |e: String| format!("preset impossible à envoyer : {e}");
    let mut z = zip::ZipWriter::new(std::fs::File::create(zp).map_err(|x| e(x.to_string()))?);
    z.start_file(format!("{id}/{PRESET}"), zip::write::SimpleFileOptions::default()).map_err(|x| e(x.to_string()))?;
    z.write_all(p).map_err(|x| e(x.to_string()))?;
    z.finish().map_err(|x| e(x.to_string()))?;
    zp.metadata().map(|m| m.len()).map_err(|x| e(x.to_string()))
}
fn unzip_preset(zp: &Path, id: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let bad = || "preset reçu illisible".to_string();
    let mut z = zip::ZipArchive::new(std::fs::File::open(zp).map_err(|e| e.to_string())?).map_err(|_| bad())?;
    let f = z.by_name(&format!("{id}/{PRESET}")).map_err(|_| bad())?;
    let mut b = vec![];
    f.take((4 << 20) + 1).read_to_end(&mut b).map_err(|_| bad())?;
    if b.len() > 4 << 20 { Err(bad()) } else { Ok(b) }
}
/// Sort le preset joint du dossier de la voiture et le range dans la liste. Illisible : la voiture reste installee.
fn take_preset(root: &Path, car: &Path, id: &str) -> Option<String> {
    let d = car.join(crate::sound::PACK);
    let raw = std::fs::read(d.join(PRESET)).ok().filter(|b| b.len() < 4 << 20);
    if d.join(PRESET).is_file() {
        let _ = std::fs::remove_file(d.join(PRESET));
        let _ = std::fs::remove_dir(&d);
    }
    crate::api::preset_joined(root, &raw?, id).ok()
}
/// Range les fichiers dans <id>/ ; la barre avance et l'annulation marche
fn write_zip(mut files: Vec<(String, PathBuf)>, id: &str, out: &Path, key: &str) -> Result<u64, String> {
    use std::io::Write;
    files.sort();
    let total: u64 = files.iter().filter_map(|(_, f)| f.metadata().ok()).map(|m| m.len()).sum();
    if total > MAX_ZIP {
        return Err("trop lourd (2 Go maximum)".into());
    }
    let f = std::fs::File::create(out).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    let mut done = 0u64;
    for (rel, p) in &files {
        let name = format!("{id}/{rel}");
        z.start_file(name, opt).map_err(|e| e.to_string())?;
        let mut src = std::fs::File::open(p).map_err(|e| e.to_string())?;
        // par blocs : la barre avance et l'annulation marche meme sur un .kn5 de plusieurs centaines de Mo
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            if is_cancelled(key) {
                return Err(CANCEL.into());
            }
            let n = std::io::Read::read(&mut src, &mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            z.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            progress(key, done, total);
        }
    }
    z.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
    Ok(std::fs::metadata(out).map(|m| m.len()).unwrap_or(0))
}

/// Zip d'une map : son dossier, sans les fichiers qui n'ont rien a y faire
fn zip_track(dir: &Path, id: &str, out: &Path, key: &str) -> Result<u64, String> {
    write_zip(track_files(dir)?, id, out, key)
}
fn track_files(dir: &Path) -> Result<Files, String> {
    let mut files = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let ft = e.file_type().map_err(|e| e.to_string())?;
            let p = e.path();
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(p);
            } else if track_ok(&p) {
                files.push((p.strip_prefix(dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/"), p));
            }
        }
    }
    if !files.iter().any(|(r, _)| !r.contains('/') && r.to_lowercase().ends_with(".kn5")) {
        return Err("cette map n'a pas de modèle 3D (.kn5)".into());
    }
    Ok(files)
}

// --------------------------------------------------------------------------- //
//  Mise a jour partielle
// --------------------------------------------------------------------------- //
/// Un morceau d'un mod du groupe. Reprend tout seul apres une coupure ; attend son tour si le serveur est occupe.
fn pull_range(st: &Value, tok: &str, base: &mut String, id: i64, from: u64, to: u64, out: &mut dyn std::io::Write, key: &str, tick: &mut dyn FnMut(u64)) -> Result<(), String> {
    let (mut at, mut tries) = (from, 0u64);
    while at < to {
        if is_cancelled(key) {
            return Err(CANCEL.into());
        }
        let r = agent(30).get(&format!("{base}/v1/drive/download?id={id}&offset={at}&len={}", to - at)).set("Authorization", &format!("Bearer {tok}")).call();
        match r {
            Ok(resp) => {
                let mut rd = resp.into_reader().take(to - at);
                let mut buf = vec![0u8; 256 * 1024];
                let had = at;
                while let Ok(n) = rd.read(&mut buf) {
                    if n == 0 || is_cancelled(key) {
                        break;
                    }
                    out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    at += n as u64;
                    tick(n as u64);
                }
                tries = if at > had { 0 } else { tries + 1 };
            }
            Err(ureq::Error::Status(429, resp)) => {
                if resp.into_json::<Value>().map_or(false, |v| v["queued"].as_bool() == Some(true)) {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }
                tries += 1;
                std::thread::sleep(Duration::from_secs(3));
            }
            Err(ureq::Error::Status(c, resp)) if c == 403 || c == 404 => return Err(err_of(ureq::Error::Status(c, resp))),
            Err(e) => {
                tries += 1;
                if tries > 5 {
                    return Err(err_of(e));
                }
                *base = fallback(st, base);
            }
        }
        if tries > 5 {
            return Err("téléchargement interrompu".into());
        }
        if tries > 0 {
            std::thread::sleep(Duration::from_secs(tries));
        }
    }
    Ok(())
}
/// Table des matieres de l'archive du groupe : (fichiers, ou commence la table). Erreur : on prendra ou on enverra tout.
fn group_files(st: &Value, tok: &str, base: &mut String, id: i64, size: u64, item: &str, key: &str) -> Result<(Vec<crate::part::Entry>, u64, Vec<u8>), String> {
    let odd = || "comparaison impossible".to_string();
    let mut from = size.saturating_sub(256 * 1024);
    let mut tail = vec![];
    pull_range(st, tok, base, id, from, size, &mut tail, key, &mut |_| {})?;
    let (at, len) = match crate::part::table(&tail, from) {
        Some(t) => t,
        None => return Err(odd()),
    };
    if len > 32 << 20 {
        return Err(odd());
    }
    if at < from {
        let mut head = vec![];
        pull_range(st, tok, base, id, at, from, &mut head, key, &mut |_| {})?;
        head.extend(tail);
        (tail, from) = (head, at);
    }
    let s = (at - from) as usize;
    let e = crate::part::entries(&tail[s..s + len as usize], at, item).ok_or_else(odd)?;
    Ok((e, at, tail.split_off(s)))
}
fn mod_files(kind: &str, dir: &Path, id: &str, root: &Path) -> Result<(Files, Temps), String> {
    if kind == "track" { Ok((track_files(dir)?, Temps(vec![]))) } else { car_files(dir, id, root, Son::Sans) }
}
/// Ce qui change entre ce PC et le groupe : {files, bytes, total, names}
pub fn drive_diff(root: &Path, ac: &Path, t: &Value, put: bool) -> Result<Value, String> {
    let st = load(root);
    let tok = st["token"].as_str().unwrap_or("").to_string();
    let (id, size, kind, item) = (t["id"].as_i64().unwrap_or(0), t["size"].as_u64().unwrap_or(0), t["kind"].as_str().unwrap_or(""), t["item"].as_str().unwrap_or(""));
    if tok.is_empty() || !safe_item(item) || !matches!(kind, "car" | "track") {
        return Err("mod invalide".into());
    }
    let dir = ac.join("content").join(if kind == "track" { "tracks" } else { "cars" }).join(item);
    if !dir.is_dir() {
        return Err("mod absent de ce PC".into());
    }
    let mut base = base_url(&st);
    let (g, _, _) = group_files(&st, &tok, &mut base, id, size, item, "drive_diff")?;
    let no = || false;
    let (names, bytes, lost): (Vec<String>, u64, usize) = if put {
        let (mine, _tmp) = mod_files(kind, &dir, item, root)?;
        let (new, gone) = crate::part::to_send(&g, &mine, &no);
        let b = new.iter().filter_map(|f| f.1.metadata().ok()).map(|m| m.len()).sum();
        let n = gone.len();
        (new.into_iter().map(|f| f.0).chain(gone).collect(), b, n)
    } else {
        let l = crate::part::to_take(&g, &dir, accept(kind), &no);
        let b = crate::part::ranges(&l).iter().map(|r| r.1 - r.0).sum();
        (l.into_iter().map(|e| e.rel).collect(), b, 0)
    };
    Ok(json!({"files": names.len(), "bytes": bytes, "gone": lost, "total": size, "names": names.iter().take(12).collect::<Vec<_>>()}))
}
/// N'installe que ce qui change. Ok(false) : pas interessant ou pas possible, il faut prendre tout le mod.
fn part_get(root: &Path, st: &Value, tok: &str, base: &mut String, to: &Path, item: &str, kind: &str, id: i64, size: u64, key: &str) -> Result<bool, String> {
    let dir = to.join(item);
    let cancel = || is_cancelled(key);
    let (all, at, table) = match group_files(st, tok, base, id, size, item, key) {
        Ok(x) => x,
        Err(m) if m == CANCEL => return Err(m),
        Err(_) => return Ok(false),
    };
    if all.iter().map(|e| e.size).sum::<u64>() > 4 * MAX_ZIP {
        return Ok(false);
    }
    let need = crate::part::to_take(&all, &dir, accept(kind), &cancel);
    if cancel() {
        return Err(CANCEL.into());
    }
    let r = crate::part::ranges(&need);
    let bytes: u64 = r.iter().map(|x| x.1 - x.0).sum();
    if bytes * 10 > size * 8 {
        return Ok(false);
    }
    job_set(key, json!({"phase": "download", "since": now_s(), "part": true, "total": bytes}));
    let pf = tmp_file("part");
    // a cote du jeu : meme disque, et ni le jeu ni Content Manager ne regardent la
    let stage = to.parent().unwrap_or(to).join(format!(".actuner_maj_{}", now_ms()));
    let res = (|| -> Result<(), String> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&pf).map_err(|e| e.to_string())?);
        let (mut map, mut pos, mut done) = (vec![], 0u64, 0u64);
        for (a, b) in &r {
            pull_range(st, tok, base, id, *a, *b, &mut f, key, &mut |n| { done += n; progress(key, done, bytes) })?;
            map.push((*a, b - a, pos));
            pos += b - a;
        }
        std::io::Write::write_all(&mut f, &table).map_err(|e| e.to_string())?;
        map.push((at, table.len() as u64, pos));
        std::io::Write::flush(&mut f).map_err(|e| e.to_string())?;
        drop(f);
        job_set(key, json!({"phase": "install", "since": now_s()}));
        let _one = install_turn();
        let mut z = crate::part::open(crate::part::Pieces { f: std::fs::File::open(&pf).map_err(|e| e.to_string())?, map, size, pos: 0 })?;
        let names: HashMap<String, usize> = (0..z.len()).filter_map(|i| Some((z.name_for_index(i)?.ok()?.to_lowercase(), i))).collect();
        for e in &need {
            let i = *names.get(&format!("{}/{}", item, e.rel).to_lowercase()).ok_or("fichier absent de l'archive")?;
            let mut src = z.by_index(i).map_err(|e| e.to_string())?;
            let p = stage.join(&e.rel);
            std::fs::create_dir_all(p.parent().unwrap_or(&stage)).map_err(|e| e.to_string())?;
            // la somme de controle de chaque fichier est verifiee a la lecture
            let n = std::io::copy(&mut (&mut src).take(e.size + 1), &mut std::fs::File::create(&p).map_err(|e| e.to_string())?).map_err(|_| "fichier abîmé pendant le téléchargement : réessaie".to_string())?;
            if n != e.size {
                return Err("fichier abîmé pendant le téléchargement : réessaie".into());
            }
        }
        // la version du groupe a un data.acd et pas de dossier data : le mien, reste d'une ancienne version, n'a plus sa place
        let has = |x: &str| all.iter().any(|e| e.rel.to_lowercase().starts_with(x));
        // modeles 3D et reglages d'une ancienne version : mis de cote aussi, comme quand tout le mod est remplace
        let theirs: std::collections::HashSet<String> = all.iter().map(|e| e.rel.to_lowercase()).collect();
        let mut out: Vec<String> = parts(kind, &dir).into_iter().map(|p| p.0).filter(|r| !theirs.contains(r)).collect();
        if kind == "car" && has("data.acd") && !has("data/") {
            out.extend(std::fs::read_dir(dir.join("data")).into_iter().flatten().flatten().filter(|e| e.path().is_file()).map(|e| format!("data/{}", e.file_name().to_string_lossy())));
        }
        if kind == "car" && !has("data.acd") && has("data/") && dir.join("data.acd").is_file() {
            out.push("data.acd".into());
        }
        let keep = root.join("backups").join("remplacees").join(format!("{item}-{}", now_s()));
        crate::part::apply(&stage, &dir, &keep, &need.iter().map(|e| e.rel.clone()).collect::<Vec<_>>(), &out)?;
        let _ = std::fs::remove_dir(dir.join("data")); // seulement s'il est vide
        Ok(())
    })();
    let _ = std::fs::remove_file(&pf);
    let _ = std::fs::remove_dir_all(&stage);
    res.map(|_| true).map_err(|e| if e.contains("os error 112") || e.contains("os error 28)") { "plus assez de place sur le disque".into() } else { e })
}
/// N'envoie que ce qui change. Ok(None) : il vaut mieux tout envoyer.
fn part_zip(root: &Path, st: &Value, tok: &str, base: &mut String, it: &DriveItem, zp: &Path, key: &str) -> Result<Option<(u64, Vec<String>)>, String> {
    let (id, size) = (it.base["id"].as_i64().unwrap_or(0), it.base["size"].as_u64().unwrap_or(0));
    let g = match group_files(st, tok, base, id, size, &it.id, key) {
        Ok(x) => x.0,
        Err(m) if m == CANCEL => return Err(m),
        Err(_) => return Ok(None),
    };
    let own = if it.tmp { it.dir.join("_") } else { root.to_path_buf() };
    let (mine, _tmp) = mod_files(&it.kind, &it.dir, &it.id, &own)?;
    let (new, gone) = crate::part::to_send(&g, &mine, &|| is_cancelled(key));
    if is_cancelled(key) {
        return Err(CANCEL.into());
    }
    if new.is_empty() && gone.is_empty() && it.preset.is_none() {
        return Err("rien n'a changé : le groupe a déjà cette version".into());
    }
    if gone.len() > 2000 {
        return Ok(None);
    }
    let mut n = write_zip(new, &it.id, zp, key)?;
    if let Some(p) = &it.preset {
        n = join_preset(zp, &it.id, p)?;
    }
    if n * 10 > size * 8 {
        return Ok(None);
    }
    Ok(Some((n, gone.into_iter().map(|r| format!("{}/{r}", it.id)).collect())))
}

fn agent(read_secs: u64) -> ureq::Agent {
    // connexions reutilisees entre les morceaux d'un envoi (une par duree de lecture)
    static POOL: std::sync::OnceLock<std::sync::Mutex<HashMap<u64, ureq::Agent>>> = std::sync::OnceLock::new();
    POOL.get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(read_secs)
        .or_insert_with(|| {
            ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .resolver(resolve)
                .timeout_read(Duration::from_secs(read_secs))
                .timeout_write(Duration::from_secs(120))
                .user_agent(&format!("ACCarTuner/{}", crate::VERSION))
                .build()
        })
        .clone()
}
fn err_of(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(_, r) => {
            let v: Value = r.into_json().unwrap_or(Value::Null);
            v.get("error").and_then(|x| x.as_str()).unwrap_or("le serveur a refusé").to_string()
        }
        ureq::Error::Transport(t) => format!("serveur injoignable ({})", t.kind()),
    }
}

/// Envoi en arriere-plan. L'interface suit l'avancement avec jobs_list().
/// Avancement de l'envoi d'un rapport, en %
pub static REPORT_PCT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Envoie un rapport de bug deja cree sur ce PC. `meta` : type, texte, voiture.
pub fn send_report(root: &Path, zip: &Path, meta: &Value) -> Result<(), String> {
    use std::sync::atomic::Ordering::Relaxed;
    REPORT_PCT.store(0, Relaxed);
    let st = load(root);
    let tok = st.get("token").and_then(|t| t.as_str()).ok_or("connecte-toi dans Social pour l'envoyer")?.to_string();
    let data = std::fs::read(zip).map_err(|e| e.to_string())?;
    let sha = { use sha2::Digest; sha2::Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect::<String>() };
    let api = |path: &str, b: &Value| http(&st, "POST", path, b).map_err(|e| match e {
        // serveur d'avant les rapports
        Fail::Api(404, m) if m == "route inconnue" => "le serveur ne reçoit pas encore les rapports".to_string(),
        Fail::Api(_, m) => m.rsplit('\u{1}').next().unwrap_or("").to_string(),
        Fail::Offline(w) => w,
    });
    let mut b = json!({"size": data.len(), "sha": sha, "app": crate::VERSION});
    for k in ["kind", "text", "car"] {
        b[k] = json!(meta[k].as_str().unwrap_or(""));
    }
    let r = api("/v1/report/start", &b)?;
    if r["ready"].as_bool() == Some(true) {
        return Ok(());
    }
    let id = r["id"].as_i64().ok_or("réponse invalide du serveur")?;
    let (mut off, mut tries, mut base) = (r["offset"].as_u64().unwrap_or(0) as usize, 0u64, base_url(&st));
    while off < data.len() {
        let end = (off + 1024 * 1024).min(data.len());
        let res = agent(60).post(&format!("{base}/v1/report/chunk?id={id}&offset={off}")).set("Authorization", &format!("Bearer {tok}")).set("Content-Type", "application/octet-stream").send_bytes(&data[off..end]);
        match res {
            Ok(r) => {
                off = r.into_json::<Value>().ok().and_then(|v| v["offset"].as_u64()).ok_or("réponse invalide du serveur")? as usize;
                tries = 0;
                REPORT_PCT.store((off * 100 / data.len()) as u64, Relaxed);
                continue;
            }
            Err(ureq::Error::Status(409, r)) => {
                // le serveur dit ou reprendre
                let v: Value = r.into_json().unwrap_or(Value::Null);
                off = v["error"].as_str().and_then(|m| m.rsplit(' ').next()).and_then(|x| x.parse().ok()).ok_or("envoi désynchronisé")?;
            }
            Err(ureq::Error::Status(c, r)) if c < 500 && c != 429 => return Err(err_of(ureq::Error::Status(c, r))),
            Err(e) => {
                if tries >= 4 {
                    return Err(err_of(e));
                }
                base = fallback(&st, &base);
            }
        }
        tries += 1;
        if tries > 5 {
            return Err("l'envoi n'avance plus".into());
        }
        std::thread::sleep(Duration::from_secs(tries));
    }
    api("/v1/report/finish", &json!({"id": id})).map(|_| ())
}

/// Recupere un rapport (le serveur verifie que le compte y a droit), le controle, puis le range dans rapports-recus.
pub fn get_report(root: &Path, id: i64, from: &str, sha: &str) -> Result<PathBuf, String> {
    use sha2::Digest;
    let st = load(root);
    let tok = st.get("token").and_then(|t| t.as_str()).ok_or("non connecté")?.to_string();
    let get = |base: &str| agent(60).get(&format!("{base}/v1/admin/report/download?id={id}")).set("Authorization", &format!("Bearer {tok}")).call();
    let first = base_url(&st);
    let r = match get(&first) {
        Err(ureq::Error::Transport(_)) => get(&fallback(&st, &first)),
        r => r,
    }
    .map_err(err_of)?;
    let dir = root.join("rapports-recus");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let who: String = from.chars().filter(|c| c.is_alphanumeric() || "-_".contains(*c)).take(40).collect();
    let (out, tmp) = (dir.join(format!("rapport-{id}-{who}.zip")), dir.join(format!("rapport-{id}.tmp")));
    let res = (|| {
        let mut data = vec![];
        r.into_reader().take(120_000_000).read_to_end(&mut data).map_err(|_| "téléchargement coupé : réessaie")?;
        if sha2::Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect::<String>() != sha {
            return Err("fichier abîmé pendant le téléchargement : réessaie".to_string());
        }
        crate::report::check(&data)?;
        std::fs::write(&tmp, &data).and_then(|_| std::fs::rename(&tmp, &out)).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_file(&tmp);
    res.map(|_| out)
}

pub fn send_car(root: PathBuf, targets: Vec<(String, i64)>, car_id: String, car_name: String, dir: PathBuf, son: Son) -> Value {
    let car_name = if son == Son::Seul { car_name + SON_SEUL } else { car_name };
    let mut go: Vec<(String, i64, String)> = vec![];
    for (to, group) in targets {
        // en direct et dans un groupe : deux envois differents
        let key = format!("send:{to}:{car_id}{}{}", if group > 0 { format!(":{group}") } else { String::new() }, if son == Son::Seul { ":son" } else { "" });
        let busy = jobs().lock().unwrap().get(&key).map_or(false, |j| !matches!(j["phase"].as_str(), Some("done") | Some("error") | Some("cancelled")));
        if busy || go.iter().any(|g| g.2 == key) {
            continue;
        }
        jobs().lock().unwrap().remove(&key);
        cancels().lock().unwrap().remove(&key);
        job_set(&key, json!({"key": key, "kind": "send", "to": to, "group": group, "car": car_name, "car_id": car_id, "phase": "wait", "done": 0, "total": 0, "at": now_s()}));
        go.push((to, group, key));
    }
    if go.is_empty() {
        return json!({"already": true, "count": 0});
    }
    let count = go.len();
    std::thread::spawn(move || {
        let st = load(&root);
        let tok = st.get("token").and_then(|t| t.as_str()).unwrap_or("").to_string();
        let mut base = base_url(&st);
        let zp = tmp_file("send");
        // la voiture est preparee une seule fois, puis envoyee a chacun ; le serveur ne garde qu'un exemplaire
        let mut ready: Option<(u64, String)> = None;
        for (to, group, key) in &go {
            let mut sid: Option<i64> = None;
            let res = (|| -> Result<(), String> {
                if tok.is_empty() {
                    return Err("non connecté".into());
                }
                if is_cancelled(key) {
                    return Err(CANCEL.into());
                }
                if ready.is_none() {
                    job_set(key, json!({"phase": "zip", "since": now_s()}));
                    let size = zip_car(&dir, &car_id, &zp, key, &root, son)?;
                    ready = Some((size, sha_file(&zp).map_err(|e| e.to_string())?));
                }
                let (size, sha) = ready.clone().unwrap();
                upload_car(&st, &tok, &mut base, &zp, size, &sha, to, *group, &car_id, &car_name, key, &mut sid)
            })();
            if matches!(&res, Err(m) if m == CANCEL) {
                if let Some(id) = sid {
                    let _ = agent(20).post(&format!("{base}/v1/transfer/cancel")).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id}));
                }
            }
            finish(&root, key, res.map(|_| json!({})));
        }
        let _ = std::fs::remove_file(&zp);
    });
    json!({"count": count})
}
#[allow(clippy::too_many_arguments)]
fn upload_car(st: &Value, tok: &str, base: &mut String, zp: &Path, size: u64, sha: &str, to: &str, group: i64, car_id: &str, car_name: &str, key: &str, sid: &mut Option<i64>) -> Result<(), String> {
    let r: Value = agent(30)
        .post(&format!("{base}/v1/transfer/start"))
        .set("Authorization", &format!("Bearer {tok}"))
        .send_json(json!({"to": to, "car_id": car_id, "car_name": car_name, "size": size, "sha": sha, "group": group}))
        .map_err(err_of)?
        .into_json()
        .map_err(|e| e.to_string())?;
    let id = r["id"].as_i64().ok_or("réponse invalide du serveur")?;
    *sid = Some(id);
    if r["ready"].as_bool().unwrap_or(false) {
        return Ok(()); // deja sur le serveur : simplement repropose
    }
    push_file(st, tok, base, zp, size, "transfer", id, r["offset"].as_u64().unwrap_or(0), key)
}
/// Envoie le fichier par morceaux (reprise, file d'attente, annulation), puis demande au serveur de le verifier.
#[allow(clippy::too_many_arguments)]
fn push_file(st: &Value, tok: &str, base: &mut String, zp: &Path, size: u64, what: &str, id: i64, mut off: u64, key: &str) -> Result<(), String> {
    let mut f = std::fs::File::open(&zp).map_err(|e| e.to_string())?;
    // les morceaux grossissent quand la connexion suit : moins d'allers-retours, donc plus vite
    let mut buf = vec![0u8; CHUNK * 2];
    let mut part = CHUNK;
    let mut tries = 0;
    job_set(key, json!({"phase": "upload", "since": now_s()}));
    while off < size {
        if is_cancelled(key) {
            return Err(CANCEL.into());
        }
        use std::io::{Read as _, Seek, SeekFrom};
        f.seek(SeekFrom::Start(off)).map_err(|e| e.to_string())?;
        let n = f.read(&mut buf[..part]).map_err(|e| e.to_string())?;
        let t0 = std::time::Instant::now();
        // progression mise a jour pendant l'envoi du morceau (pas seulement a la fin)
        let body = Counted { data: &buf[..n], pos: 0, key: key, base: off, total: size };
        let res = agent(60)
            .post(&format!("{base}/v1/{what}/chunk?id={id}&offset={off}"))
            .set("Authorization", &format!("Bearer {tok}"))
            .set("Content-Type", "application/octet-stream")
            .set("Content-Length", &n.to_string())
            .send(body);
        match res {
            Ok(r) => {
                let v: Value = r.into_json().map_err(|e| e.to_string())?;
                off = v["offset"].as_u64().ok_or("réponse invalide du serveur")?;
                tries = 0;
                part = if t0.elapsed() < Duration::from_secs(4) { CHUNK * 2 } else { CHUNK };
                if job_phase(key) != "upload" {
                    job_set(key, json!({"phase": "upload", "since": now_s(), "pos": 0}));
                }
            }
            Err(ureq::Error::Status(429, r)) => {
                let v: Value = r.into_json().unwrap_or(Value::Null);
                if v["queued"].as_bool() != Some(true) {
                    tries += 1;
                    if tries > 20 {
                        return Err("serveur trop occupé, réessaie plus tard".into());
                    }
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                }
                // serveur occupe : on attend notre tour sans compter d'erreur
                if job_phase(key) != "queue" {
                    job_set(key, json!({"phase": "queue", "since": now_s()}));
                }
                job_set(key, json!({"pos": v["pos"].as_u64().unwrap_or(1)}));
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }
            Err(ureq::Error::Status(403, r)) => return Err(err_of(ureq::Error::Status(403, r))),
            Err(ureq::Error::Status(409, r)) => {
                // le serveur indique ou reprendre
                let v: Value = r.into_json().unwrap_or(Value::Null);
                let m = v["error"].as_str().unwrap_or("");
                off = m.rsplit(' ').next().and_then(|x| x.parse().ok()).ok_or("envoi désynchronisé")?;
            }
            Err(e) => {
                if is_cancelled(key) {
                    return Err(CANCEL.into());
                }
                part = CHUNK;
                tries += 1;
                if tries > 5 {
                    return Err(err_of(e));
                }
                *base = fallback(st, base);
                std::thread::sleep(Duration::from_secs(2 * tries));
            }
        }
        progress(key, off, size);
    }
    // annule pendant le dernier morceau ou la verification : l'envoi ne doit pas partir
    let stop = || if is_cancelled(key) { Err(CANCEL.to_string()) } else { Ok(()) };
    stop()?;
    job_set(key, json!({"phase": "verify", "since": now_s()}));
    let post = |p: &str| agent(180).post(&format!("{base}/v1/{what}/{p}")).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id}));
    match post("finish") {
        Ok(_) => {}
        // reponse perdue pendant que le serveur assemble une mise a jour partielle : on lui redemande ou il en est
        Err(e) if what == "drive" && matches!(&e, ureq::Error::Transport(_)) || matches!(&e, ureq::Error::Status(c, _) if *c >= 502 && what == "drive") => {
            let mut last = err_of(e);
            let mut done = false;
            for _ in 0..120 {
                std::thread::sleep(Duration::from_secs(5));
                match post("state").map_err(err_of).and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string())) {
                    Ok(v) if v["status"] == "ready" => { done = true; break; }
                    Ok(v) if v["status"] == "merging" => {}
                    Ok(_) => { post("finish").map_err(err_of)?; done = true; break; }
                    Err(m) => last = m,
                }
            }
            if !done {
                return Err(last);
            }
        }
        Err(e) => return Err(err_of(e)),
    }
    stop()
}

/// Verifie le zip avant installation : un seul dossier <id>/, chemins propres.
/// Rend le nombre de fichiers qui ne servent pas a une voiture (sauvegardes d'editeur, programmes...) : ils sont retires, le reste est garde.
fn check_zip(path: &Path, car_id: &str, ok: Accept) -> Result<usize, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|_| "fichier reçu illisible".to_string())?;
    if z.len() > 20000 {
        return Err("archive suspecte (trop de fichiers)".into());
    }
    let mut total: u64 = 0;
    let (mut extra, mut kept) = (0, 0);
    for i in 0..z.len() {
        let e = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(p) = e.enclosed_name() else { return Err("chemin interdit dans l'archive".into()) };
        let mut comps = p.components();
        let first = comps.next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
        if !first.eq_ignore_ascii_case(car_id) {
            return Err("l'archive contient autre chose que ce mod".into());
        }
        if e.is_dir() {
            continue;
        }
        if !ok(&p) {
            extra += 1;
            continue;
        }
        kept += 1;
        total += e.size();
        if total > 4 * MAX_ZIP {
            return Err("archive suspecte (trop grosse une fois décompressée)".into());
        }
    }
    if kept == 0 {
        return Err("l'archive ne contient aucun fichier utile".into());
    }
    Ok(extra)
}
/// Reecrit le zip sans les fichiers qui n'ont rien a faire dans une voiture (copie directe, sans recompresser).
fn strip_zip(path: &Path, ok: Accept) -> Result<(), String> {
    let e = |x: std::io::Error| x.to_string();
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).map_err(e)?).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    let res = (|| -> Result<(), String> {
        let mut w = zip::ZipWriter::new(std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(e)?));
        for i in 0..z.len() {
            let f = z.by_index_raw(i).map_err(|e| e.to_string())?;
            if f.is_dir() || f.enclosed_name().map_or(true, |p| !ok(&p)) {
                continue;
            }
            w.raw_copy_file(f).map_err(|e| e.to_string())?;
        }
        std::io::Write::flush(&mut w.finish().map_err(|e| e.to_string())?).map_err(e)
    })();
    drop(z);
    if let Err(m) = res.and_then(|_| std::fs::rename(&tmp, path).map_err(e)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(m);
    }
    Ok(())
}

/// Installe une voiture qui n'existait pas : en cas d'echec, rien ne reste a moitie copie
fn extract_new(path: &Path, dest_cars: &Path, car_id: &str, ok: Accept) -> Result<(), String> {
    extract(path, dest_cars, ok).map_err(|e| {
        let _ = std::fs::remove_dir_all(dest_cars.join(car_id));
        if e.contains("os error 112") || e.contains("os error 28)") {
            return "plus assez de place sur le disque".into();
        }
        e
    })
}
fn extract(path: &Path, dest_cars: &Path, ok: Accept) -> Result<(), String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = e.enclosed_name() else { continue };
        let out = dest_cars.join(rel);
        if !out.starts_with(dest_cars) {
            return Err("chemin interdit".into());
        }
        if e.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if !ok(&out) {
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut e, &mut w).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Reception : telechargement (reprise possible), verification, puis installation ou copie du zip.
/// Ou mettre une voiture recue.
pub enum Dest {
    /// directement dans content/cars
    Install,
    /// zip copie dans ce dossier
    Folder(PathBuf),
    /// on telecharge d'abord, puis l'app demande
    Ask,
    /// envoi qui ne contient que le son
    Sound,
}
/// Son joint : le sort du dossier de la voiture et le met en place. Un son illisible ne bloque pas la voiture.
fn adopt_sound(root: &Path, ac: &Path, dir: &Path, car: Option<&Path>, from: &str) -> Result<bool, String> {
    if !dir.join("son.json").is_file() {
        return Ok(false);
    }
    let r = crate::sound::adopt(root, ac, dir, car, from).and_then(|vol| match car {
        Some(c) => crate::api::set_volumes(&root.join("backups"), c, &vol).map(|_| ()).map_err(|e| e.0),
        None => Ok(()),
    });
    let _ = std::fs::remove_dir_all(dir);
    r.map(|_| true)
}
/// Prend seulement le son d'un zip recu
fn sound_only(root: &Path, ac: &Path, zp: &Path, car_id: &str, name: &str) -> Result<PathBuf, String> {
    let t = tmp_file("pack").with_extension("d");
    let res = (|| {
        std::fs::create_dir_all(&t).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(std::fs::File::open(zp).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            let n = f.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/").to_lowercase()).unwrap_or_default();
            // deux noms connus, rien d'autre
            for k in ["son.json", "son.bank"] {
                if n == format!("{}/{}/{k}", car_id.to_lowercase(), crate::sound::PACK) {
                    let mut o = std::fs::File::create(t.join(k)).map_err(|e| e.to_string())?;
                    std::io::copy(&mut (&mut f).take(500 << 20), &mut o).map_err(|e| e.to_string())?;
                }
            }
        }
        let car = ac.join("content").join("cars").join(car_id);
        let have = car.is_dir();
        if !adopt_sound(root, ac, &t, have.then_some(car.as_path()), name)? {
            return Err("aucun son dans cet envoi".into());
        }
        Ok(if have { car } else { root.join("sons") })
    })();
    let _ = std::fs::remove_dir_all(&t);
    res
}
/// Telecharge par reprises (coupures, file d'attente, annulation)
#[allow(clippy::too_many_arguments)]
fn pull_file(st: &Value, tok: &str, base: &mut String, what: &str, id: i64, size: u64, zp: &Path, key: &str) -> Result<(), String> {
    let mut tries = 0;
    loop {
        let have = std::fs::metadata(zp).map(|m| m.len()).unwrap_or(0);
        if have >= size {
            break;
        }
        if is_cancelled(key) {
            return Err(CANCEL.into());
        }
        // lecture limitee a 30 s sans donnees : une connexion figee est relancee au lieu de bloquer
        let r = agent(30).get(&format!("{base}/v1/{what}/download?id={id}&offset={have}")).set("Authorization", &format!("Bearer {tok}")).call();
        match r {
            Err(ureq::Error::Status(429, resp)) => {
                let v: Value = resp.into_json().unwrap_or(Value::Null);
                if v["queued"].as_bool() == Some(true) {
                    if job_phase(key) != "queue" {
                        job_set(key, json!({"phase": "queue", "since": now_s()}));
                    }
                    job_set(key, json!({"pos": v["pos"].as_u64().unwrap_or(1)}));
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                }
                // serveur deborde : on insiste un moment, pas pour toujours
                tries += 1;
                if tries > 20 {
                    return Err("serveur trop occupé, réessaie plus tard".into());
                }
                std::thread::sleep(Duration::from_secs(5));
                continue;
            }
            // limite du jour : inutile d'insister, le debut du fichier est garde pour la suite
            Err(ureq::Error::Status(403, resp)) => return Err(err_of(ureq::Error::Status(403, resp))),
            Ok(resp) => {
                if job_phase(key) != "download" {
                    job_set(key, json!({"phase": "download", "since": now_s()}));
                }
                let mut f = std::fs::OpenOptions::new().create(true).append(true).open(zp).map_err(|e| e.to_string())?;
                let mut rd = resp.into_reader().take(size - have);
                let mut buf = vec![0u8; 256 * 1024];
                let mut got = have;
                loop {
                    use std::io::Write;
                    let n = match rd.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => n,
                        Err(_) => break, // coupure : on reprend a la position atteinte
                    };
                    f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    got += n as u64;
                    progress(key, got, size);
                    if is_cancelled(key) {
                        break;
                    }
                }
                tries = if got > have { 0 } else { tries + 1 };
            }
            Err(e) => {
                if is_cancelled(key) {
                    return Err(CANCEL.into());
                }
                tries += 1;
                if tries > 5 {
                    return Err(err_of(e));
                }
                *base = fallback(st, base);
            }
        }
        if tries > 5 {
            return Err("téléchargement interrompu".into());
        }
        if tries > 0 {
            std::thread::sleep(Duration::from_secs(2 * tries as u64));
        }
    }
    Ok(())
}
pub fn receive_car(root: PathBuf, ac: PathBuf, t: Value, dest: Dest) -> Value {
    let id = t["id"].as_i64().unwrap_or(0);
    let car_id = t["car_id"].as_str().unwrap_or("").to_string();
    let car_name = t["car_name"].as_str().unwrap_or(&car_id).to_string();
    let (size, sha) = (t["size"].as_u64().unwrap_or(0), t["sha"].as_str().unwrap_or("").to_lowercase());
    let from = t["from"].as_str().unwrap_or("").to_string();
    let key = format!("recv:{id}");
    let ok_id = !car_id.is_empty() && car_id.len() < 120 && car_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ' ')) && !car_id.starts_with('.');
    if !ok_id {
        return json!({"error": "nom de voiture invalide"});
    }
    if matches!(dest, Dest::Install) && ac.join("content").join("cars").join(&car_id).exists() {
        return json!({"error": "tu as déjà une voiture avec ce dossier : enregistre plutôt le zip"});
    }
    if jobs().lock().unwrap().get(&key).map_or(false, |j| !matches!(j["phase"].as_str(), Some("done") | Some("error") | Some("cancelled"))) {
        return json!({"key": key, "already": true});
    }
    jobs().lock().unwrap().remove(&key);
    job_set(&key, json!({"key": key, "kind": "recv", "id": id, "from": from, "car": car_name, "car_id": car_id, "phase": "download", "done": 0, "total": size, "at": now_s(), "since": now_s()}));
    let k2 = key.clone();
    std::thread::spawn(move || {
        let st = load(&root);
        let Some(tok) = st.get("token").and_then(|t| t.as_str()).map(|t| t.to_string()) else { return finish(&root, &k2, Err("non connecté".into())) };
        let mut base = base_url(&st);
        let zp = std::env::temp_dir().join(format!("actuner-recv-{id}.zip"));
        let res = (|| -> Result<String, String> {
            agent(30).post(&format!("{base}/v1/transfer/accept")).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id})).map_err(err_of)?;
            clean_old_zips();
            if !zp.exists() && std::fs::metadata(ready_zip(id)).map(|m| m.len()).unwrap_or(0) == size {
                let _ = std::fs::rename(ready_zip(id), &zp);
            }
            pull_file(&st, &tok, &mut base, "transfer", id, size, &zp, &k2)?;
            if sha_file(&zp).map_err(|e| e.to_string())? != sha {
                return Err("fichier reçu abîmé : redemande l'envoi".into());
            }
            if check_zip(&zp, &car_id, ext_ok)? > 0 {
                strip_zip(&zp, ext_ok)?;
            }
            if matches!(dest, Dest::Ask) {
                // l'app demande ou la mettre ; le zip attend dans le dossier temporaire
                std::fs::rename(&zp, ready_zip(id)).or_else(|_| std::fs::copy(&zp, ready_zip(id)).map(|_| ())).map_err(|e| e.to_string())?;
                job_set(&k2, json!({"phase": "choose", "since": now_s(), "done": size, "total": size, "exists": ac.join("content").join("cars").join(&car_id).exists(), "sound": has_sound(&zp_of(&zp, id))}));
                return Ok(CHOOSE.into());
            }
            job_set(&k2, json!({"phase": "install", "since": now_s()}));
            let place = match &dest {
                Dest::Folder(folder) => {
                    let mut out = folder.join(format!("{car_id}.zip"));
                    let mut n = 2;
                    while out.exists() {
                        out = folder.join(format!("{car_id} ({n}).zip"));
                        n += 1;
                    }
                    std::fs::copy(&zp, &out).map_err(|e| format!("copie impossible : {e}"))?;
                    out
                }
                Dest::Sound => sound_only(&root, &ac, &zp, &car_id, car_name.trim_end_matches(SON_SEUL))?,
                _ => {
                    let cars = ac.join("content").join("cars");
                    if cars.join(&car_id).exists() {
                        return Err("une voiture avec ce dossier existe déjà".into());
                    }
                    extract_new(&zp, &cars, &car_id, ext_ok)?;
                    let c = cars.join(&car_id);
                    crate::sound::check(&root, &c);
                    let _ = adopt_sound(&root, &ac, &c.join(crate::sound::PACK), Some(&c), &car_name);
                    c
                }
            };
            let _ = agent(30).post(&format!("{base}/v1/transfer/done")).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id}));
            Ok(place.to_string_lossy().to_string())
        })();
        // telechargement coupe : le debut est garde, le prochain essai reprend au meme endroit
        let part = matches!(&res, Err(m) if m != CANCEL) && std::fs::metadata(&zp).map_or(false, |m| m.len() > 0 && m.len() < size);
        if !part {
            let _ = std::fs::remove_file(&zp);
        }
        if matches!(&res, Ok(m) if m == CHOOSE) {
            return;
        }
        if matches!(&res, Err(m) if m == CANCEL) {
            // annule : le serveur le garde encore 1 h, l'envoyeur le voit comme refuse
            let _ = agent(20).post(&format!("{base}/v1/transfer/refuse")).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id}));
        }
        finish(&root, &k2, res.map(|place| json!({"place": place, "installed": matches!(dest, Dest::Install | Dest::Sound)})));
    });
    json!({"key": key})
}
fn zp_of(zp: &Path, id: i64) -> PathBuf {
    if zp.exists() { zp.to_path_buf() } else { ready_zip(id) }
}
fn has_sound(zp: &Path) -> bool {
    std::fs::File::open(zp).ok().and_then(|f| zip::ZipArchive::new(f).ok()).map_or(false, |z| z.file_names().any(|n| n.map_or(false, |n| n.ends_with("/actuner/son.json"))))
}
const CHOOSE: &str = "__choisir__";
/// Zips recus et jamais ranges depuis plus de 3 jours (l'envoi a expire sur le serveur).
fn clean_old_zips() {
    let Ok(rd) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(false, |d| d.as_secs() > 3 * 86400);
        if old && n.ends_with(".zip") && (n.starts_with("actuner-ready-") || n.starts_with("actuner-recv-")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
fn ready_zip(id: i64) -> PathBuf {
    std::env::temp_dir().join(format!("actuner-ready-{id}.zip"))
}
/// Installe le zip dans `cars` (ou content/tracks). `replace` : l'ancienne version est gardee de cote, et remise si ca echoue.
fn swap_in(root: &Path, cars: &Path, car_id: &str, zp: &Path, replace: bool, ok: Accept) -> Result<PathBuf, String> {
    swap_with(root, cars, car_id, replace, || extract_new(zp, cars, car_id, ok))
}
/// Meme chose avec un dossier deja ouvert : il est deplace dans le jeu (ou copie, si c'est un autre disque)
fn swap_dir(root: &Path, to: &Path, id: &str, dir: &Path) -> Result<PathBuf, String> {
    swap_with(root, to, id, true, || {
        let dst = to.join(id);
        if std::fs::rename(dir, &dst).is_ok() {
            return Ok(());
        }
        crate::car::copy_dir_all(dir, &dst).map_err(|e| {
            let _ = std::fs::remove_dir_all(&dst);
            if matches!(e.raw_os_error(), Some(112) | Some(28)) { "plus assez de place sur le disque".to_string() } else { e.to_string() }
        })
    })
}
fn swap_with(root: &Path, cars: &Path, car_id: &str, replace: bool, put: impl FnOnce() -> Result<(), String>) -> Result<PathBuf, String> {
    let cur = cars.join(car_id);
    let mut kept: Option<PathBuf> = None;
    if cur.exists() {
        if !replace {
            return Err("tu as déjà ce mod".into());
        }
        // remplacer : l'ancienne version est mise de cote dans le dossier de l'app, jamais supprimee
        if cur.join("data").join(crate::car::MARKER).is_file() {
            return Err("tes réglages sont appliqués sur cette voiture : remets-la d'origine avant de la remplacer".into());
        }
        let keep = root.join("backups").join("remplacees").join(format!("{car_id}-{}", now_s()));
        std::fs::create_dir_all(keep.parent().unwrap()).map_err(|e| e.to_string())?;
        if std::fs::rename(&cur, &keep).is_err() {
            crate::car::copy_dir_all(&cur, &keep).map_err(|e| format!("sauvegarde de l'ancienne version impossible : {e}"))?;
            std::fs::remove_dir_all(&cur).map_err(|e| format!("ancienne version verrouillée (jeu ouvert ?) : {e}"))?;
        }
        kept = Some(keep);
    }
    if let Err(e) = put() {
        // echec : on remet l'ancienne version a sa place
        if let Some(k) = &kept {
            let _ = std::fs::remove_dir_all(&cur);
            if std::fs::rename(k, &cur).is_err() {
                let _ = crate::car::copy_dir_all(k, &cur);
            }
        }
        return Err(e);
    }
    Ok(cur)
}
/// Range une voiture deja telechargee (phase « choose ») : installee dans AC, ou zip copie dans un dossier.
pub fn place_received(root: &Path, ac: &Path, key: &str, folder: Option<PathBuf>, mode: &str) -> Result<Value, String> {
    let j = jobs().lock().unwrap().get(key).cloned().ok_or("transfert introuvable")?;
    if j["phase"].as_str() != Some("choose") {
        return Err("cette voiture n'attend pas de choix".into());
    }
    let id = j["id"].as_i64().unwrap_or(0);
    let car_id = j["car_id"].as_str().unwrap_or("").to_string();
    let zp = ready_zip(id);
    if !zp.exists() {
        finish(root, key, Err("fichier temporaire perdu : redemande l'envoi".into()));
        return Err("fichier temporaire perdu : redemande l'envoi".into());
    }
    job_set(key, json!({"phase": "install", "since": now_s()}));
    let installed = folder.is_none();
    let replace = mode == "replace";
    let car_name = j["car"].as_str().unwrap_or(&car_id).to_string();
    let res = (|| -> Result<String, String> {
        let place = match &folder {
            Some(dir) => {
                let mut out = dir.join(format!("{car_id}.zip"));
                let mut n = 2;
                while out.exists() {
                    out = dir.join(format!("{car_id} ({n}).zip"));
                    n += 1;
                }
                std::fs::copy(&zp, &out).map_err(|e| format!("copie impossible : {e}"))?;
                out
            }
            None if mode == "sound" => sound_only(root, ac, &zp, &car_id, &car_name)?,
            None => {
                let cars = ac.join("content").join("cars");
                let cur = swap_in(root, &cars, &car_id, &zp, replace, ext_ok)?;
                crate::sound::check(root, &cur);
                let _ = adopt_sound(root, ac, &cur.join(crate::sound::PACK), Some(&cur), &car_name);
                cur
            }
        };
        Ok(place.to_string_lossy().to_string())
    })();
    if let Err(e) = &res {
        // on laisse choisir autre chose
        job_set(key, json!({"phase": "choose", "error_hint": e}));
        return Err(e.clone());
    }
    let _ = std::fs::remove_file(&zp);
    let st = load(root);
    if let Some(tok) = st.get("token").and_then(|t| t.as_str()) {
        let _ = agent(30).post(&format!("{}/v1/transfer/done", base_url(&st))).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id}));
    }
    if mode == "sound" {
        job_set(key, json!({"sound_only": true}));
    }
    let place = res.unwrap();
    finish(root, key, Ok(json!({"place": place, "installed": installed})));
    Ok(json!({"ok": true, "place": place, "installed": installed}))
}

// --------------------------------------------------------------------------- //
//  Drive de mods d'un groupe
// --------------------------------------------------------------------------- //
/// Un mod de ce PC a mettre dans le drive
pub struct DriveItem {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
    pub fp: String,
    pub info: Value,
    pub pic: String,
    /// vient d'un zip ouvert par l'app : son dossier temporaire est efface apres l'envoi
    pub tmp: bool,
    /// a envoyer au groupe, a installer dans le jeu de ce PC
    pub share: bool,
    pub here: bool,
    /// preset choisi pour partir avec la voiture
    pub preset: Option<Vec<u8>>,
    /// mot pour le groupe ; rien : le serveur garde celui d'avant
    pub note: Option<String>,
    /// voitures conseillees pour un son ou un preset : [{id, name}]
    pub tips: Value,
    /// n'envoyer que ce qui change depuis cette version du groupe : {id, sha, size}
    pub base: Value,
}
pub fn safe_item(id: &str) -> bool {
    !id.is_empty() && id.len() < 120 && !id.starts_with('.') && !id.ends_with(['.', ' ']) && id.chars().all(|c| c.is_ascii_alphanumeric() || "_-. '()+&".contains(c))
}
fn busy(key: &str) -> bool {
    jobs().lock().unwrap().get(key).map_or(false, |j| !matches!(j["phase"].as_str(), Some("done") | Some("error") | Some("cancelled")))
}
/// Inscrit les travaux a faire ; ceux deja en cours sont ignores
fn ticket() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
fn enlist<T>(items: Vec<T>, make: impl Fn(&T) -> (String, Value)) -> Vec<(String, T)> {
    let mut o: Vec<(String, T)> = vec![];
    for it in items {
        let (key, mut v) = make(&it);
        if busy(&key) || o.iter().any(|x| x.0 == key) {
            continue;
        }
        jobs().lock().unwrap().remove(&key);
        cancels().lock().unwrap().remove(&key);
        v["key"] = json!(key);
        v["phase"] = json!("wait");
        v["seq"] = json!(ticket());
        v["n"] = v["seq"].clone();
        v["done"] = json!(0);
        v["at"] = json!(now_s());
        job_set(&key, v);
        o.push((key, it));
    }
    o
}
/// Telechargements de mods en meme temps. Au-dela, chacun attend son tour, dans l'ordre.
const LANES: usize = 2;
static LANE: Mutex<(usize, Vec<String>)> = Mutex::new((0, Vec::new()));
struct Lane;
impl Lane {
    fn take(key: &str) -> Result<Lane, String> {
        LANE.lock().unwrap_or_else(|p| p.into_inner()).1.push(key.to_string());
        loop {
            {
                let mut g = LANE.lock().unwrap_or_else(|p| p.into_inner());
                let first = g.1.first().map_or(false, |k| k == key);
                if is_cancelled(key) {
                    if let Some(i) = g.1.iter().position(|k| k == key) {
                        g.1.remove(i);
                    }
                    return Err(CANCEL.into());
                }
                if g.0 < LANES && first {
                    g.1.remove(0);
                    g.0 += 1;
                    return Ok(Lane);
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}
impl Drop for Lane {
    fn drop(&mut self) {
        LANE.lock().unwrap_or_else(|p| p.into_inner()).0 -= 1;
    }
}
/// Une seule installation a la fois : les dossiers du jeu et les listes de l'app ne sont jamais touches a deux
fn install_turn() -> std::sync::MutexGuard<'static, ()> {
    static I: Mutex<()> = Mutex::new(());
    I.lock().unwrap_or_else(|p| p.into_inner())
}
/// Ajoute des mods de ce PC au drive, l'un apres l'autre.
pub fn drive_add(root: PathBuf, ac: PathBuf, group: i64, items: Vec<DriveItem>) -> Value {
    // un mod deja en cours d'envoi est ignore : son double sorti d'un zip ne sert plus
    let tmp: Vec<PathBuf> = items.iter().filter(|i| i.tmp).map(|i| i.dir.clone()).collect();
    let go = enlist(items, |i| (format!("dput:{group}:{}:{}", i.kind, i.id), json!({"kind": "dput", "group": group, "mod": i.kind, "car": i.name, "car_id": i.id, "total": 0, "share": i.share, "here": i.here})));
    for d in tmp.iter().filter(|d| !go.iter().any(|g| g.1.dir == **d)) {
        crate::modzip::done(d);
    }
    let n = go.len();
    std::thread::spawn(move || {
        let st = load(&root);
        let tok = st["token"].as_str().unwrap_or("").to_string();
        let mut base = base_url(&st);
        for (key, it) in &go {
            let zp = tmp_file("drive");
            let mut same = false;
            let mut here: Option<Result<bool, String>> = None;
            let res = (|| -> Result<(), String> {
                if it.share && tok.is_empty() {
                    return Err("non connecté".into());
                }
                if is_cancelled(key) {
                    return Err(CANCEL.into());
                }
                if !safe_item(&it.id) {
                    return Err("nom de dossier non accepté (accents ou caractères spéciaux)".into());
                }
                // sur ce PC, une fois l'archive a envoyer prete : le dossier temporaire peut partir
                let place = || -> Result<bool, String> {
                    let to = ac.join("content").join(if it.kind == "track" { "tracks" } else { "cars" });
                    if !to.is_dir() {
                        return Err("dossier du jeu introuvable".into());
                    }
                    let had = to.join(&it.id).exists();
                    let p = swap_dir(&root, &to, &it.id, &it.dir)?;
                    if it.kind == "car" {
                        crate::sound::check(&root, &p);
                    }
                    Ok(had)
                };
                if !it.share {
                    job_set(key, json!({"phase": "install", "since": now_s()}));
                    let r = place();
                    here = Some(r.clone());
                    return r.map(|_| ());
                }
                job_set(key, json!({"phase": "zip", "since": now_s()}));
                let part = if it.base.is_object() { part_zip(&root, &st, &tok, &mut base, it, &zp, key)? } else { None };
                let size = if let Some(p) = &part { p.0 } else if it.kind == "preset" { zip_preset(&zp, &it.id, it.preset.as_deref().unwrap_or_default())? } else if it.kind == "sound" { write_zip(["son.bank", "GUIDs.txt"].map(|n| (n.to_string(), it.dir.join(n))).to_vec(), &it.id, &zp, key)? } else if it.kind == "track" { zip_track(&it.dir, &it.id, &zp, key)? } else { {
                    // un mod sorti d'un zip n'a rien a voir avec tes reglages de la voiture du meme nom
                    let own = if it.tmp { it.dir.join("_") } else { root.clone() };
                    let n = zip_car(&it.dir, &it.id, &zp, key, &own, Son::Sans)?;
                    match &it.preset {
                        Some(p) => join_preset(&zp, &it.id, p)?,
                        None => n,
                    }
                } };
                let sha = sha_file(&zp).map_err(|e| e.to_string())?;
                if it.here {
                    job_set(key, json!({"phase": "install", "since": now_s()}));
                    here = Some(place());
                }
                let set = if matches!(it.kind.as_str(), "sound" | "preset") { vec![] } else { mod_set(&it.kind, &it.fp, &it.dir) };
                let r: Value = agent(30)
                    .post(&format!("{base}/v1/drive/start"))
                    .set("Authorization", &format!("Bearer {tok}"))
                    .send_json({
                        let mut b = json!({"id": group, "kind": it.kind, "item": it.id, "name": it.name, "info": it.info, "pic": it.pic, "fp": it.fp, "set": set, "size": size, "sha": sha});
                        if let Some(n) = &it.note {
                            b["note"] = json!(n);
                        }
                        if let Some(p) = &part {
                            b["base"] = json!({"id": it.base["id"], "sha": it.base["sha"], "gone": p.1});
                        }
                        b
                    })
                    .map_err(err_of)?
                    .into_json()
                    .map_err(|e| e.to_string())?;
                same = r["same"].as_bool() == Some(true);
                job_set(key, json!({"gupd": r["upd"].as_bool() == Some(true)}));
                // un serveur plus ancien ne connait pas les conseils : le son part quand meme
                if it.tips.as_array().map_or(false, |t| !t.is_empty()) {
                    let _ = agent(20).post(&format!("{base}/v1/drive/tips")).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": r["id"], "cars": it.tips}));
                }
                if r["ready"].as_bool() == Some(true) {
                    progress(key, size, size);
                    return Ok(());
                }
                let id = r["id"].as_i64().ok_or("réponse invalide du serveur")?;
                let r = push_file(&st, &tok, &mut base, &zp, size, "drive", id, r["offset"].as_u64().unwrap_or(0), key);
                if matches!(&r, Err(m) if m == CANCEL) {
                    let _ = agent(20).post(&format!("{base}/v1/drive/delete")).set("Authorization", &format!("Bearer {tok}")).send_json(json!({"id": id}));
                }
                r
            })();
            let _ = std::fs::remove_file(&zp);
            if it.tmp {
                crate::modzip::done(&it.dir);
            }
            // installe ici (vrai : c'etait une mise a jour), meme si l'envoi au groupe a rate
            match &here {
                Some(Ok(had)) => job_set(key, json!({"put": true, "upd": had})),
                Some(Err(m)) if it.share => job_set(key, json!({"put_err": m})),
                _ => {}
            }
            finish(&root, key, res.map(|_| json!({"same": same})));
        }
    });
    json!({"count": n})
}
/// Telecharge et installe des mods du drive : deux telechargements a la fois, et l'installation se fait pendant que les suivants arrivent. `replace` : autorise a remplacer celui qui est la.
pub fn drive_get(root: PathBuf, ac: PathBuf, items: Vec<Value>, replace: bool) -> Value {
    let go = enlist(items, |t| (format!("dget:{}", t["id"].as_i64().unwrap_or(0)), json!({"kind": "dget", "id": t["id"], "mod": t["kind"], "car": t["name"], "car_id": t["item"], "total": t["size"]})));
    let n = go.len();
    clean_old_zips();
    let ids: Vec<u64> = { let j = jobs().lock().unwrap(); go.iter().map(|x| j.get(&x.0).and_then(|v| v["n"].as_u64()).unwrap_or(0)).collect() };
    let todo = std::sync::Arc::new(Mutex::new(go.into_iter().zip(ids).collect::<std::collections::VecDeque<_>>()));
    let stop = std::sync::Arc::new(Mutex::new(None::<String>));
    // deux de plus que de telechargements : ceux-la installent ou verifient
    for _ in 0..n.min(LANES + 2) {
        let (root, ac, todo, stop) = (root.clone(), ac.clone(), todo.clone(), stop.clone());
        std::thread::spawn(move || {
        let st = load(&root);
        let tok = st["token"].as_str().unwrap_or("").to_string();
        let mut base = base_url(&st);
        loop {
            let Some(((key, t), num)) = todo.lock().unwrap_or_else(|p| p.into_inner()).pop_front() else { break };
            // prend sa place dans la file ; annule entre-temps, ou relance depuis : ce n'est plus a nous
            let key = &key;
            let lane = Lane::take(key);
            {
                let mut j = jobs().lock().unwrap();
                match j.get_mut(key) {
                    Some(v) if num > 0 && v["n"].as_u64() == Some(num) => v["n"] = json!(0),
                    _ => continue,
                }
            }
            let (id, size, sha) = (t["id"].as_i64().unwrap_or(0), t["size"].as_u64().unwrap_or(0), t["sha"].as_str().unwrap_or("").to_lowercase());
            let (kind, item) = (t["kind"].as_str().unwrap_or(""), t["item"].as_str().unwrap_or("").to_string());
            // le nom contient le debut de l'empreinte : une reprise ne melange jamais deux versions
            let zp = std::env::temp_dir().join(format!("actuner-recv-d{id}-{}.zip", sha.chars().filter(|c| c.is_ascii_hexdigit()).take(12).collect::<String>()));
            let res = (|| -> Result<String, String> {
                if tok.is_empty() {
                    return Err("non connecté".into());
                }
                let lane = lane?;
                if is_cancelled(key) {
                    return Err(CANCEL.into());
                }
                if let Some(m) = stop.lock().unwrap_or_else(|p| p.into_inner()).clone() {
                    return Err(m);
                }
                if !safe_item(&item) || !["car", "track", "sound", "preset"].contains(&kind) || size == 0 {
                    return Err("mod invalide".into());
                }
                // un preset va dans la liste des presets : rien n'est applique
                if kind == "preset" {
                    if size > 4 << 20 {
                        return Err("preset trop lourd".into());
                    }
                    job_set(key, json!({"phase": "download", "since": now_s()}));
                    pull_file(&st, &tok, &mut base, "drive", id, size, &zp, key)?;
                    drop(lane);
                    let good = sha_file(&zp).map_err(|e| e.to_string())? == sha;
                    let _one = install_turn();
                    let r = if good { unzip_preset(&zp, &item).and_then(|b| crate::api::preset_from_group(&root, &b, &item)) } else { Err("fichier abîmé pendant le téléchargement : réessaie".into()) };
                    let _ = std::fs::remove_file(&zp);
                    job_set(key, json!({"preset": r.clone()?}));
                    return Ok(String::new());
                }
                // un son va dans « Mes sons », jamais dans le jeu tant qu'il n'est pas mis sur une voiture
                if kind == "sound" {
                    job_set(key, json!({"phase": "download", "since": now_s()}));
                    pull_file(&st, &tok, &mut base, "drive", id, size, &zp, key)?;
                    drop(lane);
                    let good = sha_file(&zp).map_err(|e| e.to_string())? == sha;
                    job_set(key, json!({"phase": "install", "since": now_s()}));
                    let _one = install_turn();
                    let r = if good { crate::sound::from_group(&root, &zp, &item, t["name"].as_str().unwrap_or("")) } else { Err("fichier abîmé pendant le téléchargement : réessaie".into()) };
                    let _ = std::fs::remove_file(&zp);
                    return r.map(|p| p.to_string_lossy().to_string());
                }
                let to = ac.join("content").join(if kind == "track" { "tracks" } else { "cars" });
                if !to.is_dir() {
                    return Err("dossier du jeu introuvable".into());
                }
                let cur = to.join(&item);
                if cur.exists() && !replace {
                    return Err("tu as déjà ce mod".into());
                }
                if cur.join("data").join(crate::car::MARKER).is_file() {
                    return Err("tes réglages sont appliqués sur cette voiture : remets-la d'origine avant de la mettre à jour".into());
                }
                // deja la, dans une autre version : seulement ce qui change, sauf si on a demande tout le mod
                if cur.is_dir() && t["full"].as_bool() != Some(true) {
                    job_set(key, json!({"phase": "zip", "since": now_s()}));
                    if part_get(&root, &st, &tok, &mut base, &to, &item, kind, id, size, key)? {
                        if kind == "car" {
                            crate::sound::check(&root, &cur);
                            if let Some(n) = take_preset(&root, &cur, &item) {
                                job_set(key, json!({"preset": n}));
                            }
                        }
                        return Ok(cur.to_string_lossy().to_string());
                    }
                }
                job_set(key, json!({"phase": "download", "since": now_s()}));
                pull_file(&st, &tok, &mut base, "drive", id, size, &zp, key)?;
                drop(lane);
                job_set(key, json!({"phase": "install", "since": now_s()}));
                if sha_file(&zp).map_err(|e| e.to_string())? != sha {
                    let _ = std::fs::remove_file(&zp);
                    return Err("fichier abîmé pendant le téléchargement : réessaie".into());
                }
                let ok = accept(kind);
                let _one = install_turn();
                if is_cancelled(key) {
                    return Err(CANCEL.into());
                }
                if check_zip(&zp, &item, ok)? > 0 {
                    strip_zip(&zp, ok)?;
                }
                let place = swap_in(&root, &to, &item, &zp, replace, ok)?;
                if kind == "car" {
                    crate::sound::check(&root, &place);
                }
                if let Some(n) = (kind == "car").then(|| take_preset(&root, &place, &item)).flatten() {
                    job_set(key, json!({"preset": n}));
                }
                let _ = std::fs::remove_file(&zp);
                Ok(place.to_string_lossy().to_string())
            })();
            if matches!(&res, Err(m) if m == CANCEL) {
                let _ = std::fs::remove_file(&zp);
            }
            // limite du jour atteinte : les suivants n'essaient meme pas
            if let Err(m) = &res {
                if m.contains("limite") {
                    *stop.lock().unwrap_or_else(|p| p.into_inner()) = Some(m.clone());
                }
            }
            finish(&root, key, res.map(|p| json!({"place": p, "installed": true})));
        }
        });
    }
    json!({"count": n})
}
/// Version ecrite dans la fiche d'une voiture
pub fn car_version(dir: &Path) -> String {
    let t = std::fs::read(dir.join("ui").join("ui_car.json")).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
    regex::Regex::new(r#""version"\s*:\s*(?:"((?:[^"\\\r\n]|\\.)*)"|([0-9.]+))"#).ok().and_then(|r| r.captures(&t).map(|m| m.get(1).map(|x| json_text(x.as_str())).unwrap_or_else(|| m[2].to_string()))).unwrap_or_default()
}
/// Fiche d'une map, lue dans son ui_track.json (ou celui de son premier trace)
pub fn track_info(dir: &Path) -> Value {
    let mut c = vec![dir.join("ui").join("ui_track.json")];
    let mut l: Vec<PathBuf> = std::fs::read_dir(dir.join("ui")).into_iter().flatten().flatten().map(|e| e.path().join("ui_track.json")).collect();
    l.sort();
    c.extend(l);
    let t = c.iter().find_map(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default();
    let g = |k: &str| regex::Regex::new(&format!(r#""{k}"\s*:\s*"((?:[^"\\\r\n]|\\.)*)""#)).ok().and_then(|r| r.captures(&t).map(|m| json_text(&m[1]))).unwrap_or_default();
    json!({"place": g("country"), "length": g("length"), "author": g("author"), "version": g("version"), "year": g("year")})
}
/// Image d'une map : celle de la fiche, ou de son premier trace
pub fn track_image(dir: &Path) -> Option<PathBuf> {
    let ui = dir.join("ui");
    let mut l: Vec<PathBuf> = std::fs::read_dir(&ui).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    l.sort();
    l.insert(0, ui);
    l.iter().flat_map(|d| ["preview.png", "preview.jpg"].map(|n| d.join(n))).find(|p| p.is_file())
}

#[cfg(test)]
mod zip_tests {
    use super::*;
    #[test]
    fn map_aller_retour_et_remplacement() {
        let t = std::env::temp_dir().join(format!("actmap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let put = |p: PathBuf, b: &[u8]| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        };
        let src = t.join("src").join("ma_map");
        put(src.join("ma_map.kn5"), b"v2");
        put(src.join("ai/fast_lane.ai"), b"ia");
        put(src.join("extension/tex.zip"), b"z");
        put(src.join("virus.exe"), b"non");
        put(src.join("ui/a/ui_track.json"), br#"{"name":"Ma map","country": "La R\u00e9union","length":"4000"}"#);
        put(src.join("ui/a/preview.png"), b"p");
        let z = t.join("m.zip");
        zip_track(&src, "ma_map", &z, "k").unwrap();
        assert_eq!(check_zip(&z, "ma_map", track_ok).unwrap(), 0);
        assert!(check_zip(&z, "ma_map", ext_ok).unwrap() == 2, "une voiture n'accepte pas ces fichiers");
        let (root, to) = (t.join("root"), t.join("content/tracks"));
        std::fs::create_dir_all(&to).unwrap();
        let c = swap_in(&root, &to, "ma_map", &z, false, track_ok).unwrap();
        assert!(c.join("ai/fast_lane.ai").is_file() && c.join("extension/tex.zip").is_file() && !c.join("virus.exe").exists());
        assert_eq!(track_sig(&c), track_sig(&src));
        assert!(swap_in(&root, &to, "ma_map", &z, false, track_ok).is_err());
        put(c.join("ma_map.kn5"), b"ancienne");
        assert_ne!(track_sig(&c), track_sig(&src));
        swap_in(&root, &to, "ma_map", &z, true, track_ok).unwrap();
        assert_eq!(std::fs::read(c.join("ma_map.kn5")).unwrap(), b"v2");
        // l'ancienne est gardee ; un zip casse la remet en place
        assert_eq!(std::fs::read_dir(root.join("backups/remplacees")).unwrap().count(), 1);
        std::fs::write(&z, b"casse").unwrap();
        assert!(swap_in(&root, &to, "ma_map", &z, true, track_ok).is_err());
        assert_eq!(std::fs::read(c.join("ma_map.kn5")).unwrap(), b"v2");
        assert_eq!(track_info(&src)["place"], "La Réunion");
        assert!(track_image(&src).is_some() && kunos_track("Imola") && !kunos_track("ma_map"));
        assert!(safe_item("ma_map") && !safe_item("..") && !safe_item("a/b") && !safe_item("a.") && !safe_item("é"));
        let _ = std::fs::remove_dir_all(&t);
    }
    #[test]
    fn fichier_inconnu_ne_bloque_pas() {
        use std::io::Write;
        let t = std::env::temp_dir().join(format!("actz2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).unwrap();
        let mk = |names: &[&str]| {
            let p = t.join("a.zip");
            let mut w = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            for n in names {
                w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
                w.write_all(n.as_bytes()).unwrap();
            }
            w.finish().unwrap();
            p
        };
        let p = mk(&["r5/data/cameras.ini", "r5/data/cameras.ini.candidate", "r5/x.exe", "r5/r5.kn5"]);
        assert_eq!(check_zip(&p, "r5", ext_ok).unwrap(), 2);
        strip_zip(&p, ext_ok).unwrap();
        assert_eq!(check_zip(&p, "r5", ext_ok).unwrap(), 0);
        extract(&p, &t.join("cars"), ext_ok).unwrap();
        let d = t.join("cars").join("r5");
        assert_eq!(std::fs::read_to_string(d.join("data").join("cameras.ini")).unwrap(), "r5/data/cameras.ini");
        assert!(!d.join("x.exe").exists() && !d.join("data").join("cameras.ini.candidate").exists() && d.join("r5.kn5").exists());
        assert!(check_zip(&mk(&["r5/a.exe"]), "r5", ext_ok).is_err() && check_zip(&mk(&["autre/a.ini"]), "r5", ext_ok).is_err());
        let _ = std::fs::remove_dir_all(&t);
    }
    #[test]
    fn sends_original_not_tuned() {
        let t = std::env::temp_dir().join(format!("actz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let car = t.join("cars").join("ks_test");
        let root = t.join("app");
        std::fs::create_dir_all(car.join("data")).unwrap();
        std::fs::create_dir_all(car.join("ui")).unwrap();
        std::fs::write(car.join("ui").join("ui_car.json"), "{}").unwrap();
        std::fs::write(car.join("data").join(crate::car::MARKER), "acd=1\n").unwrap();
        std::fs::write(car.join("data").join("engine.ini"), "TUNED").unwrap();
        std::fs::write(car.join("data.acd"), "TUNEDACD").unwrap();
        std::fs::write(car.join(crate::car::PARKED), "ORIGACD").unwrap();
        // son change par l'app : c'est celui du mod qui part
        let (o, cars) = (t.join("cars").join("autre"), t.join("rien"));
        std::fs::create_dir_all(o.join("sfx")).unwrap();
        std::fs::create_dir_all(car.join("sfx")).unwrap();
        let g = |c: &str| crate::sound::tests::guids(c, 50);
        std::fs::write(o.join("sfx").join("autre.bank"), crate::sound::tests::bank(2)).unwrap();
        std::fs::write(o.join("sfx").join("GUIDs.txt"), g("autre")).unwrap();
        std::fs::write(car.join("sfx").join("ks_test.bank"), crate::sound::tests::bank(1)).unwrap();
        std::fs::write(car.join("sfx").join("GUIDs.txt"), g("ks_test")).unwrap();
        crate::sound::install_from(&root, &cars, &car, &o, "Autre").unwrap();
        let z = t.join("out.zip");
        zip_car(&car, "ks_test", &z, "k", &root, Son::Sans).unwrap();
        let mut a = zip::ZipArchive::new(std::fs::File::open(&z).unwrap()).unwrap();
        let names: Vec<String> = (0..a.len()).map(|i| a.by_index(i).unwrap().name().unwrap().to_string()).collect();
        assert!(names.contains(&"ks_test/data.acd".to_string()), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("engine.ini") || n.contains("accartuner")), "{names:?}");
        let mut s = String::new();
        use std::io::Read;
        a.by_name("ks_test/data.acd").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "ORIGACD");
        // avec le son : l'original ET le son a part ; seul : rien que lui
        let list = |son| {
            zip_car(&car, "ks_test", &t.join("s.zip"), "k", &root, son).unwrap();
            zip::ZipArchive::new(std::fs::File::open(t.join("s.zip")).unwrap()).unwrap().file_names().map(|n| n.unwrap().to_string()).collect::<Vec<_>>()
        };
        let w = list(Son::Avec);
        assert!(w.iter().filter(|n| n.contains("/sfx/")).count() == 2 && w.iter().filter(|n| n.contains("/actuner/")).count() == 2 && has_sound(&t.join("s.zip")), "{w:?}");
        assert_eq!(list(Son::Seul).len(), 2);
        let mut b = vec![];
        a.by_name("ks_test/sfx/ks_test.bank").unwrap().read_to_end(&mut b).unwrap();
        assert!(b == crate::sound::tests::bank(1) && names.iter().filter(|n| n.contains("/sfx/")).count() == 2, "{names:?}");
        let _ = std::fs::remove_dir_all(&t);
    }
}

#[cfg(test)]
mod cancel_tests {
    use super::*;
    #[test]
    fn cancelled_body_stops() {
        let key = "test:cancel";
        cancels().lock().unwrap().insert(key.into());
        let data = [0u8; 1000];
        let mut c = Counted { data: &data, pos: 0, key, base: 0, total: 1000 };
        assert!(std::io::copy(&mut c, &mut std::io::sink()).is_err());
        cancels().lock().unwrap().remove(key);
    }
}

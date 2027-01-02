//! act-server : serveur d'amis d'AC Car Tuner.
//!
//! Ecoute uniquement en local (127.0.0.1) : l'acces depuis internet passe par Tailscale Funnel (HTTPS).
//! Donnees : comptes (mots de passe Argon2id), sessions (jetons hashes), amis, confidentialite,
//! collections (noms + empreintes de voitures/maps, jamais de fichiers), messages et presets partages.

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Request, Response, Server};

mod drive;
mod net;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_BODY: usize = 2 * 1024 * 1024;
const CATS: [&str; 3] = ["cars", "tracks", "presets"];

type R<T> = Result<T, (u16, String)>;
fn bad<T>(code: u16, msg: &str) -> R<T> {
    Err((code, msg.to_string()))
}
fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
fn db_err(e: rusqlite::Error) -> (u16, String) {
    eprintln!("db: {e}");
    (500, "erreur interne du serveur".into())
}

// --------------------------------------------------------------------------- //
//  Limites de debit (memoire)
// --------------------------------------------------------------------------- //
struct Limiter {
    hits: HashMap<String, Vec<Instant>>,
}
impl Limiter {
    fn allow(&mut self, key: &str, max: usize, window: Duration) -> bool {
        let t = Instant::now();
        let v = self.hits.entry(key.to_string()).or_default();
        v.retain(|x| t.duration_since(*x) < window);
        if v.len() >= max {
            return false;
        }
        v.push(t);
        true
    }
    fn gc(&mut self) {
        let t = Instant::now();
        self.hits.retain(|_, v| v.iter().any(|x| t.duration_since(*x) < Duration::from_secs(3600)));
    }
}

/// Envois et telechargements simultanes par defaut ; les suivants attendent leur tour.
const TX_SLOTS: i64 = 6;
#[derive(Default)]
struct Slots {
    /// transfert -> (derniere activite, requetes en cours, joueur)
    active: HashMap<i64, (Instant, u32, i64)>,
    /// file d'attente dans l'ordre d'arrivee : (transfert, dernier passage, joueur)
    waiting: Vec<(i64, Instant, i64)>,
}
/// Places qu'un meme joueur peut prendre en meme temps
const SLOTS_USER: usize = 3;
impl Slots {
    fn clean(&mut self) {
        self.active.retain(|_, (t, busy, _)| *busy > 0 || t.elapsed() < Duration::from_secs(25));
        self.waiting.retain(|(_, t, _)| t.elapsed() < Duration::from_secs(10));
    }
    /// Ok si le transfert peut avancer, sinon sa place dans la file (1 = le prochain).
    fn take(&mut self, id: i64, who: i64, max: usize) -> Result<(), usize> {
        self.clean();
        if let Some(a) = self.active.get_mut(&id) {
            // deux connexions au plus sur le meme fichier (une coupee, une qui reprend)
            if a.1 >= 2 {
                return Err(1);
            }
            a.0 = Instant::now();
            a.1 += 1;
            return Ok(());
        }
        // un transfert a lui, coupe ou annule, ne le fait pas attendre
        let mine: Vec<(i64, bool)> = self.active.iter().filter(|(_, a)| a.2 == who).map(|(k, a)| (*k, a.1 == 0 && a.0.elapsed() > Duration::from_secs(4))).collect();
        if mine.len() >= SLOTS_USER {
            if let Some(o) = mine.iter().find(|m| m.1) {
                self.active.remove(&o.0);
            }
        }
        let pos = match self.waiting.iter().position(|w| w.0 == id) {
            Some(p) => {
                self.waiting[p].1 = Instant::now();
                p
            }
            None => {
                self.waiting.push((id, Instant::now(), who));
                self.waiting.len() - 1
            }
        };
        // le premier de la file qui a encore droit a une place : un joueur a sa limite ne bloque pas les autres
        let full = |u: i64| self.active.values().filter(|a| a.2 == u).count() >= SLOTS_USER;
        if self.active.len() < max && self.waiting.iter().position(|w| !full(w.2)) == Some(pos) {
            self.waiting.remove(pos);
            self.active.insert(id, (Instant::now(), 1, who));
            return Ok(());
        }
        Err(pos + 1)
    }
    fn done_req(&mut self, id: i64) {
        if let Some(a) = self.active.get_mut(&id) {
            a.0 = Instant::now();
            a.1 = a.1.saturating_sub(1);
        }
    }
    /// Fichier parti en entier : sa place est libre tout de suite, sauf si une autre connexion le lit encore
    fn sent(&mut self, id: i64) {
        if self.active.get(&id).map_or(false, |a| a.1 <= 1) {
            self.active.remove(&id);
        }
    }
    fn release(&mut self, id: i64) {
        self.active.remove(&id);
        self.waiting.retain(|w| w.0 != id);
    }
}

struct App {
    db: Mutex<Connection>,
    lim: Mutex<Limiter>,
    dir: PathBuf,
    /// numero d'evenement par joueur : l'app attend dessus (/v1/wait) au lieu d'interroger en boucle
    ev: Mutex<HashMap<i64, u64>>,
    /// identifiant de ce lancement : l'app verifie que l'adresse rapide mene bien ici
    sid: String,
    slots: Mutex<Slots>,
    cv: std::sync::Condvar,
}
/// Adresse du tunnel rapide Cloudflare (cloudflared, service act-tunnel), lue sur son port local.
/// Gardee 20 s en memoire ; vide si le tunnel n'est pas lance.
fn fast_url() -> Option<String> {
    static C: Mutex<Option<(Instant, Option<String>)>> = Mutex::new(None);
    let mut g = C.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((t, v)) = g.as_ref() {
        if t.elapsed() < Duration::from_secs(if v.is_some() { 20 } else { 3 }) {
            return v.clone();
        }
    }
    let v = ["/quicktunnel", "/metrics"].iter().find_map(|p| local_get(20241, p).and_then(|body| find_trycf(&body)));
    *g = Some((Instant::now(), v.clone()));
    v
}
fn local_get(port: u16, path: &str) -> Option<String> {
    use std::io::{Read as _, Write as _};
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut st = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    st.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    write!(st, "GET {path} HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n").ok()?;
    let mut buf = vec![];
    st.take(2_000_000).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}
fn find_trycf(body: &str) -> Option<String> {
    let end = body.find(".trycloudflare.com")?;
    let start = body[..end].rfind(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')).map(|i| i + 1).unwrap_or(0);
    let host = &body[start..end];
    if host.is_empty() || host.len() > 80 || host.starts_with('-') {
        return None;
    }
    Some(format!("https://{host}.trycloudflare.com"))
}

fn bump(app: &App, users: &[i64]) {
    if users.is_empty() {
        return;
    }
    let mut ev = app.ev.lock().unwrap_or_else(|p| p.into_inner());
    let n = now() as u64 * 1000 + (std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_millis()).unwrap_or(0) as u64);
    for u in users {
        let e = ev.entry(*u).or_insert(0);
        *e = (*e + 1).max(n);
    }
    app.cv.notify_all();
}
/// Joueurs concernes par une action (calcule avant de l'executer, pour les groupes supprimes).
fn affected(c: &Connection, me: i64, path: &str, b: &Value) -> Vec<i64> {
    let uid = |n: &str| user_id(c, n).ok();
    let gid = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let members = |g: i64| -> Vec<i64> {
        c.prepare("SELECT user FROM gmembers WHERE grp=?1").and_then(|mut st| st.query_map([g], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect())).unwrap_or_default()
    };
    let friends = || -> Vec<i64> {
        c.prepare("SELECT CASE WHEN a=?1 THEN b ELSE a END FROM friends WHERE (a=?1 OR b=?1) AND status='accepted'")
            .and_then(|mut st| st.query_map([me], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect()))
            .unwrap_or_default()
    };
    let mut out: Vec<i64> = match path {
        "/v1/messages/send" | "/v1/proposals/add" => uid(s(b, "to")).into_iter().collect(),
        "/v1/proposals/ask" => uid(s(b, "from")).into_iter().collect(),
        "/v1/messages/clear" => uid(s(b, "with")).into_iter().collect(),
        "/v1/messages/delete" => c
            .query_row("SELECT recipient FROM messages WHERE id=?1 AND sender=?2", params![b.get("id").and_then(|v| v.as_i64()).unwrap_or(0), me], |r| r.get(0))
            .ok()
            .into_iter()
            .collect(),
        "/v1/friends/request" => {
            if !s(b, "code").trim().is_empty() {
                let code = norm_code(s(b, "code"));
                let fmt = if code.len() == 8 { format!("{}-{}", &code[..4], &code[4..]) } else { code };
                c.query_row("SELECT id FROM users WHERE code=?1", [fmt], |r| r.get(0)).ok().into_iter().collect()
            } else {
                uid(s(b, "name").trim()).into_iter().collect()
            }
        }
        "/v1/friends/accept" | "/v1/friends/remove" | "/v1/friends/block" => uid(s(b, "name")).into_iter().collect(),
        "/v1/privacy" => b.get("friend").and_then(|v| v.as_str()).and_then(uid).into_iter().collect(),
        // nouvelle collection : la comparaison des potes se met a jour toute seule
        "/v1/profile" | "/v1/rename" | "/v1/collection" => friends(),
        // maintenance et fonctions coupees : tout le monde est prevenu tout de suite
        "/v1/admin/push" if b.get("who").map_or(false, |w| w.is_array()) => b["who"].as_array().into_iter().flatten().filter_map(|n| n.as_str().and_then(uid)).collect(),
        "/v1/admin/settings" | "/v1/admin/push" => c.prepare("SELECT id FROM users").and_then(|mut st| st.query_map([], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect())).unwrap_or_default(),
        "/v1/admin/restrict" | "/v1/admin/ban" | "/v1/admin/rename" | "/v1/admin/role" | "/v1/admin/drive/access" => uid(s(b, "name")).into_iter().collect(),
        p if p.starts_with("/v1/groups/") && p != "/v1/groups/messages" && p != "/v1/groups/create" => {
            let mut m = members(gid);
            if p == "/v1/groups/invite" {
                m.extend(uid(s(b, "name")));
            }
            m
        }
        p if p.starts_with("/v1/proposals/") => c
            .query_row("SELECT sender, recipient FROM proposals WHERE id=?1", [gid], |r| Ok(vec![r.get::<_, i64>(0)?, r.get::<_, i64>(1)?]))
            .unwrap_or_default(),
        // un doublon est publie tout de suite : le groupe est prevenu des le depart
        "/v1/admin/drive/act" => drive::members_of(c, &drive::ids(b)),
        "/v1/drive/start" | "/v1/drive/chk_set" => drive::members(c, gid),
        "/v1/drive/ready" => uid(s(b, "by")).into_iter().collect(),
        "/v1/drive/delete" | "/v1/drive/note" | "/v1/drive/tips" => drive::members(c, drive::group_of(c, gid)),
        "/v1/transfer/start" => uid(s(b, "to")).into_iter().collect(),
        p if p.starts_with("/v1/transfer/") => c
            .query_row("SELECT sender, recipient FROM transfers WHERE id=?1", [gid], |r| Ok(vec![r.get::<_, i64>(0)?, r.get::<_, i64>(1)?]))
            .unwrap_or_default(),
        _ => vec![],
    };
    out.retain(|x| *x != me);
    out.sort();
    out.dedup();
    out
}

// --------------------------------------------------------------------------- //
//  Base
// --------------------------------------------------------------------------- //
fn open_db(path: &PathBuf) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-16000; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;
        CREATE TABLE IF NOT EXISTS users(
            id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, pass TEXT NOT NULL,
            created INTEGER NOT NULL, last_seen INTEGER NOT NULL DEFAULT 0,
            p_cars INTEGER NOT NULL DEFAULT 1, p_tracks INTEGER NOT NULL DEFAULT 1, p_presets INTEGER NOT NULL DEFAULT 1);
        CREATE TABLE IF NOT EXISTS sessions(
            hash TEXT PRIMARY KEY, user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created INTEGER NOT NULL, last INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS friends(
            a INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, b INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            status TEXT NOT NULL, by_user INTEGER NOT NULL, created INTEGER NOT NULL, PRIMARY KEY(a,b));
        CREATE TABLE IF NOT EXISTS overrides(
            owner INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, friend INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            cat TEXT NOT NULL, allow INTEGER NOT NULL, PRIMARY KEY(owner,friend,cat));
        CREATE TABLE IF NOT EXISTS collections(
            user INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data TEXT NOT NULL, updated INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS messages(
            id INTEGER PRIMARY KEY, sender INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            recipient INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            kind TEXT NOT NULL, body TEXT NOT NULL, created INTEGER NOT NULL, seen INTEGER NOT NULL DEFAULT 0);
        CREATE INDEX IF NOT EXISTS msg_pair ON messages(sender, recipient, id);
        CREATE INDEX IF NOT EXISTS msg_rcpt ON messages(recipient, seen);",
    )?;
    // colonnes ajoutees en 1.1.0
    let cols: Vec<String> = c.prepare("PRAGMA table_info(users)")?.query_map([], |r| r.get::<_, String>(1))?.filter_map(|x| x.ok()).collect();
    for (col, def) in [("code", "TEXT"), ("recov", "TEXT"), ("profile", "TEXT NOT NULL DEFAULT '{}'"), ("searchable", "INTEGER NOT NULL DEFAULT 1")] {
        if !cols.iter().any(|x| x == col) {
            c.execute_batch(&format!("ALTER TABLE users ADD COLUMN {col} {def};"))?;
        }
    }
    c.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS users_code ON users(code);")?;
    // 1.2.0 : admin, suspension, envois de voitures, reglages
    let cols: Vec<String> = c.prepare("PRAGMA table_info(users)")?.query_map([], |r| r.get::<_, String>(1))?.filter_map(|x| x.ok()).collect();
    for (col, def) in [("admin", "INTEGER NOT NULL DEFAULT 0"), ("banned", "INTEGER NOT NULL DEFAULT 0")] {
        if !cols.iter().any(|x| x == col) {
            c.execute_batch(&format!("ALTER TABLE users ADD COLUMN {col} {def};"))?;
        }
    }
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS transfers(
            id INTEGER PRIMARY KEY, sender INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            recipient INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            car_id TEXT NOT NULL, car_name TEXT NOT NULL, size INTEGER NOT NULL, sha TEXT NOT NULL,
            status TEXT NOT NULL, created INTEGER NOT NULL, expires INTEGER NOT NULL, updated INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS tr_rcpt ON transfers(recipient, status);
        CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS proposals(
            id INTEGER PRIMARY KEY, sender INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            recipient INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            kind TEXT NOT NULL, item TEXT NOT NULL, name TEXT NOT NULL, status TEXT NOT NULL, created INTEGER NOT NULL, updated INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS prop_pair ON proposals(sender, recipient);
        CREATE TABLE IF NOT EXISTS groups(id INTEGER PRIMARY KEY, name TEXT NOT NULL, owner INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, created INTEGER NOT NULL);
        CREATE TABLE IF NOT EXISTS gmembers(
            grp INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE, user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            status TEXT NOT NULL, invited_by INTEGER NOT NULL, joined INTEGER NOT NULL, last_read INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(grp, user));
        CREATE TABLE IF NOT EXISTS gmessages(
            id INTEGER PRIMARY KEY, grp INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
            sender INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL, body TEXT NOT NULL, created INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS gmsg_grp ON gmessages(grp, id);
        CREATE INDEX IF NOT EXISTS fr_b ON friends(b, status);
        CREATE INDEX IF NOT EXISTS prop_rcpt ON proposals(recipient, status);
        CREATE INDEX IF NOT EXISTS tr_send ON transfers(sender, status);
        CREATE INDEX IF NOT EXISTS gm_user ON gmembers(user);
        CREATE INDEX IF NOT EXISTS sess_user ON sessions(user);",
    )?;
    // 1.12.0 : voiture envoyee a un groupe
    let cols: Vec<String> = c.prepare("PRAGMA table_info(transfers)")?.query_map([], |r| r.get::<_, String>(1))?.filter_map(|x| x.ok()).collect();
    if !cols.iter().any(|x| x == "grp") {
        c.execute_batch("ALTER TABLE transfers ADD COLUMN grp INTEGER NOT NULL DEFAULT 0;")?;
    }
    // 1.11.0 : rapports de bug (le fichier est dans reports/<id>.zip)
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS reports(
            id INTEGER PRIMARY KEY, user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            kind TEXT NOT NULL, text TEXT NOT NULL, app TEXT NOT NULL, car TEXT NOT NULL, size INTEGER NOT NULL, sha TEXT NOT NULL,
            status TEXT NOT NULL, seen INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS rep_status ON reports(status, id);",
    )?;
    drive::init(&c)?;
    net::init(&c)?;
    net::reload(&c);
    // 1.16 : le proprietaire (boss) nomme des admins, qui ont moins de droits que lui. Les admins d'avant sont proprietaires.
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('users') WHERE name='boss'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch("ALTER TABLE users ADD COLUMN boss INTEGER NOT NULL DEFAULT 0; UPDATE users SET boss=1 WHERE admin=1;")?;
    }
    let cols: Vec<String> = c.prepare("PRAGMA table_info(users)")?.query_map([], |r| r.get::<_, String>(1))?.filter_map(|x| x.ok()).collect();
    // version de l'app de chacun, et celle que le proprietaire lui demande d'installer
    for col in ["appv", "push"] {
        if !cols.iter().any(|x| x == col) {
            c.execute_batch(&format!("ALTER TABLE users ADD COLUMN {col} TEXT NOT NULL DEFAULT '';"))?;
        }
    }
    if !cols.iter().any(|x| x == "restrict") {
        c.execute_batch("ALTER TABLE users ADD COLUMN restrict TEXT NOT NULL DEFAULT '';")?;
    }
    Ok(c)
}

// --------------------------------------------------------------------------- //
//  Outils
// --------------------------------------------------------------------------- //
fn valid_name(n: &str) -> bool {
    (3..=20).contains(&n.chars().count()) && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}
fn hash_token(t: &str) -> String {
    hex::encode(Sha256::digest(t.as_bytes()))
}
fn new_token() -> String {
    let mut b = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}
const CODE_ALPHA: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
fn rand_code(groups: usize) -> String {
    let mut b = vec![0u8; groups * 4];
    rand::thread_rng().fill_bytes(&mut b);
    b.chunks(4).map(|g| g.iter().map(|x| CODE_ALPHA[(*x as usize) % CODE_ALPHA.len()] as char).collect::<String>()).collect::<Vec<_>>().join("-")
}
fn norm_code(c: &str) -> String {
    c.chars().filter(|x| x.is_ascii_alphanumeric()).map(|x| x.to_ascii_uppercase()).collect()
}
fn argon(secret: &str) -> R<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(secret.as_bytes(), &salt).map(|h| h.to_string()).map_err(|_| (500, "erreur interne du serveur".to_string()))
}
fn argon_ok(hash: &str, secret: &str) -> bool {
    PasswordHash::new(hash).map(|ph| Argon2::default().verify_password(secret.as_bytes(), &ph).is_ok()).unwrap_or(false)
}
/// Code ami (8 caracteres, cree a la demande) : XXXX-XXXX
fn friend_code(c: &Connection, id: i64) -> R<String> {
    let cur: Option<String> = c.query_row("SELECT code FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
    if let Some(x) = cur.filter(|x| !x.is_empty()) {
        return Ok(x);
    }
    for _ in 0..20 {
        let code = rand_code(2);
        if c.execute("UPDATE users SET code=?2 WHERE id=?1", params![id, code]).is_ok() {
            return Ok(code);
        }
    }
    bad(500, "erreur interne du serveur")
}
/// Code de recuperation (24 caracteres), seule son empreinte Argon2 est gardee.
fn new_recovery(c: &Connection, id: i64) -> R<String> {
    let code = rand_code(6);
    c.execute("UPDATE users SET recov=?2 WHERE id=?1", params![id, argon(&norm_code(&code))?]).map_err(db_err)?;
    Ok(code)
}
/// Profil public : seuls les blocs que l'utilisateur affiche.
fn clean_profile(v: &Value) -> Value {
    let show = |k: &str| v.get("show").and_then(|x| x.get(k)).and_then(|x| x.as_bool()).unwrap_or(true);
    let mut out = json!({"show": {"bio": show("bio"), "fav": show("fav"), "stats": show("stats")}, "public": v.get("public").and_then(|x| x.as_bool()).unwrap_or(false)});
    out["bio"] = json!(clean_text(v.get("bio").and_then(|x| x.as_str()).unwrap_or(""), 160));
    if let Some(f) = v.get("fav").filter(|f| f.is_object()) {
        out["fav"] = json!({"id": clean_text(s(f, "id"), 120), "name": clean_text(s(f, "name"), 120)});
    }
    if let Some(st) = v.get("stats").filter(|x| x.is_object()) {
        let n = |k: &str| st.get(k).and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, 10_000_000);
        let laps: Vec<Value> = st
            .get("recent")
            .and_then(|x| x.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .take(10)
            .map(|l| json!({"car": clean_text(s(l, "car"), 120), "track": clean_text(s(l, "track"), 120), "ms": l.get("ms").and_then(|x| x.as_i64()).unwrap_or(0).clamp(0, 86_400_000), "date": l.get("date").and_then(|x| x.as_i64()).unwrap_or(0)}))
            .collect();
        out["stats"] = json!({"cars": n("cars"), "tracks": n("tracks"), "records": n("records"), "driven_tracks": n("driven_tracks"), "recent": laps});
    }
    out
}
fn public_profile(p: &Value) -> Value {
    let show = |k: &str| p["show"][k].as_bool().unwrap_or(true);
    let mut out = json!({});
    for k in ["bio", "fav", "stats"] {
        if show(k) {
            if let Some(v) = p.get(k) {
                out[k] = v.clone();
            }
        }
    }
    out
}

fn s<'a>(b: &'a Value, k: &str) -> &'a str {
    b.get(k).and_then(|v| v.as_str()).unwrap_or("")
}
fn pair(x: i64, y: i64) -> (i64, i64) {
    if x < y { (x, y) } else { (y, x) }
}
fn clean_text(t: &str, max: usize) -> String {
    t.chars().filter(|c| (!c.is_control() || *c == '\n') && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(max).collect::<String>().trim().to_string()
}

fn user_id(c: &Connection, name: &str) -> R<i64> {
    c.query_row("SELECT id FROM users WHERE name=?1", [name], |r| r.get(0)).optional().map_err(db_err)?.ok_or((404, "joueur introuvable".into()))
}
fn user_name(c: &Connection, id: i64) -> R<String> {
    c.query_row("SELECT name FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)
}
fn relation(c: &Connection, me: i64, other: i64) -> R<Option<(String, i64)>> {
    let (a, b) = pair(me, other);
    c.query_row("SELECT status, by_user FROM friends WHERE a=?1 AND b=?2", params![a, b], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db_err)
}
fn are_friends(c: &Connection, me: i64, other: i64) -> R<bool> {
    Ok(matches!(relation(c, me, other)?, Some((st, _)) if st == "accepted"))
}
/// La confidentialite est verifiee ici, cote serveur.
fn can_see(c: &Connection, viewer: i64, owner: i64, cat: &str) -> R<bool> {
    if viewer == owner {
        return Ok(true);
    }
    if !are_friends(c, viewer, owner)? {
        return Ok(false);
    }
    if let Some(a) = c
        .query_row("SELECT allow FROM overrides WHERE owner=?1 AND friend=?2 AND cat=?3", params![owner, viewer, cat], |r| r.get::<_, i64>(0))
        .optional()
        .map_err(db_err)?
    {
        return Ok(a == 1);
    }
    let col = format!("p_{cat}");
    let v: i64 = c.query_row(&format!("SELECT {col} FROM users WHERE id=?1"), [owner], |r| r.get(0)).map_err(db_err)?;
    Ok(v == 1)
}

// --------------------------------------------------------------------------- //
//  Routes
// --------------------------------------------------------------------------- //
fn auth(c: &Connection, token: Option<&str>) -> R<(i64, String)> {
    let Some(t) = token.filter(|t| t.len() == 64 && t.chars().all(|c| c.is_ascii_hexdigit())) else {
        return bad(401, "non connecté");
    };
    let h = hash_token(t);
    let row: Option<(i64, String, i64, i64)> = c
        .prepare_cached("SELECT u.id, u.name, u.banned, s.last FROM sessions s JOIN users u ON u.id=s.user WHERE s.hash=?1")
        .and_then(|mut st| st.query_row([&h], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional())
        .map_err(db_err)?;
    let Some((id, name, banned, last)) = row else { return bad(401, "session expirée : reconnecte-toi") };
    if banned == 1 {
        let _ = c.execute("DELETE FROM sessions WHERE user=?1", [id]);
        return bad(401, "compte suspendu");
    }
    // ecriture au plus toutes les 20 s par session (au lieu de 2 ecritures disque par requete)
    let t = now();
    if t - last >= 20 {
        c.execute("UPDATE sessions SET last=?2 WHERE hash=?1", params![h, t]).map_err(db_err)?;
        c.execute("UPDATE users SET last_seen=?2 WHERE id=?1", params![id, t]).map_err(db_err)?;
    }
    Ok((id, name))
}

fn me_json(c: &Connection, id: i64) -> R<Value> {
    let code = friend_code(c, id)?;
    let (name, pc, pt, pp, prof, srch): (String, i64, i64, i64, String, i64) = c
        .query_row("SELECT name,p_cars,p_tracks,p_presets,profile,searchable FROM users WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        .map_err(db_err)?;
    let has_recov: bool = c.query_row("SELECT recov IS NOT NULL FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
    let admin: i64 = c.query_row("SELECT admin FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
    let restrict: String = c.query_row("SELECT restrict FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
    let mut feats = json!({});
    for (f, key, _) in FEATURES {
        feats[f] = json!(admin == 1 || (setting(c, key, 1) == 1 && !restrict.split(',').any(|x| x == f)));
    }
    let mut out = json!({"name": name, "code": code, "searchable": srch == 1, "recovery": has_recov, "admin": admin == 1, "features": feats, "notice": notice_json(c),
              "profile": serde_json::from_str::<Value>(&prof).unwrap_or(json!({})),
              "privacy": {"cars": pc == 1, "tracks": pt == 1, "presets": pp == 1}});
    let up: String = c.query_row("SELECT push FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
    if !up.is_empty() {
        out["update_to"] = json!(up);
    }
    let lv = drive::level(c, id)?;
    out["drive"] = json!(lv);
    out["features"]["drive_note"] = json!(true);
    out["features"]["drive_tips"] = json!(true);
    out["features"]["drive_part"] = json!(true);
    out["features"]["drive_presets"] = json!(true);
    out["features"]["drive"] = json!(admin == 1 || (lv == 2 && setting(c, "drive_on", 1) == 1));
    if admin == 1 {
        out["boss"] = json!(is_boss(c, id)?);
        out["reports"] = json!(c.query_row("SELECT COUNT(*) FROM reports WHERE status='ready' AND seen=0", [], |r| r.get::<_, i64>(0)).map_err(db_err)?);
    }
    Ok(out)
}

fn login_ok(c: &Connection, id: i64) -> R<Value> {
    let tok = new_token();
    let t = now();
    c.execute("INSERT INTO sessions(hash,user,created,last) VALUES(?1,?2,?3,?3)", params![hash_token(&tok), id, t]).map_err(db_err)?;
    // au plus 10 sessions par compte
    c.execute("DELETE FROM sessions WHERE user=?1 AND hash NOT IN (SELECT hash FROM sessions WHERE user=?1 ORDER BY last DESC LIMIT 10)", [id]).map_err(db_err)?;
    let mut me = me_json(c, id)?;
    me["token"] = json!(tok);
    Ok(me)
}

fn route(app: &App, ip: &str, method: &Method, path: &str, token: Option<&str>, b: &Value) -> R<Value> {
    if path == "/v1/health" {
        let (m, msg) = {
            let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
            let m = setting(&c, "maintenance", 0) == 1;
            (m, if m { setting_str(&c, "maintenance_msg", "") } else { String::new() })
        };
        let notice = notice_json(&app.db.lock().unwrap_or_else(|p| p.into_inner()));
        let mut out = json!({"ok": true, "version": VERSION, "maintenance": m, "message": msg, "sid": app.sid, "notice": notice, "signup": setting(&app.db.lock().unwrap_or_else(|p| p.into_inner()), "signup_on", 1) == 1});
        if let Some(f) = fast_url() {
            out["fast"] = json!(f);
        }
        return Ok(out);
    }
    {
        let mut l = app.lim.lock().unwrap_or_else(|p| p.into_inner());
        if !l.allow(&format!("ip:{ip}"), 240, Duration::from_secs(60)) {
            return bad(429, "trop de requêtes, attends un peu");
        }
    }
    if path == "/v1/transfer/finish" {
        // verification du fichier sans bloquer la base (sinon tout le monde attend pendant le calcul)
        let tid = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let (me, row) = {
            let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
            let me = auth(&c, token)?.0;
            if setting(&c, "maintenance", 0) == 1 && !is_admin(&c, me)? {
                return Err((503, "Le système d'amis est en maintenance. Réessaie un peu plus tard.".into()));
            }
            (me, transfer_row(&c, tid)?)
        };
        if row.1 != me || row.7 != "uploading" {
            return bad(404, "envoi introuvable");
        }
        let f = tfile(app, tid);
        let have = std::fs::metadata(&f).map(|m| m.len() as i64).unwrap_or(0);
        if have != row.5 {
            return bad(409, "fichier incomplet");
        }
        let mut h = Sha256::new();
        let mut fh = std::fs::File::open(&f).map_err(|_| (500, "erreur interne du serveur".to_string()))?;
        std::io::copy(&mut fh, &mut h).map_err(|_| (500, "erreur interne du serveur".to_string()))?;
        let good = hex::encode(h.finalize()) == row.6;
        {
            let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
            if !good {
                delete_transfer(app, &c, tid, "failed");
                return bad(422, "fichier abîmé pendant l'envoi : recommence");
            }
            let t = now();
            c.execute("UPDATE transfers SET status='ready', expires=?2, updated=?3 WHERE id=?1 AND status='uploading'", params![tid, t + READY_KEEP, t]).map_err(db_err)?;
            announce(&c, tid)?;
        }
        app.slots.lock().unwrap_or_else(|p| p.into_inner()).release(tid);
        bump(app, &[row.2]);
        return Ok(json!({"ok": true}));
    }
    if path == "/v1/drive/finish" {
        return drive::finish(app, token, b);
    }
    if path == "/v1/report/finish" {
        return report_finish(app, token, b);
    }
    if path == "/v1/wait" {
        // attente longue (25 s max) : repond des qu'un evenement concerne ce joueur
        let me = {
            let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
            auth(&c, token)?.0
        };
        // chaque attente occupe une place : un seul compte ne peut pas toutes les prendre
        let Some(_hold) = net::hold_wait(me) else { return bad(429, "serveur occupé") };
        let since = b.get("since").and_then(|v| v.as_u64()).unwrap_or(0);
        let deadline = Instant::now() + Duration::from_secs(25);
        let mut ev = app.ev.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            let cur = *ev.get(&me).unwrap_or(&0);
            if since == 0 || cur > since {
                return Ok(json!({"v": cur.max(1)}));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(json!({"v": cur.max(since)}));
            }
            ev = app.cv.wait_timeout(ev, left).unwrap_or_else(|p| p.into_inner()).0;
        }
    }
    let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
    match (method, path) {
        (Method::Post, "/v1/register") => {
            // les essais rates ne comptent pas comme des comptes crees : ils ont leur propre limite, plus large
            if !app.lim.lock().unwrap_or_else(|p| p.into_inner()).allow(&format!("regtry:{ip}"), 40, Duration::from_secs(900)) {
                return bad(429, "trop d'essais à la suite : attends 15 minutes");
            }
            if setting(&c, "signup_on", 1) == 0 {
                return bad(403, "les inscriptions sont fermées pour le moment");
            }
            let (name, pw) = (s(b, "name").trim(), s(b, "password"));
            if !valid_name(name) {
                return bad(400, "pseudo : 3 à 20 caractères, sans espace ni accent (lettres, chiffres, _ - .)");
            }
            if pw.chars().count() > 128 {
                return bad(400, "mot de passe : 128 caractères maximum");
            }
            if pw.chars().count() < 8 {
                return bad(400, "mot de passe : 8 caractères minimum");
            }
            if user_id(&c, name).is_ok() {
                return bad(409, "ce pseudo est déjà pris : choisis-en un autre, ou connecte-toi si c'est le tien");
            }
            if !app.lim.lock().unwrap_or_else(|p| p.into_inner()).allow(&format!("reg:{ip}"), 8, Duration::from_secs(3600)) {
                return bad(429, "trop de comptes créés depuis cette connexion internet : réessaie dans une heure");
            }
            let salt = SaltString::generate(&mut OsRng);
            let ph = Argon2::default().hash_password(pw.as_bytes(), &salt).map_err(|_| (500, "erreur interne du serveur".to_string()))?.to_string();
            c.execute("INSERT INTO users(name,pass,created,last_seen) VALUES(?1,?2,?3,?3)", params![name, ph, now()]).map_err(db_err)?;
            let id = user_id(&c, name)?;
            let rc = new_recovery(&c, id)?;
            let mut out = login_ok(&c, id)?;
            out["recovery_code"] = json!(rc);
            Ok(out)
        }
        (Method::Post, "/v1/recover") => {
            let name = s(b, "name").trim();
            {
                let mut l = app.lim.lock().unwrap_or_else(|p| p.into_inner());
                if !l.allow(&format!("recip:{ip}"), 10, Duration::from_secs(3600)) || !l.allow(&format!("rec:{}", name.to_lowercase()), 5, Duration::from_secs(3600)) {
                    return bad(429, "trop d'essais : réessaie dans une heure");
                }
            }
            let pw = s(b, "password");
            if !(8..=128).contains(&pw.chars().count()) {
                return bad(400, "nouveau mot de passe : 8 caractères minimum");
            }
            let row: Option<(i64, Option<String>)> =
                c.query_row("SELECT id, recov FROM users WHERE name=?1", [name], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db_err)?;
            let code = norm_code(s(b, "code"));
            let ok = match &row {
                Some((_, Some(h))) => argon_ok(h, &code),
                _ => {
                    let _ = argon(&code);
                    false
                }
            };
            if !ok {
                return bad(401, "pseudo ou code de récupération incorrect");
            }
            let id = row.unwrap().0;
            c.execute("UPDATE users SET pass=?2 WHERE id=?1", params![id, argon(pw)?]).map_err(db_err)?;
            c.execute("DELETE FROM sessions WHERE user=?1", [id]).map_err(db_err)?;
            let rc = new_recovery(&c, id)?;
            let mut out = login_ok(&c, id)?;
            out["recovery_code"] = json!(rc);
            Ok(out)
        }
        (Method::Post, "/v1/login") => {
            let (name, pw) = (s(b, "name").trim(), s(b, "password"));
            let key = format!("login:{}", name.to_lowercase());
            {
                let mut l = app.lim.lock().unwrap_or_else(|p| p.into_inner());
                if !l.allow(&format!("loginip:{ip}"), 20, Duration::from_secs(900)) || !l.allow(&key, 8, Duration::from_secs(900)) {
                    return bad(429, "trop d'essais : réessaie dans 15 minutes");
                }
            }
            let row: Option<(i64, String)> =
                c.query_row("SELECT id, pass FROM users WHERE name=?1", [name], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db_err)?;
            let ok = match &row {
                Some((_, h)) => PasswordHash::new(h).map(|ph| Argon2::default().verify_password(pw.as_bytes(), &ph).is_ok()).unwrap_or(false),
                None => {
                    // meme temps de reponse que pour un vrai compte
                    let salt = SaltString::generate(&mut OsRng);
                    let _ = Argon2::default().hash_password(pw.as_bytes(), &salt);
                    false
                }
            };
            if !ok {
                return bad(401, "pseudo ou mot de passe incorrect");
            }
            let id = row.unwrap().0;
            if c.query_row("SELECT banned FROM users WHERE id=?1", [id], |r| r.get::<_, i64>(0)).map_err(db_err)? == 1 {
                return bad(403, "compte suspendu");
            }
            login_ok(&c, id)
        }
        _ => {
            let (me, _name) = auth(&c, token)?;
            if setting(&c, "maintenance", 0) == 1 && !is_admin(&c, me)? {
                let m = setting_str(&c, "maintenance_msg", "");
                let down = setting_str(&c, "maint_kind", "maintenance") == "down";
                return Err((503, if !m.is_empty() { m } else if down { "Le système d'amis est momentanément indisponible. Réessaie un peu plus tard.".into() } else { "Le système d'amis est en maintenance. Réessaie un peu plus tard.".into() }));
            }
            if path.ends_with("/send") {
                if let Some(n) = b.get("nonce").and_then(|v| v.as_str()).filter(|n| n.len() <= 64) {
                    if !app.lim.lock().unwrap_or_else(|p| p.into_inner()).allow(&format!("nonce:{me}:{n}"), 1, Duration::from_secs(900)) {
                        return Ok(json!({"ok": true, "duplicate": true}));
                    }
                }
            }
            let aff = if *method == Method::Post { affected(&c, me, path, b) } else { vec![] };
            let res = (|| {
                if *method == Method::Post && path.starts_with("/v1/groups") {
                    gate(&c, me, "groups")?;
                    return groups_route(&c, me, path, b);
                }
                if *method == Method::Post && path.starts_with("/v1/proposals") {
                    return proposals_route(&c, me, path, b);
                }
                if *method == Method::Post && (path.starts_with("/v1/transfer")) {
                    return transfers_route(app, &c, me, path, b);
                }
                if *method == Method::Post && path == "/v1/drive/live" {
                    let (r, who) = drive::live_set(&c, me, ip, b)?;
                    bump(app, &who);
                    return Ok(r);
                }
                if *method == Method::Post && path.starts_with("/v1/drive/") {
                    return drive::route(app, &c, me, path, b);
                }
                if *method == Method::Post && path == "/v1/report/start" {
                    return report_start(app, &c, me, b);
                }
                if *method == Method::Post && path.starts_with("/v1/admin/") {
                    return admin_route(app, &c, me, path, b);
                }
                authed(app, &c, me, method, path, b)
            })();
            if res.is_ok() && matches!(path, "/v1/transfer/done" | "/v1/transfer/cancel" | "/v1/transfer/refuse") {
                if let Some(id) = b.get("id").and_then(|v| v.as_i64()) {
                    app.slots.lock().unwrap_or_else(|p| p.into_inner()).release(id);
                }
            }
            if res.is_ok() && !aff.is_empty() && !matches!(path, "/v1/drive/list" | "/v1/drive/pics" | "/v1/transfers" | "/v1/proposals" | "/v1/groups" | "/v1/sync" | "/v1/search" | "/v1/friends/collection" | "/v1/friends/profile") {
                drop(c);
                bump(app, &aff);
            }
            res
        }
    }
}

fn authed(app: &App, c: &Connection, me: i64, method: &Method, path: &str, b: &Value) -> R<Value> {
    match (method, path) {
        (Method::Get, "/v1/me") => me_json(c, me),
        (Method::Post, "/v1/logout") => Ok(json!({"ok": true})), // gere par l'appelant (jeton courant)
        (Method::Post, "/v1/logout_all") => {
            c.execute("DELETE FROM sessions WHERE user=?1", [me]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/v1/password") => {
            let (old, new) = (s(b, "old"), s(b, "new"));
            let h: String = c.query_row("SELECT pass FROM users WHERE id=?1", [me], |r| r.get(0)).map_err(db_err)?;
            let ok = PasswordHash::new(&h).map(|ph| Argon2::default().verify_password(old.as_bytes(), &ph).is_ok()).unwrap_or(false);
            if !ok {
                return bad(401, "ancien mot de passe incorrect");
            }
            if !(8..=128).contains(&new.chars().count()) {
                return bad(400, "mot de passe : 8 caractères minimum");
            }
            let salt = SaltString::generate(&mut OsRng);
            let ph = Argon2::default().hash_password(new.as_bytes(), &salt).map_err(|_| (500, "erreur interne du serveur".to_string()))?.to_string();
            c.execute("UPDATE users SET pass=?2 WHERE id=?1", params![me, ph]).map_err(db_err)?;
            c.execute("DELETE FROM sessions WHERE user=?1", [me]).map_err(db_err)?;
            login_ok(c, me)
        }
        (Method::Post, "/v1/delete_account") => {
            let h: String = c.query_row("SELECT pass FROM users WHERE id=?1", [me], |r| r.get(0)).map_err(db_err)?;
            let ok = PasswordHash::new(&h).map(|ph| Argon2::default().verify_password(s(b, "password").as_bytes(), &ph).is_ok()).unwrap_or(false);
            if !ok {
                return bad(401, "mot de passe incorrect");
            }
            c.execute("DELETE FROM users WHERE id=?1", [me]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/v1/rename") => {
            let h: String = c.query_row("SELECT pass FROM users WHERE id=?1", [me], |r| r.get(0)).map_err(db_err)?;
            if !argon_ok(&h, s(b, "password")) {
                return bad(401, "mot de passe incorrect");
            }
            let admin = is_admin(c, me)?;
            let last = setting(c, &format!("renamed:{me}"), 0);
            let wait = last + 7 * 86400 - now();
            if wait > 0 && !admin {
                return Err((429, format!("tu pourras rechanger de pseudo dans {} jour(s)", (wait + 86399) / 86400)));
            }
            rename_user(c, me, s(b, "name").trim())?;
            set_setting(c, &format!("renamed:{me}"), now())?;
            me_json(c, me)
        }
        (Method::Post, "/v1/recovery/new") => {
            let h: String = c.query_row("SELECT pass FROM users WHERE id=?1", [me], |r| r.get(0)).map_err(db_err)?;
            if !argon_ok(&h, s(b, "password")) {
                return bad(401, "mot de passe incorrect");
            }
            Ok(json!({"recovery_code": new_recovery(c, me)?}))
        }
        (Method::Post, "/v1/profile") => {
            let txt = b.to_string();
            if txt.len() > 30_000 {
                return bad(400, "profil trop gros");
            }
            if let Some(pv) = b.get("profile").filter(|v| v.is_object()) {
                let p = clean_profile(pv);
                c.execute("UPDATE users SET profile=?2 WHERE id=?1", params![me, p.to_string()]).map_err(db_err)?;
            }
            if let Some(v) = b.get("searchable").and_then(|v| v.as_bool()) {
                c.execute("UPDATE users SET searchable=?2 WHERE id=?1", params![me, v as i64]).map_err(db_err)?;
            }
            me_json(c, me)
        }
        (Method::Post, "/v1/friends/profile") => {
            let other = user_id(c, s(b, "name"))?;
            let prof: String = c.query_row("SELECT profile FROM users WHERE id=?1", [other], |r| r.get(0)).map_err(db_err)?;
            let pv = serde_json::from_str::<Value>(&prof).unwrap_or(json!({}));
            let friend = other == me || are_friends(c, me, other)?;
            // profil public : visible aussi hors amis (sauf si l'un a bloque l'autre)
            let blocked = matches!(relation(c, me, other)?, Some((st, _)) if st == "blocked");
            if !friend && (blocked || !pv["public"].as_bool().unwrap_or(false)) {
                return Ok(json!({"name": user_name(c, other)?, "private": true}));
            }
            Ok(json!({"name": user_name(c, other)?, "profile": public_profile(&pv), "public": pv["public"].as_bool().unwrap_or(false)}))
        }
        (Method::Post, "/v1/search") => {
            let q = s(b, "q").trim();
            if q.chars().count() < 2 || !q.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) {
                return Ok(json!({"results": []}));
            }
            let like = format!("{}%", q.replace('%', "").replace('_', "\\_"));
            let mut st = c
                .prepare("SELECT id, name FROM users WHERE searchable=1 AND id<>?1 AND name LIKE ?2 ESCAPE '\\' ORDER BY length(name), name COLLATE NOCASE LIMIT 10")
                .map_err(db_err)?;
            let rows: Vec<(i64, String)> = st.query_map(params![me, like], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?.filter_map(|x| x.ok()).collect();
            let mut out = vec![];
            for (id, name) in rows {
                let state = match relation(c, me, id)? {
                    Some((st, _)) if st == "accepted" => "friend",
                    Some((st, by)) if st == "pending" && by == me => "sent",
                    Some((st, _)) if st == "pending" => "received",
                    Some((_, by)) if by != me => continue, // il m'a bloque : invisible
                    Some(_) => "blocked",
                    None => "",
                };
                out.push(json!({"name": name, "state": state}));
            }
            Ok(json!({"results": out}))
        }
        (Method::Post, "/v1/privacy") => {
            // global : {"cars": true, "tracks": false, "presets": true}
            for cat in CATS {
                if let Some(v) = b.get(cat).and_then(|v| v.as_bool()) {
                    c.execute(&format!("UPDATE users SET p_{cat}=?2 WHERE id=?1"), params![me, v as i64]).map_err(db_err)?;
                }
            }
            // par ami : {"friend": "pseudo", "cat": "cars", "allow": true|false|null}
            if let Some(f) = b.get("friend").and_then(|v| v.as_str()) {
                let fid = user_id(c, f)?;
                let cat = s(b, "cat");
                if !CATS.contains(&cat) {
                    return bad(400, "catégorie inconnue");
                }
                match b.get("allow").and_then(|v| v.as_bool()) {
                    Some(a) => c
                        .execute("INSERT INTO overrides(owner,friend,cat,allow) VALUES(?1,?2,?3,?4) ON CONFLICT(owner,friend,cat) DO UPDATE SET allow=?4", params![me, fid, cat, a as i64])
                        .map_err(db_err)?,
                    None => c.execute("DELETE FROM overrides WHERE owner=?1 AND friend=?2 AND cat=?3", params![me, fid, cat]).map_err(db_err)?,
                };
            }
            me_json(c, me)
        }
        (Method::Post, "/v1/collection") => {
            // {"cars":[{"id","name","fp"}], "tracks":[...]} : noms et empreintes uniquement
            let mut out = json!({});
            for cat in ["cars", "tracks"] {
                let mut list = vec![];
                for it in b.get(cat).and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[]).iter().take(20000) {
                    let id = clean_text(s(it, "id"), 120);
                    if id.is_empty() {
                        continue;
                    }
                    // fp = version d'origine, lv = data.acd actuel (reglages appliques compris)
                    let mut e = json!({"id": id, "name": clean_text(s(it, "name"), 120), "fp": clean_text(s(it, "fp"), 64)});
                    let lv = clean_text(s(it, "lv"), 64);
                    if !lv.is_empty() {
                        e["lv"] = json!(lv);
                    }
                    list.push(e);
                }
                out[cat] = Value::Array(list);
            }
            c.execute(
                "INSERT INTO collections(user,data,updated) VALUES(?1,?2,?3) ON CONFLICT(user) DO UPDATE SET data=?2, updated=?3",
                params![me, out.to_string(), now()],
            )
            .map_err(db_err)?;
            Ok(json!({"ok": true, "cars": out["cars"].as_array().map_or(0, |a| a.len()), "tracks": out["tracks"].as_array().map_or(0, |a| a.len())}))
        }
        (Method::Get, "/v1/friends") => friends_json(c, me),
        (Method::Post, "/v1/sync") => {
            let groups = if gate(c, me, "groups").is_ok() { groups_list(c, me)? } else { json!([]) };
            // ce que l'app doit faire toute seule : envoyer ce que tes potes ont demande, recevoir ce que tu as demande
            let auto_send: Vec<Value> = c
                .prepare("SELECT p.id, u.name, p.kind, p.item, p.name FROM proposals p JOIN users u ON u.id=p.recipient WHERE p.sender=?1 AND p.status='requested'")
                .map_err(db_err)?
                .query_map([me], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "to": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "item": r.get::<_, String>(3)?, "name": r.get::<_, String>(4)?})))
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            let mut st = c
                .prepare(
                    "SELECT DISTINCT t.id,t.sender,t.recipient,t.car_id,t.car_name,t.size,t.sha,t.status,t.created,t.expires FROM transfers t JOIN proposals p
                     ON p.sender=t.sender AND p.recipient=t.recipient AND p.kind='car' AND p.item=t.car_id AND p.status='accepted' AND p.updated > ?2
                     WHERE t.recipient=?1 AND t.status='ready'",
                )
                .map_err(db_err)?;
            let rows: Vec<TRow> = st
                .query_map(params![me, now() - 86400], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            drop(st);
            let mut auto_recv = vec![];
            for r in rows {
                auto_recv.push(transfer_json(c, me, r, app)?);
            }
            let incoming: i64 = c.query_row("SELECT COUNT(*) FROM transfers WHERE recipient=?1 AND status='ready'", [me], |r| r.get(0)).map_err(db_err)?;
            Ok(json!({"me": me_json(c, me)?, "friends": friends_json(c, me)?["friends"].clone(), "groups": groups, "time": now(),
                      "auto_send": auto_send, "auto_recv": auto_recv, "incoming": incoming}))
        }
        (Method::Post, "/v1/friends/request") => {
            gate(c, me, "friends")?;
            let recent: i64 = c.query_row("SELECT COUNT(*) FROM friends WHERE by_user=?1 AND created>?2", params![me, now() - 3600], |r| r.get(0)).map_err(db_err)?;
            if recent >= setting(c, "friendreq_per_hour", 20) && !is_admin(c, me)? {
                return bad(429, "trop de demandes d'ami cette heure-ci, attends un peu");
            }
            let other = if !s(b, "code").trim().is_empty() {
                let code = norm_code(s(b, "code"));
                let fmt = if code.len() == 8 { format!("{}-{}", &code[..4], &code[4..]) } else { code };
                c.query_row("SELECT id FROM users WHERE code=?1", [&fmt], |r| r.get(0)).optional().map_err(db_err)?.ok_or((404, "aucun joueur avec ce code".to_string()))?
            } else {
                user_id(c, s(b, "name").trim())?
            };
            if other == me {
                return bad(400, "c'est toi");
            }
            let (a, bb) = pair(me, other);
            match relation(c, me, other)? {
                Some((st, _)) if st == "accepted" => return bad(409, "vous êtes déjà amis"),
                Some((st, by)) if st == "pending" && by != me => {
                    c.execute("UPDATE friends SET status='accepted' WHERE a=?1 AND b=?2", params![a, bb]).map_err(db_err)?;
                    return Ok(json!({"ok": true, "state": "friend", "name": user_name(c, other)?}));
                }
                Some((st, _)) if st == "pending" => return Ok(json!({"ok": true, "state": "sent", "name": user_name(c, other)?})),
                Some((st, by)) if st == "blocked" && by != me => return Ok(json!({"ok": true, "state": "sent", "name": user_name(c, other)?})), // ne revele pas le blocage
                Some((st, _)) if st == "blocked" => return bad(409, "tu as bloqué ce joueur : débloque-le d'abord"),
                _ => {}
            }
            let pending: i64 = c.query_row("SELECT COUNT(*) FROM friends WHERE by_user=?1 AND status='pending'", [me], |r| r.get(0)).map_err(db_err)?;
            if pending >= 50 {
                return bad(429, "trop de demandes en attente");
            }
            c.execute("INSERT INTO friends(a,b,status,by_user,created) VALUES(?1,?2,'pending',?3,?4)", params![a, bb, me, now()]).map_err(db_err)?;
            Ok(json!({"ok": true, "state": "sent", "name": user_name(c, other)?}))
        }
        (Method::Post, "/v1/friends/accept") => {
            let other = user_id(c, s(b, "name"))?;
            let (a, bb) = pair(me, other);
            match relation(c, me, other)? {
                Some((st, by)) if st == "pending" && by != me => {
                    c.execute("UPDATE friends SET status='accepted' WHERE a=?1 AND b=?2", params![a, bb]).map_err(db_err)?;
                    Ok(json!({"ok": true}))
                }
                _ => bad(404, "aucune demande de ce joueur"),
            }
        }
        (Method::Post, "/v1/friends/remove") => {
            let other = user_id(c, s(b, "name"))?;
            let (a, bb) = pair(me, other);
            // retire l'ami, refuse ou annule une demande, ou debloque
            c.execute("DELETE FROM friends WHERE a=?1 AND b=?2 AND NOT (status='blocked' AND by_user<>?3)", params![a, bb, me]).map_err(db_err)?;
            c.execute("DELETE FROM overrides WHERE (owner=?1 AND friend=?2) OR (owner=?2 AND friend=?1)", params![me, other]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/v1/friends/block") => {
            let other = user_id(c, s(b, "name"))?;
            let (a, bb) = pair(me, other);
            c.execute(
                "INSERT INTO friends(a,b,status,by_user,created) VALUES(?1,?2,'blocked',?3,?4) ON CONFLICT(a,b) DO UPDATE SET status='blocked', by_user=?3",
                params![a, bb, me, now()],
            )
            .map_err(db_err)?;
            c.execute("DELETE FROM overrides WHERE (owner=?1 AND friend=?2) OR (owner=?2 AND friend=?1)", params![me, other]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/v1/friends/collection") => {
            let other = user_id(c, s(b, "name"))?;
            if other != me && !are_friends(c, me, other)? {
                return bad(403, "ce joueur n'est pas dans tes amis");
            }
            let row: Option<(String, i64)> =
                c.query_row("SELECT data, updated FROM collections WHERE user=?1", [other], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db_err)?;
            let (data, updated) = match row {
                Some((d, u)) => (serde_json::from_str::<Value>(&d).unwrap_or(json!({})), u),
                None => (json!({}), 0),
            };
            let mut out = json!({"name": user_name(c, other)?, "updated": updated});
            for cat in ["cars", "tracks"] {
                out[cat] = if can_see(c, me, other, cat)? { data.get(cat).cloned().unwrap_or(json!([])) } else { Value::Null };
            }
            Ok(out)
        }
        (Method::Post, "/v1/messages/send") => {
            gate(c, me, "chat")?;
            let other = user_id(c, s(b, "to"))?;
            if !are_friends(c, me, other)? {
                return bad(403, "tu ne peux écrire qu'à tes amis");
            }
            let kind = s(b, "kind");
            let body = match kind {
                "text" => {
                    let t = clean_text(s(b, "text"), 2000);
                    if t.is_empty() {
                        return bad(400, "message vide");
                    }
                    t
                }
                "preset" => object_body(b, "preset", 300_000)?,
                // serveur de jeu partage (voitures, map, presets)
                "server" => object_body(b, "server", 120_000)?,
                // demande a voir la liste de voitures et de maps (une seule par heure)
                "askcol" => {
                    let recent: i64 = c
                        .query_row("SELECT COUNT(*) FROM messages WHERE sender=?1 AND recipient=?2 AND kind='askcol' AND created>?3", params![me, other, now() - 3600], |r| r.get(0))
                        .map_err(db_err)?;
                    if recent > 0 {
                        return bad(429, "demande déjà envoyée, attends sa réponse");
                    }
                    String::new()
                }
                _ => return bad(400, "type de message inconnu"),
            };
            // les presets et serveurs partages ne comptent pas dans la limite de messages
            // (seul un garde-fou anti-inondation tres large reste : 300 par minute)
            let shared = kind == "preset" || kind == "server";
            let sent_last_min: i64 = c
                .query_row(
                    if shared { "SELECT COUNT(*) FROM messages WHERE sender=?1 AND created>?2 AND kind IN ('preset','server','car')" } else { "SELECT COUNT(*) FROM messages WHERE sender=?1 AND created>?2 AND kind NOT IN ('preset','server','car')" },
                    params![me, now() - 60],
                    |r| r.get(0),
                )
                .map_err(db_err)?;
            if sent_last_min >= if shared { 300 } else { setting(c, "msg_per_min", 30) } && !is_admin(c, me)? {
                return bad(429, "trop de messages, attends un peu");
            }
            c.execute("INSERT INTO messages(sender,recipient,kind,body,created) VALUES(?1,?2,?3,?4,?5)", params![me, other, kind, body, now()]).map_err(db_err)?;
            Ok(json!({"ok": true, "id": c.last_insert_rowid()}))
        }
        (Method::Post, "/v1/messages/list") => {
            let other = user_id(c, s(b, "with"))?;
            if !are_friends(c, me, other)? {
                return bad(403, "ce joueur n'est pas dans tes amis");
            }
            let after = b.get("after").and_then(|v| v.as_i64()).unwrap_or(0);
            let mut st = c
                .prepare(
                    "SELECT id, sender, kind, body, created FROM messages
                     WHERE id>?3 AND kind<>'deleted' AND ((sender=?1 AND recipient=?2) OR (sender=?2 AND recipient=?1))
                     ORDER BY id DESC LIMIT 200",
                )
                .map_err(db_err)?;
            let mut out: Vec<Value> = st
                .query_map(params![me, other, after], |r| {
                    let (id, from, kind, body, t): (i64, i64, String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
                    Ok(json!({"id": id, "mine": from == me, "content": msg_content(&kind, body), "kind": kind, "time": t}))
                })
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            out.reverse();
            c.execute("UPDATE messages SET seen=1 WHERE sender=?2 AND recipient=?1 AND seen=0", params![me, other]).map_err(db_err)?;
            // messages supprimes recemment : l'app les retire de l'affichage
            let gone: Vec<i64> = c
                .prepare_cached("SELECT id FROM messages WHERE kind='deleted' AND ((sender=?1 AND recipient=?2) OR (sender=?2 AND recipient=?1)) ORDER BY id DESC LIMIT 2000")
                .map_err(db_err)?
                .query_map(params![me, other], |r| r.get(0))
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            Ok(json!({"messages": out, "gone": gone}))
        }
        (Method::Post, "/v1/messages/clear") => {
            // vider toute la discussion privee (pour les deux)
            let other = user_id(c, s(b, "with"))?;
            if !are_friends(c, me, other)? {
                return bad(403, "ce joueur n'est pas dans tes amis");
            }
            c.execute(
                "UPDATE messages SET kind='deleted', body='', seen=1 WHERE kind<>'deleted' AND ((sender=?1 AND recipient=?2) OR (sender=?2 AND recipient=?1))",
                params![me, other],
            )
            .map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        (Method::Post, "/v1/messages/delete") => {
            // supprimer un de ses propres messages (texte, preset, serveur), pour les deux
            let id = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            let n = c.execute("UPDATE messages SET kind='deleted', body='', seen=1 WHERE id=?1 AND sender=?2 AND kind<>'deleted'", params![id, me]).map_err(db_err)?;
            if n == 0 {
                return bad(404, "message introuvable");
            }
            Ok(json!({"ok": true}))
        }
        _ => bad(404, "route inconnue"),
    }
}


// --------------------------------------------------------------------------- //
//  Envois de voitures et reglages
// --------------------------------------------------------------------------- //
const MAX_FILE: i64 = 2 * 1024 * 1024 * 1024;
const CHUNK_MAX: usize = 8 * 1024 * 1024;

fn setting(c: &Connection, k: &str, def: i64) -> i64 {
    c.query_row("SELECT value FROM settings WHERE key=?1", [k], |r| r.get::<_, String>(0)).ok().and_then(|v| v.parse().ok()).unwrap_or(def)
}
fn set_setting(c: &Connection, k: &str, v: i64) -> R<()> {
    c.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2", params![k, v.to_string()]).map_err(db_err)?;
    Ok(())
}
/// Annonce et maintenance programmee, envoyees a l'app (bandeau + compte a rebours).
fn notice_json(c: &Connection) -> Value {
    let t = now();
    let ann = setting_str(c, "announce", "");
    let until = setting(c, "announce_until", 0);
    let ann = if !ann.is_empty() && (until == 0 || until > t) { ann } else { String::new() };
    let at = setting(c, "maint_at", 0);
    json!({"announce": ann, "announce_at": setting(c, "announce_at", 0), "maint_at": if at > t { at } else { 0 }, "now": t,
           "maint_msg": if at > t { setting_str(c, "maintenance_msg", "") } else { String::new() }})
}
fn version_ok(v: &str) -> bool {
    v.len() <= 20 && v.split('.').count() == 3 && v.split('.').all(|x| !x.is_empty() && x.len() <= 6 && x.chars().all(|c| c.is_ascii_digit()))
}
fn setting_str(c: &Connection, k: &str, def: &str) -> String {
    c.query_row("SELECT value FROM settings WHERE key=?1", [k], |r| r.get::<_, String>(0)).unwrap_or_else(|_| def.to_string())
}
/// Espace libre toujours garde sur le disque, en Go
pub const MIN_FREE: i64 = 12;
/// Octets encore a recevoir pour les envois en cours : ils sont deja promis
fn coming(app: &App, c: &Connection) -> i64 {
    let sum = |sql: &str, f: &dyn Fn(i64) -> PathBuf| -> i64 {
        c.prepare(sql).and_then(|mut s| s.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).map(|it| it.filter_map(|x| x.ok()).map(|(id, size)| (size - std::fs::metadata(f(id)).map(|m| m.len() as i64).unwrap_or(0)).max(0)).sum())).unwrap_or(0)
    };
    sum("SELECT id,size FROM transfers WHERE status='uploading'", &|id| tfile(app, id)) + sum("SELECT id,size FROM drive WHERE status='uploading'", &|id| drive::file(app, id))
}
const FEATURES: [(&str, &str, &str); 5] = [
    ("drive", "drive_on", "l'ajout de mods au drive est désactivé"),
    ("chat", "chat_on", "la discussion est désactivée"),
    ("transfers", "transfers_enabled", "l'envoi de voitures est désactivé"),
    ("groups", "groups_on", "les groupes sont désactivés"),
    ("friends", "friendreq_on", "les demandes d'ami sont désactivées"),
];
/// Fonction coupee pour tout le monde ou pour ce joueur (l'admin n'est jamais bloque).
fn gate(c: &Connection, me: i64, feat: &str) -> R<()> {
    if is_admin(c, me)? {
        return Ok(());
    }
    let (_, key, label) = FEATURES.iter().find(|f| f.0 == feat).copied().unwrap_or((feat, "", "cette fonction est désactivée"));
    if !key.is_empty() && setting(c, key, 1) != 1 {
        return Err((403, format!("{label} pour le moment")));
    }
    let r: String = c.query_row("SELECT restrict FROM users WHERE id=?1", [me], |r| r.get(0)).map_err(db_err)?;
    if r.split(',').any(|x| x == feat) {
        return Err((403, format!("{label} pour ton compte")));
    }
    Ok(())
}
fn tdir(app: &App) -> PathBuf {
    app.dir.join("transfers")
}
fn tfile(app: &App, id: i64) -> PathBuf {
    tdir(app).join(format!("{id}.zip"))
}
/// (libre, total) en octets sur le disque du dossier de donnees.
fn disk(dir: &PathBuf) -> (i64, i64) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let Ok(cs) = CString::new(dir.as_os_str().as_bytes()) else { return (0, 0) };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(cs.as_ptr(), &mut st) } != 0 {
        return (0, 0);
    }
    ((st.f_bavail as i64) * (st.f_frsize as i64), (st.f_blocks as i64) * (st.f_frsize as i64))
}
fn used_by_transfers(app: &App) -> i64 {
    used_in(&tdir(app))
}
fn used_in(dir: &PathBuf) -> i64 {
    // un meme fichier envoye a plusieurs personnes n'occupe le disque qu'une fois (lien physique)
    let mut seen = std::collections::HashSet::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .filter_map(|e| e.metadata().ok())
        .filter(|m| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                seen.insert(m.ino())
            }
            #[cfg(not(unix))]
            seen.insert(m.len())
        })
        .map(|m| m.len() as i64)
        .sum()
}
/// Etat du stockage : l'envoi de voitures se met en pause tout seul si le disque se remplit.
fn storage(app: &App, c: &Connection) -> Value {
    let (free, total) = disk(&app.dir);
    let used = used_by_transfers(app);
    let quota = setting(c, "quota_gb", 15) * 1_073_741_824;
    let min_free = setting(c, "min_free_gb", MIN_FREE) * 1_073_741_824;
    let enabled = setting(c, "transfers_enabled", 1) == 1;
    let low = free < min_free || (total > 0 && free * 100 / total < 10);
    let reason = if !enabled {
        "l'envoi de voitures est désactivé par l'admin"
    } else if low {
        "stockage du serveur presque plein : envoi de voitures en pause"
    } else if used >= quota {
        "trop de voitures en attente sur le serveur : réessaie plus tard"
    } else {
        ""
    };
    json!({"free": free, "total": total, "used": used, "quota": quota, "min_free": min_free, "enabled": enabled, "available": reason.is_empty(), "reason": reason})
}
/// Ce qui passe en ce moment par le serveur, et ce qui attend son tour : voitures envoyees a un ami et mods des groupes
fn live_json(app: &App, c: &Connection) -> (Vec<Value>, Vec<Value>) {
    let info = |slot: i64, user: i64| -> Value {
        let mut o = json!({"id": slot.to_string(), "user": user_name(c, user).unwrap_or_default()});
        let got: rusqlite::Result<(String, String, String)> = if slot < 0 {
            c.query_row("SELECT d.name,d.kind,g.name FROM drive d JOIN groups g ON g.id=d.grp WHERE d.id=?1", [drive::slot_id(slot)], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        } else {
            c.query_row("SELECT t.car_name,'car',COALESCE(u.name,'') FROM transfers t LEFT JOIN users u ON u.id=CASE WHEN t.sender=?2 THEN t.recipient ELSE t.sender END WHERE t.id=?1", [slot, user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        };
        if let Ok((name, kind, with)) = got {
            o["name"] = json!(name);
            o["kind"] = json!(kind);
            o[if slot < 0 { "group" } else { "with" }] = json!(with);
        }
        o
    };
    let live: Vec<Value> = net::live_list().into_iter().map(|(id, user, up, done, size, bps)| {
        let mut o = info(id, user);
        o["up"] = json!(up);
        o["done"] = json!(done);
        o["size"] = json!(size);
        o["bps"] = json!(bps);
        o
    }).collect();
    let wait: Vec<(i64, i64)> = {
        let mut s = app.slots.lock().unwrap_or_else(|p| p.into_inner());
        s.clean();
        s.waiting.iter().map(|w| (w.0, w.2)).collect()
    };
    (live, wait.into_iter().map(|(id, u)| info(id, u)).collect())
}
fn transfer_json(c: &Connection, me: i64, row: (i64, i64, i64, String, String, i64, String, String, i64, i64), app: &App) -> R<Value> {
    let (id, snd, rcp, car_id, car_name, size, sha, status, created, expires) = row;
    let have = std::fs::metadata(tfile(app, id)).map(|m| m.len() as i64).unwrap_or(0);
    // place dans la file d'attente du serveur (0 = en cours ou pas concerne)
    let queue = app.slots.lock().unwrap_or_else(|p| p.into_inner()).waiting.iter().position(|w| w.0 == id).map(|p| p + 1).unwrap_or(0);
    let grp: i64 = c.query_row("SELECT grp FROM transfers WHERE id=?1", [id], |r| r.get(0)).unwrap_or(0);
    Ok(json!({"id": id, "group": grp, "from": user_name(c, snd)?, "to": user_name(c, rcp)?, "mine": snd == me, "car_id": car_id, "car_name": car_name,
              "size": size, "sha": sha, "status": status, "created": created, "expires": expires, "uploaded": have, "queue": queue}))
}
/// Une voiture prete a etre telechargee laisse une trace dans la discussion (ou dans le groupe, une seule fois).
fn announce(c: &Connection, id: i64) -> R<()> {
    let r = transfer_row(c, id)?;
    let g: i64 = c.query_row("SELECT grp FROM transfers WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
    let t = now();
    if g > 0 {
        let body = json!({"sha": r.6, "car_id": r.3, "car_name": r.4, "size": r.5}).to_string();
        let have: i64 = c.query_row("SELECT COUNT(*) FROM gmessages WHERE grp=?1 AND sender=?2 AND kind='car' AND body=?3 AND created>?4", params![g, r.1, body, t - 3600], |r| r.get(0)).map_err(db_err)?;
        if have == 0 {
            c.execute("INSERT INTO gmessages(grp,sender,kind,body,created) VALUES(?1,?2,'car',?3,?4)", params![g, r.1, body, t]).map_err(db_err)?;
            c.execute("UPDATE gmembers SET last_read=?3 WHERE grp=?1 AND user=?2", params![g, r.1, c.last_insert_rowid()]).map_err(db_err)?;
        }
        return Ok(());
    }
    let body = json!({"transfer": id, "car_id": r.3, "car_name": r.4, "size": r.5}).to_string();
    c.execute("INSERT INTO messages(sender,recipient,kind,body,created) VALUES(?1,?2,'car',?3,?4)", params![r.1, r.2, body, t]).map_err(db_err)?;
    Ok(())
}
/// Une voiture prete attend 3 jours : un pote absent un soir ne la perd pas.
const READY_KEEP: i64 = 3 * 86400;
type TRow = (i64, i64, i64, String, String, i64, String, String, i64, i64);
fn transfer_row(c: &Connection, id: i64) -> R<TRow> {
    c.query_row("SELECT id,sender,recipient,car_id,car_name,size,sha,status,created,expires FROM transfers WHERE id=?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?))
    })
    .optional()
    .map_err(db_err)?
    .ok_or((404, "envoi introuvable ou expiré".into()))
}
fn delete_transfer(app: &App, c: &Connection, id: i64, status: &str) {
    let _ = std::fs::remove_file(tfile(app, id));
    let _ = c.execute("UPDATE transfers SET status=?2, updated=?3 WHERE id=?1", params![id, status, now()]);
}
fn valid_sha(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}
/// Proprietaire du serveur : le seul a regler le serveur, renommer, et nommer des admins
fn is_boss(c: &Connection, id: i64) -> R<bool> {
    c.query_row("SELECT admin=1 AND boss=1 FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)
}
/// Un admin nomme ne touche ni au proprietaire, ni aux autres admins
fn may_touch(c: &Connection, me: i64, id: i64) -> R<()> {
    if id != me && (is_boss(c, id)? || is_admin(c, id)? && !is_boss(c, me)?) {
        return bad(403, "tu ne peux pas modifier un autre admin");
    }
    Ok(())
}
fn is_admin(c: &Connection, me: i64) -> R<bool> {
    Ok(c.query_row("SELECT admin FROM users WHERE id=?1", [me], |r| r.get::<_, i64>(0)).map_err(db_err)? == 1)
}

fn transfers_route(app: &App, c: &Connection, me: i64, path: &str, b: &Value) -> R<Value> {
    let tid = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    match path {
        "/v1/transfer/start" => {
            gate(c, me, "transfers")?;
            // la meme voiture envoyee a plusieurs personnes compte pour un seul envoi
            let cd = setting(c, "transfer_cooldown_min", 0) * 60;
            if cd > 0 && !is_admin(c, me)? {
                let last: i64 = c.query_row("SELECT COALESCE(MAX(created),0) FROM transfers WHERE sender=?1 AND sha<>?2", params![me, s(b, "sha").to_lowercase()], |r| r.get(0)).map_err(db_err)?;
                let wait = last + cd - now();
                if wait > 0 {
                    return Err((429, format!("attends encore {} min avant d'envoyer une autre voiture", (wait + 59) / 60)));
                }
            }
            let other = user_id(c, s(b, "to"))?;
            // dans un groupe, on peut envoyer a tous ses membres, meme s'ils ne sont pas amis entre eux
            let grp = b.get("group").and_then(|v| v.as_i64()).unwrap_or(0);
            if grp > 0 {
                gate(c, me, "groups")?;
                if member_status(c, grp, me)?.as_deref() != Some("member") || member_status(c, grp, other)?.as_deref() != Some("member") || other == me {
                    return bad(403, "ce joueur n'est pas dans ce groupe");
                }
            } else if !are_friends(c, me, other)? {
                return bad(403, "tu ne peux envoyer qu'à tes amis");
            }
            let (car_id, car_name) = (clean_text(s(b, "car_id"), 120), clean_text(s(b, "car_name"), 120));
            let size = b.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
            let sha = s(b, "sha").to_lowercase();
            if car_id.is_empty() || !valid_sha(&sha) || size <= 0 {
                return bad(400, "envoi invalide");
            }
            if size > MAX_FILE {
                return bad(413, "voiture trop lourde (2 Go maximum)");
            }
            // meme fichier deja sur le serveur pour ce pote : on le repropose sans le renvoyer
            let same: Option<(i64, String)> = c
                .query_row(
                    "SELECT id, status FROM transfers WHERE sender=?1 AND recipient=?2 AND sha=?3 AND grp=?4 AND status IN ('uploading','ready','refused','accepted') ORDER BY id DESC LIMIT 1",
                    params![me, other, sha, grp],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(db_err)?;
            if let Some((id, st)) = same {
                let have = std::fs::metadata(tfile(app, id)).map(|m| m.len() as i64).unwrap_or(-1);
                if have >= 0 {
                    let t = now();
                    if st != "uploading" {
                        c.execute("UPDATE transfers SET status='ready', created=?2, expires=?3, updated=?2 WHERE id=?1", params![id, t, t + READY_KEEP]).map_err(db_err)?;
                    }
                    return Ok(json!({"id": id, "offset": have, "ready": st != "uploading", "again": st != "uploading"}));
                }
            }
            let name = if car_name.is_empty() { car_id.clone() } else { car_name };
            // ce fichier est deja la, envoye par moi a quelqu'un d'autre : inutile de le renvoyer
            let twin: Option<i64> = c
                .query_row("SELECT id FROM transfers WHERE sender=?1 AND sha=?2 AND size=?3 AND status IN ('ready','refused','accepted') ORDER BY id DESC LIMIT 1", params![me, sha, size], |r| r.get(0))
                .optional()
                .map_err(db_err)?;
            if let Some(o) = twin.filter(|o| std::fs::metadata(tfile(app, *o)).map_or(false, |m| m.len() as i64 == size) && setting(c, "transfers_enabled", 1) == 1) {
                let t = now();
                c.execute(
                    "INSERT INTO transfers(sender,recipient,car_id,car_name,size,sha,status,created,expires,updated,grp) VALUES(?1,?2,?3,?4,?5,?6,'uploading',?7,?8,?7,?9)",
                    params![me, other, car_id, name, size, sha, t, t + READY_KEEP, grp],
                )
                .map_err(db_err)?;
                let id = c.last_insert_rowid();
                let _ = std::fs::remove_file(tfile(app, id));
                if std::fs::hard_link(tfile(app, o), tfile(app, id)).is_ok() {
                    c.execute("UPDATE transfers SET status='ready' WHERE id=?1", [id]).map_err(db_err)?;
                    announce(c, id)?;
                    return Ok(json!({"id": id, "offset": size, "ready": true}));
                }
                c.execute("DELETE FROM transfers WHERE id=?1", [id]).map_err(db_err)?;
            }
            let stg = storage(app, c);
            if !stg["available"].as_bool().unwrap_or(false) {
                return bad(507, stg["reason"].as_str().unwrap_or("stockage indisponible"));
            }
            let free = stg["free"].as_i64().unwrap_or(0) - coming(app, c);
            if stg["used"].as_i64().unwrap_or(0) + size > stg["quota"].as_i64().unwrap_or(0) || free - size < stg["min_free"].as_i64().unwrap_or(0) {
                return bad(507, "pas assez de place sur le serveur pour cette voiture : réessaie plus tard");
            }
            let active: i64 = c.query_row("SELECT COUNT(*) FROM transfers WHERE sender=?1 AND status IN ('uploading','ready','accepted')", [me], |r| r.get(0)).map_err(db_err)?;
            if active >= 40 {
                return bad(429, "40 envois en attente maximum : attends que tes potes répondent");
            }
            let t = now();
            c.execute(
                "INSERT INTO transfers(sender,recipient,car_id,car_name,size,sha,status,created,expires,updated,grp) VALUES(?1,?2,?3,?4,?5,?6,'uploading',?7,?8,?7,?9)",
                params![me, other, car_id, name, size, sha, t, t + 6 * 3600, grp],
            )
            .map_err(db_err)?;
            let id = c.last_insert_rowid();
            let _ = std::fs::create_dir_all(tdir(app));
            std::fs::write(tfile(app, id), b"").map_err(|_| (500, "erreur interne du serveur".to_string()))?;
            Ok(json!({"id": id, "offset": 0, "ready": false}))
        }
        "/v1/transfers" => {
            let mut st = c
                .prepare(
                    "SELECT id,sender,recipient,car_id,car_name,size,sha,status,created,expires FROM transfers
                     WHERE (sender=?1 OR recipient=?1) AND status IN ('uploading','ready','refused','accepted','done','cancelled','expired') AND updated > ?2 ORDER BY id DESC LIMIT 200",
                )
                .map_err(db_err)?;
            let rows: Vec<TRow> = st
                .query_map(params![me, now() - 7 * 86400], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            let mut out = vec![];
            for r in rows {
                // le destinataire voit aussi l'envoi en cours (progression), sans pouvoir le telecharger
                out.push(transfer_json(c, me, r, app)?);
            }
            Ok(json!({"transfers": out, "storage": {"available": storage(app, c)["available"], "reason": storage(app, c)["reason"]}}))
        }
        "/v1/transfer/accept" | "/v1/transfer/refuse" | "/v1/transfer/done" | "/v1/transfer/cancel" => {
            let row = transfer_row(c, tid)?;
            let t = now();
            match path {
                "/v1/transfer/accept" if row.2 == me && matches!(row.7.as_str(), "ready" | "refused" | "accepted") => {
                    c.execute("UPDATE transfers SET status='accepted', expires=?2, updated=?3 WHERE id=?1", params![tid, t + READY_KEEP, t]).map_err(db_err)?;
                }
                "/v1/transfer/refuse" if row.2 == me && matches!(row.7.as_str(), "ready" | "accepted") => {
                    c.execute("UPDATE transfers SET status='refused', expires=?2, updated=?3 WHERE id=?1", params![tid, t + 3600, t]).map_err(db_err)?;
                }
                "/v1/transfer/done" if row.2 == me => delete_transfer(app, c, tid, "done"),
                "/v1/transfer/cancel" if row.1 == me => delete_transfer(app, c, tid, "cancelled"),
                _ => return bad(404, "envoi introuvable"),
            }
            Ok(json!({"ok": true}))
        }
        _ => bad(404, "route inconnue"),
    }
}

// --------------------------------------------------------------------------- //
//  Propositions (voitures et presets a demander) et groupes
// --------------------------------------------------------------------------- //
fn preview(kind: &str, body: &str) -> String {
    if kind == "deleted" {
        return "Message supprimé".into();
    }
    if kind == "server" {
        let name = serde_json::from_str::<Value>(body).ok().and_then(|v| v.get("name").and_then(|n| n.as_str()).map(|n| n.to_string())).unwrap_or_default();
        return format!("Serveur « {name} »");
    }
    if kind == "car" {
        let name = serde_json::from_str::<Value>(body).ok().and_then(|v| v.get("car_name").and_then(|n| n.as_str()).map(|n| n.to_string())).unwrap_or_default();
        return format!("Voiture « {name} »");
    }
    if kind == "askcol" {
        return "Demande à voir la liste de voitures".into();
    }
    if kind == "preset" {
        let name = serde_json::from_str::<Value>(body).ok().and_then(|v| v.get("name").and_then(|n| n.as_str()).map(|n| n.to_string())).unwrap_or_default();
        return format!("Preset « {name} »");
    }
    let t: String = body.chars().take(80).collect();
    t.replace('\n', " ")
}
/// Contenu d'un message preset ou serveur : objet JSON de taille raisonnable.
fn object_body(b: &Value, key: &str, max: usize) -> R<String> {
    let p = b.get(key).cloned().unwrap_or(Value::Null);
    let txt = p.to_string();
    if !p.is_object() || txt.len() > max {
        return bad(400, if key == "server" { "serveur invalide ou trop gros" } else { "preset invalide ou trop gros" });
    }
    Ok(txt)
}
fn msg_content(kind: &str, body: String) -> Value {
    if kind == "preset" || kind == "server" || kind == "car" { serde_json::from_str::<Value>(&body).unwrap_or(Value::Null) } else { Value::String(body) }
}

fn friends_json(c: &Connection, me: i64) -> R<Value> {
    let mut st = c
        .prepare(
            "SELECT u.id, u.name, f.status, f.by_user, u.last_seen, (SELECT COUNT(*) FROM messages m WHERE m.sender=u.id AND m.recipient=?1 AND m.seen=0) + (SELECT COUNT(*) FROM proposals p WHERE p.sender=?1 AND p.recipient=u.id AND p.status='requested')
             FROM friends f JOIN users u ON u.id = CASE WHEN f.a=?1 THEN f.b ELSE f.a END
             WHERE (f.a=?1 OR f.b=?1) ORDER BY u.name COLLATE NOCASE",
        )
        .map_err(db_err)?;
    let rows: Vec<(i64, String, String, i64, i64, i64)> = st
        .query_map([me], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        .map_err(db_err)?
        .filter_map(|x| x.ok())
        .collect();
    let mut out = vec![];
    for (fid, name, status, by, seen, unread) in rows {
        let state = match status.as_str() {
            "accepted" => "friend",
            "pending" if by == me => "sent",
            "pending" => "received",
            "blocked" if by == me => "blocked",
            _ => continue, // bloque par l'autre : invisible
        };
        let mut ov = json!({});
        let mut q = c.prepare_cached("SELECT cat, allow FROM overrides WHERE owner=?1 AND friend=?2").map_err(db_err)?;
        for x in q.query_map(params![me, fid], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(db_err)? {
            let (cat, a) = x.map_err(db_err)?;
            ov[cat] = json!(a == 1);
        }
        let last: Option<(String, String, i64, i64)> = if state == "friend" {
            c.prepare_cached(
                "SELECT kind, body, sender, created FROM messages WHERE kind<>'deleted' AND ((sender=?1 AND recipient=?2) OR (sender=?2 AND recipient=?1)) ORDER BY id DESC LIMIT 1",
            )
            .map_err(db_err)?
            .query_row(params![me, fid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()
            .map_err(db_err)?
        } else {
            None
        };
        let online = state == "friend" && now() - seen < 120;
        let mut f = json!({"name": name, "state": state, "online": online, "last_seen": if state == "friend" { seen } else { 0 }, "unread": unread, "overrides": ov});
        if let Some((k, body, snd, t)) = last {
            f["last"] = json!({"text": preview(&k, &body), "mine": snd == me, "time": t});
        }
        out.push(f);
    }
    Ok(json!({"friends": out}))
}
fn groups_list(c: &Connection, me: i64) -> R<Value> {
    let t = now();
    let mut st = c
        .prepare(
            "SELECT g.id, g.name, g.owner, m.status, m.invited_by,
               (SELECT COUNT(*) FROM gmessages x WHERE x.grp=g.id AND x.id>m.last_read AND x.sender<>?1)
             FROM gmembers m JOIN groups g ON g.id=m.grp WHERE m.user=?1 ORDER BY g.name COLLATE NOCASE",
        )
        .map_err(db_err)?;
    let rows: Vec<(i64, String, i64, String, i64, i64)> =
        st.query_map([me], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map_err(db_err)?.filter_map(|x| x.ok()).collect();
    let mut out = vec![];
    let see = drive::level(c, me)? > 0;
    for (id, name, owner, status, inv, unread) in rows {
        let mut q = c.prepare_cached("SELECT u.name, m.status, u.last_seen FROM gmembers m JOIN users u ON u.id=m.user WHERE m.grp=?1 ORDER BY m.joined").map_err(db_err)?;
        let members: Vec<Value> = q
            .query_map([id], |r| Ok(json!({"name": r.get::<_, String>(0)?, "status": r.get::<_, String>(1)?, "online": t - r.get::<_, i64>(2)? < 120})))
            .map_err(db_err)?
            .filter_map(|x| x.ok())
            .collect();
        let mut g = json!({"id": id, "name": name, "owner": user_name(c, owner)?, "mine": owner == me, "status": status,
                           "invited_by": user_name(c, inv)?, "unread": if status == "member" { unread } else { 0 }, "members": members});
        if status == "member" {
            if see {
                let (n, at): (i64, i64) = c.prepare_cached("SELECT COUNT(*), COALESCE(MAX(updated),0) FROM drive WHERE grp=?1 AND status='ready'").map_err(db_err)?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?;
                g["mods"] = json!(n);
                g["mods_at"] = json!(at);
                // le dernier mod ajoute ou mis a jour, pour la notification
                if let Ok(x) = c.query_row("SELECT d.name,d.item,d.kind,d.updated-d.created>1,u.name,d.user,d.info,d.note FROM drive d LEFT JOIN users u ON u.id=d.user WHERE d.grp=?1 AND d.status='ready' ORDER BY d.updated DESC,d.id DESC LIMIT 1", [id], |r| {
                    Ok(json!({"name": r.get::<_, String>(0)?, "item": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "upd": r.get::<_, bool>(3)?, "by": r.get::<_, Option<String>>(4)?, "mine": r.get::<_, Option<i64>>(5)? == Some(me),
                        "version": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).ok().and_then(|i| i["version"].as_str().map(String::from)).unwrap_or_default(), "note": r.get::<_, String>(7)?}))
                }) {
                    g["mods_last"] = x;
                }
                let live = drive::live_of(c, id, me);
                g["srv_off"] = json!(drive::known_of(c, id, me, &live));
                g["live"] = json!(live);
                g["ready"] = json!(drive::ready_of(c, id, me));
                g["chk"] = json!(drive::chk_of(c, id));
            }
            let last: Option<(String, String, String, i64, i64)> = c
                .prepare_cached("SELECT x.kind, x.body, u.name, x.sender, x.created FROM gmessages x JOIN users u ON u.id=x.sender WHERE x.grp=?1 AND x.kind<>'deleted' ORDER BY x.id DESC LIMIT 1")
                .map_err(db_err)?
                .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
                .optional()
                .map_err(db_err)?;
            if let Some((k, body, from, snd, tm)) = last {
                g["last"] = json!({"text": preview(&k, &body), "from": from, "mine": snd == me, "time": tm});
            }
        }
        out.push(g);
    }
    Ok(Value::Array(out))
}

/// Change le pseudo (meme regles qu'a l'inscription). Les amis, messages et groupes suivent : ils sont lies a l'id.
fn rename_user(c: &Connection, id: i64, name: &str) -> R<()> {
    if !valid_name(name) {
        return bad(400, "pseudo : 3 à 20 caractères (lettres, chiffres, _ - .)");
    }
    if let Ok(other) = user_id(c, name) {
        if other != id {
            return bad(409, "ce pseudo est déjà pris");
        }
    }
    c.execute("UPDATE users SET name=?2 WHERE id=?1", params![id, name]).map_err(db_err)?;
    Ok(())
}

fn proposals_route(c: &Connection, me: i64, path: &str, b: &Value) -> R<Value> {
    let t = now();
    let pid = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let row = |id: i64| -> R<(i64, i64, String, String, String, String)> {
        c.query_row("SELECT sender,recipient,kind,item,name,status FROM proposals WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .optional()
            .map_err(db_err)?
            .ok_or((404, "proposition introuvable".to_string()))
    };
    match path {
        "/v1/proposals/add" => {
            let other = user_id(c, s(b, "to"))?;
            if !are_friends(c, me, other)? {
                return bad(403, "tu ne peux proposer qu'à tes amis");
            }
            let items = b.get("items").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            if items.is_empty() || items.len() > 30 {
                return bad(400, "choisis entre 1 et 30 éléments");
            }
            let open: i64 = c
                .query_row("SELECT COUNT(*) FROM proposals WHERE sender=?1 AND recipient=?2 AND status IN ('proposed','requested')", params![me, other], |r| r.get(0))
                .map_err(db_err)?;
            if open + items.len() as i64 > 60 {
                return bad(429, "trop de propositions en attente pour ce joueur");
            }
            let mut n = 0;
            for it in items {
                let kind = s(&it, "kind");
                if !matches!(kind, "car" | "preset") {
                    continue;
                }
                gate(c, me, if kind == "car" { "transfers" } else { "chat" })?;
                let (item, name) = (clean_text(s(&it, "id"), 120), clean_text(s(&it, "name"), 120));
                if item.is_empty() {
                    continue;
                }
                let dup: i64 = c
                    .query_row("SELECT COUNT(*) FROM proposals WHERE sender=?1 AND recipient=?2 AND kind=?3 AND item=?4 AND status IN ('proposed','requested')", params![me, other, kind, item], |r| r.get(0))
                    .map_err(db_err)?;
                if dup > 0 {
                    continue;
                }
                c.execute(
                    "INSERT INTO proposals(sender,recipient,kind,item,name,status,created,updated) VALUES(?1,?2,?3,?4,?5,'proposed',?6,?6)",
                    params![me, other, kind, item, if name.is_empty() { item.clone() } else { name }, t],
                )
                .map_err(db_err)?;
                n += 1;
            }
            Ok(json!({"ok": true, "added": n}))
        }
        "/v1/proposals" => {
            let other = user_id(c, s(b, "with"))?;
            let mut st = c
                .prepare(
                    "SELECT id,sender,kind,item,name,status,created,updated FROM proposals
                     WHERE ((sender=?1 AND recipient=?2) OR (sender=?2 AND recipient=?1)) AND (status IN ('proposed','requested','asked') OR updated > ?3) ORDER BY id",
                )
                .map_err(db_err)?;
            let list: Vec<Value> = st
                .query_map(params![me, other, t - 86400], |r| {
                    Ok(json!({"id": r.get::<_, i64>(0)?, "mine": r.get::<_, i64>(1)? == me, "kind": r.get::<_, String>(2)?, "item": r.get::<_, String>(3)?,
                              "name": r.get::<_, String>(4)?, "status": r.get::<_, String>(5)?, "created": r.get::<_, i64>(6)?, "updated": r.get::<_, i64>(7)?}))
                })
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            Ok(json!({"proposals": list}))
        }
        "/v1/proposals/ask" => {
            // demander a un pote une voiture qu'il a (depuis la comparaison)
            let owner = user_id(c, s(b, "from"))?;
            if !are_friends(c, me, owner)? {
                return bad(403, "ce joueur n'est pas dans tes amis");
            }
            // car = la voiture, preset = un preset par son nom, tune = ses reglages appliques sur une voiture
            let kind = match s(b, "kind") { "preset" => "preset", "tune" => "tune", _ => "car" };
            if kind == "car" {
                gate(c, me, "transfers")?;
            }
            let (item, name) = (clean_text(s(b, "item"), 120), clean_text(s(b, "name"), 120));
            if item.is_empty() {
                return bad(400, "élément invalide");
            }
            let open: i64 = c
                .query_row("SELECT COUNT(*) FROM proposals WHERE sender=?1 AND recipient=?2 AND status IN ('proposed','requested','asked')", params![owner, me], |r| r.get(0))
                .map_err(db_err)?;
            if open >= 60 {
                return bad(429, "trop de demandes en attente pour ce joueur");
            }
            let dup: Option<(i64, String)> = c
                .query_row("SELECT id,status FROM proposals WHERE sender=?1 AND recipient=?2 AND kind=?4 AND item=?3 AND status IN ('proposed','requested','asked')", params![owner, me, item, kind], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(db_err)?;
            if let Some((id, st)) = dup {
                if st == "proposed" {
                    c.execute("UPDATE proposals SET status='requested', updated=?2 WHERE id=?1", params![id, t]).map_err(db_err)?;
                }
                return Ok(json!({"ok": true, "id": id}));
            }
            c.execute(
                "INSERT INTO proposals(sender,recipient,kind,item,name,status,created,updated) VALUES(?1,?2,?6,?3,?4,'asked',?5,?5)",
                params![owner, me, item, if name.is_empty() { item.clone() } else { name }, t, kind],
            )
            .map_err(db_err)?;
            Ok(json!({"ok": true, "id": c.last_insert_rowid()}))
        }
        "/v1/proposals/request" => {
            let (snd, rcp, ..) = row(pid)?;
            if rcp != me {
                return bad(404, "proposition introuvable");
            }
            let _ = snd;
            c.execute("UPDATE proposals SET status='requested', updated=?2 WHERE id=?1 AND status='proposed'", params![pid, t]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/proposals/answer" => {
            let (snd, _, kind, ..) = row(pid)?;
            if snd != me {
                return bad(404, "proposition introuvable");
            }
            let accept = b.get("accept").and_then(|v| v.as_bool()).unwrap_or(false);
            if accept {
                gate(c, me, if kind == "car" { "transfers" } else { "chat" })?;
            }
            let n = c
                .execute("UPDATE proposals SET status=?2, updated=?3 WHERE id=?1 AND status IN ('requested','asked')", params![pid, if accept { "accepted" } else { "declined" }, t])
                .map_err(db_err)?;
            Ok(json!({"ok": true, "changed": n > 0}))
        }
        "/v1/proposals/remove" => {
            let (snd, rcp, ..) = row(pid)?;
            if snd != me && rcp != me {
                return bad(404, "proposition introuvable");
            }
            c.execute("UPDATE proposals SET status='withdrawn', updated=?2 WHERE id=?1", params![pid, t]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        _ => bad(404, "route inconnue"),
    }
}

fn member_status(c: &Connection, g: i64, u: i64) -> R<Option<String>> {
    c.query_row("SELECT status FROM gmembers WHERE grp=?1 AND user=?2", params![g, u], |r| r.get(0)).optional().map_err(db_err)
}
fn group_owner(c: &Connection, g: i64) -> R<i64> {
    c.query_row("SELECT owner FROM groups WHERE id=?1", [g], |r| r.get(0)).optional().map_err(db_err)?.ok_or((404, "groupe introuvable".into()))
}
fn valid_gname(n: &str) -> Option<String> {
    let n = clean_text(n, 40).replace('\n', " ");
    if n.chars().count() >= 2 { Some(n) } else { None }
}

fn groups_route(c: &Connection, me: i64, path: &str, b: &Value) -> R<Value> {
    let t = now();
    let g = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let need_member = |g: i64| -> R<()> {
        if member_status(c, g, me)?.as_deref() == Some("member") { Ok(()) } else { bad(404, "groupe introuvable") }
    };
    match path {
        "/v1/groups" => Ok(json!({"groups": groups_list(c, me)?})),
        "/v1/groups/create" => {
            let Some(name) = valid_gname(s(b, "name")) else { return bad(400, "nom de groupe : 2 à 40 caractères") };
            let owned: i64 = c.query_row("SELECT COUNT(*) FROM groups WHERE owner=?1", [me], |r| r.get(0)).map_err(db_err)?;
            if owned >= 10 {
                return bad(429, "10 groupes maximum");
            }
            c.execute("INSERT INTO groups(name,owner,created) VALUES(?1,?2,?3)", params![name, me, t]).map_err(db_err)?;
            let id = c.last_insert_rowid();
            c.execute("INSERT INTO gmembers(grp,user,status,invited_by,joined,last_read) VALUES(?1,?2,'member',?2,?3,0)", params![id, me, t]).map_err(db_err)?;
            Ok(json!({"ok": true, "id": id}))
        }
        "/v1/groups/invite" => {
            need_member(g)?;
            let other = user_id(c, s(b, "name"))?;
            if !are_friends(c, me, other)? {
                return bad(403, "tu ne peux inviter que tes amis");
            }
            let count: i64 = c.query_row("SELECT COUNT(*) FROM gmembers WHERE grp=?1", [g], |r| r.get(0)).map_err(db_err)?;
            if count >= 30 {
                return bad(429, "30 membres maximum");
            }
            if member_status(c, g, other)?.is_some() {
                return bad(409, "déjà invité ou membre");
            }
            c.execute("INSERT INTO gmembers(grp,user,status,invited_by,joined,last_read) VALUES(?1,?2,'invited',?3,?4,0)", params![g, other, me, t]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/groups/accept" => {
            if member_status(c, g, me)?.as_deref() != Some("invited") {
                return bad(404, "invitation introuvable");
            }
            let last: i64 = c.query_row("SELECT COALESCE(MAX(id),0) FROM gmessages WHERE grp=?1", [g], |r| r.get(0)).map_err(db_err)?;
            c.execute("UPDATE gmembers SET status='member', joined=?3, last_read=?4 WHERE grp=?1 AND user=?2", params![g, me, t, last]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/groups/decline" | "/v1/groups/leave" => {
            let owner = group_owner(c, g)?;
            c.execute("DELETE FROM gmembers WHERE grp=?1 AND user=?2", params![g, me]).map_err(db_err)?;
            if owner == me {
                // le plus ancien membre devient proprietaire, sinon le groupe disparait
                let next: Option<i64> = c
                    .query_row("SELECT user FROM gmembers WHERE grp=?1 AND status='member' ORDER BY joined LIMIT 1", [g], |r| r.get(0))
                    .optional()
                    .map_err(db_err)?;
                match next {
                    Some(n) => {
                        c.execute("UPDATE groups SET owner=?2 WHERE id=?1", params![g, n]).map_err(db_err)?;
                    }
                    None => {
                        c.execute("DELETE FROM groups WHERE id=?1", [g]).map_err(db_err)?;
                    }
                }
            }
            Ok(json!({"ok": true}))
        }
        "/v1/groups/kick" | "/v1/groups/rename" | "/v1/groups/delete" => {
            if group_owner(c, g)? != me {
                return bad(403, "réservé au créateur du groupe");
            }
            match path {
                "/v1/groups/kick" => {
                    let other = user_id(c, s(b, "name"))?;
                    if other == me {
                        return bad(400, "utilise « Quitter le groupe »");
                    }
                    c.execute("DELETE FROM gmembers WHERE grp=?1 AND user=?2", params![g, other]).map_err(db_err)?;
                }
                "/v1/groups/rename" => {
                    let Some(name) = valid_gname(s(b, "name")) else { return bad(400, "nom de groupe : 2 à 40 caractères") };
                    c.execute("UPDATE groups SET name=?2 WHERE id=?1", params![g, name]).map_err(db_err)?;
                }
                _ => {
                    c.execute("DELETE FROM groups WHERE id=?1", [g]).map_err(db_err)?;
                }
            }
            Ok(json!({"ok": true}))
        }
        "/v1/groups/messages" => {
            need_member(g)?;
            let after = b.get("after").and_then(|v| v.as_i64()).unwrap_or(0);
            let mut st = c
                .prepare("SELECT x.id, u.name, x.sender, x.kind, x.body, x.created FROM gmessages x JOIN users u ON u.id=x.sender WHERE x.grp=?1 AND x.id>?2 AND x.kind<>'deleted' ORDER BY x.id DESC LIMIT 200")
                .map_err(db_err)?;
            let mut out: Vec<Value> = st
                .query_map(params![g, after], |r| {
                    let (id, from, sid, kind, body, tm): (i64, String, i64, String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?);
                    Ok(json!({"id": id, "from": from, "mine": sid == me, "content": msg_content(&kind, body), "kind": kind, "time": tm}))
                })
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            out.reverse();
            if let Some(last) = out.last().and_then(|m| m["id"].as_i64()) {
                c.execute("UPDATE gmembers SET last_read=MAX(last_read, ?3) WHERE grp=?1 AND user=?2", params![g, me, last]).map_err(db_err)?;
            }
            let gone: Vec<i64> = c
                .prepare_cached("SELECT id FROM gmessages WHERE grp=?1 AND kind='deleted' ORDER BY id DESC LIMIT 2000")
                .map_err(db_err)?
                .query_map([g], |r| r.get(0))
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            Ok(json!({"messages": out, "gone": gone}))
        }
        "/v1/groups/clear" => {
            // vider l'historique du groupe : reserve au createur
            let owner: i64 = c.query_row("SELECT owner FROM groups WHERE id=?1", [g], |r| r.get(0)).map_err(|_| (404, "groupe introuvable".to_string()))?;
            if owner != me {
                return bad(403, "seul le créateur du groupe peut vider l'historique");
            }
            c.execute("UPDATE gmessages SET kind='deleted', body='' WHERE grp=?1 AND kind<>'deleted'", [g]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/groups/msgdelete" => {
            need_member(g)?;
            let mid = b.get("msg").and_then(|v| v.as_i64()).unwrap_or(0);
            let n = c.execute("UPDATE gmessages SET kind='deleted', body='' WHERE id=?1 AND grp=?2 AND sender=?3 AND kind<>'deleted'", params![mid, g, me]).map_err(db_err)?;
            if n == 0 {
                return bad(404, "message introuvable");
            }
            Ok(json!({"ok": true}))
        }
        "/v1/groups/send" => {
            need_member(g)?;
            gate(c, me, "chat")?;
            let kind = s(b, "kind");
            let body = match kind {
                "text" => {
                    let tx = clean_text(s(b, "text"), 2000);
                    if tx.is_empty() {
                        return bad(400, "message vide");
                    }
                    tx
                }
                "preset" => object_body(b, "preset", 300_000)?,
                "server" => object_body(b, "server", 120_000)?,
                _ => return bad(400, "type de message inconnu"),
            };
            let shared = kind == "preset" || kind == "server";
            let filt = if shared { "kind IN ('preset','server','car')" } else { "kind NOT IN ('preset','server','car')" };
            let n: i64 = c
                .query_row(
                    &format!("SELECT (SELECT COUNT(*) FROM messages WHERE sender=?1 AND created>?2 AND {filt}) + (SELECT COUNT(*) FROM gmessages WHERE sender=?1 AND created>?2 AND {filt})"),
                    params![me, t - 60],
                    |r| r.get(0),
                )
                .map_err(db_err)?;
            if n >= if shared { 300 } else { setting(c, "msg_per_min", 30) } && !is_admin(c, me)? {
                return bad(429, "trop de messages, attends un peu");
            }
            c.execute("INSERT INTO gmessages(grp,sender,kind,body,created) VALUES(?1,?2,?3,?4,?5)", params![g, me, kind, body, t]).map_err(db_err)?;
            let id = c.last_insert_rowid();
            c.execute("UPDATE gmembers SET last_read=?3 WHERE grp=?1 AND user=?2", params![g, me, id]).map_err(db_err)?;
            Ok(json!({"ok": true, "id": id}))
        }
        _ => bad(404, "route inconnue"),
    }
}

fn admin_settings(c: &Connection) -> Value {
    json!({"maintenance": setting(c, "maintenance", 0) == 1, "maintenance_msg": setting_str(c, "maintenance_msg", ""),
           "transfers_enabled": setting(c, "transfers_enabled", 1) == 1, "chat_on": setting(c, "chat_on", 1) == 1,
           "groups_on": setting(c, "groups_on", 1) == 1, "drive_on": setting(c, "drive_on", 1) == 1, "drive_gb": setting(c, "drive_gb", drive::TOTAL), "drive_user_gb": setting(c, "drive_user_gb", drive::EACH), "drive_idle_days": setting(c, "drive_idle_days", 0), "drive_auto": setting(c, "drive_auto", 0) == 1, "friendreq_on": setting(c, "friendreq_on", 1) == 1,
           "quota_gb": setting(c, "quota_gb", 15), "min_free_gb": setting(c, "min_free_gb", MIN_FREE), "msg_per_min": setting(c, "msg_per_min", 30),
           "transfer_cooldown_min": setting(c, "transfer_cooldown_min", 0), "friendreq_per_hour": setting(c, "friendreq_per_hour", 20), "tx_slots": setting(c, "tx_slots", TX_SLOTS), "net_mbit": setting(c, "net_mbit", net::MBIT), "user_day_gb": setting(c, "user_day_gb", net::USER_GB), "all_day_gb": setting(c, "all_day_gb", net::ALL_GB), "signup_on": setting(c, "signup_on", 1) == 1,
           "min_app": setting_str(c, "min_app", MIN_APP), "announce": setting_str(c, "announce", ""), "maint_kind": setting_str(c, "maint_kind", "maintenance"), "announce_until": setting(c, "announce_until", 0), "maint_at": setting(c, "maint_at", 0)})
}

fn admin_route(app: &App, c: &Connection, me: i64, path: &str, b: &Value) -> R<Value> {
    if !is_admin(c, me)? {
        return bad(403, "réservé à l'admin");
    }
    let boss = is_boss(c, me)?;
    if !boss && matches!(path, "/v1/admin/settings" | "/v1/admin/rename" | "/v1/admin/role" | "/v1/admin/push") {
        return bad(403, "réservé au propriétaire du serveur");
    }
    let t = now();
    match path {
        "/v1/admin/stats" => {
            let q = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
            Ok(json!({
                "users": q("SELECT COUNT(*) FROM users"),
                "online": c.query_row("SELECT COUNT(*) FROM users WHERE last_seen > ?1", [t - 120], |r| r.get::<_, i64>(0)).unwrap_or(0),
                "active_7d": c.query_row("SELECT COUNT(*) FROM users WHERE last_seen > ?1", [t - 7 * 86400], |r| r.get::<_, i64>(0)).unwrap_or(0),
                "friendships": q("SELECT COUNT(*) FROM friends WHERE status='accepted'"),
                "messages": q("SELECT COUNT(*) FROM messages") + q("SELECT COUNT(*) FROM gmessages"),
                "messages_24h": c.query_row("SELECT (SELECT COUNT(*) FROM messages WHERE created>?1)+(SELECT COUNT(*) FROM gmessages WHERE created>?1)", [t - 86400], |r| r.get::<_, i64>(0)).unwrap_or(0),
                "new_users_7d": c.query_row("SELECT COUNT(*) FROM users WHERE created>?1", [t - 7 * 86400], |r| r.get::<_, i64>(0)).unwrap_or(0),
                "transfers_done_7d": c.query_row("SELECT COUNT(*) FROM transfers WHERE status='done' AND updated>?1", [t - 7 * 86400], |r| r.get::<_, i64>(0)).unwrap_or(0),
                "banned": q("SELECT COUNT(*) FROM users WHERE banned=1"),
                "transfers_waiting": q("SELECT COUNT(*) FROM transfers WHERE status IN ('uploading','ready','refused','accepted')"),
                "storage": storage(app, c),
                "drive": drive::space(app, c),
                "net": net::stats(c),
                "link": net::link(),
                "mods": q("SELECT COUNT(*) FROM drive WHERE status='ready'"),
                "settings": admin_settings(c),
                "groups": q("SELECT COUNT(*) FROM groups"),
                "version": VERSION,
            }))
        }
        "/v1/admin/users" => {
            let q = clean_text(s(b, "q"), 40);
            let mut st = c
                .prepare(
                    "SELECT u.name, u.created, u.last_seen, u.admin, u.banned, u.restrict, u.boss,
                       (SELECT COUNT(*) FROM friends f WHERE (f.a=u.id OR f.b=u.id) AND f.status='accepted'),
                       (SELECT COUNT(*) FROM messages m WHERE m.sender=u.id), u.appv, u.push
                     FROM users u WHERE u.name LIKE ?1 ORDER BY u.last_seen DESC LIMIT 300",
                )
                .map_err(db_err)?;
            let like = format!("%{}%", q.replace(['%', '_'], ""));
            let rows: Vec<Value> = st
                .query_map([like], |r| {
                    Ok(json!({"name": r.get::<_, String>(0)?, "created": r.get::<_, i64>(1)?, "last_seen": r.get::<_, i64>(2)?, "admin": r.get::<_, i64>(3)? == 1,
                              "banned": r.get::<_, i64>(4)? == 1, "restrict": r.get::<_, String>(5)?, "boss": r.get::<_, i64>(6)? == 1 && r.get::<_, i64>(3)? == 1, "friends": r.get::<_, i64>(7)?, "messages": r.get::<_, i64>(8)?, "app": r.get::<_, String>(9)?, "push": r.get::<_, String>(10)?}))
                })
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            Ok(json!({"users": rows}))
        }
        // mise a jour demandee : l'app de chaque joueur vise l'installe toute seule, depuis GitHub. Le serveur ne donne qu'un numero.
        "/v1/admin/push" => {
            let v = s(b, "version").trim().to_string();
            if !v.is_empty() && !version_ok(&v) {
                return bad(400, "version invalide");
            }
            match b.get("who").and_then(|w| w.as_array()) {
                Some(l) => {
                    for n in l.iter().filter_map(|n| n.as_str()) {
                        c.execute("UPDATE users SET push=?2 WHERE id=?1", params![user_id(c, n)?, v]).map_err(db_err)?;
                    }
                }
                None => {
                    c.execute("UPDATE users SET push=?1", [&v]).map_err(db_err)?;
                }
            }
            Ok(json!({"ok": true}))
        }
        "/v1/admin/user" => {
            let id = user_id(c, s(b, "name"))?;
            let (name, created, seen, prof, adm, ban, code): (String, i64, i64, String, i64, i64, Option<String>) = c
                .query_row("SELECT name,created,last_seen,profile,admin,banned,code FROM users WHERE id=?1", [id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
                })
                .map_err(db_err)?;
            let coll: Value = c
                .query_row("SELECT data FROM collections WHERE user=?1", [id], |r| r.get::<_, String>(0))
                .optional()
                .map_err(db_err)?
                .and_then(|d| serde_json::from_str(&d).ok())
                .unwrap_or(json!({}));
            let mut st = c
                .prepare("SELECT u.name, f.status FROM friends f JOIN users u ON u.id = CASE WHEN f.a=?1 THEN f.b ELSE f.a END WHERE f.a=?1 OR f.b=?1 ORDER BY u.name")
                .map_err(db_err)?;
            let friends: Vec<Value> =
                st.query_map([id], |r| Ok(json!({"name": r.get::<_, String>(0)?, "status": r.get::<_, String>(1)?}))).map_err(db_err)?.filter_map(|x| x.ok()).collect();
            let msgs: i64 = c.query_row("SELECT COUNT(*) FROM messages WHERE sender=?1", [id], |r| r.get(0)).map_err(db_err)?;
            let restrict: String = c.query_row("SELECT restrict FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
            let lv: i64 = c.query_row("SELECT drive FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
            let groups: i64 = c.query_row("SELECT COUNT(*) FROM gmembers WHERE user=?1 AND status='member'", [id], |r| r.get(0)).map_err(db_err)?;
            Ok(json!({"drive": lv, "restrict": restrict.split(',').filter(|x| !x.is_empty()).collect::<Vec<_>>(), "groups": groups, "name": name, "created": created, "last_seen": seen, "admin": adm == 1, "boss": is_boss(c, id)?, "banned": ban == 1, "code": if boss { code } else { None },
                      "profile": serde_json::from_str::<Value>(&prof).unwrap_or(json!({})), "collection": coll, "friends": friends, "messages": msgs}))
        }
        "/v1/admin/ban" => {
            let id = user_id(c, s(b, "name"))?;
            if id == me {
                return bad(400, "tu ne peux pas te suspendre toi-même");
            }
            may_touch(c, me, id)?;
            let ban = b.get("ban").and_then(|v| v.as_bool()).unwrap_or(true);
            // un admin suspendu perd son role
            c.execute("UPDATE users SET banned=?2, admin=CASE WHEN ?2=1 THEN 0 ELSE admin END WHERE id=?1", params![id, ban as i64]).map_err(db_err)?;
            if ban {
                c.execute("DELETE FROM sessions WHERE user=?1", [id]).map_err(db_err)?;
            }
            Ok(json!({"ok": true}))
        }
        "/v1/admin/settings" => {
            for k in ["maintenance", "transfers_enabled", "chat_on", "groups_on", "friendreq_on", "drive_on", "drive_auto", "signup_on"] {
                if let Some(v) = b.get(k).and_then(|v| v.as_bool()) {
                    set_setting(c, k, v as i64)?;
                }
            }
            // la regle demarre maintenant : un jour de delai avant la premiere suppression
            if b.get("drive_idle_days").and_then(|v| v.as_i64()).map_or(false, |d| d != setting(c, "drive_idle_days", 0)) {
                set_setting(c, "drive_idle_at", now())?;
            }
            for (k, lo, hi) in [("net_mbit", 0, 10000), ("user_day_gb", 0, 10000), ("all_day_gb", 0, 100000), ("drive_idle_days", 0, 3650), ("drive_gb", 1, 4000), ("drive_user_gb", 1, 4000), ("quota_gb", 1, 500), ("min_free_gb", 1, 500), ("msg_per_min", 1, 600), ("transfer_cooldown_min", 0, 1440), ("friendreq_per_hour", 1, 500), ("tx_slots", 1, 20)] {
                if let Some(v) = b.get(k).and_then(|v| v.as_i64()) {
                    set_setting(c, k, v.clamp(lo, hi))?;
                }
            }
            if let Some(m) = b.get("maintenance_msg").and_then(|v| v.as_str()) {
                c.execute("INSERT INTO settings(key,value) VALUES('maintenance_msg',?1) ON CONFLICT(key) DO UPDATE SET value=?1", [clean_text(m, 300)]).map_err(db_err)?;
            }
            if let Some(v) = b.get("min_app").and_then(|v| v.as_str()) {
                let v: String = v.trim().chars().filter(|c| c.is_ascii_digit() || *c == '.').take(20).collect();
                if version_ok(&v) {
                    c.execute("INSERT INTO settings(key,value) VALUES('min_app',?1) ON CONFLICT(key) DO UPDATE SET value=?1", [&v]).map_err(db_err)?;
                }
            }
            // type d'arret affiche aux joueurs : « maintenance » ou « momentanement indisponible »
            if let Some(k) = b.get("maint_kind").and_then(|v| v.as_str()) {
                let k = if k == "down" { "down" } else { "maintenance" };
                c.execute("INSERT INTO settings(key,value) VALUES('maint_kind',?1) ON CONFLICT(key) DO UPDATE SET value=?1", [k]).map_err(db_err)?;
            }
            // annonce a tous les joueurs (bandeau), avec duree d'affichage en heures (0 = jusqu'a retrait)
            if let Some(m) = b.get("announce").and_then(|v| v.as_str()) {
                let m = clean_text(m, 300);
                c.execute("INSERT INTO settings(key,value) VALUES('announce',?1) ON CONFLICT(key) DO UPDATE SET value=?1", [&m]).map_err(db_err)?;
                let h = b.get("announce_hours").and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 24 * 30);
                set_setting(c, "announce_until", if m.is_empty() || h == 0 { 0 } else { now() + h * 3600 })?;
                set_setting(c, "announce_at", now())?;
            }
            // maintenance programmee : compte a rebours chez tout le monde, puis bascule automatique
            if let Some(min) = b.get("maint_in_min").and_then(|v| v.as_i64()) {
                set_setting(c, "maint_at", if min <= 0 { 0 } else { now() + min.clamp(1, 7 * 24 * 60) * 60 })?;
            }
            net::reload(c);
            Ok(json!({"settings": admin_settings(c), "net": net::stats(c), "storage": storage(app, c), "drive": drive::space(app, c)}))
        }
        "/v1/admin/rename" => {
            let id = user_id(c, s(b, "name"))?;
            rename_user(c, id, s(b, "new").trim())?;
            Ok(json!({"ok": true}))
        }
        "/v1/admin/role" => {
            let id = user_id(c, s(b, "name"))?;
            if id == me {
                return bad(400, "tu ne peux pas changer ton propre rôle");
            }
            may_touch(c, me, id)?;
            let on = b.get("admin").and_then(|v| v.as_bool()).ok_or((400, "rôle invalide".to_string()))?;
            if on && c.query_row("SELECT banned FROM users WHERE id=?1", [id], |r| r.get::<_, i64>(0)).map_err(db_err)? == 1 {
                return bad(400, "ce compte est suspendu");
            }
            c.execute("UPDATE users SET admin=?2, boss=0, restrict=CASE WHEN ?2=1 THEN '' ELSE restrict END WHERE id=?1", params![id, on as i64]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/admin/restrict" => {
            let id = user_id(c, s(b, "name"))?;
            may_touch(c, me, id)?;
            let list: Vec<&str> = b.get("features").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).filter(|x| FEATURES.iter().any(|f| f.0 == *x)).collect()).unwrap_or_default();
            c.execute("UPDATE users SET restrict=?2 WHERE id=?1", params![id, list.join(",")]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/admin/drive" => drive::admin_list(app, c),
        "/v1/admin/drive/act" => drive::admin_act(app, c, b),
        "/v1/admin/drive/access" => {
            let id = user_id(c, s(b, "name"))?;
            may_touch(c, me, id)?;
            let l = b.get("level").and_then(|v| v.as_i64()).filter(|l| (0..=2).contains(l)).ok_or((400, "accès invalide".to_string()))?;
            c.execute("UPDATE users SET drive=?2 WHERE id=?1", params![id, l]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/admin/transfers" => {
            let mut st = c
                .prepare("SELECT id,sender,recipient,car_id,car_name,size,sha,status,created,expires FROM transfers WHERE status IN ('uploading','ready','refused','accepted') ORDER BY id DESC LIMIT 200")
                .map_err(db_err)?;
            let rows: Vec<TRow> = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            let mut out = vec![];
            for r in rows {
                out.push(transfer_json(c, me, r, app)?);
            }
            let (live, queue) = live_json(app, c);
            Ok(json!({"transfers": out, "live": live, "queue": queue}))
        }
        "/v1/admin/transfer/delete" => {
            let id = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            transfer_row(c, id)?;
            delete_transfer(app, c, id, "deleted");
            Ok(json!({"ok": true}))
        }
        "/v1/admin/reports" => {
            let mut st = c
                .prepare("SELECT r.id,u.name,r.kind,r.text,r.app,r.car,r.size,r.sha,r.seen,r.created FROM reports r JOIN users u ON u.id=r.user WHERE r.status='ready' ORDER BY r.id DESC LIMIT 200")
                .map_err(db_err)?;
            let rows: Vec<Value> = st
                .query_map([], |r| {
                    Ok(json!({"id": r.get::<_, i64>(0)?, "from": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)?, "app": r.get::<_, String>(4)?,
                              "car": r.get::<_, String>(5)?, "size": r.get::<_, i64>(6)?, "sha": r.get::<_, String>(7)?, "seen": r.get::<_, i64>(8)? == 1, "created": r.get::<_, i64>(9)?}))
                })
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            if b.get("seen").and_then(|v| v.as_bool()) == Some(true) {
                c.execute("UPDATE reports SET seen=1 WHERE status='ready' AND seen=0", []).map_err(db_err)?;
            }
            Ok(json!({"reports": rows, "used": reports_used(c), "quota": REPORTS_QUOTA}))
        }
        "/v1/admin/report/delete" => {
            let id = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
            report_row(c, id)?;
            delete_report(app, c, id);
            Ok(json!({"ok": true}))
        }
        _ => bad(404, "route inconnue"),
    }
}

// --------------------------------------------------------------------------- //
//  Rapports de bug : envoyes par un joueur connecte, lus par l'admin seulement
// --------------------------------------------------------------------------- //
const REPORT_MAX: i64 = 110_000_000;
const REPORTS_QUOTA: i64 = 2 * 1024 * 1024 * 1024;
const REPORTS_DAY: i64 = 10;

fn rdir(app: &App) -> PathBuf {
    app.dir.join("reports")
}
fn rfile(app: &App, id: i64) -> PathBuf {
    rdir(app).join(format!("{id}.zip"))
}
/// Place prise ou reservee (un envoi en cours compte pour sa taille finale)
fn reports_used(c: &Connection) -> i64 {
    c.query_row("SELECT COALESCE(SUM(size),0) FROM reports WHERE status IN ('uploading','ready')", [], |r| r.get(0)).unwrap_or(0)
}
/// (joueur, taille, empreinte, etat)
fn report_row(c: &Connection, id: i64) -> R<(i64, i64, String, String)> {
    c.query_row("SELECT user,size,sha,status FROM reports WHERE id=?1 AND status IN ('uploading','ready')", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()
        .map_err(db_err)?
        .ok_or((404, "rapport introuvable".into()))
}
/// La ligne vide reste 7 jours : elle compte dans la limite par jour.
fn delete_report(app: &App, c: &Connection, id: i64) {
    let _ = std::fs::remove_file(rfile(app, id));
    let _ = c.execute("UPDATE reports SET status='deleted', text='', car='', size=0, sha='' WHERE id=?1", [id]);
}
fn report_start(app: &App, c: &Connection, me: i64, b: &Value) -> R<Value> {
    let size = b.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
    let sha = s(b, "sha").to_lowercase();
    let text: String = s(b, "text").chars().filter(|x| *x == '\n' || !x.is_control()).take(20_000).collect::<String>().trim().to_string();
    if size <= 0 || !valid_sha(&sha) || text.is_empty() {
        return bad(400, "rapport invalide");
    }
    if size > REPORT_MAX {
        return bad(413, "rapport trop lourd (100 Mo maximum)");
    }
    // meme fichier deja envoye, ou envoi coupe : on reprend sans creer de doublon
    let same: Option<(i64, String)> = c
        .query_row("SELECT id,status FROM reports WHERE user=?1 AND sha=?2 AND size=?3 AND status IN ('uploading','ready') ORDER BY id DESC LIMIT 1", params![me, sha, size], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(db_err)?;
    if let Some((id, st)) = same {
        if let Ok(m) = std::fs::metadata(rfile(app, id)) {
            return Ok(json!({"id": id, "offset": m.len(), "ready": st == "ready"}));
        }
        delete_report(app, c, id);
    }
    // un seul envoi a la fois par joueur
    let old: Vec<i64> = c.prepare("SELECT id FROM reports WHERE user=?1 AND status='uploading'").and_then(|mut st| st.query_map([me], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect())).map_err(db_err)?;
    for id in old {
        delete_report(app, c, id);
    }
    let day: i64 = c.query_row("SELECT COUNT(*) FROM reports WHERE user=?1 AND created>?2", params![me, now() - 86400], |r| r.get(0)).map_err(db_err)?;
    if day >= REPORTS_DAY && !is_admin(c, me)? {
        return bad(429, "10 rapports par jour maximum : réessaie demain");
    }
    let free = disk(&app.dir).0;
    if reports_used(c) + size > REPORTS_QUOTA || free - size < setting(c, "min_free_gb", MIN_FREE) * 1_073_741_824 {
        return bad(507, "plus de place sur le serveur pour les rapports");
    }
    let short = |k: &str, n: usize| clean_text(s(b, k), n);
    let kind = if ["Bug", "Avis", "Idée"].contains(&s(b, "kind")) { s(b, "kind") } else { "Bug" };
    c.execute("INSERT INTO reports(user,kind,text,app,car,size,sha,status,created) VALUES(?1,?2,?3,?4,?5,?6,?7,'uploading',?8)", params![me, kind, text, short("app", 20), short("car", 160), size, sha, now()]).map_err(db_err)?;
    let id = c.last_insert_rowid();
    std::fs::create_dir_all(rdir(app)).and_then(|_| std::fs::write(rfile(app, id), b"")).map_err(|_| (500, "erreur interne du serveur".to_string()))?;
    Ok(json!({"id": id, "offset": 0, "ready": false}))
}
fn report_finish(app: &App, token: Option<&str>, b: &Value) -> R<Value> {
    let id = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let (_, size, sha, status) = {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let me = auth(&c, token)?.0;
        let r = report_row(&c, id)?;
        if r.0 != me {
            return bad(404, "rapport introuvable");
        }
        r
    };
    if status == "ready" {
        return Ok(json!({"ok": true}));
    }
    // empreinte calculee sans bloquer la base
    let err = |_| (500, "erreur interne du serveur".to_string());
    let mut f = std::fs::File::open(rfile(app, id)).map_err(err)?;
    if f.metadata().map_err(err)?.len() as i64 != size {
        return bad(409, "fichier incomplet");
    }
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).map_err(err)?;
    let admins: Vec<i64> = {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        if hex::encode(h.finalize()) != sha {
            delete_report(app, &c, id);
            return bad(422, "fichier abîmé pendant l'envoi : recommence");
        }
        c.execute("UPDATE reports SET status='ready' WHERE id=?1 AND status='uploading'", [id]).map_err(db_err)?;
        let l = c.prepare("SELECT id FROM users WHERE admin=1").and_then(|mut st| st.query_map([], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect()));
        l.map_err(db_err)?
    };
    bump(app, &admins);
    Ok(json!({"ok": true}))
}
/// Morceaux d'un rapport (son auteur) et telechargement (admin).
fn report_binary(app: &App, mut req: Request, ip: &str, path: &str, token: Option<&str>) {
    let url = req.url().to_string();
    let (id, offset) = (query(&url, "id").unwrap_or(0), query(&url, "offset").unwrap_or(-1));
    let fail = |req: Request, code: u16, m: &str| {
        let _ = req.respond(json_resp(code, json!({"error": m})));
    };
    if !app.lim.lock().unwrap_or_else(|p| p.into_inner()).allow(&format!("bin:{ip}"), 600, Duration::from_secs(60)) {
        return fail(req, 429, "trop de requêtes, attends un peu");
    }
    let got = {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        auth(&c, token).and_then(|(me, _)| Ok((me, is_admin(&c, me)?, report_row(&c, id))))
    };
    let (me, admin, row) = match got {
        Ok(x) => x,
        Err((code, m)) => return fail(req, code, &m),
    };
    let down = path == "/v1/admin/report/download";
    // un joueur n'apprend rien sur les rapports des autres, pas meme s'ils existent
    if down && !admin {
        return fail(req, 403, "réservé à l'admin");
    }
    let Ok((owner, size, _, status)) = row else { return fail(req, 404, "rapport introuvable") };
    let f = rfile(app, id);
    if down {
        if *req.method() != Method::Get || status != "ready" {
            return fail(req, 404, "rapport introuvable");
        }
        let Ok(fh) = std::fs::File::open(&f) else { return fail(req, 404, "fichier introuvable") };
        let mut resp = Response::new(tiny_http::StatusCode(200), vec![Header::from_bytes("Content-Type", "application/zip").unwrap(), Header::from_bytes("Cache-Control", "no-store").unwrap()], fh, Some(size as usize), None);
        resp.add_header(Header::from_bytes("X-Content-Type-Options", "nosniff").unwrap());
        let _ = req.respond(resp);
        return;
    }
    if *req.method() != Method::Post || owner != me || status != "uploading" {
        return fail(req, 404, "rapport introuvable");
    }
    let mut buf = Vec::new();
    let n = req.as_reader().take(CHUNK_MAX as u64 + 1).read_to_end(&mut buf).unwrap_or(usize::MAX);
    // la position est relue sous verrou : deux morceaux en meme temps ne se melangent pas
    let res = {
        let _c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let have = std::fs::metadata(&f).map(|m| m.len() as i64).unwrap_or(-1);
        if have < 0 {
            Err((404, "rapport introuvable".to_string()))
        } else if offset != have {
            Err((409, format!("position attendue : {have}")))
        } else if n > CHUNK_MAX || have + n as i64 > size {
            Err((413, "morceau trop gros".into()))
        } else {
            use std::io::Write;
            std::fs::OpenOptions::new().append(true).open(&f).and_then(|mut fh| fh.write_all(&buf)).map(|_| have + n as i64).map_err(|_| (500, "écriture impossible sur le serveur".into()))
        }
    };
    match res {
        Ok(o) => { let _ = req.respond(json_resp(200, json!({"offset": o}))); }
        Err((code, m)) => fail(req, code, &m),
    }
}
/// Envois de rapport abandonnes (1 h), lignes supprimees et fichiers sans ligne. Un rapport recu reste jusqu'a ce que l'admin le supprime.
fn cleanup_reports(app: &App) {
    let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
    let t = now();
    let ids: Vec<i64> = c.prepare("SELECT id FROM reports WHERE status='uploading' AND created < ?1").and_then(|mut st| st.query_map([t - 3600], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect())).unwrap_or_default();
    for id in ids {
        delete_report(app, &c, id);
    }
    let _ = c.execute("DELETE FROM reports WHERE status='deleted' AND created < ?1", [t - 7 * 86400]);
    // en cas d'erreur de lecture de la base, on ne supprime rien
    let Ok(live) = c.prepare("SELECT id FROM reports WHERE status IN ('uploading','ready')").and_then(|mut st| st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<Vec<i64>>>()) else { return };
    for e in std::fs::read_dir(rdir(app)).into_iter().flatten().flatten() {
        let id: i64 = e.path().file_stem().and_then(|x| x.to_str()).and_then(|x| x.parse().ok()).unwrap_or(-1);
        if !live.contains(&id) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Nettoyage des envois : refuses (1 h), sans reponse (24 h), televersements abandonnes (6 h).
fn cleanup_transfers(app: &App) {
    let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
    let t = now();
    let ids: Vec<(i64, String)> = c
        .prepare("SELECT id, status FROM transfers WHERE status IN ('uploading','ready','refused','accepted') AND expires < ?1")
        .and_then(|mut st| st.query_map([t], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.filter_map(|x| x.ok()).collect()))
        .unwrap_or_default();
    for (id, _) in ids {
        delete_transfer(app, &c, id, "expired");
    }
    // fichiers orphelins
    if let Ok(rd) = std::fs::read_dir(tdir(app)) {
        for e in rd.flatten() {
            let id: i64 = e.path().file_stem().and_then(|x| x.to_str()).and_then(|x| x.parse().ok()).unwrap_or(-1);
            let live: bool = c
                .query_row("SELECT COUNT(*) FROM transfers WHERE id=?1 AND status IN ('uploading','ready','refused','accepted')", [id], |r| r.get::<_, i64>(0))
                .map(|n| n > 0)
                .unwrap_or(false);
            if !live {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let _ = c.execute("DELETE FROM transfers WHERE status NOT IN ('uploading','ready','refused','accepted') AND updated < ?1", [t - 7 * 86400]);
}

// --------------------------------------------------------------------------- //
//  HTTP
// --------------------------------------------------------------------------- //
fn header(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}


fn query(url: &str, k: &str) -> Option<i64> {
    url.split_once('?')?.1.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).and_then(|(_, v)| v.parse().ok()))
}
fn json_resp(code: u16, v: Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let mut r = Response::from_string(v.to_string()).with_status_code(code);
    r.add_header(Header::from_bytes("Content-Type", "application/json; charset=utf-8").unwrap());
    r.add_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
    r
}
/// Televersement par morceaux (reprise possible) et telechargement a partir d'une position.
fn binary(app: &App, mut req: Request, ip: &str, path: &str, token: Option<&str>) {
    let url = req.url().to_string();
    let (id, offset) = (query(&url, "id").unwrap_or(0), query(&url, "offset").unwrap_or(-1));
    let fail = |req: Request, code: u16, m: &str| {
        let _ = req.respond(json_resp(code, json!({"error": m})));
    };
    if !app.lim.lock().unwrap_or_else(|p| p.into_inner()).allow(&format!("bin:{ip}"), 600, Duration::from_secs(60)) {
        return fail(req, 429, "trop de requêtes, attends un peu");
    }
    let row = {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let me = match auth(&c, token) {
            Ok((me, _)) => me,
            Err((code, m)) => return fail(req, code, &m),
        };
        match transfer_row(&c, id) {
            Ok(r) => match net::check(&c, me) {
                Ok(()) => (me, r, setting(&c, "tx_slots", TX_SLOTS).clamp(1, 20) as usize),
                Err((code, m)) => {
                    drop(c);
                    let _ = req.respond(json_resp(code, json!({"error": m, "limit": true})));
                    return;
                }
            },
            Err((code, m)) => return fail(req, code, &m),
        }
    };
    let (me, r, max) = row;
    let f = tfile(app, id);
    // file d'attente : pas plus de `max` envois/telechargements a la fois sur le serveur
    let ok_state = (path == "/v1/transfer/chunk" && r.1 == me && r.7 == "uploading") || (path == "/v1/transfer/download" && r.2 == me && r.7 == "accepted");
    if ok_state {
        if let Err(pos) = app.slots.lock().unwrap_or_else(|p| p.into_inner()).take(id, me, max) {
            let _ = req.respond(json_resp(429, json!({"error": format!("file d'attente : {pos}e"), "queued": true, "pos": pos})));
            return;
        }
    }
    struct Busy<'a>(&'a App, i64, bool);
    impl Drop for Busy<'_> {
        fn drop(&mut self) {
            if self.2 {
                self.0.slots.lock().unwrap_or_else(|p| p.into_inner()).done_req(self.1);
            }
        }
    }
    let _busy = Busy(app, id, ok_state);
    let have = std::fs::metadata(&f).map(|m| m.len() as i64).unwrap_or(-1);
    if path == "/v1/transfer/chunk" {
        if *req.method() != Method::Post || r.1 != me || r.7 != "uploading" || have < 0 {
            return fail(req, 404, "envoi introuvable");
        }
        if offset != have {
            return fail(req, 409, &format!("position attendue : {have}"));
        }
        net::live_set(id, me, true, have, r.5);
        let mut buf = Vec::new();
        let n = req.as_reader().take(CHUNK_MAX as u64 + 1).read_to_end(&mut buf).unwrap_or(usize::MAX);
        if n > CHUNK_MAX || have + n as i64 > r.5 {
            return fail(req, 413, "morceau trop gros");
        }
        use std::io::Write;
        let ok = std::fs::OpenOptions::new().append(true).open(&f).and_then(|mut fh| fh.write_all(&buf)).is_ok();
        if !ok {
            return fail(req, 500, "écriture impossible sur le serveur");
        }
        {
            let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
            let _ = c.execute("UPDATE transfers SET updated=?2 WHERE id=?1", params![id, now()]);
            net::add(&c, me, 0, n as i64);
        }
        net::live_add(id, n as i64);
        if have + n as i64 >= r.5 {
            net::live_end(id);
        }
        let _ = req.respond(json_resp(200, json!({"offset": have + n as i64})));
        // le destinataire suit la progression (tous les 5 %)
        if r.5 > 0 && (have * 20 / r.5) != ((have + n as i64) * 20 / r.5) {
            bump(app, &[r.2]);
        }
    } else {
        if *req.method() != Method::Get || r.2 != me || r.7 != "accepted" || have != r.5 {
            return fail(req, 404, "envoi introuvable ou pas encore accepté");
        }
        let off = offset.max(0).min(have);
        let Ok(mut fh) = std::fs::File::open(&f) else { return fail(req, 404, "fichier introuvable") };
        use std::io::{Seek, SeekFrom};
        if fh.seek(SeekFrom::Start(off as u64)).is_err() {
            return fail(req, 500, "lecture impossible");
        }
        let len = (have - off) as usize;
        net::live_set(id, me, false, off, have);
        let mut resp = Response::new(tiny_http::StatusCode(200), vec![Header::from_bytes("Content-Type", "application/zip").unwrap(), Header::from_bytes("Cache-Control", "no-store").unwrap()], net::Metered { f: std::io::Read::take(fh, len as u64), app, user: me, n: 0, live: id }, Some(len), None);
        resp.add_header(Header::from_bytes("X-Content-Type-Options", "nosniff").unwrap());
        if req.respond(resp).is_ok() {
            app.slots.lock().unwrap_or_else(|p| p.into_inner()).sent(id);
        }
    }
}

/// Version minimum de l'app par defaut (l'admin peut la changer).
const MIN_APP: &str = "2.10.0";
fn ver_lt(a: &str, b: &str) -> bool {
    let p = |s: &str| s.split('.').map(|x| x.trim().parse::<u64>().unwrap_or(0)).chain(std::iter::repeat(0)).take(3).collect::<Vec<_>>();
    p(a) < p(b)
}

fn handle(app: &App, mut req: Request) {
    let peer = req.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    // derriere Funnel ou Cloudflare, l'IP du client est la derniere ajoutee dans X-Forwarded-For
    // (la premiere peut etre inventee par le client)
    let ip = if peer == "127.0.0.1" || peer == "::1" {
        header(&req, "X-Forwarded-For").and_then(|v| v.rsplit(',').next().map(|x| x.trim().to_string())).filter(|x| !x.is_empty()).unwrap_or(peer)
    } else {
        peer
    };
    let path = req.url().split('?').next().unwrap_or("").to_string();
    let method = req.method().clone();
    let Some(_hold) = net::hold_ip(&ip) else {
        let _ = req.respond(json_resp(429, json!({"error": "trop de connexions en même temps, attends un peu"})));
        return;
    };
    let token = header(&req, "Authorization").and_then(|v| v.strip_prefix("Bearer ").map(|t| t.trim().to_string()));
    // version minimum de l'app pour les fonctions en ligne (reglable par l'admin)
    if path != "/v1/health" {
        if let Some(v) = header(&req, "User-Agent").and_then(|ua| ua.strip_prefix("ACCarTuner/").map(|x| x.trim().to_string())) {
            if matches!(path.as_str(), "/v1/me" | "/v1/sync") && version_ok(&v) {
                let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
                if let Ok((id, _)) = auth(&c, token.as_deref()) {
                    let _ = c.execute("UPDATE users SET appv=?2 WHERE id=?1 AND appv<>?2", params![id, v]);
                }
            }
            // l'admin garde l'acces : il ne peut pas s'enfermer dehors avec une version minimum trop haute
            let (min, admin) = {
                let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
                let min = setting_str(&c, "min_app", MIN_APP);
                let admin = ver_lt(&v, &min) && auth(&c, token.as_deref()).and_then(|(id, _)| is_admin(&c, id)).unwrap_or(false);
                (min, admin)
            };
            if !admin && ver_lt(&v, &min) {
                let _ = req.respond(json_resp(426, json!({"error": format!("Mets à jour AC Car Tuner (version {min} ou plus) pour utiliser les amis."), "update_required": true, "min": min})));
                return;
            }
        }
    }
    if path == "/v1/transfer/chunk" || path == "/v1/transfer/download" {
        return binary(app, req, &ip, &path, token.as_deref());
    }
    if path == "/v1/drive/chunk" || path == "/v1/drive/download" {
        return drive::binary(app, req, &ip, &path, token.as_deref());
    }
    if path == "/v1/report/chunk" || path == "/v1/admin/report/download" {
        return report_binary(app, req, &ip, &path, token.as_deref());
    }
    let mut raw = Vec::new();
    let too_big = req.as_reader().take(MAX_BODY as u64 + 1).read_to_end(&mut raw).map(|n| n > MAX_BODY).unwrap_or(true);
    let res: R<Value> = if too_big {
        bad(413, "requête trop grosse")
    } else {
        let b: Value = if raw.is_empty() { json!({}) } else { serde_json::from_slice(&raw).unwrap_or(Value::Null) };
        if !b.is_object() {
            bad(400, "requête invalide")
        } else if path == "/v1/logout" {
            let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(t) = &token {
                let _ = c.execute("DELETE FROM sessions WHERE hash=?1", [hash_token(t)]);
            }
            Ok(json!({"ok": true}))
        } else {
            route(app, &ip, &method, &path, token.as_deref(), &b)
        }
    };
    let (code, body) = match res {
        Ok(v) => (200, v),
        Err((c, m)) if c == 503 => {
            let kind = setting_str(&app.db.lock().unwrap_or_else(|p| p.into_inner()), "maint_kind", "maintenance");
            (c, json!({"error": m, "maintenance": true, "kind": kind}))
        }
        Err((c, m)) => (c, json!({"error": m})),
    };
    let mut resp = Response::from_string(body.to_string()).with_status_code(code);
    for (k, v) in [
        ("Content-Type", "application/json; charset=utf-8"),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Strict-Transport-Security", "max-age=31536000"),
    ] {
        resp.add_header(Header::from_bytes(k, v).unwrap());
    }
    let _ = req.respond(resp);
}

fn maintenance(app: &App) {
    let mut last_day = String::new();
    let mut tick = 0u64;
    loop {
        std::thread::sleep(Duration::from_secs(60));
        cleanup_transfers(app);
        cleanup_reports(app);
        drive::cleanup(app);
        tick += 1;
        if tick % 10 != 0 {
            continue;
        }
        app.lim.lock().unwrap_or_else(|p| p.into_inner()).gc();
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let t = now();
        net::clean(&c);
        let _ = c.execute("DELETE FROM sessions WHERE last < ?1", [t - 90 * 86400]);
        let _ = c.execute("DELETE FROM messages WHERE created < ?1", [t - 180 * 86400]);
        // sauvegarde quotidienne, 7 jours gardes
        let day = format!("{}", t / 86400);
        if day != last_day {
            last_day = day.clone();
            let dir = app.dir.join("backups");
            let _ = std::fs::create_dir_all(&dir);
            let f = dir.join(format!("act-{day}.db"));
            if !f.exists() {
                let _ = c.execute("VACUUM INTO ?1", [f.to_string_lossy().to_string()]);
            }
            if let Ok(rd) = std::fs::read_dir(&dir) {
                let mut v: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "db")).collect();
                v.sort();
                while v.len() > 7 {
                    let _ = std::fs::remove_file(v.remove(0));
                }
            }
        }
    }
}

fn main() {
    let mut dir = PathBuf::from("/opt/act-server");
    let mut port: u16 = 8787;
    let mut admin_name: Option<String> = None;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" if i + 1 < args.len() => {
                dir = PathBuf::from(&args[i + 1]);
                i += 1;
            }
            "--port" if i + 1 < args.len() => {
                port = args[i + 1].parse().unwrap_or(8787);
                i += 1;
            }
            "--version" => {
                println!("act-server {VERSION}");
                return;
            }
            "--create-admin" if i + 1 < args.len() => {
                admin_name = Some(args[i + 1].clone());
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    let _ = std::fs::create_dir_all(&dir);
    let db = open_db(&dir.join("act.db")).expect("base de donnees");
    if let Some(name) = admin_name {
        // mot de passe aleatoire de 32 caracteres, affiche une seule fois ici
        const AL: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!#%+=?@";
        let mut b = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut b);
        let pw: String = b.iter().map(|x| AL[(*x as usize) % AL.len()] as char).collect();
        if !valid_name(&name) {
            eprintln!("pseudo invalide : 3 a 20 caracteres (lettres, chiffres, _ - .)");
            std::process::exit(1);
        }
        let ph = argon(&pw).expect("argon2");
        let t = now();
        let id = match user_id(&db, &name) {
            Ok(id) => {
                db.execute("UPDATE users SET pass=?2, admin=1, boss=1, banned=0 WHERE id=?1", params![id, ph]).expect("base");
                db.execute("DELETE FROM sessions WHERE user=?1", [id]).expect("base");
                id
            }
            Err(_) => {
                db.execute("INSERT INTO users(name,pass,created,last_seen,admin,boss) VALUES(?1,?2,?3,?3,1,1)", params![name, ph, t]).expect("base");
                user_id(&db, &name).expect("base")
            }
        };
        let rc = new_recovery(&db, id).expect("base");
        println!("Compte admin : {name}");
        println!("Mot de passe : {pw}");
        println!("Code de recuperation : {rc}");
        println!("Note-les maintenant : ils ne seront plus affiches.");
        return;
    }
    let app = Arc::new(App { db: Mutex::new(db), lim: Mutex::new(Limiter { hits: HashMap::new() }), dir, ev: Mutex::new(HashMap::new()), cv: std::sync::Condvar::new(), sid: hex::encode(rand::random::<[u8; 8]>()), slots: Mutex::new(Slots::default()) });
    let server = Arc::new(Server::http(("127.0.0.1", port)).expect("port deja utilise"));
    println!("act-server {VERSION} : http://127.0.0.1:{port}");
    {
        let a = app.clone();
        std::thread::spawn(move || maintenance(&a));
    }
    {
        // bascule de la maintenance programmee a l'heure dite (verifie toutes les 2 s)
        let a = app.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            let users: Vec<i64> = {
                let c = a.db.lock().unwrap_or_else(|p| p.into_inner());
                let at = setting(&c, "maint_at", 0);
                if at == 0 || now() < at {
                    continue;
                }
                let _ = set_setting(&c, "maintenance", 1);
                let _ = set_setting(&c, "maint_at", 0);
                c.prepare("SELECT id FROM users").and_then(|mut st| st.query_map([], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect())).unwrap_or_default()
            };
            bump(&a, &users);
        });
    }
    let mut workers = vec![];
    // assez de threads pour les attentes longues (/v1/wait) de tous les joueurs connectes
    for _ in 0..160 {
        let (s, a) = (server.clone(), app.clone());
        workers.push(std::thread::spawn(move || loop {
            if let Ok(req) = s.recv() {
                // une erreur imprevue sur une requete ne doit pas tuer le thread
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(&a, req)));
            }
        }));
    }
    for w in workers {
        let _ = w.join();
    }
}

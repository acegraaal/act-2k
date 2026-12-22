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

struct App {
    db: Mutex<Connection>,
    lim: Mutex<Limiter>,
    dir: PathBuf,
}

// --------------------------------------------------------------------------- //
//  Base
// --------------------------------------------------------------------------- //
fn open_db(path: &PathBuf) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;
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
    let mut out = json!({"show": {"bio": show("bio"), "fav": show("fav"), "stats": show("stats")}});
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
    t.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect::<String>().trim().to_string()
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
    let row: Option<(i64, String)> = c
        .query_row("SELECT u.id, u.name FROM sessions s JOIN users u ON u.id=s.user WHERE s.hash=?1", [&h], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(db_err)?;
    let Some(u) = row else { return bad(401, "session expirée : reconnecte-toi") };
    let t = now();
    c.execute("UPDATE sessions SET last=?2 WHERE hash=?1", params![h, t]).map_err(db_err)?;
    c.execute("UPDATE users SET last_seen=?2 WHERE id=?1", params![u.0, t]).map_err(db_err)?;
    Ok(u)
}

fn me_json(c: &Connection, id: i64) -> R<Value> {
    let code = friend_code(c, id)?;
    let (name, pc, pt, pp, prof, srch): (String, i64, i64, i64, String, i64) = c
        .query_row("SELECT name,p_cars,p_tracks,p_presets,profile,searchable FROM users WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        .map_err(db_err)?;
    let has_recov: bool = c.query_row("SELECT recov IS NOT NULL FROM users WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
    Ok(json!({"name": name, "code": code, "searchable": srch == 1, "recovery": has_recov,
              "profile": serde_json::from_str::<Value>(&prof).unwrap_or(json!({})),
              "privacy": {"cars": pc == 1, "tracks": pt == 1, "presets": pp == 1}}))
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
        return Ok(json!({"ok": true, "version": VERSION}));
    }
    {
        let mut l = app.lim.lock().unwrap();
        if !l.allow(&format!("ip:{ip}"), 240, Duration::from_secs(60)) {
            return bad(429, "trop de requêtes, attends un peu");
        }
    }
    let c = app.db.lock().unwrap();
    match (method, path) {
        (Method::Post, "/v1/register") => {
            if !app.lim.lock().unwrap().allow(&format!("reg:{ip}"), 5, Duration::from_secs(3600)) {
                return bad(429, "trop de comptes créés depuis cette connexion, réessaie plus tard");
            }
            let (name, pw) = (s(b, "name").trim(), s(b, "password"));
            if !valid_name(name) {
                return bad(400, "pseudo : 3 à 20 caractères (lettres, chiffres, _ - .)");
            }
            if !(8..=128).contains(&pw.chars().count()) {
                return bad(400, "mot de passe : 8 caractères minimum");
            }
            if user_id(&c, name).is_ok() {
                return bad(409, "ce pseudo est déjà pris");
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
                let mut l = app.lim.lock().unwrap();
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
                let mut l = app.lim.lock().unwrap();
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
            login_ok(&c, row.unwrap().0)
        }
        _ => {
            let (me, _name) = auth(&c, token)?;
            authed(&c, me, method, path, b)
        }
    }
}

fn authed(c: &Connection, me: i64, method: &Method, path: &str, b: &Value) -> R<Value> {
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
            if other != me && !are_friends(c, me, other)? {
                return bad(403, "ce joueur n'est pas dans tes amis");
            }
            let prof: String = c.query_row("SELECT profile FROM users WHERE id=?1", [other], |r| r.get(0)).map_err(db_err)?;
            Ok(json!({"name": user_name(c, other)?, "profile": public_profile(&serde_json::from_str::<Value>(&prof).unwrap_or(json!({})))}))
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
                    list.push(json!({"id": id, "name": clean_text(s(it, "name"), 120), "fp": clean_text(s(it, "fp"), 64)}));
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
        (Method::Get, "/v1/friends") => {
            let mut st = c
                .prepare(
                    "SELECT u.name, f.status, f.by_user, u.last_seen, (SELECT COUNT(*) FROM messages m WHERE m.sender=u.id AND m.recipient=?1 AND m.seen=0)
                     FROM friends f JOIN users u ON u.id = CASE WHEN f.a=?1 THEN f.b ELSE f.a END
                     WHERE (f.a=?1 OR f.b=?1) ORDER BY u.name COLLATE NOCASE",
                )
                .map_err(db_err)?;
            let rows = st
                .query_map([me], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)))
                .map_err(db_err)?;
            let mut out = vec![];
            for r in rows {
                let (name, status, by, seen, unread) = r.map_err(db_err)?;
                let state = match status.as_str() {
                    "accepted" => "friend",
                    "pending" if by == me => "sent",
                    "pending" => "received",
                    "blocked" if by == me => "blocked",
                    _ => continue, // bloque par l'autre : invisible
                };
                let fid = user_id(c, &name)?;
                let mut ov = json!({});
                let mut q = c.prepare("SELECT cat, allow FROM overrides WHERE owner=?1 AND friend=?2").map_err(db_err)?;
                for x in q.query_map(params![me, fid], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).map_err(db_err)? {
                    let (cat, a) = x.map_err(db_err)?;
                    ov[cat] = json!(a == 1);
                }
                let online = state == "friend" && now() - seen < 120;
                out.push(json!({"name": name, "state": state, "online": online, "last_seen": if state == "friend" { seen } else { 0 }, "unread": unread, "overrides": ov}));
            }
            Ok(json!({"friends": out}))
        }
        (Method::Post, "/v1/friends/request") => {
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
                "preset" => {
                    let p = b.get("preset").cloned().unwrap_or(Value::Null);
                    let txt = p.to_string();
                    if !p.is_object() || txt.len() > 300_000 {
                        return bad(400, "preset invalide ou trop gros");
                    }
                    txt
                }
                _ => return bad(400, "type de message inconnu"),
            };
            let sent_last_min: i64 = c
                .query_row("SELECT COUNT(*) FROM messages WHERE sender=?1 AND created>?2", params![me, now() - 60], |r| r.get(0))
                .map_err(db_err)?;
            if sent_last_min >= 30 {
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
                     WHERE id>?3 AND ((sender=?1 AND recipient=?2) OR (sender=?2 AND recipient=?1))
                     ORDER BY id DESC LIMIT 200",
                )
                .map_err(db_err)?;
            let mut out: Vec<Value> = st
                .query_map(params![me, other, after], |r| {
                    let (id, from, kind, body, t): (i64, i64, String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
                    let content = if kind == "preset" { serde_json::from_str::<Value>(&body).unwrap_or(Value::Null) } else { Value::String(body) };
                    Ok(json!({"id": id, "mine": from == me, "kind": kind, "content": content, "time": t}))
                })
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            out.reverse();
            c.execute("UPDATE messages SET seen=1 WHERE sender=?2 AND recipient=?1 AND seen=0", params![me, other]).map_err(db_err)?;
            Ok(json!({"messages": out}))
        }
        _ => bad(404, "route inconnue"),
    }
}

// --------------------------------------------------------------------------- //
//  HTTP
// --------------------------------------------------------------------------- //
fn header(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name)).map(|h| h.value.as_str().to_string())
}

fn handle(app: &App, mut req: Request) {
    let peer = req.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    // derriere Funnel, l'IP du client arrive dans X-Forwarded-For (le proxy est local)
    let ip = if peer == "127.0.0.1" || peer == "::1" {
        header(&req, "X-Forwarded-For").and_then(|v| v.split(',').next().map(|x| x.trim().to_string())).filter(|x| !x.is_empty()).unwrap_or(peer)
    } else {
        peer
    };
    let path = req.url().split('?').next().unwrap_or("").to_string();
    let method = req.method().clone();
    let token = header(&req, "Authorization").and_then(|v| v.strip_prefix("Bearer ").map(|t| t.trim().to_string()));
    let mut raw = Vec::new();
    let too_big = req.as_reader().take(MAX_BODY as u64 + 1).read_to_end(&mut raw).map(|n| n > MAX_BODY).unwrap_or(true);
    let res: R<Value> = if too_big {
        bad(413, "requête trop grosse")
    } else {
        let b: Value = if raw.is_empty() { json!({}) } else { serde_json::from_slice(&raw).unwrap_or(Value::Null) };
        if !b.is_object() {
            bad(400, "requête invalide")
        } else if path == "/v1/logout" {
            let c = app.db.lock().unwrap();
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
    loop {
        std::thread::sleep(Duration::from_secs(600));
        app.lim.lock().unwrap().gc();
        let c = app.db.lock().unwrap();
        let t = now();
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
            _ => {}
        }
        i += 1;
    }
    let _ = std::fs::create_dir_all(&dir);
    let db = open_db(&dir.join("act.db")).expect("base de donnees");
    let app = Arc::new(App { db: Mutex::new(db), lim: Mutex::new(Limiter { hits: HashMap::new() }), dir });
    let server = Arc::new(Server::http(("127.0.0.1", port)).expect("port deja utilise"));
    println!("act-server {VERSION} : http://127.0.0.1:{port}");
    {
        let a = app.clone();
        std::thread::spawn(move || maintenance(&a));
    }
    let mut workers = vec![];
    for _ in 0..4 {
        let (s, a) = (server.clone(), app.clone());
        workers.push(std::thread::spawn(move || loop {
            if let Ok(req) = s.recv() {
                handle(&a, req);
            }
        }));
    }
    for w in workers {
        let _ = w.join();
    }
}

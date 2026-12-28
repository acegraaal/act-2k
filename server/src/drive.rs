//! Drive de mods d'un groupe : ses membres y rangent leurs voitures et leurs maps.
//! Un fichier par mod, garde jusqu'a ce que quelqu'un le retire. Seuls les membres du groupe y ont acces.
use super::*;

const PIC_MAX: usize = 60_000;
/// Limites de depart, en Go : tout le monde, et par joueur
pub const TOTAL: i64 = 20;
pub const EACH: i64 = 10;
/// Un mod ajoute depuis moins longtemps n'est jamais retire pour faire de la place
const FRESH: i64 = 3 * 86400;
const ITEMS_MAX: i64 = 1000;

pub fn init(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS drive(
            id INTEGER PRIMARY KEY, grp INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
            user INTEGER REFERENCES users(id) ON DELETE SET NULL,
            kind TEXT NOT NULL, item TEXT NOT NULL COLLATE NOCASE, name TEXT NOT NULL, info TEXT NOT NULL, pic TEXT NOT NULL,
            fp TEXT NOT NULL, size INTEGER NOT NULL, sha TEXT NOT NULL, status TEXT NOT NULL,
            created INTEGER NOT NULL, updated INTEGER NOT NULL);
        CREATE INDEX IF NOT EXISTS drive_grp ON drive(grp, status);",
    )?;
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('users') WHERE name='drive'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch("ALTER TABLE users ADD COLUMN drive INTEGER NOT NULL DEFAULT 0;")?;
    }
    // 1.14 : dernier telechargement, nombre, suppression programmee, mod protege
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('drive') WHERE name='keep'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch(
            "ALTER TABLE drive ADD COLUMN used INTEGER NOT NULL DEFAULT 0; ALTER TABLE drive ADD COLUMN dl INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE drive ADD COLUMN del_at INTEGER NOT NULL DEFAULT 0; ALTER TABLE drive ADD COLUMN keep INTEGER NOT NULL DEFAULT 0;
             CREATE TABLE IF NOT EXISTS drive_log(id INTEGER PRIMARY KEY, name TEXT NOT NULL, grp TEXT NOT NULL, size INTEGER NOT NULL, why TEXT NOT NULL, at INTEGER NOT NULL);",
        )?;
        // l'espace libre minimum passe a 12 Go, une seule fois ; une valeur plus haute est gardee
        c.execute("UPDATE settings SET value='12' WHERE key='min_free_gb' AND CAST(value AS INTEGER)<12", [])?;
    }
    // 1.18 : tout membre peut mettre un mod a jour. `user` = celui qui a mis cette version, `author` = celui qui l'a ajoute.
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('drive') WHERE name='author'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch(
            "BEGIN; ALTER TABLE drive ADD COLUMN author INTEGER REFERENCES users(id) ON DELETE SET NULL;
             ALTER TABLE drive ADD COLUMN note TEXT NOT NULL DEFAULT ''; UPDATE drive SET author=(SELECT id FROM users WHERE id=drive.user); COMMIT;",
        )?;
    }
    // 1.19 : empreinte de chaque fichier important, pour reconnaitre une version meme avec des restes d'une ancienne
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('drive') WHERE name='parts'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch("ALTER TABLE drive ADD COLUMN parts TEXT NOT NULL DEFAULT '';")?;
    }
    // 1.21 : voitures conseillees pour un son, par celui qui l'a mis
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('drive') WHERE name='tips'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch("BEGIN; ALTER TABLE drive ADD COLUMN tips TEXT NOT NULL DEFAULT '[]'; ALTER TABLE drive ADD COLUMN tip_by INTEGER REFERENCES users(id) ON DELETE SET NULL; COMMIT;")?;
    }
    // 1.23 : mise a jour partielle : le mod complete `base`, dont les fichiers `gone` disparaissent
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('drive') WHERE name='base'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch("BEGIN; ALTER TABLE drive ADD COLUMN base INTEGER NOT NULL DEFAULT 0; ALTER TABLE drive ADD COLUMN gone TEXT NOT NULL DEFAULT '[]'; COMMIT;")?;
    }
    // 1.20 : ce que le serveur de jeu d'un pote verifie (empreintes seulement), et ce qui bloque chez chacun
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS gchk(grp INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE, user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            srv TEXT NOT NULL, h TEXT NOT NULL, code TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(grp,user,srv));",
    )?;
    // 1.19 : serveurs de jeu partages, gardes meme quand ils sont eteints
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS gservers(grp INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE, user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            body TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(grp,user));
         CREATE TABLE IF NOT EXISTS gready(grp INTEGER NOT NULL REFERENCES groups(id) ON DELETE CASCADE, user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            host INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, srv TEXT NOT NULL, miss INTEGER NOT NULL, diff INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(grp,user,host,srv));",
    )?;
    let have: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('gready') WHERE name='probs'", [], |r| r.get(0))?;
    if have == 0 {
        c.execute_batch("BEGIN; ALTER TABLE gready ADD COLUMN h TEXT NOT NULL DEFAULT ''; ALTER TABLE gready ADD COLUMN probs TEXT NOT NULL DEFAULT '[]'; COMMIT;")?;
    }
    Ok(())
}
const NOTE_MAX: usize = 300;
fn dir(app: &App) -> PathBuf {
    app.dir.join("drive")
}
pub fn file(app: &App, id: i64) -> PathBuf {
    dir(app).join(format!("{id}.zip"))
}
// --------------------------------------------------------------------------- //
//  Serveurs de jeu allumes : l'app de celui qui heberge le redit toutes les 30 s. Rien n'est garde sur le disque.
// --------------------------------------------------------------------------- //
/// sans nouvelles depuis ce temps, le serveur est considere comme coupe
const LIVE_TTL: i64 = 100;
struct Live {
    at: i64,
    since: i64,
    list: Vec<Value>,
}
static LIVE: Mutex<Option<HashMap<(i64, i64), Live>>> = Mutex::new(None);

fn game_id(t: &str) -> String {
    let t = t.trim();
    if t.len() < 120 && !t.starts_with('.') && t.chars().all(|c| c.is_ascii_alphanumeric() || "_-. '()+&".contains(c)) { t.to_string() } else { String::new() }
}
/// Adresse publique IPv4 (le jeu ne connait pas l'IPv6)
fn public_v4(ip: &str) -> Option<String> {
    let a: std::net::Ipv4Addr = ip.parse().ok()?;
    let o = a.octets();
    let cgnat = o[0] == 100 && (64..128).contains(&o[1]);
    (!a.is_private() && !a.is_loopback() && !a.is_link_local() && !a.is_unspecified() && !a.is_multicast() && !cgnat).then(|| a.to_string())
}
/// L'app dit quels serveurs tournent chez elle. Liste vide : plus rien.
pub fn live_set(c: &Connection, me: i64, ip: &str, b: &Value) -> R<(Value, Vec<i64>)> {
    let g = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    need(c, me, 1)?;
    member(c, g, me)?;
    let list = servers(b, "servers", ip, 5);
    // tous ses serveurs, allumes ou non : sans adresse ni joueurs. Une app plus ancienne n'envoie pas « off » : rien ne change.
    let mut renew = false;
    if b.get("off").is_some() {
        let all: Vec<Value> = list.iter().cloned().chain(servers(b, "off", "", 12)).map(|x| json!({"name": x["name"], "track": x["track"], "layout": x["layout"], "cars": x["cars"]})).take(16).collect();
        let body = json!(all).to_string();
        let old: Option<String> = c.query_row("SELECT body FROM gservers WHERE grp=?1 AND user=?2", [g, me], |r| r.get(0)).optional().map_err(db_err)?;
        if all.is_empty() {
            c.execute("DELETE FROM gchk WHERE grp=?1 AND user=?2", [g, me]).map_err(db_err)?;
            renew = c.execute("DELETE FROM gservers WHERE grp=?1 AND user=?2", [g, me]).map_err(db_err)? > 0;
        } else if old.as_deref() != Some(&body) {
            c.execute("INSERT INTO gservers(grp,user,body,at) VALUES(?1,?2,?3,?4) ON CONFLICT(grp,user) DO UPDATE SET body=?3, at=?4", params![g, me, body, now()]).map_err(db_err)?;
            renew = true;
        }
    }
    let mut l = LIVE.lock().unwrap_or_else(|p| p.into_inner());
    let m = l.get_or_insert_with(HashMap::new);
    m.retain(|_, v| now() - v.at < LIVE_TTL);
    let old = m.remove(&(g, me));
    // les joueurs qui entrent et sortent ne previennent personne : seul un vrai changement reveille les apps
    let key = |l: &[Value]| l.iter().map(|x| format!("{}|{}|{}|{}|{}", x["name"], x["track"], x["layout"], x["cars"], x["join"])).collect::<Vec<_>>();
    let changed = renew || key(old.as_ref().map(|o| o.list.as_slice()).unwrap_or(&[])) != key(&list);
    if !list.is_empty() {
        m.insert((g, me), Live { at: now(), since: old.map(|o| o.since).unwrap_or_else(now), list });
    }
    drop(l);
    Ok((json!({"ok": true}), if changed { members(c, g) } else { vec![] }))
}
/// Fiches envoyees par l'app, nettoyees
fn servers(b: &Value, k: &str, ip: &str, max: usize) -> Vec<Value> {
    let mut list = vec![];
    for x in b.get(k).and_then(|v| v.as_array()).into_iter().flatten().take(max) {
        let n = |k: &str| x.get(k).and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 1000);
        let port = x.get("port").and_then(|v| v.as_i64()).unwrap_or(0);
        let host = s(x, "host").trim();
        let host = if host.is_empty() { public_v4(ip).unwrap_or_default() } else if host.len() <= 100 && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c)) { host.to_string() } else { String::new() };
        let mut cars: Vec<String> = x.get("cars").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()).map(game_id).filter(|c| !c.is_empty()).take(100).collect();
        cars.sort();
        cars.dedup();
        let name = clean_text(s(x, "name"), 80).replace('\n', " ");
        let mut o = json!({"name": if name.is_empty() { "Serveur".into() } else { name }, "track": game_id(s(x, "track")), "layout": game_id(s(x, "layout")), "cars": cars, "clients": n("clients"), "max": n("max"), "pass": x["pass"].as_bool() == Some(true)});
        if !host.is_empty() && (1..=65535).contains(&port) {
            o["join"] = json!({"host": host, "port": port});
        }
        list.push(o);
    }
    list
}
/// Ce qui bloque chez un joueur : des voitures et des raisons connues, rien d'autre
fn probs(b: &Value) -> String {
    let one = |x: &Value| {
        let (kind, why) = (s(x, "kind"), s(x, "why"));
        (matches!(kind, "car" | "collider" | "track" | "system") && matches!(why, "" | "folder" | "open" | "packed" | "file" | "tuned_me" | "tune" | "mod")).then(|| json!({"car": game_id(s(x, "car")), "kind": kind, "why": why, "t": x["t"].as_bool() == Some(true)}))
    };
    json!(b.get("probs").and_then(|v| v.as_array()).into_iter().flatten().take(12).filter_map(one).collect::<Vec<_>>()).to_string()
}
/// Les serveurs partages dont on connait les empreintes (la liste seulement : le code se demande a part)
pub fn chk_of(c: &Connection, g: i64) -> Vec<Value> {
    c.prepare_cached("SELECT u.name,k.srv,k.h FROM gchk k JOIN users u ON u.id=k.user JOIN gservers s ON s.grp=k.grp AND s.user=k.user JOIN gmembers m ON m.grp=k.grp AND m.user=k.user AND m.status='member' WHERE k.grp=?1")
        .and_then(|mut s| s.query_map([g], |r| Ok(json!({"by": r.get::<_, String>(0)?, "srv": r.get::<_, String>(1)?, "h": r.get::<_, String>(2)?}))).map(|it| it.filter_map(|x| x.ok()).collect()))
        .unwrap_or_default()
}
/// Pour celui qui heberge : ou en sont les membres, serveur par serveur
pub fn ready_of(c: &Connection, g: i64, me: i64) -> Vec<Value> {
    c.prepare_cached("SELECT u.name,r.srv,r.miss,r.diff,r.at,r.h,r.probs FROM gready r JOIN users u ON u.id=r.user JOIN gmembers m ON m.grp=r.grp AND m.user=r.user AND m.status='member' WHERE r.grp=?1 AND r.host=?2")
        .and_then(|mut s| s.query_map([g, me], |r| Ok(json!({"who": r.get::<_, String>(0)?, "srv": r.get::<_, String>(1)?, "miss": r.get::<_, i64>(2)?, "diff": r.get::<_, i64>(3)?, "at": r.get::<_, i64>(4)?, "h": r.get::<_, String>(5)?, "probs": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or(json!([]))}))).map(|it| it.filter_map(|x| x.ok()).collect()))
        .unwrap_or_default()
}
/// Serveurs partages dans ce groupe et eteints en ce moment (`live` : ceux qui tournent)
pub fn known_of(c: &Connection, g: i64, me: i64, live: &[Value]) -> Vec<Value> {
    let l: Vec<(i64, String, String)> = c
        .prepare_cached("SELECT s.user,u.name,s.body FROM gservers s JOIN users u ON u.id=s.user JOIN gmembers m ON m.grp=s.grp AND m.user=s.user AND m.status='member' WHERE s.grp=?1 ORDER BY u.name")
        .and_then(|mut s| s.query_map([g], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|it| it.filter_map(|x| x.ok()).collect()))
        .unwrap_or_default();
    let mut o = vec![];
    for (u, by, body) in l {
        for mut x in serde_json::from_str::<Vec<Value>>(&body).unwrap_or_default() {
            // celui qui tourne est deja dans la liste des allumes, meme si son nom a change au lancement
            if live.iter().any(|v| v["by"] == json!(by) && v["track"] == x["track"] && v["layout"] == x["layout"] && (v["name"] == x["name"] || v["cars"] == x["cars"])) {
                continue;
            }
            x["by"] = json!(by);
            x["mine"] = json!(u == me);
            o.push(x);
        }
    }
    o
}
/// Serveurs allumes dans ce groupe. Quelqu'un qui n'est plus membre ne compte plus.
pub fn live_of(c: &Connection, g: i64, me: i64) -> Vec<Value> {
    let l = LIVE.lock().unwrap_or_else(|p| p.into_inner());
    let Some(m) = l.as_ref() else { return vec![] };
    let mut o: Vec<(i64, Value)> = vec![];
    for ((_, u), v) in m.iter().filter(|((x, _), v)| *x == g && now() - v.at < LIVE_TTL) {
        if member_status(c, g, *u).ok().flatten().as_deref() != Some("member") {
            continue;
        }
        let by = user_name(c, *u).unwrap_or_default();
        for x in &v.list {
            let mut x = x.clone();
            x["by"] = json!(by);
            x["mine"] = json!(*u == me);
            x["since"] = json!(v.since);
            o.push((v.since, x));
        }
    }
    o.sort_by_key(|x| x.0);
    o.into_iter().map(|x| x.1).collect()
}

fn author(c: &Connection, id: i64) -> R<Option<i64>> {
    c.query_row("SELECT author FROM drive WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)
}
fn parts(b: &Value) -> String {
    let l: Vec<&str> = b.get("set").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()).filter(|x| x.len() == 8 && x.bytes().all(|c| c.is_ascii_hexdigit())).take(300).collect();
    l.join(",")
}
fn old_note(c: &Connection, id: i64) -> String {
    c.query_row("SELECT note FROM drive WHERE id=?1", [id], |r| r.get(0)).unwrap_or_default()
}
/// (groupe, celui qui a envoye cette version, taille, sha, etat)
type Row = (i64, Option<i64>, i64, String, String);
fn row(c: &Connection, id: i64) -> R<Row> {
    c.query_row("SELECT grp,user,size,sha,status FROM drive WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .optional()
        .map_err(db_err)?
        .ok_or((404, "ce mod n'est plus dans le drive".into()))
}
fn member(c: &Connection, g: i64, me: i64) -> R<()> {
    if member_status(c, g, me)?.as_deref() != Some("member") {
        return bad(403, "tu n'es pas dans ce groupe");
    }
    Ok(())
}
/// Acces donne par l'admin, joueur par joueur : 0 aucun, 1 installer, 2 installer et ajouter. L'admin a tout.
pub fn level(c: &Connection, me: i64) -> R<i64> {
    let (l, adm): (i64, i64) = c.query_row("SELECT drive,admin FROM users WHERE id=?1", [me], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?;
    Ok(if adm == 1 { 2 } else { l })
}
fn need(c: &Connection, me: i64, min: i64) -> R<()> {
    let l = level(c, me)?;
    if l < min {
        return bad(403, if l == 0 { "tu n'as pas accès aux serveurs de mods" } else { "tu peux installer les mods, mais pas en ajouter" });
    }
    Ok(())
}
fn drop_item(app: &App, c: &Connection, id: i64) {
    let _ = c.execute("DELETE FROM drive WHERE id=?1", [id]);
    let _ = std::fs::remove_file(file(app, id));
}
pub fn members(c: &Connection, g: i64) -> Vec<i64> {
    c.prepare("SELECT user FROM gmembers WHERE grp=?1 AND status='member'").and_then(|mut s| s.query_map([g], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect())).unwrap_or_default()
}
pub fn group_of(c: &Connection, id: i64) -> i64 {
    row(c, id).map(|r| r.0).unwrap_or(0)
}
/// Place prise et limites
pub fn space(app: &App, c: &Connection) -> Value {
    let (free, total) = disk(&app.dir);
    let quota = setting(c, "drive_gb", TOTAL) << 30;
    let min_free = setting(c, "min_free_gb", MIN_FREE) << 30;
    let low = free < min_free || (total > 0 && free * 100 / total < 10);
    json!({"used": used_in(&dir(app)), "quota": quota, "free": free, "min_free": min_free, "low": low})
}

pub fn route(app: &App, c: &Connection, me: i64, path: &str, b: &Value) -> R<Value> {
    let id = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    match path {
        "/v1/drive/list" => {
            need(c, me, 1)?;
            member(c, id, me)?;
            let boss = group_owner(c, id)? == me || is_admin(c, me)?;
            let put = level(c, me)? >= 2;
            let items: Vec<Value> = c
                .prepare("SELECT d.id,d.kind,d.item,d.name,d.info,d.fp,d.size,d.sha,d.created,d.updated,u.name,d.user,d.pic<>'',d.del_at,d.keep,MAX(d.used,d.updated),d.author,a.name,d.note,d.parts,d.tips,(SELECT name FROM users WHERE id=d.tip_by) FROM drive d LEFT JOIN users u ON u.id=d.user LEFT JOIN users a ON a.id=d.author WHERE d.grp=?1 AND d.status='ready' ORDER BY d.updated DESC, d.id DESC")
                .map_err(db_err)?
                .query_map([id], |r| {
                    let (who, author): (Option<i64>, Option<i64>) = (r.get(11)?, r.get(16)?);
                    Ok(json!({"id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "item": r.get::<_, String>(2)?, "name": r.get::<_, String>(3)?,
                        "info": serde_json::from_str::<Value>(&r.get::<_, String>(4)?).unwrap_or(json!({})), "fp": r.get::<_, String>(5)?, "size": r.get::<_, i64>(6)?, "sha": r.get::<_, String>(7)?,
                        "created": r.get::<_, i64>(8)?, "updated": r.get::<_, i64>(9)?, "by": r.get::<_, Option<String>>(10)?, "mine": who == Some(me), "can": boss || author == Some(me), "put": put, "edit": put && (boss || author == Some(me) || who == Some(me)), "first": r.get::<_, Option<String>>(17)?, "note": r.get::<_, String>(18)?, "set": r.get::<_, String>(19)?.split(',').filter(|x| !x.is_empty()).collect::<Vec<_>>(), "tips": serde_json::from_str::<Value>(&r.get::<_, String>(20)?).unwrap_or(json!([])), "tip_by": r.get::<_, Option<String>>(21)?, "pic": r.get::<_, bool>(12)?, "del": leaves(c, r.get(13)?, r.get(14)?, r.get(15)?)}))
                })
                .map_err(db_err)?
                .filter_map(|x| x.ok())
                .collect();
            let sp = space(app, c);
            Ok(json!({"items": items, "now": now(), "space": {"used": sp["used"], "quota": sp["quota"], "low": sp["low"]}}))
        }
        // les images a part : la liste reste legere, l'app garde celles qu'elle a deja
        "/v1/drive/pics" => {
            need(c, me, 1)?;
            member(c, id, me)?;
            let mut o = serde_json::Map::new();
            for n in b.get("items").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_i64()).take(30) {
                if let Ok(p) = c.query_row("SELECT pic FROM drive WHERE id=?1 AND grp=?2", [n, id], |r| r.get::<_, String>(0)) {
                    o.insert(n.to_string(), json!(p));
                }
            }
            Ok(json!({"pics": o}))
        }
        "/v1/drive/start" => {
            gate(c, me, "groups")?;
            gate(c, me, "drive")?;
            need(c, me, 2)?;
            member(c, id, me)?;
            let kind = s(b, "kind");
            let item = s(b, "item").to_string();
            let ok = !item.is_empty() && item.len() < 120 && !item.starts_with('.') && item.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ' ' | '\'' | '(' | ')' | '+' | '&'));
            let (size, sha) = (b.get("size").and_then(|v| v.as_i64()).unwrap_or(0), s(b, "sha").to_lowercase());
            if !ok || !["car", "track", "sound", "preset"].contains(&kind) || !valid_sha(&sha) || size <= 0 {
                return bad(400, "mod invalide");
            }
            if size > MAX_FILE {
                return bad(413, "mod trop lourd (2 Go maximum une fois compressé)");
            }
            // un preset ne contient que des reglages : quelques centaines de Ko au plus
            if kind == "preset" && size > 4 << 20 {
                return bad(413, "preset trop lourd");
            }
            let mut name = clean_text(s(b, "name"), 120);
            if name.is_empty() {
                name = item.clone();
            }
            // fiche : quelques textes courts, rien d'autre
            let mut info = json!({});
            for k in ["brand", "author", "year", "version", "place", "length", "preset", "car"] {
                let v = clean_text(s(&b["info"], k), 60);
                if !v.is_empty() {
                    info[k] = json!(v);
                }
            }
            let fp = clean_text(s(b, "fp"), 64);
            // image : jpeg en base64, petit, ou rien
            let pic = Some(s(b, "pic")).filter(|p| p.len() <= PIC_MAX && p.starts_with("/9j/") && p.bytes().all(|c| c.is_ascii_alphanumeric() || b"+/=".contains(&c))).unwrap_or("");
            let old: Option<(i64, String)> = c
                .query_row("SELECT id,sha FROM drive WHERE grp=?1 AND kind=?2 AND item=?3 AND status='ready'", params![id, kind, item], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .map_err(db_err)?;
            // sans note dans la demande (bouton « Ajouter », ou app plus ancienne) : celle d'avant reste
            let note = b.get("note").and_then(|v| v.as_str()).map(|t| clean_text(t, NOTE_MAX));
            if let Some((o, osha)) = &old {
                if *osha == sha {
                    if let Some(n) = &note {
                        c.execute("UPDATE drive SET note=?2 WHERE id=?1", params![o, n]).map_err(db_err)?;
                    }
                    return Ok(json!({"id": o, "offset": size, "ready": true, "same": true}));
                }
            }
            // seulement ce qui a change : le reste est repris de la version en ligne, qui doit etre celle que l'app a comparee
            let base = b["base"]["id"].as_i64().unwrap_or(0);
            let mut left = vec![];
            let mut whole = 0;
            if base > 0 {
                let b0 = &b["base"];
                if !matches!(kind, "car" | "track") || old.as_ref().map_or(true, |(o, osha)| *o != base || *osha != s(b0, "sha").to_lowercase()) {
                    return bad(409, "ce mod vient d'être changé dans le groupe : recommence");
                }
                whole = row(c, base)?.2;
                left = b0["gone"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|x| x.len() < 400).take(5000).map(|x| x.to_lowercase()).collect::<Vec<String>>();
            }
            let n: i64 = c.query_row("SELECT COUNT(*) FROM drive WHERE grp=?1 AND status='ready'", [id], |r| r.get(0)).map_err(db_err)?;
            if n >= ITEMS_MAX && old.is_none() {
                return bad(429, "ce drive est plein (1000 mods)");
            }
            // envoi coupe : on reprend ou il en etait
            let up: Option<i64> = c.query_row("SELECT id FROM drive WHERE grp=?1 AND kind=?2 AND item=?3 AND user=?4 AND sha=?5 AND size=?6 AND base=?7 AND status='uploading'", params![id, kind, item, me, sha, size, base], |r| r.get(0)).optional().map_err(db_err)?;
            if let Some(u) = up {
                if let Ok(m) = std::fs::metadata(file(app, u)) {
                    if let Some(n) = &note {
                        c.execute("UPDATE drive SET note=?2 WHERE id=?1", params![u, n]).map_err(db_err)?;
                    }
                    return Ok(json!({"id": u, "offset": m.len(), "ready": false, "upd": old.is_some()}));
                }
                drop_item(app, c, u);
            }
            let sp = space(app, c);
            let g = |k: &str| sp[k].as_i64().unwrap_or(0);
            // le meme fichier que j'ai deja mis dans un autre groupe : pas renvoye, pas de place en plus
            let twin: Option<i64> = c
                .query_row("SELECT id FROM drive WHERE user=?1 AND sha=?2 AND size=?3 AND status='ready' LIMIT 1", params![me, sha, size], |r| r.get(0))
                .optional()
                .map_err(db_err)?
                .filter(|_| base == 0)
                .filter(|t| std::fs::metadata(file(app, *t)).map_or(false, |m| m.len() as i64 == size));
            if twin.is_none() {
                // assez de place sur le disque et dans la limite, envois en cours compris
                let full = |sp: &Value| -> Option<&'static str> {
                    let g = |k: &str| sp[k].as_i64().unwrap_or(0);
                    let soon = coming(app, c) + size + whole;
                    if sp["low"] == json!(true) || g("free") - soon < g("min_free") {
                        Some("le disque du serveur est presque plein : impossible d'ajouter un mod pour le moment")
                    } else if g("used") + soon > g("quota") {
                        Some("il n'y a plus de place pour les mods sur le serveur")
                    } else {
                        None
                    }
                };
                let mut why = full(&sp);
                if why.is_some() && setting(c, "drive_auto", 0) == 1 {
                    // les moins utilises d'abord, jusqu'a avoir la place ; rien si ca ne suffirait pas
                    let old: Vec<(i64, i64)> = c
                        .prepare("SELECT id,size FROM drive WHERE status='ready' AND keep=0 AND id<>?2 AND MAX(used,updated)<?1 ORDER BY MAX(used,updated)")
                        .map_err(db_err)?
                        .query_map([now() - FRESH, old.as_ref().map_or(0, |o| o.0)], |r| Ok((r.get(0)?, r.get(1)?)))
                        .map_err(db_err)?
                        .filter_map(|x| x.ok())
                        .collect();
                    let soon = coming(app, c) + size + whole;
                    let miss = (g("used") + soon - g("quota")).max(soon + g("min_free") - g("free"));
                    if old.iter().map(|o| o.1).sum::<i64>() >= miss {
                        for (o, _) in old {
                            if full(&space(app, c)).is_none() {
                                break;
                            }
                            gone(app, c, o, "plus de place");
                        }
                        why = full(&space(app, c));
                    }
                }
                if let Some(m) = why {
                    return bad(507, m);
                }
                let mine: i64 = c.query_row("SELECT COALESCE(SUM(size),0) FROM (SELECT DISTINCT sha,size FROM drive WHERE user=?1)", [me], |r| r.get(0)).map_err(db_err)?;
                let max = setting(c, "drive_user_gb", EACH);
                if !is_boss(c, me)? && mine + size.max(whole) > max << 30 {
                    return Err((507, format!("tu as atteint ta limite de {max} Go dans les drives : retire un de tes mods avant")));
                }
            }
            let t = now();
            c.execute("INSERT INTO drive(grp,user,author,kind,item,name,info,pic,fp,size,sha,status,created,updated,note,parts,base,gone) VALUES(?1,?2,?2,?3,?4,?5,?6,?7,?8,?9,?10,'uploading',?11,?11,?12,?13,?14,?15)", params![id, me, kind, item, name, info.to_string(), pic, fp, size, sha, t, note.unwrap_or_else(|| old_note(c, old.as_ref().map_or(0, |o| o.0))), parts(b), base, json!(left).to_string()])
                .map_err(db_err)?;
            let new = c.last_insert_rowid();
            let _ = std::fs::create_dir_all(dir(app));
            let _ = std::fs::remove_file(file(app, new));
            if let Some(tw) = twin {
                if std::fs::hard_link(file(app, tw), file(app, new)).is_ok() {
                    publish(app, c, new)?;
                    return Ok(json!({"id": new, "offset": size, "ready": true, "upd": old.is_some()}));
                }
            }
            if std::fs::write(file(app, new), b"").is_err() {
                drop_item(app, c, new);
                return bad(500, "erreur interne du serveur");
            }
            Ok(json!({"id": new, "offset": 0, "ready": false, "upd": old.is_some()}))
        }
        // l'app redemande ou en est l'assemblage d'une mise a jour partielle, si sa reponse s'est perdue
        "/v1/drive/state" => {
            need(c, me, 1)?;
            let r = row(c, id)?;
            member(c, r.0, me)?;
            Ok(json!({"status": if busy_set(id, None) { "merging" } else { &r.4 }}))
        }
        // mods mis en ligne avant la 1.19 : l'app de celui qui l'a envoye complete, sans rien renvoyer d'autre
        "/v1/drive/set" => {
            let r = row(c, id)?;
            need(c, me, 1)?;
            member(c, r.0, me)?;
            if r.1 == Some(me) && r.4 == "ready" {
                c.execute("UPDATE drive SET parts=?2 WHERE id=?1 AND parts='' AND sha=?3", params![id, parts(b), s(b, "sha")]).map_err(db_err)?;
            }
            Ok(json!({"ok": true}))
        }
        // l'app de chaque membre dit combien de mods il lui manque pour le serveur d'un pote (un nombre, rien d'autre)
        "/v1/drive/ready" => {
            need(c, me, 1)?;
            member(c, id, me)?;
            let host = user_id(c, s(b, "by"))?;
            member(c, id, host)?;
            let srv = clean_text(s(b, "srv"), 220);
            let n = |k: &str| b.get(k).and_then(|v| v.as_i64()).unwrap_or(0).clamp(0, 1000);
            if srv.is_empty() || host == me {
                return bad(400, "serveur invalide");
            }
            c.execute("INSERT INTO gready(grp,user,host,srv,miss,diff,at,h,probs) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(grp,user,host,srv) DO UPDATE SET miss=?5, diff=?6, at=?7, h=?8, probs=?9", params![id, me, host, srv, n("miss"), n("diff"), now(), s(b, "h").chars().filter(|x| x.is_ascii_hexdigit()).take(12).collect::<String>(), probs(b)]).map_err(db_err)?;
            c.execute("DELETE FROM gready WHERE grp=?1 AND user=?2 AND (at<?3 OR rowid NOT IN (SELECT rowid FROM gready WHERE grp=?1 AND user=?2 ORDER BY at DESC LIMIT 60))", params![id, me, now() - 30 * 86400]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        // l'app de l'hote donne les empreintes des fichiers que son serveur compare : celle de chaque membre verifie toute seule
        "/v1/drive/chk_set" => {
            need(c, me, 1)?;
            member(c, id, me)?;
            let (srv, code) = (clean_text(s(b, "srv"), 220), s(b, "code"));
            if srv.is_empty() || code.len() > 40_000 || !code.starts_with("ACTCHK1.") || !code[8..].bytes().all(|x| x.is_ascii_alphanumeric() || x == b'-' || x == b'_') {
                return bad(400, "code de vérification invalide");
            }
            let shared: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM gservers WHERE grp=?1 AND user=?2)", [id, me], |r| r.get(0)).map_err(db_err)?;
            if !shared {
                return bad(409, "ce serveur n'est pas partagé dans ce groupe");
            }
            c.execute("INSERT INTO gchk(grp,user,srv,h,code,at) VALUES(?1,?2,?3,?4,?5,?6) ON CONFLICT(grp,user,srv) DO UPDATE SET h=?4, code=?5, at=?6", params![id, me, srv, &hash_token(code)[..12], code, now()]).map_err(db_err)?;
            c.execute("DELETE FROM gchk WHERE grp=?1 AND user=?2 AND srv NOT IN (SELECT srv FROM gchk WHERE grp=?1 AND user=?2 ORDER BY at DESC, rowid DESC LIMIT 16)", [id, me]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        "/v1/drive/chk" => {
            need(c, me, 1)?;
            member(c, id, me)?;
            let host = user_id(c, s(b, "by"))?;
            member(c, id, host)?;
            let r: Option<(String, String)> = c.query_row("SELECT h,code FROM gchk WHERE grp=?1 AND user=?2 AND srv=?3", params![id, host, s(b, "srv")], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(db_err)?;
            let Some((h, code)) = r else { return bad(404, "pas encore vérifié par l'hôte") };
            Ok(json!({"h": h, "code": code}))
        }
        // la note se change apres coup, sans renvoyer le mod
        "/v1/drive/note" => {
            let r = row(c, id)?;
            need(c, me, 2)?;
            member(c, r.0, me)?;
            if r.4 != "ready" {
                return bad(404, "ce mod n'est plus dans le groupe");
            }
            if r.1 != Some(me) && author(c, id)? != Some(me) && group_owner(c, r.0)? != me && !is_admin(c, me)? {
                return bad(403, "seul celui qui a ajouté ou mis à jour ce mod peut changer la note");
            }
            c.execute("UPDATE drive SET note=?2 WHERE id=?1", params![id, clean_text(s(b, "note"), NOTE_MAX)]).map_err(db_err)?;
            Ok(json!({"ok": true}))
        }
        // voitures qui vont avec ce son ou ce preset, d'apres celui qui l'a mis
        "/v1/drive/tips" => {
            let r = row(c, id)?;
            need(c, me, 2)?;
            member(c, r.0, me)?;
            let kind: String = c.query_row("SELECT kind FROM drive WHERE id=?1", [id], |r| r.get(0)).map_err(db_err)?;
            if !matches!(kind.as_str(), "sound" | "preset") {
                return bad(400, "les conseils ne concernent que les sons et les presets");
            }
            if r.1 != Some(me) && (r.4 != "ready" || author(c, id)? != Some(me) && group_owner(c, r.0)? != me && !is_admin(c, me)?) {
                return bad(403, "seul celui qui l'a ajouté peut conseiller des voitures");
            }
            let mut l: Vec<Value> = vec![];
            for x in b.get("cars").and_then(|v| v.as_array()).into_iter().flatten().take(40) {
                let car = game_id(s(x, "id"));
                if car.is_empty() || l.len() >= 8 || l.iter().any(|y| s(y, "id").eq_ignore_ascii_case(&car)) {
                    continue;
                }
                let name = clean_text(s(x, "name"), 80);
                l.push(json!({"id": car, "name": if name.is_empty() { car.clone() } else { name }}));
            }
            c.execute("UPDATE drive SET tips=?2, tip_by=?3 WHERE id=?1", params![id, json!(l).to_string(), (!l.is_empty()).then_some(me)]).map_err(db_err)?;
            Ok(json!({"ok": true, "tips": l}))
        }
        "/v1/drive/delete" => {
            let r = row(c, id)?;
            // un envoi en cours s'annule par celui qui l'envoie ; un mod en ligne se retire par celui qui l'a ajoute
            let mine = if r.4 == "ready" { author(c, id)? } else { r.1 } == Some(me);
            if !is_admin(c, me)? {
                member(c, r.0, me)?;
                if !mine && group_owner(c, r.0)? != me {
                    return bad(403, "seul celui qui l'a ajouté ou le créateur du groupe peut le retirer");
                }
            }
            drop_item(app, c, id);
            Ok(json!({"ok": true}))
        }
        _ => bad(404, "route inconnue"),
    }
}
/// Page admin : qui a acces, la place de chacun, et les mods les plus lourds
pub fn admin_list(app: &App, c: &Connection) -> R<Value> {
    let users: Vec<Value> = c
        .prepare("SELECT u.name,u.admin,u.drive,u.last_seen,(SELECT COUNT(*) FROM drive d WHERE d.user=u.id AND d.status='ready'),(SELECT COALESCE(SUM(size),0) FROM (SELECT DISTINCT sha,size FROM drive d WHERE d.user=u.id)) FROM users u WHERE u.banned=0 ORDER BY u.admin DESC, u.drive DESC, u.last_seen DESC LIMIT 1000")
        .map_err(db_err)?
        .query_map([], |r| Ok(json!({"name": r.get::<_, String>(0)?, "admin": r.get::<_, i64>(1)? == 1, "level": r.get::<_, i64>(2)?, "last_seen": r.get::<_, i64>(3)?, "mods": r.get::<_, i64>(4)?, "size": r.get::<_, i64>(5)?})))
        .map_err(db_err)?
        .filter_map(|x| x.ok())
        .collect();
    let big: Vec<Value> = c
        .prepare("SELECT d.id,d.name,d.kind,d.size,d.updated,g.name,u.name,MAX(d.used,d.updated),d.dl,d.del_at,d.keep,d.item FROM drive d JOIN groups g ON g.id=d.grp LEFT JOIN users u ON u.id=d.user WHERE d.status='ready' ORDER BY d.size DESC LIMIT 5000")
        .map_err(db_err)?
        .query_map([], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "size": r.get::<_, i64>(3)?, "updated": r.get::<_, i64>(4)?, "group": r.get::<_, String>(5)?, "by": r.get::<_, Option<String>>(6)?,
            "used": r.get::<_, i64>(7)?, "dl": r.get::<_, i64>(8)?, "plan": r.get::<_, i64>(9)?, "keep": r.get::<_, bool>(10)?, "item": r.get::<_, String>(11)?,
            "del": leaves(c, r.get(9)?, r.get(10)?, r.get(7)?)})))
        .map_err(db_err)?
        .filter_map(|x| x.ok())
        .collect();
    let mut sp = space(app, c);
    sp["total"] = json!(disk(&app.dir).1);
    let log: Vec<Value> = c
        .prepare("SELECT name,grp,size,why,at FROM drive_log ORDER BY id DESC LIMIT 60")
        .map_err(db_err)?
        .query_map([], |r| Ok(json!({"name": r.get::<_, String>(0)?, "group": r.get::<_, String>(1)?, "size": r.get::<_, i64>(2)?, "why": r.get::<_, String>(3)?, "at": r.get::<_, i64>(4)?})))
        .map_err(db_err)?
        .filter_map(|x| x.ok())
        .collect();
    Ok(json!({"users": users, "mods": big, "space": sp, "log": log}))
}
pub fn ids(b: &Value) -> Vec<i64> {
    b.get("ids").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_i64()).take(5000).collect()
}
pub fn members_of(c: &Connection, ids: &[i64]) -> Vec<i64> {
    let g: std::collections::HashSet<i64> = ids.iter().map(|i| group_of(c, *i)).collect();
    g.into_iter().flat_map(|g| members(c, g)).collect()
}
/// Retire un mod et le note : l'admin sait ce qui est parti, quand et pourquoi.
fn gone(app: &App, c: &Connection, id: i64, why: &str) {
    let _ = c.execute("INSERT INTO drive_log(name,grp,size,why,at) SELECT d.name,g.name,d.size,?2,?3 FROM drive d JOIN groups g ON g.id=d.grp WHERE d.id=?1", params![id, why, now()]);
    drop_item(app, c, id);
}
/// Date de suppression prevue (0 = aucune) : celle choisie par l'admin, ou la regle « plus utilise »
fn leaves(c: &Connection, del_at: i64, keep: bool, used: i64) -> i64 {
    let days = setting(c, "drive_idle_days", 0);
    let idle = if days > 0 && !keep { (used + days * 86400).max(setting(c, "drive_idle_at", 0) + 86400) } else { 0 };
    match (del_at, idle) {
        (0, x) | (x, 0) => x,
        (a, b) => a.min(b),
    }
}
/// Actions du gestionnaire, sur plusieurs mods a la fois
pub fn admin_act(app: &App, c: &Connection, b: &Value) -> R<Value> {
    let at = b.get("at").and_then(|v| v.as_i64()).unwrap_or(0);
    let act = s(b, "do");
    if act == "plan" && (at < now() || at > now() + 3650 * 86400) {
        return bad(400, "choisis une date à venir");
    }
    let mut n = 0;
    for id in ids(b) {
        if row(c, id).map_or(true, |r| r.4 != "ready") {
            continue;
        }
        match act {
            "delete" => gone(app, c, id, "par l'admin"),
            // programmer un mod protege leve la protection, et inversement : jamais les deux
            "plan" => c.execute("UPDATE drive SET del_at=?2, keep=0 WHERE id=?1", [id, at]).map(|_| ()).map_err(db_err)?,
            "unplan" => c.execute("UPDATE drive SET del_at=0 WHERE id=?1", [id]).map(|_| ()).map_err(db_err)?,
            "keep" => c.execute("UPDATE drive SET keep=1, del_at=0 WHERE id=?1", [id]).map(|_| ()).map_err(db_err)?,
            "unkeep" => c.execute("UPDATE drive SET keep=0 WHERE id=?1", [id]).map(|_| ()).map_err(db_err)?,
            _ => return bad(400, "action inconnue"),
        }
        n += 1;
    }
    Ok(json!({"count": n}))
}
/// L'envoi est complet : il remplace l'ancienne version du meme mod.
fn publish(app: &App, c: &Connection, id: i64) -> R<()> {
    let (g, kind, item): (i64, String, String) = c.query_row("SELECT grp,kind,item FROM drive WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(db_err)?;
    let t = now();
    let old: Vec<(i64, i64)> = c
        .prepare("SELECT id,created FROM drive WHERE grp=?1 AND kind=?2 AND item=?3 AND status='ready' AND id<>?4")
        .map_err(db_err)?
        .query_map(params![g, kind, item, id], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(db_err)?
        .filter_map(|x| x.ok())
        .collect();
    let first = old.iter().map(|o| o.1).min().unwrap_or(t);
    c.execute("UPDATE drive SET status='ready', created=?2, updated=?3 WHERE id=?1", [id, first, t]).map_err(db_err)?;
    for (o, ..) in old {
        c.execute("UPDATE drive SET (keep,del_at,dl,used,author)=(SELECT keep,del_at,dl,used,author FROM drive WHERE id=?2) WHERE id=?1", [id, o]).map_err(db_err)?;
        drop_item(app, c, o);
    }
    Ok(())
}
/// Verifie le fichier sans bloquer la base, puis le met dans le drive.
pub fn finish(app: &App, token: Option<&str>, b: &Value) -> R<Value> {
    let id = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
    let (me, r) = {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let me = auth(&c, token)?.0;
        if setting(&c, "maintenance", 0) == 1 && !is_admin(&c, me)? {
            return Err((503, "Le système d'amis est en maintenance. Réessaie un peu plus tard.".into()));
        }
        let r = row(&c, id)?;
        if r.1 == Some(me) {
            need(&c, me, 2)?;
            member(&c, r.0, me)?;
        }
        (me, r)
    };
    if r.1 != Some(me) || r.4 != "uploading" {
        return bad(404, "envoi introuvable");
    }
    let mut fh = std::fs::File::open(file(app, id)).map_err(|_| (404, "envoi introuvable".to_string()))?;
    if fh.metadata().map(|m| m.len() as i64).unwrap_or(0) != r.2 {
        return bad(409, "fichier incomplet");
    }
    let mut h = Sha256::new();
    std::io::copy(&mut fh, &mut h).map_err(|_| (500, "erreur interne du serveur".to_string()))?;
    let good = hex::encode(h.finalize()) == r.3;
    if good && app.db.lock().unwrap_or_else(|p| p.into_inner()).query_row("SELECT base FROM drive WHERE id=?1", [id], |x| x.get::<_, i64>(0)).unwrap_or(0) > 0 {
        if busy_set(id, Some(true)) {
            return bad(409, "assemblage déjà en cours");
        }
        let res = assemble(app, id);
        busy_set(id, Some(false));
        if let Err(e) = res {
            drop_item(app, &app.db.lock().unwrap_or_else(|p| p.into_inner()), id);
            return Err(e);
        }
    }
    let who = {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        if !good {
            drop_item(app, &c, id);
            return bad(422, "fichier abîmé pendant l'envoi : recommence");
        }
        publish(app, &c, id)?;
        members(&c, r.0)
    };
    app.slots.lock().unwrap_or_else(|p| p.into_inner()).release(slot(id, me));
    bump(app, &who);
    Ok(json!({"ok": true}))
}
/// Mises a jour partielles en cours d'assemblage. None : y est-elle ? Some(vrai) : l'ajouter (vrai si elle y etait deja)
fn busy_set(id: i64, on: Option<bool>) -> bool {
    static B: Mutex<Vec<i64>> = Mutex::new(vec![]);
    let mut g = B.lock().unwrap_or_else(|p| p.into_inner());
    let had = g.contains(&id);
    match on {
        Some(true) if !had => g.push(id),
        Some(false) => g.retain(|x| *x != id),
        _ => {}
    }
    had
}
/// Refait le fichier complet : la version en ligne, moins ce qui a disparu, plus ce qui a change. Rien n'est decompresse.
/// La base n'est pas bloquee pendant ce temps.
fn assemble(app: &App, id: i64) -> R<()> {
    let ko = |m: &str| -> (u16, String) { (500, m.to_string()) };
    let lost = || -> (u16, String) { (409, "ce mod vient d'être changé dans le groupe : recommence".into()) };
    let (base, gone, item, bsha, old, new) = {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let (base, gone, item): (i64, String, String) = c.query_row("SELECT base,gone,item FROM drive WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map_err(db_err)?;
        let b = row(&c, base).map_err(|_| lost())?;
        // ouverts tout de suite : meme retiree entre-temps, l'ancienne version reste lisible jusqu'au bout
        (base, gone, item, b.3, std::fs::File::open(file(app, base)).map_err(|_| lost())?, std::fs::File::open(file(app, id)).map_err(|_| ko("envoi introuvable"))?)
    };
    let gone: std::collections::HashSet<String> = serde_json::from_str::<Vec<String>>(&gone).unwrap_or_default().into_iter().collect();
    let tmp = dir(app).join(format!("{id}.new"));
    let res = (|| -> R<(i64, String)> {
        let bad_zip = |_| (422, "mise à jour illisible".to_string());
        let (mut a, mut n) = (zip::ZipArchive::new(std::io::BufReader::new(old)).map_err(|_| ko("version en ligne illisible : envoie tout le fichier"))?, zip::ZipArchive::new(std::io::BufReader::new(new)).map_err(bad_zip)?);
        if a.len() + n.len() > 20000 {
            return bad(413, "trop de fichiers");
        }
        let top = item.to_lowercase() + "/";
        let mut seen = std::collections::HashSet::new();
        let mut w = zip::ZipWriter::new(std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp).map_err(|_| ko("erreur interne du serveur"))?));
        for i in 0..n.len() {
            let f = n.by_index_raw(i).map_err(bad_zip)?;
            let k = f.name().map_err(|_| (422, "nom de fichier illisible".to_string()))?.to_lowercase();
            if f.enclosed_name().is_none() || !k.starts_with(&top) {
                return bad(422, "la mise à jour contient autre chose que ce mod");
            }
            if seen.insert(k) {
                w.raw_copy_file(f).map_err(|_| ko("écriture impossible sur le serveur"))?;
            }
        }
        for i in 0..a.len() {
            let f = a.by_index_raw(i).map_err(|_| ko("version en ligne illisible : envoie tout le fichier"))?;
            let k = f.name().map_err(|_| (422, "nom de fichier illisible".to_string()))?.to_lowercase();
            if !gone.contains(&k) && seen.insert(k) {
                w.raw_copy_file(f).map_err(|_| ko("écriture impossible sur le serveur"))?;
            }
        }
        let mut f = w.finish().map_err(|_| ko("écriture impossible sur le serveur"))?;
        std::io::Write::flush(&mut f).map_err(|_| ko("écriture impossible sur le serveur"))?;
        drop(f);
        let size = std::fs::metadata(&tmp).map(|m| m.len() as i64).unwrap_or(0);
        if size > MAX_FILE {
            return bad(413, "mod trop lourd (2 Go maximum une fois compressé)");
        }
        let mut h = Sha256::new();
        std::io::copy(&mut std::fs::File::open(&tmp).map_err(|_| ko("erreur interne du serveur"))?, &mut h).map_err(|_| ko("erreur interne du serveur"))?;
        Ok((size, hex::encode(h.finalize())))
    })();
    let done = res.and_then(|(size, sha)| {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        if row(&c, base).map_or(true, |b| b.3 != bsha || b.4 != "ready") {
            return Err(lost());
        }
        row(&c, id)?;
        std::fs::rename(&tmp, file(app, id)).map_err(|_| ko("écriture impossible sur le serveur"))?;
        c.execute("UPDATE drive SET size=?2, sha=?3, base=0, gone='[]' WHERE id=?1", params![id, size, sha]).map_err(db_err)?;
        Ok(())
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}
/// Numero de file d'attente : negatif pour ne jamais tomber sur celui d'un envoi entre amis.
fn slot(id: i64, me: i64) -> i64 {
    -(id.wrapping_mul(1_000_000).wrapping_add(me))
}
/// Le mod derriere ce numero
pub fn slot_id(slot: i64) -> i64 {
    -slot / 1_000_000
}
/// Morceaux envoyes (reprise possible) et telechargement a partir d'une position.
pub fn binary(app: &App, mut req: Request, ip: &str, path: &str, token: Option<&str>) {
    let url = req.url().to_string();
    let (id, offset) = (query(&url, "id").unwrap_or(0), query(&url, "offset").unwrap_or(-1));
    let fail = |req: Request, code: u16, m: &str| {
        let _ = req.respond(json_resp(code, json!({"error": m})));
    };
    if !app.lim.lock().unwrap_or_else(|p| p.into_inner()).allow(&format!("bin:{ip}"), 600, Duration::from_secs(60)) {
        return fail(req, 429, "trop de requêtes, attends un peu");
    }
    let up = path == "/v1/drive/chunk";
    let got = (|| {
        let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let me = auth(&c, token)?.0;
        if setting(&c, "maintenance", 0) == 1 && !is_admin(&c, me)? {
            return Err((503, "Le serveur est en maintenance.".to_string()));
        }
        need(&c, me, if up { 2 } else { 1 })?;
        let r = row(&c, id)?;
        member(&c, r.0, me)?;
        if up && (r.1 != Some(me) || r.4 != "uploading") || !up && r.4 != "ready" {
            return Err((404, "ce mod n'est plus dans le drive".to_string()));
        }
        net::check(&c, me).map_err(|(code, m)| (code, format!("\u{1}{m}")))?;
        Ok((me, r, setting(&c, "tx_slots", TX_SLOTS).clamp(1, 20) as usize))
    })();
    let (me, r, max) = match got {
        Ok(x) => x,
        Err((code, m)) if m.starts_with('\u{1}') => {
            let _ = req.respond(json_resp(code, json!({"error": &m[1..], "limit": true})));
            return;
        }
        Err((code, m)) => return fail(req, code, &m),
    };
    let sl = slot(id, me);
    if let Err(pos) = app.slots.lock().unwrap_or_else(|p| p.into_inner()).take(sl, me, max) {
        let _ = req.respond(json_resp(429, json!({"error": format!("file d'attente : {pos}e"), "queued": true, "pos": pos})));
        return;
    }
    struct Busy<'a>(&'a App, i64);
    impl Drop for Busy<'_> {
        fn drop(&mut self) {
            self.0.slots.lock().unwrap_or_else(|p| p.into_inner()).done_req(self.1);
        }
    }
    let _busy = Busy(app, sl);
    let f = file(app, id);
    let have = std::fs::metadata(&f).map(|m| m.len() as i64).unwrap_or(-1);
    if up {
        if *req.method() != Method::Post || have < 0 {
            return fail(req, 404, "envoi introuvable");
        }
        if offset != have {
            return fail(req, 409, &format!("position attendue : {have}"));
        }
        net::live_set(sl, me, true, have, r.2);
        let mut buf = Vec::new();
        let n = req.as_reader().take(CHUNK_MAX as u64 + 1).read_to_end(&mut buf).unwrap_or(usize::MAX);
        if n > CHUNK_MAX || have + n as i64 > r.2 {
            return fail(req, 413, "morceau trop gros");
        }
        use std::io::Write;
        if std::fs::OpenOptions::new().append(true).open(&f).and_then(|mut fh| fh.write_all(&buf)).is_err() {
            // disque plein : on revient a la derniere position sure
            let _ = std::fs::OpenOptions::new().write(true).open(&f).and_then(|fh| fh.set_len(have as u64));
            return fail(req, 500, "écriture impossible sur le serveur");
        }
        {
            let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
            let _ = c.execute("UPDATE drive SET updated=?2 WHERE id=?1", [id, now()]);
            net::add(&c, me, 0, n as i64);
        }
        net::live_add(sl, n as i64);
        if have + n as i64 >= r.2 {
            net::live_end(sl);
        }
        let _ = req.respond(json_resp(200, json!({"offset": have + n as i64})));
    } else {
        if *req.method() != Method::Get || have != r.2 {
            return fail(req, 404, "ce mod n'est plus dans le drive");
        }
        let off = offset.max(0).min(have);
        // un morceau seulement, pour une app qui ne prend que ce qui a change
        let end = query(&url, "len").filter(|l| *l > 0).map_or(have, |l| off.saturating_add(l).min(have));
        // sert a savoir quels mods ne servent plus ; une reprise ne compte pas deux fois
        let _ = app.db.lock().unwrap_or_else(|p| p.into_inner()).execute("UPDATE drive SET used=?2, dl=dl+?3 WHERE id=?1", [id, now(), (off == 0) as i64]);
        let Ok(mut fh) = std::fs::File::open(&f) else { return fail(req, 404, "fichier introuvable") };
        use std::io::{Seek, SeekFrom};
        if fh.seek(SeekFrom::Start(off as u64)).is_err() {
            return fail(req, 500, "lecture impossible");
        }
        net::live_set(sl, me, false, off, end);
        let mut resp = Response::new(tiny_http::StatusCode(200), vec![Header::from_bytes("Content-Type", "application/zip").unwrap(), Header::from_bytes("Cache-Control", "no-store").unwrap()], net::Metered { f: std::io::Read::take(fh, (end - off) as u64), app, user: me, n: 0, live: sl }, Some((end - off) as usize), None);
        resp.add_header(Header::from_bytes("X-Content-Type-Options", "nosniff").unwrap());
        if req.respond(resp).is_ok() {
            app.slots.lock().unwrap_or_else(|p| p.into_inner()).sent(sl);
        }
    }
}
/// Envois abandonnes (6 h sans rien recevoir) et fichiers dont le groupe a ete supprime.
pub fn cleanup(app: &App) {
    let c = app.db.lock().unwrap_or_else(|p| p.into_inner());
    let old: Vec<i64> = c.prepare("SELECT id FROM drive WHERE status='uploading' AND updated<?1").and_then(|mut s| s.query_map([now() - 6 * 3600], |r| r.get(0)).map(|it| it.filter_map(|x| x.ok()).collect())).unwrap_or_default();
    for id in old {
        drop_item(app, &c, id);
    }
    // suppressions prevues : date choisie par l'admin, ou mod plus utilise
    let t = now();
    let due: Vec<(i64, bool)> = c
        .prepare("SELECT id,del_at,keep,MAX(used,updated) FROM drive WHERE status='ready'")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)?, r.get::<_, bool>(2)?, r.get::<_, i64>(3)?))).map(|it| it.filter_map(|x| x.ok()).collect::<Vec<(i64, i64, bool, i64)>>()))
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, d, k, u)| { let l = leaves(&c, *d, *k, *u); l > 0 && l <= t })
        .map(|(i, d, ..)| (i, d > 0 && d <= t))
        .collect();
    let who = members_of(&c, &due.iter().map(|d| d.0).collect::<Vec<_>>());
    for (id, plan) in due {
        gone(app, &c, id, if plan { "programmé" } else { "plus utilisé" });
    }
    let _ = c.execute("DELETE FROM drive_log WHERE at<?1", [t - 90 * 86400]);
    bump(app, &who);
    // si la base ne repond pas, on ne supprime rien
    let Ok(live) = c.prepare("SELECT id FROM drive").and_then(|mut s| s.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<std::collections::HashSet<i64>>>()) else { return };
    for e in std::fs::read_dir(dir(app)).into_iter().flatten().flatten() {
        let p = e.path();
        // assemblage interrompu par un arret du serveur
        if p.extension().map_or(false, |x| x == "new") && p.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(false, |d| d.as_secs() > 3600) {
            let _ = std::fs::remove_file(&p);
            continue;
        }
        if p.extension().map_or(true, |x| x != "zip") {
            continue;
        }
        if let Some(id) = p.file_stem().and_then(|x| x.to_str()).and_then(|x| x.parse::<i64>().ok()) {
            if !live.contains(&id) {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

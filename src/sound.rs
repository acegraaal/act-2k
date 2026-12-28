//! Son des voitures. Un son = un fichier .bank et la liste de ses evenements (GUIDs.txt), dans le dossier sfx de la voiture.
//! L'app garde l'original hors du jeu, range les sons ajoutes dans sa bibliotheque et adapte les noms a la voiture.
//! Rien de tout ca n'est dans data.acd.

use crate::util::{latin1_decode, latin1_encode};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;

/// taille max d'un son, et de tout ce qu'on lit dans une archive
const MAX_BANK: u64 = 400 << 20;
const MAX_ALL: u64 = 900 << 20;
pub const MAX_UP: usize = 700_000_000;
/// nom de voiture neutre dans la bibliotheque
const ANY: &str = "@voiture@";
/// evenements qui existent dehors et dans le cockpit
const PAIRS: [&str; 3] = ["engine", "gear", "backfire"];

fn e2s(e: std::io::Error) -> String {
    match e.raw_os_error() {
        Some(32) | Some(33) if cfg!(windows) => "le fichier son est utilisé : ferme Assetto Corsa et réessaie".into(),
        Some(112) if cfg!(windows) => "plus assez de place sur le disque".into(),
        Some(5) if cfg!(windows) => "Windows refuse l'accès au dossier du jeu : ferme Assetto Corsa et réessaie".into(),
        _ => e.to_string(),
    }
}
fn sha(b: &[u8]) -> String {
    sha1_smol::Sha1::from(b).digest().to_string()
}
fn is_bank(b: &[u8]) -> bool {
    b.len() > 64 && &b[..4] == b"RIFF" && &b[8..12] != b"WAVE"
}
/// ecriture complete a cote, puis remplacement : jamais de fichier a moitie ecrit
fn put(p: &Path, b: &[u8]) -> R<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(e2s)?;
    }
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(".actuner_tmp");
    let t = p.with_file_name(n);
    let r = fs::write(&t, b).and_then(|_| fs::rename(&t, p)).map_err(e2s);
    if r.is_err() {
        let _ = fs::remove_file(&t);
    }
    r
}
fn text(b: &[u8]) -> String {
    match b {
        [0xEF, 0xBB, 0xBF, r @ ..] => latin1_decode(r),
        [0xFF, 0xFE, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        _ => latin1_decode(b),
    }
}

// --------------------------------------------------------------------------- //
//  GUIDs.txt
// --------------------------------------------------------------------------- //
/// « {guid} event:/cars/<nom>/engine_ext » -> (guid, genre, chemin)
fn line(l: &str) -> Option<(&str, &str)> {
    let l = l.trim();
    let e = l.find('}')?;
    let p = l[e + 1..].trim();
    (l.starts_with('{') && (30..=40).contains(&e) && p.contains(":/")).then(|| (&l[..=e], p))
}
/// nom de voiture et evenement d'un chemin « event:/cars/<nom>/<evenement> »
fn car_event(p: &str) -> Option<(&str, &str)> {
    let r = p.get(..12).filter(|h| h.eq_ignore_ascii_case("event:/cars/")).map(|_| &p[12..])?;
    r.split_once('/').filter(|(c, e)| !c.is_empty() && !e.is_empty())
}
fn names(g: &str) -> Vec<String> {
    let mut o: Vec<String> = vec![];
    for (_, p) in g.lines().filter_map(line) {
        if let Some((c, _)) = car_event(p) {
            if !o.iter().any(|x| x.eq_ignore_ascii_case(c)) {
                o.push(c.into());
            }
        }
    }
    o
}
/// Les lignes de la voiture `from`, au nom de `to`. Les lignes communes (bus, vca, banque commune) restent, celles des autres voitures partent.
fn rename(g: &str, from: &str, to: &str) -> String {
    let mut o = String::new();
    for (id, p) in g.lines().filter_map(line) {
        let new = if let Some((c, e)) = car_event(p) {
            if !c.eq_ignore_ascii_case(from) {
                continue;
            }
            format!("event:/cars/{to}/{e}")
        } else if let Some(b) = p.get(..6).filter(|h| h.eq_ignore_ascii_case("bank:/")).map(|_| &p[6..]) {
            if b.eq_ignore_ascii_case(from) {
                format!("bank:/{to}")
            } else if b.to_lowercase().starts_with("common") || b.to_lowercase().starts_with("master") {
                p.to_string()
            } else {
                continue;
            }
        } else if p.to_lowercase().starts_with("event:/") {
            continue;
        } else {
            p.to_string()
        };
        o += &format!("{id} {new}\r\n");
    }
    o
}
fn events(g: &str) -> Vec<String> {
    let mut o: Vec<String> = g.lines().filter_map(line).filter_map(|(_, p)| car_event(p)).map(|(_, e)| e.to_lowercase()).collect();
    o.sort();
    o.dedup();
    o
}
/// Meme son dehors et dans le cockpit : « ext » = celui de dehors partout, « int » = celui du cockpit partout
fn cabin(g: &str, mode: &str) -> String {
    let (from, to) = match mode {
        "ext" => ("_ext", "_int"),
        "int" => ("_int", "_ext"),
        _ => return g.into(),
    };
    let find = |ev: &str| g.lines().filter_map(line).find(|(_, p)| car_event(p).map_or(false, |(_, e)| e.eq_ignore_ascii_case(ev))).map(|(id, _)| id.to_string());
    let mut o = String::new();
    for (id, p) in g.lines().filter_map(line) {
        let ev = car_event(p).map(|(_, e)| e.to_lowercase()).unwrap_or_default();
        let other = PAIRS.iter().find(|k| ev == format!("{k}{to}")).and_then(|k| find(&format!("{k}{from}")));
        o += &format!("{} {p}\r\n", other.as_deref().unwrap_or(id));
    }
    o
}

// --------------------------------------------------------------------------- //
//  Fichiers d'une voiture
// --------------------------------------------------------------------------- //
fn dir_ci(d: &Path, n: &str) -> Option<PathBuf> {
    fs::read_dir(d).ok()?.flatten().find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(n)).map(|e| e.path())
}
fn sfx(car: &Path) -> PathBuf {
    dir_ci(car, "sfx").unwrap_or_else(|| car.join("sfx"))
}
fn id_of(car: &Path) -> String {
    car.file_name().unwrap_or_default().to_string_lossy().to_string()
}
pub fn live_bank(car: &Path) -> Option<PathBuf> {
    dir_ci(&sfx(car), &format!("{}.bank", id_of(car))).filter(|p| p.is_file())
}
fn live_guids(car: &Path) -> Option<PathBuf> {
    dir_ci(&sfx(car), "GUIDs.txt").filter(|p| p.is_file())
}
fn global_guids(ac: &Path) -> String {
    dir_ci(&ac.join("content").join("sfx"), "GUIDs.txt").and_then(|p| fs::read(p).ok()).map(|b| text(&b)).unwrap_or_default()
}
/// Voitures du jeu de base et de ses DLC : le jeu liste lui-meme leurs sons dans content/sfx/GUIDs.txt.
/// Un mod range les siens dans son propre dossier. None : fichier absent.
pub fn game_cars(ac: &Path) -> Option<std::collections::HashSet<String>> {
    let o: std::collections::HashSet<String> = global_guids(ac).to_lowercase().lines().filter_map(|l| Some(l.split_once("event:/cars/")?.1.split('/').next()?.trim().to_string())).filter(|x| !x.is_empty()).collect();
    (!o.is_empty()).then_some(o)
}
fn keep(root: &Path, id: &str) -> PathBuf {
    root.join("backups").join(id).join("son")
}
fn state(root: &Path, id: &str) -> Value {
    fs::read(keep(root, id).join("son.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(|v: &Value| v.is_object()).unwrap_or(Value::Null)
}
fn save_state(root: &Path, id: &str, v: &Value) -> R<()> {
    put(&keep(root, id).join("son.json"), &serde_json::to_vec_pretty(v).unwrap_or_default())
}
fn stamp(p: Option<PathBuf>) -> String {
    let Some(m) = p.and_then(|p| p.metadata().ok()) else { return "-".into() };
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
    format!("{}/{t}", m.len())
}
/// Etat du son de la voiture. Si le mod a ete reinstalle par-dessus, son son redevient l'original.
fn current(root: &Path, car: &Path) -> Value {
    let id = id_of(car);
    let mut st = state(root, &id);
    if st.is_null() {
        return st;
    }
    let live = live_bank(car);
    let now = stamp(live.clone());
    if st["stamp"].as_str() != Some(&now) {
        let h = live.and_then(|p| fs::read(p).ok()).map(|b| sha(&b)).unwrap_or_default();
        if st["sha"].as_str() != Some(&h) {
            let k = keep(root, &id);
            let old = k.with_file_name("son_ancien");
            let _ = fs::remove_dir_all(&old);
            let _ = fs::rename(&k, &old);
            return Value::Null;
        }
        st["stamp"] = json!(now);
        let _ = save_state(root, &id, &st);
    }
    st
}
/// (bank, GUIDs) d'origine : la copie gardee si l'app a change le son, sinon les fichiers en place
fn original(root: &Path, car: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let st = current(root, car);
    if st.is_null() {
        return (live_bank(car), live_guids(car));
    }
    let k = keep(root, &id_of(car));
    let bank = if st["own_bank"].as_bool() == Some(true) { live_bank(car) } else { Some(k.join("origine.bank")).filter(|p| p.is_file()) };
    (bank, Some(k.join("GUIDs.txt")).filter(|p| p.is_file()))
}
/// Pour l'envoi a un ami : Some(...) si le son en place n'est pas celui du mod
pub fn to_send(root: &Path, car: &Path) -> Option<(Option<PathBuf>, Option<PathBuf>)> {
    (!current(root, car).is_null()).then(|| original(root, car))
}
/// Est-ce un fichier remplace par l'app ? (chemin relatif a la voiture)
pub fn is_ours(id: &str, rel: &str) -> bool {
    let r = rel.to_lowercase();
    r == "sfx/guids.txt" || r == format!("sfx/{}.bank", id.to_lowercase())
}

/// Lignes GUIDs de la voiture, a son nom : son propre fichier, sinon la liste commune du jeu
fn guids_for(ac: &Path, g: Option<&Path>, stem: &str, to: &str) -> String {
    let own = g.and_then(|p| fs::read(p).ok()).map(|b| text(&b)).unwrap_or_default();
    pick_guids(&own, stem, to).or_else(|| pick_guids(&global_guids(ac), stem, to)).unwrap_or_default()
}
fn pick_guids(g: &str, stem: &str, to: &str) -> Option<String> {
    let n = names(g);
    let from = n.iter().find(|x| x.eq_ignore_ascii_case(stem)).or(if n.len() == 1 { n.first() } else { None })?;
    Some(rename(g, from, to))
}

/// Met un son en place. `src` : (bank, GUIDs au nom ANY, description) ; None = garder le son actuel, changer seulement le cockpit
fn place(root: &Path, ac: &Path, car: &Path, src: Option<(Vec<u8>, String, Value)>, mode: Option<&str>) -> R<()> {
    let id = id_of(car);
    let st = current(root, car);
    let k = keep(root, &id);
    let mode = mode.map(String::from).unwrap_or_else(|| st["cabin"].as_str().unwrap_or("").into());
    if src.is_none() && mode.is_empty() && (st.is_null() || st["own_bank"].as_bool() == Some(true)) {
        return restore(root, car);
    }
    let (obank, oguids) = original(root, car);
    // 1. l'original d'abord, en lieu sur
    let own = st["own_bank"].as_bool().unwrap_or(true);
    if st.is_null() {
        let _ = fs::remove_dir_all(&k);
        fs::create_dir_all(&k).map_err(e2s)?;
        if let Some(g) = &oguids {
            fs::copy(g, k.join("GUIDs.txt")).map_err(e2s)?;
        }
    }
    if src.is_some() && own {
        if let Some(b) = &obank {
            let to = k.join("origine.bank");
            let n = fs::copy(b, &to).map_err(e2s)?;
            if n != b.metadata().map_err(e2s)?.len() {
                return Err("la copie du son d'origine a échoué : rien n'a été changé".into());
            }
        }
    }
    // 2. la liste des evenements
    let (guids, info) = match &src {
        Some((_, g, i)) => (g.clone(), i.clone()),
        None if st.is_null() || own => (guids_for(ac, oguids.as_deref(), &id, ANY), Value::Null),
        None => (st["guids"].as_str().unwrap_or("").into(), st["info"].clone()),
    };
    if events(&guids).is_empty() {
        if st.is_null() {
            let _ = fs::remove_dir_all(&k);
        }
        return Err("impossible de lire la liste des sons de cette voiture (GUIDs.txt)".into());
    }
    let d = sfx(car);
    let mut s = json!({"v": 1, "info": info, "guids": guids, "cabin": mode, "had_bank": obank.is_some()});
    // l'etat est ecrit AVANT les fichiers du jeu : meme si l'app s'arrete au milieu, l'original est retrouve
    if let Some((b, _, _)) = &src {
        s["own_bank"] = json!(false);
        s["sha"] = json!(sha(b));
        s["stamp"] = json!("");
        let before = state(root, &id);
        save_state(root, &id, &s)?;
        let p = live_bank(car).unwrap_or_else(|| d.join(format!("{id}.bank")));
        if let Err(e) = put(&p, b) {
            // rien n'a bouge dans le jeu : on revient a l'etat d'avant
            if before.is_null() { let _ = fs::remove_dir_all(&k); } else { let _ = save_state(root, &id, &before); }
            return Err(e);
        }
    } else {
        s["own_bank"] = json!(own);
        s["sha"] = if st.is_null() { json!(live_bank(car).and_then(|p| fs::read(p).ok()).map(|b| sha(&b)).unwrap_or_default()) } else { st["sha"].clone() };
    }
    s["stamp"] = json!(stamp(live_bank(car)));
    save_state(root, &id, &s)?;
    let g = cabin(&guids, &mode).replace(ANY, &id);
    put(&live_guids(car).unwrap_or_else(|| d.join("GUIDs.txt")), &latin1_encode(&g).unwrap_or_else(|_| g.clone().into_bytes()))
}

/// Remet le son d'origine et oublie le reste
pub fn restore(root: &Path, car: &Path) -> R<()> {
    let id = id_of(car);
    let st = current(root, car);
    if st.is_null() {
        return Ok(());
    }
    let k = keep(root, &id);
    let d = sfx(car);
    if st["own_bank"].as_bool() != Some(true) {
        let o = k.join("origine.bank");
        if o.is_file() {
            put(&live_bank(car).unwrap_or_else(|| d.join(format!("{id}.bank"))), &fs::read(&o).map_err(e2s)?)?;
        } else if st["had_bank"].as_bool() == Some(true) {
            return Err("la copie du son d'origine a disparu : réinstalle le mod, ou vérifie les fichiers du jeu dans Steam".into());
        } else if let Some(p) = live_bank(car) {
            fs::remove_file(p).map_err(e2s)?;
        }
    }
    let g = k.join("GUIDs.txt");
    if g.is_file() {
        put(&live_guids(car).unwrap_or_else(|| d.join("GUIDs.txt")), &fs::read(&g).map_err(e2s)?)?;
    } else if let Some(p) = live_guids(car) {
        fs::remove_file(p).map_err(e2s)?;
    }
    let _ = fs::remove_dir(&d); // seulement s'il est vide
    fs::remove_dir_all(&k).map_err(e2s)
}

// --------------------------------------------------------------------------- //
//  Bibliotheque
// --------------------------------------------------------------------------- //
fn lib(root: &Path) -> PathBuf {
    root.join("sons")
}
fn key_ok(k: &str) -> bool {
    k.len() == 16 && k.chars().all(|c| c.is_ascii_hexdigit())
}
/// Un son de la bibliotheque a mettre dans un groupe : (nom, voiture prevue par le mod, dossier)
pub fn shared(root: &Path, key: &str) -> Option<(String, String, PathBuf)> {
    let d = lib(root).join(key);
    let v: Value = key_ok(key).then(|| fs::read(d.join("info.json")).ok()).flatten().and_then(|b| serde_json::from_slice(&b).ok())?;
    (d.join("son.bank").is_file() && d.join("GUIDs.txt").is_file()).then(|| (v["name"].as_str().unwrap_or("Son").to_string(), v["from"].as_str().filter(|f| *f != "groupe").unwrap_or("").to_string(), d))
}
/// Une archive deposee dans un groupe qui n'est qu'un son : elle rejoint la bibliotheque. None : aucun son dedans.
pub fn from_archive(root: &Path, ac: &Path, f: &Path, name: &str) -> Option<R<Vec<Value>>> {
    if f.metadata().ok()?.len() > MAX_UP as u64 {
        return None;
    }
    let l = open_any(name, &fs::read(f).ok()?).ok()?;
    l.iter().any(|(n, _)| n.to_lowercase().ends_with(".bank")).then(|| ingest(root, ac, name, l))
}
/// Son telecharge depuis un groupe. Tout est reverifie : le fichier vient de quelqu'un d'autre.
pub fn from_group(root: &Path, zip: &Path, key: &str, name: &str) -> R<PathBuf> {
    let bad = || "son reçu illisible".to_string();
    let l = open_zip(std::io::BufReader::new(fs::File::open(zip).map_err(e2s)?), false)?;
    let b = l.iter().find(|(n, b)| n.to_lowercase().ends_with(".bank") && is_bank(b) && b.len() as u64 <= MAX_BANK).ok_or_else(bad)?;
    let g = l.iter().find(|(n, _)| n.to_lowercase().ends_with(".txt")).map(|(_, b)| text(b)).ok_or_else(bad)?;
    let g = pick_guids(&g.replace(ANY, "voiture"), "voiture", ANY).filter(|g| !events(g).is_empty()).ok_or_else(bad)?;
    let n: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
    let a = add(root, if n.trim().is_empty() { "Son" } else { n.trim() }, "groupe", &b.1, &g)?;
    if a["key"].as_str() != Some(key) {
        return Err(bad());
    }
    Ok(lib(root).join(key))
}

/// Sons de la bibliotheque poses en ce moment : dossier de la voiture -> cle du son
pub fn used(root: &Path) -> Value {
    let l = fs::read_dir(root.join("backups")).into_iter().flatten().flatten().filter_map(|e| {
        let id = e.file_name().to_string_lossy().to_string();
        let k = state(root, &id)["info"]["key"].as_str()?.to_string();
        Some((id, json!(k)))
    });
    Value::Object(l.collect())
}
pub fn library(root: &Path) -> Value {
    let mut o: Vec<Value> = fs::read_dir(lib(root)).into_iter().flatten().flatten().filter_map(|e| {
        let k = e.file_name().to_string_lossy().to_string();
        let mut v: Value = serde_json::from_slice(&fs::read(e.path().join("info.json")).ok()?).ok()?;
        if !key_ok(&k) || !e.path().join("son.bank").is_file() {
            return None;
        }
        v["key"] = json!(k);
        Some(v)
    }).collect();
    o.sort_by_key(|v| std::cmp::Reverse(v["added"].as_u64().unwrap_or(0)));
    json!(o)
}
fn add(root: &Path, name: &str, stem: &str, bank: &[u8], guids: &str) -> R<Value> {
    let k = sha(&[bank, guids.as_bytes()].concat())[..16].to_string();
    let d = lib(root).join(&k);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut v = json!({"name": name, "from": stem, "events": events(guids), "size": bank.len(), "added": t});
    if !d.join("info.json").is_file() {
        put(&d.join("son.bank"), bank)?;
        put(&d.join("GUIDs.txt"), guids.as_bytes())?;
        put(&d.join("info.json"), &serde_json::to_vec_pretty(&v).unwrap_or_default())?;
    } else if let Some(old) = fs::read(d.join("info.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        v = old;
    }
    v["key"] = json!(k);
    Ok(v)
}
pub fn remove(root: &Path, k: &str) -> R<()> {
    if !key_ok(k) {
        return Err("son introuvable".into());
    }
    fs::remove_dir_all(lib(root).join(k)).map_err(e2s)
}
pub fn rename_sound(root: &Path, k: &str, name: &str) -> R<()> {
    let name: String = name.trim().chars().filter(|c| !c.is_control()).take(80).collect();
    if !key_ok(k) || name.is_empty() {
        return Err("donne un nom au son".into());
    }
    let p = lib(root).join(k).join("info.json");
    let mut v: Value = fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or("son introuvable")?;
    v["name"] = json!(name);
    put(&p, &serde_json::to_vec_pretty(&v).unwrap_or_default())
}

// --------------------------------------------------------------------------- //
//  Archives et fichiers deposes
// --------------------------------------------------------------------------- //
fn leaf(n: &str) -> &str {
    n.rsplit(['/', '\\']).next().unwrap_or(n)
}
fn wanted(n: &str) -> bool {
    let l = leaf(n).to_lowercase();
    !l.starts_with("._") && ((l.ends_with(".bank") && !l.ends_with(".strings.bank")) || (l.starts_with("guid") && l.ends_with(".txt")))
}
fn is_archive(n: &str) -> bool {
    let l = n.to_lowercase();
    [".zip", ".7z", ".rar"].iter().any(|x| l.ends_with(x))
}
fn read_max(r: &mut dyn Read, total: &mut u64) -> R<Vec<u8>> {
    let mut b = vec![];
    r.take(MAX_BANK + 1).read_to_end(&mut b).map_err(|e| format!("archive abîmée ({e})"))?;
    *total += b.len() as u64;
    if b.len() as u64 > MAX_BANK || *total > MAX_ALL {
        return Err("fichier son trop gros".into());
    }
    Ok(b)
}
fn open_zip<T: Read + std::io::Seek>(r: T, only_names: bool) -> R<Vec<(String, Vec<u8>)>> {
    let mut z = zip::ZipArchive::new(r).map_err(|_| "ce zip est abîmé : retélécharge-le")?;
    let (mut o, mut tot) = (vec![], 0u64);
    for i in 0..z.len() {
        let useful = z.name_for_index(i).and_then(|n| n.ok()).map_or(false, |n| wanted(&n));
        let mut f = match z.by_index(i) {
            Ok(f) => f,
            Err(e) => {
                // une entree illisible sans rapport avec le son ne bloque rien
                if useful {
                    return Err(if e.to_string().to_lowercase().contains("password") { "ce zip est protégé par un mot de passe : ouvre-le et dépose les fichiers".into() } else { "ce zip utilise un format spécial : ouvre-le et dépose les fichiers .bank et GUIDs.txt".into() });
                }
                continue;
            }
        };
        let Ok(n) = f.name().map(|n| n.to_string()) else { continue };
        if f.is_dir() || !wanted(&n) {
            continue;
        }
        let b = if only_names { vec![] } else { read_max(&mut f, &mut tot)? };
        o.push((n, b));
    }
    Ok(o)
}
fn open_7z<T: Read + std::io::Seek>(r: T, only_names: bool) -> R<Vec<(String, Vec<u8>)>> {
    let bad = || "ce 7z ne s'ouvre pas (abîmé ou protégé) : ouvre-le et dépose les fichiers .bank et GUIDs.txt".to_string();
    let mut z = sevenz_rust2::ArchiveReader::new(r, sevenz_rust2::Password::empty()).map_err(|_| bad())?;
    if only_names {
        return Ok(z.archive().files.iter().filter(|f| !f.is_directory() && wanted(f.name())).map(|f| (f.name().to_string(), vec![])).collect());
    }
    let (mut o, mut tot, mut err) = (vec![], 0u64, None);
    let r = z.for_each_entries(|f, rd| {
        if f.is_directory() || !wanted(f.name()) {
            // archive d'un seul bloc : il faut derouler ce qu'on saute
            std::io::copy(rd, &mut std::io::sink())?;
            return Ok(true);
        }
        match read_max(rd, &mut tot) {
            Ok(b) => o.push((f.name().to_string(), b)),
            Err(e) => {
                err = Some(e);
                return Ok(false);
            }
        }
        Ok(true)
    });
    if let Some(e) = err {
        return Err(e);
    }
    r.map_err(|_| bad())?;
    Ok(o)
}
/// Les .rar : avec WinRAR, 7-Zip ou l'outil de Windows, seulement les fichiers utiles, dans un dossier a part
fn open_rar(p: &Path) -> R<Vec<(String, Vec<u8>)>> {
    use std::process::{Command, Stdio};
    let d = std::env::temp_dir().join(format!("actuner_rar_{}_{}", std::process::id(), stamp(Some(p.to_path_buf())).replace('/', "_")));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).map_err(e2s)?;
    struct Clean(PathBuf);
    impl Drop for Clean {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _c = Clean(d.clone());
    let pf: Vec<PathBuf> = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).map(PathBuf::from).collect();
    let mut cmds: Vec<Command> = vec![];
    for b in &pf {
        let u = b.join("WinRAR").join("UnRAR.exe");
        if u.is_file() {
            let mut c = Command::new(u);
            let mut to = d.clone().into_os_string();
            to.push(std::path::MAIN_SEPARATOR_STR);
            c.args(["x", "-y", "-o+", "-p-", "-inul", "-r"]).arg(p).args(["*.bank", "GUID*.txt"]).arg(to);
            cmds.push(c);
        }
        let z = b.join("7-Zip").join("7z.exe");
        if z.is_file() {
            let mut c = Command::new(z);
            let mut to = std::ffi::OsString::from("-o");
            to.push(&d);
            c.args(["x", "-y", "-p-", "-r"]).arg(to).arg(p).args(["*.bank", "GUID*.txt"]);
            cmds.push(c);
        }
    }
    // Windows 11 sait lire les .rar
    let tar = std::env::var_os("SystemRoot").map(|w| PathBuf::from(w).join("System32").join("tar.exe")).unwrap_or_else(|| "bsdtar".into());
    let mut c = Command::new(tar);
    c.arg("-xf").arg(p).arg("-C").arg(&d).args(["--include", "*.bank", "--include", "*GUID*.txt", "--include", "*guid*.txt"]);
    cmds.push(c);
    for mut c in cmds {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // sans fenetre noire
        }
        let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let (mut o, mut tot, mut st) = (vec![], 0u64, vec![d.clone()]);
        while let Some(x) = st.pop() {
            for e in fs::read_dir(&x).into_iter().flatten().flatten() {
                let Ok(t) = e.file_type() else { continue };
                let q = e.path();
                if t.is_dir() {
                    st.push(q);
                } else if t.is_file() {
                    let rel = q.strip_prefix(&d).unwrap_or(&q).to_string_lossy().replace('\\', "/");
                    if wanted(&rel) {
                        o.push((rel, read_max(&mut fs::File::open(&q).map_err(e2s)?, &mut tot)?));
                    }
                }
            }
        }
        if o.iter().any(|(n, _)| n.to_lowercase().ends_with(".bank")) {
            return Ok(o);
        }
    }
    Err("l'app n'a pas pu ouvrir ce .rar : ouvre-le toi-même et dépose les fichiers .bank et GUIDs.txt".into())
}
fn title(n: &str) -> String {
    let b = leaf(n);
    let b = b.rsplit_once('.').map(|x| x.0).unwrap_or(b);
    let t = b.replace(['_', '+'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    t.chars().filter(|c| !c.is_control()).take(80).collect()
}

/// Trouve les sons dans des fichiers et les range dans la bibliotheque
fn ingest(root: &Path, ac: &Path, name: &str, files: Vec<(String, Vec<u8>)>) -> R<Vec<Value>> {
    let banks: Vec<&(String, Vec<u8>)> = files.iter().filter(|(n, _)| n.to_lowercase().ends_with(".bank")).collect();
    if banks.is_empty() {
        return Err("aucun son trouvé dedans : il faut un fichier .bank".into());
    }
    let real: Vec<_> = banks.iter().filter(|(n, _)| !["common", "master bank", "master"].contains(&title(n).to_lowercase().as_str())).collect();
    if real.is_empty() {
        return Err("c'est un pack de sons général du jeu (common.bank), pas le son d'une voiture".into());
    }
    let dir = |n: &str| n[..n.len() - leaf(n).len()].to_string();
    let txts: Vec<(String, String)> = files.iter().filter(|(n, _)| n.to_lowercase().ends_with(".txt")).map(|(n, b)| (dir(n), text(b))).collect();
    let (mut out, mut err) = (vec![], String::new());
    for (n, b) in real.iter().map(|x| (&x.0, &x.1)) {
        let stem = leaf(n)[..leaf(n).len() - 5].to_string();
        if !is_bank(b) {
            err = format!("{} n'est pas un fichier son du jeu (abîmé ou d'un autre jeu)", leaf(n));
            continue;
        }
        // la liste a cote du .bank, sinon celle qui parle de ce son, sinon la seule du zip
        let near = txts.iter().filter(|(d, _)| *d == dir(n)).find_map(|(_, g)| pick_guids(g, &stem, ANY));
        let named = || txts.iter().find_map(|(_, g)| names(g).iter().any(|x| x.eq_ignore_ascii_case(&stem)).then(|| pick_guids(g, &stem, ANY)).flatten());
        let alone = || if txts.len() == 1 && real.len() == 1 { pick_guids(&txts[0].1, &stem, ANY) } else { None };
        // pas de liste : la voiture prevue par le mod est peut-etre installee, ou c'est une voiture du jeu
        let known = || {
            let c = dir_ci(&ac.join("content").join("cars"), &stem)?;
            let g = guids_for(ac, original(root, &c).1.as_deref(), &stem, ANY);
            (!g.is_empty()).then_some(g)
        };
        let g = near.or_else(named).or_else(alone).or_else(known).or_else(|| pick_guids(&global_guids(ac), &stem, ANY).filter(|_| names(&global_guids(ac)).iter().any(|x| x.eq_ignore_ascii_case(&stem))));
        match g.filter(|g| !events(g).is_empty()) {
            Some(g) => out.push(add(root, &if real.len() > 1 { title(&stem) } else { title(name) }, &stem, b, &g)?),
            None => err = format!("il manque le fichier GUIDs.txt pour {} : sans lui la voiture serait muette", leaf(n)),
        }
    }
    if out.is_empty() {
        return Err(err);
    }
    Ok(out)
}
fn open_any(name: &str, data: &[u8]) -> R<Vec<(String, Vec<u8>)>> {
    if data.starts_with(b"PK") {
        open_zip(std::io::Cursor::new(data), false)
    } else if data.starts_with(b"7z\xBC\xAF\x27\x1C") {
        open_7z(std::io::Cursor::new(data), false)
    } else if data.starts_with(b"Rar!") {
        let mut r = [0u8; 8];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut r);
        let p = std::env::temp_dir().join(format!("actuner_{}.rar", sha(&r)));
        fs::write(&p, data).map_err(e2s)?;
        let o = open_rar(&p);
        let _ = fs::remove_file(&p);
        o
    } else {
        Err(format!("{} : format non reconnu (zip, 7z, rar, ou .bank avec son GUIDs.txt)", leaf(name)))
    }
}
/// Corps : taille de l'en-tete (4 octets), en-tete {files:[{name,size}]}, puis les fichiers a la suite
pub fn import(root: &Path, ac: &Path, body: &[u8]) -> R<Value> {
    let bad = || "Requête invalide.".to_string();
    let n = u32::from_le_bytes(body.get(..4).ok_or_else(bad)?.try_into().unwrap()) as usize;
    let head: Value = serde_json::from_slice(body.get(4..4usize.saturating_add(n)).ok_or_else(bad)?).map_err(|_| bad())?;
    let mut rest = &body[4 + n..];
    let mut loose = vec![];
    let (mut out, mut err): (Vec<Value>, _) = (vec![], None);
    for f in head["files"].as_array().ok_or_else(bad)? {
        let (name, size) = (f["name"].as_str().unwrap_or("").to_string(), f["size"].as_u64().unwrap_or(u64::MAX) as usize);
        let b = rest.get(..size).ok_or_else(bad)?;
        rest = &rest[size..];
        if wanted(&name) {
            loose.push((name, b.to_vec()));
        } else {
            match open_any(&name, b).and_then(|l| ingest(root, ac, &name, l)) {
                Ok(l) => out.extend(l),
                Err(e) => err = Some(e),
            }
        }
    }
    if !loose.is_empty() {
        let name = loose.iter().find(|(n, _)| n.to_lowercase().ends_with(".bank")).map(|x| x.0.clone()).unwrap_or_default();
        match ingest(root, ac, &name, loose) {
            Ok(l) => out.extend(l),
            Err(e) => err = Some(e),
        }
    }
    if out.is_empty() {
        return Err(err.unwrap_or_else(|| "aucun son trouvé dedans : il faut un fichier .bank".into()));
    }
    Ok(json!({"added": out}))
}

/// Archives avec un son dans les telechargements de la semaine
pub fn downloads(dir: &Path) -> Vec<(PathBuf, String)> {
    let now = std::time::SystemTime::now();
    let mut l: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let m = e.metadata().ok()?;
        let t = m.modified().ok()?;
        let recent = now.duration_since(t).map_or(true, |d| d.as_secs() < 7 * 86400);
        (m.is_file() && recent && m.len() < MAX_UP as u64 && is_archive(&e.file_name().to_string_lossy())).then(|| (t, e.path()))
    }).collect();
    l.sort_by(|a, b| b.0.cmp(&a.0));
    l.truncate(40);
    l.into_iter().filter_map(|(_, p)| {
        let n = p.file_name()?.to_string_lossy().to_string();
        let low = n.to_lowercase();
        let has = |r: R<Vec<(String, Vec<u8>)>>| r.map_or(false, |v| v.iter().any(|(n, _)| n.to_lowercase().ends_with(".bank")));
        let ok = if low.ends_with(".zip") {
            fs::File::open(&p).map_or(false, |f| has(open_zip(std::io::BufReader::new(f), true)))
        } else if low.ends_with(".7z") {
            fs::File::open(&p).map_or(false, |f| has(open_7z(std::io::BufReader::new(f), true)))
        } else {
            // un .rar ne se lit pas sans l'ouvrir : on se fie a son nom
            ["sound", "son", "sfx", "audio"].iter().any(|k| low.contains(k))
        };
        ok.then_some((p, n))
    }).take(6).collect()
}
pub fn import_download(root: &Path, ac: &Path, dir: &Path, name: &str) -> R<Value> {
    // seulement un fichier de la liste, jamais un chemin envoye par la page
    let (p, n) = downloads(dir).into_iter().find(|(_, n)| n == name).ok_or("ce fichier n'est plus dans les téléchargements")?;
    let b = fs::read(&p).map_err(e2s)?;
    Ok(json!({"added": ingest(root, ac, &n, open_any(&n, &b)?)?}))
}

// --------------------------------------------------------------------------- //
//  Actions
// --------------------------------------------------------------------------- //
pub fn install(root: &Path, ac: &Path, car: &Path, key: &str) -> R<()> {
    if !key_ok(key) {
        return Err("son introuvable".into());
    }
    let d = lib(root).join(key);
    let b = fs::read(d.join("son.bank")).map_err(|_| "ce son n'est plus dans ta liste")?;
    let g = fs::read_to_string(d.join("GUIDs.txt")).map_err(|_| "ce son n'est plus dans ta liste")?;
    let i: Value = fs::read(d.join("info.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({}));
    place(root, ac, car, Some((b, g, json!({"name": i["name"], "key": key}))), None)
}
pub fn install_from(root: &Path, ac: &Path, car: &Path, from: &Path, name: &str) -> R<()> {
    let (b, g) = original(root, from);
    let fid = id_of(from);
    let b = b.and_then(|p| fs::read(p).ok()).filter(|b| is_bank(b)).ok_or("cette voiture n'a pas son propre son")?;
    let g = guids_for(ac, g.as_deref(), &fid, ANY);
    if events(&g).is_empty() {
        return Err("impossible de lire la liste des sons de cette voiture (GUIDs.txt)".into());
    }
    place(root, ac, car, Some((b, g, json!({"name": name, "car": fid}))), None)
}
pub fn set_cabin(root: &Path, ac: &Path, car: &Path, mode: &str) -> R<()> {
    if !["", "ext", "int"].contains(&mode) {
        return Err("choix inconnu".into());
    }
    place(root, ac, car, None, Some(mode))
}
pub fn info(root: &Path, ac: &Path, car: &Path) -> Value {
    let st = current(root, car);
    let g = if st.is_null() { guids_for(ac, live_guids(car).as_deref(), &id_of(car), ANY) } else { st["guids"].as_str().unwrap_or("").into() };
    json!({"bank": live_bank(car).is_some(), "custom": st["info"].clone(), "cabin": st["cabin"].as_str().unwrap_or(""), "events": events(&g)})
}

/// La voiture vient d'etre remplacee : un ancien etat qui ne correspond plus est mis de cote
pub fn check(root: &Path, car: &Path) {
    let _ = current(root, car);
}
/// Le mod est livre sans son : l'enlever la laisserait muette
pub fn none_of_its_own(root: &Path, car: &Path) -> bool {
    original(root, car).0.is_none()
}
/// Son ou cockpit change par l'app ?
pub fn changed(root: &Path, id: &str) -> bool {
    keep(root, id).join("son.json").is_file()
}

// --------------------------------------------------------------------------- //
//  Son joint a une voiture envoyee : <voiture>/actuner/son.json (+ son.bank)
// --------------------------------------------------------------------------- //
pub const PACK: &str = "actuner";
/// Fichiers a joindre : (nom, chemin). `vol` : volumes choisis. Vide si le son est celui du mod.
pub fn pack(root: &Path, car: &Path, vol: Value, tmp: &Path) -> R<Vec<(String, PathBuf)>> {
    let st = current(root, car);
    if st.is_null() && vol.as_object().map_or(true, |v| v.is_empty()) {
        return Ok(vec![]);
    }
    let mut o = vec![];
    let mut j = json!({"v": 1, "cabin": st["cabin"].as_str().unwrap_or(""), "vol": vol, "name": Value::Null});
    if !st.is_null() && st["own_bank"].as_bool() != Some(true) {
        j["name"] = json!(st["info"]["name"].as_str().unwrap_or("Son"));
        j["guids"] = st["guids"].clone();
        o.push((format!("{PACK}/son.bank"), live_bank(car).ok_or("le son de la voiture est introuvable")?));
    }
    fs::write(tmp, serde_json::to_vec(&j).unwrap_or_default()).map_err(e2s)?;
    o.push((format!("{PACK}/son.json"), tmp.to_path_buf()));
    Ok(o)
}
/// Son recu : range dans la bibliotheque, puis mis sur la voiture si elle est la. Rend les volumes a appliquer.
/// Tout est reverifie : le fichier vient de quelqu'un d'autre.
pub fn adopt(root: &Path, ac: &Path, dir: &Path, car: Option<&Path>, from: &str) -> R<Value> {
    let j: Value = fs::read(dir.join("son.json")).ok().filter(|b| b.len() < 4 << 20).and_then(|b| serde_json::from_slice(&b).ok()).ok_or("son reçu illisible")?;
    let mode = j["cabin"].as_str().filter(|m| ["ext", "int"].contains(m)).unwrap_or("").to_string();
    if let Some(n) = j["name"].as_str() {
        let b = fs::read(dir.join("son.bank")).map_err(|_| "le fichier son manque")?;
        let g = pick_guids(&j["guids"].as_str().unwrap_or("").replace(ANY, "voiture"), "voiture", ANY).filter(|g| !events(g).is_empty());
        let (true, Some(g)) = (is_bank(&b) && b.len() as u64 <= MAX_BANK, g) else { return Err("son reçu illisible".into()) };
        let n: String = n.chars().filter(|c| !c.is_control()).take(80).collect();
        let a = add(root, if n.trim().is_empty() { from } else { n.trim() }, from, &b, &g)?;
        if let Some(c) = car {
            place(root, ac, c, Some((b, g, json!({"name": a["name"], "key": a["key"]}))), Some(&mode))?;
        }
    } else if let (Some(c), false) = (car, mode.is_empty()) {
        set_cabin(root, ac, c, &mode)?;
    }
    Ok(j["vol"].clone())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub fn bank(x: u8) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0FEV FMT ".to_vec();
        b.extend(vec![x; 5000]);
        b
    }
    fn gid(n: u32) -> String {
        format!("{{{n:08x}-1111-2222-3333-444444444444}}")
    }
    pub fn guids(car: &str, n: u32) -> String {
        let ev = ["engine_ext", "engine_int", "backfire_ext", "backfire_int", "turbo"];
        let mut t = format!("{} bank:/common\r\n{} bus:/\r\n{} bank:/{car}\r\n", gid(1), gid(2), gid(n));
        for (i, e) in ev.iter().enumerate() {
            t += &format!("{} event:/cars/{car}/{e}\r\n", gid(n + 1 + i as u32));
        }
        t
    }
    fn setup(tag: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let t = std::env::temp_dir().join(format!("actuner_son_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let (root, ac) = (t.join("app"), t.join("ac"));
        let (a, b) = (ac.join("content/cars/Ma_Voiture"), ac.join("content/cars/ks_jeu"));
        put(&a.join("sfx/Ma_Voiture.bank"), &bank(1)).unwrap();
        put(&a.join("sfx/GUIDs.txt"), guids("Ma_Voiture", 100).as_bytes()).unwrap();
        put(&b.join("sfx/ks_jeu.bank"), &bank(2)).unwrap();
        put(&ac.join("content/sfx/GUIDs.txt"), (guids("ks_autre", 500) + &guids("ks_jeu", 200)).as_bytes()).unwrap();
        (root, ac, a, b)
    }
    fn zipped(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, b) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    pub fn body(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let h = json!({"files": files.iter().map(|(n, b)| json!({"name": n, "size": b.len()})).collect::<Vec<_>>()}).to_string();
        let mut o = (h.len() as u32).to_le_bytes().to_vec();
        o.extend(h.as_bytes());
        for (_, b) in files {
            o.extend(b);
        }
        o
    }
    fn rd(p: PathBuf) -> Vec<u8> {
        fs::read(p).unwrap()
    }

    #[test]
    fn zip_puis_origine() {
        let (root, ac, a, _) = setup("zip");
        let z = zipped(&[("Mon Mod/lisez.txt", b"x".to_vec()), ("Mon Mod/content/cars/autre/sfx/autre.bank", bank(9)), ("Mon Mod/content/cars/autre/sfx/GUIDs.txt", guids("autre", 300).into_bytes())]);
        let r = import(&root, &ac, &body(&[("Mon_Mod v2.zip", z)])).unwrap();
        assert_eq!(r["added"][0]["name"], "Mon Mod v2");
        install(&root, &ac, &a, r["added"][0]["key"].as_str().unwrap()).unwrap();
        assert_eq!(rd(a.join("sfx/Ma_Voiture.bank")), bank(9));
        let g = String::from_utf8(rd(a.join("sfx/GUIDs.txt"))).unwrap();
        assert!(g.contains("event:/cars/Ma_Voiture/engine_ext") && g.contains("bank:/Ma_Voiture") && g.contains("bank:/common") && !g.contains("autre"), "{g}");
        // un deuxieme son par-dessus ne perd pas l'original
        set_cabin(&root, &ac, &a, "ext").unwrap();
        let g = String::from_utf8(rd(a.join("sfx/GUIDs.txt"))).unwrap();
        assert!(g.contains(&format!("{} event:/cars/Ma_Voiture/engine_int", gid(301))), "{g}");
        assert!(to_send(&root, &a).unwrap().0.map(rd).unwrap() == bank(1));
        restore(&root, &a).unwrap();
        assert_eq!((rd(a.join("sfx/Ma_Voiture.bank")), rd(a.join("sfx/GUIDs.txt"))), (bank(1), guids("Ma_Voiture", 100).into_bytes()));
        assert!(to_send(&root, &a).is_none() && info(&root, &ac, &a)["custom"].is_null());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
    #[test]
    fn son_joint_a_la_voiture() {
        let (root, ac, a, b) = setup("joint");
        let t = root.parent().unwrap().join("tmp.json");
        assert!(pack(&root, &a, json!({}), &t).unwrap().is_empty());
        install_from(&root, &ac, &a, &b, "V8 du jeu").unwrap();
        set_cabin(&root, &ac, &a, "ext").unwrap();
        let l = pack(&root, &a, json!({"turbo": 1.5}), &t).unwrap();
        // chez l'ami : une autre installation, la meme voiture
        let (r2, ac2, c2, _) = setup("joint2");
        let d = c2.join(PACK);
        for (n, p) in &l {
            put(&c2.join(n), &fs::read(p).unwrap()).unwrap();
        }
        let v = adopt(&r2, &ac2, &d, Some(&c2), "Ma voiture").unwrap();
        assert_eq!(v["turbo"], 1.5);
        assert_eq!((rd(c2.join("sfx/Ma_Voiture.bank")), rd(c2.join("sfx/GUIDs.txt"))), (bank(2), rd(a.join("sfx/GUIDs.txt"))));
        assert_eq!(info(&r2, &ac2, &c2)["custom"]["name"], "V8 du jeu");
        restore(&r2, &c2).unwrap();
        assert_eq!(rd(c2.join("sfx/Ma_Voiture.bank")), bank(1));
        // fichier piege : refuse, rien ne bouge
        put(&d.join("son.bank"), b"nimporte quoi").unwrap();
        assert!(adopt(&r2, &ac2, &d, Some(&c2), "x").is_err() && rd(c2.join("sfx/Ma_Voiture.bank")) == bank(1));
        let _ = (fs::remove_dir_all(root.parent().unwrap()), fs::remove_dir_all(r2.parent().unwrap()));
    }
    #[test]
    fn voitures_du_jeu() {
        let (root, ac, _, _) = setup("kunos");
        let g = game_cars(&ac).unwrap();
        assert!(g.contains("ks_jeu") && g.contains("ks_autre") && !g.contains("ma_voiture"), "{g:?}");
        assert!(game_cars(&root).is_none());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
    #[test]
    fn voiture_du_jeu_et_cockpit() {
        let (root, ac, a, b) = setup("jeu");
        // une voiture du jeu n'a pas de GUIDs.txt : l'app prend ses lignes dans la liste commune
        install_from(&root, &ac, &a, &b, "Voiture du jeu").unwrap();
        let g = String::from_utf8(rd(a.join("sfx/GUIDs.txt"))).unwrap();
        assert!(g.contains(&format!("{} event:/cars/Ma_Voiture/turbo", gid(205))) && !g.contains("ks_"), "{g}");
        // dans l'autre sens : la source reste son original, meme si elle a ete changee
        install_from(&root, &ac, &b, &a, "Ma voiture").unwrap();
        assert_eq!(rd(b.join("sfx/ks_jeu.bank")), bank(1));
        restore(&root, &b).unwrap();
        assert!(!b.join("sfx/GUIDs.txt").exists() && rd(b.join("sfx/ks_jeu.bank")) == bank(2));
        // cockpit seul : le .bank ne bouge pas, et revenir a normal efface tout
        set_cabin(&root, &ac, &b, "int").unwrap();
        assert!(String::from_utf8(rd(b.join("sfx/GUIDs.txt"))).unwrap().contains(&format!("{} event:/cars/ks_jeu/engine_ext", gid(202))));
        // un son par-dessus un reglage de cockpit garde le vrai original
        install_from(&root, &ac, &b, &a, "x").unwrap();
        assert_eq!(info(&root, &ac, &b)["cabin"], "int");
        restore(&root, &b).unwrap();
        assert!(!b.join("sfx/GUIDs.txt").exists() && rd(b.join("sfx/ks_jeu.bank")) == bank(2));
        set_cabin(&root, &ac, &b, "int").unwrap();
        set_cabin(&root, &ac, &b, "").unwrap();
        assert!(!b.join("sfx/GUIDs.txt").exists() && !keep(&root, "ks_jeu").exists());
        // mod reinstalle par-dessus : son nouveau son devient l'original
        put(&a.join("sfx/Ma_Voiture.bank"), &bank(7)).unwrap();
        assert!(info(&root, &ac, &a)["custom"].is_null());
        restore(&root, &a).unwrap();
        assert_eq!(rd(a.join("sfx/Ma_Voiture.bank")), bank(7));
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
    #[test]
    fn fichiers_bizarres() {
        let (root, ac, _, _) = setup("bizarre");
        let im = |f: &[(&str, Vec<u8>)]| import(&root, &ac, &body(f));
        assert!(im(&[("a.zip", zipped(&[("readme.txt", vec![1])]))]).unwrap_err().contains(".bank"));
        assert!(im(&[("a.zip", zipped(&[("sfx/common.bank", bank(3))]))]).unwrap_err().contains("général"));
        assert!(im(&[("a.zip", zipped(&[("sfx/inconnue.bank", bank(3))]))]).unwrap_err().contains("GUIDs"));
        assert!(im(&[("a.zip", zipped(&[("sfx/x.bank", vec![0; 100]), ("sfx/GUIDs.txt", guids("x", 9).into_bytes())]))]).is_err());
        assert!(im(&[("a.zip", b"PK nimporte quoi".to_vec())]).is_err());
        assert!(import(&root, &ac, &[255, 255, 255, 255, 1]).is_err() && import(&root, &ac, &[]).is_err());
        // .bank seul d'une voiture du jeu, puis fichiers deposes sans zip, puis pack de deux sons
        assert_eq!(im(&[("ks_jeu.bank", bank(3))]).unwrap()["added"][0]["events"].as_array().unwrap().len(), 5);
        assert_eq!(im(&[("GUIDs.txt", guids("zz", 700).into_bytes()), ("zz.bank", bank(4))]).unwrap()["added"][0]["name"], "zz");
        let two = im(&[("pack.zip", zipped(&[("a/sfx/a.bank", bank(5)), ("a/sfx/GUIDs.txt", guids("a", 40).into_bytes()), ("b/sfx/b.bank", bank(6)), ("b/sfx/GUIDs.txt", guids("b", 60).into_bytes())]))]).unwrap();
        assert_eq!(two["added"].as_array().unwrap().len(), 2);
        let k = two["added"][0]["key"].as_str().unwrap().to_string();
        rename_sound(&root, &k, " V8 ").unwrap();
        assert!(library(&root).to_string().contains("\"V8\""));
        remove(&root, &k).unwrap();
        assert!(remove(&root, "../../..").is_err() && !library(&root).to_string().contains(&k));
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }
}

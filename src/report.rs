//! Signaler un bug : un seul .zip, cree sur ce PC, avec le texte, les fichiers choisis et l'etat de l'app.
//! Un joueur connecte peut ensuite l'envoyer au serveur (friends::send_report), sinon il transmet le fichier.
//! Jamais de jeton de connexion dedans.

use serde_json::Value;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const MAX: usize = 100_000_000;
const KEEP: usize = 20;
/// Programmes et scripts : un rapport passe de main en main, il ne doit rien contenir qui s'execute.
const REFUSED: [&str; 21] = ["exe", "dll", "bat", "cmd", "com", "msi", "msix", "ps1", "vbs", "vbe", "js", "jse", "wsf", "scr", "pif", "lnk", "reg", "hta", "cpl", "jar", "url"];

/// Rapport recu d'un autre joueur : un vrai zip, sans programme ni chemin qui sort du dossier.
pub fn check(data: &[u8]) -> Result<(), String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| "ce rapport n'est pas un fichier zip valide")?;
    if z.len() > 60 {
        return Err("ce rapport contient trop de fichiers".into());
    }
    let mut total = 0u64;
    for i in 0..z.len() {
        let f = z.by_index_raw(i).map_err(|_| "ce rapport est illisible")?;
        let n = f.name().map_err(|_| "ce rapport est illisible")?.to_string();
        total = total.saturating_add(f.size());
        let ext = n.trim_end_matches(['.', ' ']).rsplit('.').next().unwrap_or("").to_lowercase();
        if n.contains(['\\', ':']) || n.starts_with('/') || n.split('/').any(|p| p == "..") || REFUSED.contains(&ext.as_str()) {
            return Err("ce rapport contient un programme ou un nom de fichier interdit : il n'a pas été enregistré".into());
        }
    }
    if total > 1_000_000_000 { Err("ce rapport est trop gros une fois ouvert".into()) } else { Ok(()) }
}

fn clean(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let s: String = base.chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect();
    let s = s.trim_matches(['.', ' ']);
    // on garde la fin : c'est la que se trouve l'extension
    let n = s.chars().count();
    let s: String = s.chars().skip(n.saturating_sub(80)).collect();
    if s.is_empty() { "fichier".into() } else { s }
}

/// Nom d'un rapport cree par l'app, sans chemin
pub fn ours(f: &str) -> bool {
    f.starts_with("rapport-") && f.ends_with(".zip") && f.len() < 60 && f[8..f.len() - 4].chars().all(|c| c.is_ascii_digit() || c == '-')
}

/// Le chemin du dossier personnel contient le nom de l'utilisateur : il est retire des textes.
fn hide_home(txt: &str, home: &str) -> String {
    if home.len() < 4 {
        return txt.to_string();
    }
    let pat: String = regex::escape(home).replace(r"\\", r"[\\/]+");
    regex::Regex::new(&format!("(?i){pat}")).map(|r| r.replace_all(txt, "(dossier personnel)").to_string()).unwrap_or_default()
}

fn tail(p: &Path, max: u64) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut b = vec![];
    f.take(max).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).to_string())
}

fn game_logs() -> Vec<PathBuf> {
    let mut roots = vec![crate::car::home_dir()];
    roots.extend(["OneDrive", "OneDriveConsumer"].iter().filter_map(|e| std::env::var_os(e)).map(PathBuf::from));
    roots
        .into_iter()
        .map(|r| r.join("Documents").join("Assetto Corsa").join("logs"))
        .find(|d| d.is_dir())
        .map(|d| ["log.txt", "errors.txt", "custom_shaders_patch.log"].iter().map(|n| d.join(n)).filter(|p| p.is_file()).collect())
        .unwrap_or_default()
}

/// `body` : taille de l'en-tete (u32), en-tete JSON, puis les fichiers bout a bout.
/// `state` : l'etat de l'app, une ligne par information.
pub fn create(root: &Path, body: &[u8], state: impl FnOnce(&Value) -> String) -> Result<PathBuf, String> {
    let bad = || "Requête invalide.".to_string();
    let n = body.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize).ok_or_else(bad)?;
    let h: Value = serde_json::from_slice(body.get(4..4usize.saturating_add(n)).ok_or_else(bad)?).map_err(|_| bad())?;
    let mut rest = &body[4 + n..];
    let g = |k: &str| h[k].as_str().unwrap_or("").trim().to_string();
    let text: String = g("text").chars().take(20_000).collect();
    if text.is_empty() {
        return Err("Écris d'abord ce qui se passe.".into());
    }
    let files = h["files"].as_array().cloned().unwrap_or_default();
    if files.len() > 20 {
        return Err("20 fichiers au maximum.".into());
    }
    let mut parts: Vec<(String, &[u8])> = vec![];
    for (i, f) in files.iter().enumerate() {
        let name = clean(f["name"].as_str().unwrap_or(""));
        let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
        if REFUSED.contains(&ext.as_str()) {
            return Err(format!("{name} : les programmes ne sont pas acceptés."));
        }
        let size = f["size"].as_u64().unwrap_or(0) as usize;
        if size > rest.len() {
            return Err(bad());
        }
        let (a, b) = rest.split_at(size);
        parts.push((format!("fichiers/{}-{name}", i + 1), a));
        rest = b;
    }
    let home = crate::car::home_dir().to_string_lossy().to_string();
    let line = |k: &str, l: &str| { let v = g(k); if v.is_empty() { String::new() } else { format!("{l} : {}\n", v.replace(['\r', '\n'], " ")) } };
    let mut t = format!("{}{}\n{text}\n\n----- État de l'app -----\n{}{}", line("kind", "Type"), line("date", "Date"), state(&h), line("screen", "Écran"));
    let errs: Vec<String> = h["errors"].as_array().into_iter().flatten().filter_map(|e| e.as_str()).take(30).map(|e| e.chars().take(600).collect()).collect();
    if !errs.is_empty() {
        t += &format!("\n----- Derniers messages d'erreur -----\n{}\n", errs.join("\n"));
    }
    let dir = root.join("rapports");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp: String = g("stamp").chars().filter(|c| c.is_ascii_digit() || *c == '-').take(20).collect();
    let mut out = dir.join(format!("rapport-{stamp}.zip"));
    for i in 2.. {
        if !out.exists() {
            break;
        }
        out = dir.join(format!("rapport-{stamp}-{i}.zip"));
    }
    let tmp = out.with_extension("tmp");
    let write = || -> Result<(), String> {
        let e = |x: std::io::Error| x.to_string();
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(e)?));
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let mut put = |n: &str, b: &[u8]| -> Result<(), String> {
            z.start_file(n, opt).map_err(|x| x.to_string())?;
            z.write_all(b).map_err(e)
        };
        // marque UTF-8 et fins de ligne Windows : lisible dans le Bloc-notes
        put("rapport.txt", format!("\u{feff}{}", hide_home(&t, &home).replace("\r\n", "\n").replace('\n', "\r\n")).as_bytes())?;
        if let Some(l) = tail(&root.join("erreur.log"), 200_000) {
            put("erreur-app.txt", hide_home(&l, &home).as_bytes())?;
        }
        if h["logs"].as_bool() == Some(true) {
            for p in game_logs() {
                if let Some(l) = tail(&p, 2_000_000) {
                    put(&format!("journaux/{}", p.file_name().unwrap().to_string_lossy()), hide_home(&l, &home).as_bytes())?;
                }
            }
        }
        for (n, b) in &parts {
            put(n, b)?;
        }
        z.finish().map_err(|x| x.to_string())?.flush().map_err(e)
    };
    if let Err(e) = write().and_then(|_| std::fs::rename(&tmp, &out).map_err(|e| e.to_string())) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Le rapport n'a pas pu être créé : {e}"));
    }
    // les plus vieux rapports sont retires (seulement les notres)
    let mut old: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| { let n = e.file_name().to_string_lossy().to_string(); n.starts_with("rapport-") && n.ends_with(".zip") }).filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    old.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in old.into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(p);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn req(h: Value, data: &[u8]) -> Vec<u8> {
        let j = h.to_string();
        [&(j.len() as u32).to_le_bytes()[..], j.as_bytes(), data].concat()
    }
    #[test]
    fn rapport() {
        let root = std::env::temp_dir().join(format!("act-rapport-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let home = crate::car::home_dir().to_string_lossy().to_string();
        let h = serde_json::json!({"kind": "Bug", "text": format!("ça plante {home}/x"), "stamp": "2026-12-25-1432", "files": [{"name": "../../a é.png", "size": 3}, {"name": "b.txt", "size": 2}]});
        let p = create(&root, &req(h.clone(), b"abcde"), |_| "Version : 1\n".into()).unwrap();
        let q = create(&root, &req(h, b"abcde"), |_| String::new()).unwrap();
        assert!(p != q && p.ends_with("rapport-2026-12-25-1432.zip"));
        assert!(check(&std::fs::read(&p).unwrap()).is_ok() && check(b"MZ").is_err());
        for bad in ["a.exe", "../a.txt", "x/../../a.txt", "/a.txt", "c:a.txt", "a\\b.txt", "a.bat."] {
            let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
            w.start_file(bad, zip::write::SimpleFileOptions::default()).unwrap();
            assert!(check(&w.finish().unwrap().into_inner()).is_err(), "{bad}");
        }
        let mut z = zip::ZipArchive::new(std::fs::File::open(&p).unwrap()).unwrap();
        let names: Vec<String> = z.file_names().map(|n| n.unwrap().to_string()).collect();
        assert_eq!(names, ["rapport.txt", "fichiers/1-a é.png", "fichiers/2-b.txt"]);
        let mut s = String::new();
        z.by_name("fichiers/1-a é.png").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "abc");
        s.clear();
        z.by_name("rapport.txt").unwrap().read_to_string(&mut s).unwrap();
        assert!(s.contains("ça plante") && s.contains("Version : 1") && !s.contains(&home), "{s}");
        let e = |h: Value, d: &[u8]| create(&root, &req(h, d), |_| String::new()).is_err();
        assert!(e(serde_json::json!({"text": " "}), b""));
        assert!(e(serde_json::json!({"text": "x", "files": [{"name": "a.EXE", "size": 1}]}), b"a"));
        assert!(e(serde_json::json!({"text": "x", "files": [{"name": "a.txt", "size": 9}]}), b"a"));
        assert!(create(&root, &[255, 255, 255, 255, 1], |_| String::new()).is_err());
        assert_eq!(hide_home(r"c:\users\Raph\a C:/Users/raph/b", r"C:\Users\raph"), r"(dossier personnel)\a (dossier personnel)/b");
        let _ = std::fs::remove_dir_all(&root);
    }
}

//! Mises a jour par les Releases GitHub.
//!
//! Le depot est fixe a la compilation : la variable ACCT_REPO ("proprietaire/depot") est remplie
//! automatiquement par le workflow GitHub Actions. Compilation locale sans ACCT_REPO = pas de mise a jour.
//! Chaque release contient AC-Car-Tuner.exe et AC-Car-Tuner.exe.sha256 (verifie avant installation).

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const ASSET: &str = "AC-Car-Tuner.exe";

fn api_base() -> String {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("ACCT_TEST_API") {
        return v;
    }
    "https://api.github.com".into()
}

fn url_ok(u: &str) -> bool {
    u.starts_with("https://github.com/") || (cfg!(debug_assertions) && u.starts_with("http://127.0.0.1:"))
}

pub fn repo() -> String {
    #[cfg(debug_assertions)]
    if let Ok(v) = std::env::var("ACCT_TEST_REPO") {
        return v;
    }
    let r = option_env!("ACCT_REPO").unwrap_or("").trim().to_string();
    let ok = r.split('/').count() == 2 && r.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'));
    if ok { r } else { String::new() }
}

pub fn vtuple(v: &str) -> Vec<u64> {
    let mut out = vec![];
    let mut cur = String::new();
    for c in v.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.parse().unwrap_or(0));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.parse().unwrap_or(0));
    }
    out.truncate(4);
    while out.len() < 3 {
        out.push(0);
    }
    out
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(60))
        .user_agent(&format!("ACCarTuner/{}", crate::VERSION))
        .build()
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let r = agent()
        .get(url)
        .set("Accept", "application/vnd.github+json, application/octet-stream, */*")
        .set("Cache-Control", "no-cache")
        .call()
        .map_err(|e| match e {
        ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => "GitHub limite les vérifications : réessaie dans une heure".to_string(),
        ureq::Error::Status(404, _) => "dépôt introuvable sur GitHub (privé ou supprimé ?)".to_string(),
        ureq::Error::Status(c, _) => format!("GitHub a répondu {c}"),
        ureq::Error::Transport(t) => format!("pas de connexion ({})", t.kind()),
    })?;
    let mut buf = vec![];
    r.into_reader().take(limit + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() as u64 > limit {
        return Err("fichier trop gros".into());
    }
    Ok(buf)
}

/// Releases publiees (hors brouillons) qui contiennent l'exe, de la plus recente a la plus ancienne.
pub fn releases() -> Result<Vec<Value>, String> {
    releases_full().map(|(l, _)| l)
}

/// (releases avec exe, version la plus recente publiee sans exe = encore en preparation)
fn releases_full() -> Result<(Vec<Value>, Option<String>), String> {
    let repo = repo();
    if repo.is_empty() {
        return Err("mises à jour non configurées dans cette version".into());
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // parametre unique : evite la liste en cache de GitHub juste apres une publication
    let raw = get(&format!("{}/repos/{repo}/releases?per_page=30&t={now}", api_base()), 5_000_000)?;
    let list: Value = serde_json::from_slice(&raw).map_err(|_| "réponse de GitHub illisible".to_string())?;
    let mut out = vec![];
    let mut pending: Option<String> = None;
    for r in list.as_array().cloned().unwrap_or_default() {
        if r["draft"].as_bool().unwrap_or(false) {
            continue;
        }
        let assets = r["assets"].as_array().cloned().unwrap_or_default();
        let find = |name: &str| assets.iter().find(|a| a["name"].as_str().map(|n| n.eq_ignore_ascii_case(name)).unwrap_or(false)).cloned();
        let Some(exe) = find(ASSET) else {
            if !r["prerelease"].as_bool().unwrap_or(false) {
                let t = r["tag_name"].as_str().unwrap_or("").to_string();
                if pending.as_ref().map_or(true, |p| vtuple(&t) > vtuple(p)) {
                    pending = Some(t);
                }
            }
            continue;
        };
        let url = exe["browser_download_url"].as_str().unwrap_or("");
        if !url_ok(url) {
            continue;
        }
        let tag = r["tag_name"].as_str().unwrap_or("").to_string();
        let v = vtuple(&tag);
        out.push(json!({
            "tag": tag,
            "version": format!("{}.{}.{}", v[0], v[1], v[2]),
            "name": r["name"].as_str().unwrap_or(""),
            "notes": public_notes(r["body"].as_str().unwrap_or("")),
            "date": r["published_at"].as_str().unwrap_or("").chars().take(10).collect::<String>(),
            "prerelease": r["prerelease"].as_bool().unwrap_or(false),
            "url": url,
            "size": exe["size"].as_u64().unwrap_or(0),
            "sha_url": find(&format!("{ASSET}.sha256")).and_then(|a| a["browser_download_url"].as_str().map(|s| s.to_string())).unwrap_or_default(),
            "page": r["html_url"].as_str().unwrap_or(""),
        }));
    }
    out.sort_by(|a, b| vtuple(b["tag"].as_str().unwrap_or("")).cmp(&vtuple(a["tag"].as_str().unwrap_or(""))));
    Ok((out, pending))
}

/// Ce qui ne concerne que le gestionnaire du serveur ne s'affiche pas chez tout le monde
fn public_notes(b: &str) -> String {
    b.lines().filter(|l| { let l = l.to_lowercase(); !["admin", "modérat", "suspend"].iter().any(|w| l.contains(w)) }).collect::<Vec<_>>().join("\n").chars().take(6000).collect()
}

/// Une version est obligatoire si ses notes ont une ligne « ! Mise à jour obligatoire »
pub fn is_required(notes: &str) -> bool {
    notes.lines().any(|l| l.trim().strip_prefix('!').map_or(false, |x| x.trim().to_lowercase().starts_with("mise à jour obligatoire")))
}

pub fn check() -> Value {
    let repo = repo();
    let mut info = json!({"configured": !repo.is_empty(), "repo": repo, "current": crate::VERSION, "available": false});
    if repo.is_empty() {
        return info;
    }
    match releases_full() {
        Ok((list, pending)) => {
            let cur = vtuple(crate::VERSION);
            // une version plus recente est publiee mais son .exe n'est pas encore en ligne : on attend
            if let Some(p) = pending {
                let newest = list.iter().find(|r| !r["prerelease"].as_bool().unwrap_or(false)).map(|r| vtuple(r["tag"].as_str().unwrap_or("")));
                if vtuple(&p) > cur && newest.map_or(true, |n| vtuple(&p) > n) {
                    let v = vtuple(&p);
                    info["pending"] = json!(format!("{}.{}.{}", v[0], v[1], v[2]));
                    return info;
                }
            }
            if let Some(latest) = list.iter().find(|r| !r["prerelease"].as_bool().unwrap_or(false)) {
                info["latest"] = latest["version"].clone();
                if vtuple(latest["tag"].as_str().unwrap_or("")) > cur {
                    info["available"] = json!(true);
                    info["release"] = latest.clone();
                    // patch notes cumulees de toutes les versions manquees
                    let missed: Vec<Value> = list
                        .iter()
                        .filter(|r| !r["prerelease"].as_bool().unwrap_or(false) && vtuple(r["tag"].as_str().unwrap_or("")) > cur)
                        .map(|r| json!({"version": r["version"], "date": r["date"], "notes": r["notes"]}))
                        .collect();
                    info["required"] = json!(missed.iter().any(|r| is_required(r["notes"].as_str().unwrap_or(""))));
                    info["missed"] = Value::Array(missed);
                }
            }
        }
        Err(e) => info["error"] = json!(e),
    }
    info
}

/// Chemin du programme, lu une fois au demarrage : apres le renommage d'une mise a jour,
/// le systeme renverrait le nouveau nom (.old) de l'exe en cours.
static EXE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

pub fn exe_path() -> Result<PathBuf, String> {
    EXE.get_or_init(|| std::env::current_exe().ok()).clone().ok_or_else(|| "chemin du programme introuvable".to_string())
}

pub fn old_path(exe: &Path) -> PathBuf {
    exe.with_file_name(format!("{}.old", exe.file_name().unwrap().to_string_lossy()))
}

/// Au demarrage : supprime l'ancien exe laisse par une mise a jour.
pub fn cleanup_old() {
    let _ = exe_path();
    if let Ok(exe) = exe_path() {
        let old = old_path(&exe);
        for _ in 0..20 {
            if !old.exists() || std::fs::remove_file(&old).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

/// Telecharge la version demandee, verifie, remplace l'exe. Retourne la version installee.
pub fn install(tag: &str) -> Result<String, String> {
    let list = releases()?;
    let rel = list.iter().find(|r| r["tag"].as_str() == Some(tag)).ok_or("version introuvable sur GitHub")?;
    let blob = get(rel["url"].as_str().unwrap(), 150_000_000)?;
    let native = if cfg!(windows) { blob.starts_with(b"MZ") } else { blob.starts_with(b"MZ") || blob.starts_with(b"\x7fELF") };
    if blob.len() < 100_000 || !native {
        return Err("le fichier téléchargé n'est pas un programme Windows valide".into());
    }
    // l'empreinte publiee avec la release est obligatoire : sans elle, rien n'est installe
    let sha_url = rel["sha_url"].as_str().unwrap_or("");
    if !url_ok(sha_url) {
        return Err("cette version n'a pas d'empreinte SHA-256 publiée : installation refusée".into());
    }
    let want = String::from_utf8_lossy(&get(sha_url, 10_000)?).split_whitespace().next().unwrap_or("").to_lowercase();
    let got = format!("{:x}", Sha256::digest(&blob));
    if want.len() != 64 || want != got {
        return Err("le fichier téléchargé ne correspond pas à l'empreinte SHA-256 publiée : rien n'a été changé".into());
    }
    let exe = exe_path()?;
    let new = exe.with_file_name(format!("{}.new", exe.file_name().unwrap().to_string_lossy()));
    let old = old_path(&exe);
    std::fs::write(&new, &blob).map_err(|e| format!("écriture impossible dans {} : {e}", exe.parent().unwrap().display()))?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        format!("impossible de remplacer le programme : {e}")
    })?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("impossible d'installer la nouvelle version : {e}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755));
    }
    Ok(rel["version"].as_str().unwrap_or(tag).to_string())
}

/// Lance la nouvelle version (elle attend que celle-ci soit fermee). L'appelant ferme ensuite l'app.
pub fn spawn_new() {
    if let Ok(exe) = exe_path() {
        let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--updated").collect();
        let mut cmd = std::process::Command::new(exe);
        cmd.args(&args).arg("--updated");
        crate::platform::detach(&mut cmd);
        crate::platform::allow_front();
        let _ = cmd.spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(vtuple("v2.0.10") > vtuple("2.0.9"));
        assert!(vtuple("v2.1") > vtuple("2.0.9"));
        assert_eq!(vtuple("v2.1"), vec![2, 1, 0]);
    }
}

//! Serveur de jeu allume sur ce PC (acServer, Content Manager, AssettoServer) : ils repondent tous a http://adresse:port/INFO.
//! L'app le voit toute seule, et le dit aux groupes que l'utilisateur a choisis.

use crate::friends;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

static LAST: Mutex<Option<(Instant, Vec<Value>)>> = Mutex::new(None);

/// VPN de jeu allumes sur ce PC : (nom, adresse, a prendre tout seul).
/// On demande a Windows par quelle adresse il sortirait vers leur reseau ; aucun paquet n'est envoye.
pub fn nets() -> Vec<(&'static str, String, bool)> {
    type Test = fn([u8; 4]) -> bool;
    let l: [(&str, &str, Test, bool); 3] = [
        ("Radmin VPN", "26.255.255.254:9", |o| o[0] == 26, true),
        ("Hamachi", "25.255.255.254:9", |o| o[0] == 25, true),
        // Tailscale sert souvent a autre chose que jouer : propose, jamais choisi d'office
        ("Tailscale", "100.100.100.100:9", |o| o[0] == 100 && (64..128).contains(&o[1]), false),
    ];
    l.iter()
        .filter_map(|(n, to, ok, auto)| {
            let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
            s.connect(to).ok()?;
            match s.local_addr().ok()?.ip() {
                std::net::IpAddr::V4(a) if ok(a.octets()) => Some((*n, a.to_string(), *auto)),
                _ => None,
            }
        })
        .collect()
}
pub fn host_ok(h: &str) -> bool {
    !h.is_empty() && h.len() <= 100 && h.chars().all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c))
}
/// Reponse de /INFO : None si ce n'est pas un serveur Assetto Corsa
fn parse(t: &str, port: u64, cfgs: &[Value]) -> Option<Value> {
    let j: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
    let cars: Vec<&str> = j["cars"].as_array()?.iter().filter_map(|c| c.as_str()).collect();
    let max = j["maxclients"].as_u64()?;
    let full = j["track"].as_str()?.to_string();
    // Content Manager ajoute son port a la fin du nom, apres un petit « i »
    let name = j["name"].as_str().unwrap_or("").split('ℹ').next().unwrap_or("").trim().chars().take(80).collect::<String>();
    // « map-trace » : le vrai decoupage est dans la config de ce serveur, un nom de map peut avoir un tiret
    let of = |c: &&Value| { let (t, l) = (c["track"].as_str().unwrap_or(""), c["layout"].as_str().unwrap_or("")); if l.is_empty() { full == t } else { full == format!("{t}-{l}") } };
    let hit = cfgs.iter().filter(|c| c["http_port"].as_u64() == Some(port)).find(of).or_else(|| cfgs.iter().find(of));
    let (track, layout) = match hit {
        Some(c) => (c["track"].as_str().unwrap_or("").to_string(), c["layout"].as_str().unwrap_or("").to_string()),
        None => (full.clone(), String::new()),
    };
    // AssettoServer ecrit « csp/1234/../map » pour demander une version de CSP
    let track = track.rsplit('/').next().unwrap_or("").to_string();
    Some(json!({"name": name, "track": track, "layout": layout, "cars": cars, "clients": j["clients"].as_u64().unwrap_or(0), "max": max, "pass": j["pass"].as_bool().unwrap_or(false), "port": port}))
}
fn ask(host: &str, port: u64, cfgs: &[Value]) -> Option<Value> {
    let a = ureq::AgentBuilder::new().timeout_connect(Duration::from_millis(500)).timeout(Duration::from_millis(1500)).redirects(0).build();
    let mut t = String::new();
    a.get(&format!("http://{host}:{port}/INFO")).call().ok()?.into_reader().take(200_000).read_to_string(&mut t).ok()?;
    parse(&t, port, cfgs)
}
/// Serveurs qui tournent en ce moment sur ce PC, ou a l'adresse que l'utilisateur a indiquee
pub fn mine(ac: &Path, extra: Option<PathBuf>, host: &str) -> Vec<Value> {
    if let Some((t, v)) = LAST.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
        if t.elapsed() < Duration::from_secs(8) {
            return v.clone();
        }
    }
    let cfgs = friends::ac_servers(ac, extra.as_deref());
    let mut ports: BTreeSet<u64> = cfgs.iter().filter_map(|c| c["http_port"].as_u64()).filter(|p| (1..=65535).contains(p)).take(24).collect();
    ports.insert(8081);
    let mut hosts = vec!["127.0.0.1".to_string()];
    if host_ok(host) && host != "127.0.0.1" && host != "localhost" {
        hosts.push(host.to_string());
    }
    let mut out: Vec<Value> = vec![];
    // tous les ports en meme temps : un port qui ne repond pas ne ralentit pas les autres
    std::thread::scope(|s| {
        let cf = &cfgs;
        let l: Vec<_> = hosts.iter().flat_map(|h| ports.iter().map(move |p| (h, *p))).map(|(h, p)| s.spawn(move || ask(h, p, cf))).collect();
        for t in l {
            if let Ok(Some(v)) = t.join() {
                if !out.iter().any(|o| o["port"] == v["port"] && o["name"] == v["name"]) {
                    out.push(v);
                }
            }
        }
    });
    *LAST.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), out.clone()));
    out
}
/// Tous les serveurs prepares sur ce PC (dossiers « server » du jeu), sans ceux qui tournent
pub fn off(ac: &Path, extra: Option<PathBuf>, on: &[Value]) -> Vec<Value> {
    let set = |v: &Value| v["cars"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).map(|c| c.to_lowercase()).collect::<BTreeSet<_>>();
    friends::ac_servers(ac, extra.as_deref())
        .into_iter()
        .filter(|c| !on.iter().any(|x| x["track"] == c["track"] && x["layout"] == c["layout"] && set(x) == set(c)))
        .map(|c| json!({"name": c["name"], "track": c["track"], "layout": c["layout"], "cars": c["cars"]}))
        .take(12)
        .collect()
}
/// Dit aux groupes choisis les serveurs d'ici. `said` : ce que chaque groupe sait deja.
/// Un serveur allume est redit a chaque fois (sinon il passe pour eteint) ; le reste, seulement quand ca change.
pub fn tell(root: &Path, groups: &[i64], list: &[Value], off: &[Value], host: &str, said: &mut BTreeMap<i64, String>) {
    let mut v: Vec<Value> = list.to_vec();
    for x in &mut v {
        x["host"] = json!(host);
    }
    let now = format!("{}|{}", v.len(), json!(off));
    for g in groups {
        if (!v.is_empty() || said.get(g) != Some(&now)) && friends::say(root, "/v1/drive/live", &json!({"id": g, "servers": v, "off": off})) {
            said.insert(*g, now.clone());
        }
    }
    // groupe decoche : on retire tout de suite
    let gone: Vec<i64> = said.keys().filter(|g| !groups.contains(g)).copied().collect();
    for g in gone {
        if friends::say(root, "/v1/drive/live", &json!({"id": g, "servers": [], "off": []})) {
            said.remove(&g);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lit_info() {
        let cf = vec![json!({"track": "ks_nurburgring", "layout": "layout_gp_a", "http_port": 8081}), json!({"track": "ma-map", "layout": "", "http_port": 8082})];
        let r = parse(r#"{"ip":"","port":9600,"name":"Drift du soir ℹ8081","clients":3,"maxclients":20,"track":"ks_nurburgring-layout_gp_a","cars":["a","b"],"pass":true}"#, 8081, &cf).unwrap();
        assert_eq!((r["name"].as_str(), r["track"].as_str(), r["layout"].as_str(), r["clients"].as_u64(), r["pass"].as_bool()), (Some("Drift du soir"), Some("ks_nurburgring"), Some("layout_gp_a"), Some(3), Some(true)));
        let r = parse(r#"{"name":"x","clients":0,"maxclients":8,"track":"ma-map","cars":[]}"#, 8082, &cf).unwrap();
        assert_eq!((r["track"].as_str(), r["layout"].as_str()), (Some("ma-map"), Some("")));
        assert_eq!(parse(r#"{"name":"x","maxclients":8,"track":"csp/2144/../shuto","cars":[]}"#, 1, &[]).unwrap()["track"], "shuto");
        assert!(parse("<html>", 1, &cf).is_none() && parse(r#"{"ok":true}"#, 1, &cf).is_none());
        assert!(!host_ok("a b") && !host_ok("x/y") && host_ok("maison.ddns.net"));
    }
}

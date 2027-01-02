//! Protege la connexion de celui qui heberge : vitesse max, volume max par joueur et par jour, connexions max par adresse.
use super::*;
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};

/// Vitesse d'envoi max, en Mbit/s, pour tous les telechargements reunis (0 = sans limite)
pub const MBIT: i64 = 120;
/// Volume max sur 24 h, en Go : par joueur, et tous ensemble (0 = sans limite)
pub const USER_GB: i64 = 10;
pub const ALL_GB: i64 = 100;
/// Requetes en meme temps pour une meme adresse, et pour toutes les attentes longues
const PER_IP: usize = 24;
const WAITS: usize = 110;
const WAITS_USER: usize = 4;
const STEP: i64 = 16 << 20;

static RATE: AtomicI64 = AtomicI64::new(MBIT);

pub fn init(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS usage(h INTEGER NOT NULL, user INTEGER NOT NULL, down INTEGER NOT NULL DEFAULT 0, up INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(h,user)) WITHOUT ROWID;")?;
    Ok(())
}
pub fn reload(c: &Connection) {
    RATE.store(setting(c, "net_mbit", MBIT).max(0), Relaxed);
}
pub fn add(c: &Connection, user: i64, down: i64, up: i64) {
    let _ = c.execute("INSERT INTO usage(h,user,down,up) VALUES(?1,?2,?3,?4) ON CONFLICT(h,user) DO UPDATE SET down=down+?3, up=up+?4", params![now() / 3600, user, down, up]);
}
fn used(c: &Connection, user: Option<i64>) -> i64 {
    let h = now() / 3600 - 23;
    match user {
        Some(u) => c.query_row("SELECT COALESCE(SUM(down+up),0) FROM usage WHERE h>=?1 AND user=?2", [h, u], |r| r.get(0)),
        None => c.query_row("SELECT COALESCE(SUM(down+up),0) FROM usage WHERE h>=?1", [h], |r| r.get(0)),
    }
    .unwrap_or(0)
}
/// Encore de la marge pour ce joueur ? Le proprietaire n'est jamais bloque.
pub fn check(c: &Connection, me: i64) -> R<()> {
    if is_boss(c, me)? {
        return Ok(());
    }
    let (u, a) = (setting(c, "user_day_gb", USER_GB), setting(c, "all_day_gb", ALL_GB));
    if u > 0 && used(c, Some(me)) >= u << 30 {
        return Err((403, format!("tu as atteint ta limite de {u} Go sur 24 h : réessaie plus tard, ça reprendra où tu en étais")));
    }
    if a > 0 && used(c, None) >= a << 30 {
        return bad(403, "le serveur a atteint sa limite de la journée : réessaie plus tard, ça reprendra où tu en étais");
    }
    Ok(())
}
/// Pour l'admin : ce qui est passe sur 24 h, et qui
pub fn stats(c: &Connection) -> Value {
    let h = now() / 3600 - 23;
    let (d, u): (i64, i64) = c.query_row("SELECT COALESCE(SUM(down),0),COALESCE(SUM(up),0) FROM usage WHERE h>=?1", [h], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((0, 0));
    let top: Vec<Value> = c
        .prepare("SELECT COALESCE(u.name,'compte supprimé'),SUM(g.down),SUM(g.up) FROM usage g LEFT JOIN users u ON u.id=g.user WHERE g.h>=?1 GROUP BY g.user ORDER BY SUM(g.down+g.up) DESC LIMIT 5")
        .and_then(|mut s| s.query_map([h], |r| Ok(json!({"name": r.get::<_, String>(0)?, "down": r.get::<_, i64>(1)?, "up": r.get::<_, i64>(2)?}))).map(|it| it.filter_map(|x| x.ok()).collect()))
        .unwrap_or_default();
    json!({"down": d, "up": u, "top": top})
}
/// Carte reseau de sortie : (nom, vitesse en Mbit/s, Wi-Fi ?). Une prise a 100 limite tout, quel que soit le reglage.
pub fn link() -> Value {
    let r = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    let Some(n) = r.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|c| c.len() > 7 && c[1] == "00000000" && c[7] == "00000000").min_by_key(|c| c[6].parse::<u32>().unwrap_or(0)).map(|c| c[0].to_string()) else { return Value::Null };
    if n.contains('/') || n.starts_with('.') {
        return Value::Null;
    }
    let d = std::path::Path::new("/sys/class/net").join(&n);
    let v = std::fs::read_to_string(d.join("speed")).ok().and_then(|x| x.trim().parse::<i64>().ok()).filter(|x| *x > 0);
    json!({"wifi": d.join("wireless").is_dir(), "mbit": v})
}
pub fn clean(c: &Connection) {
    let _ = c.execute("DELETE FROM usage WHERE h<?1", [now() / 3600 - 24 * 7]);
}

/// Reserve sa place dans le debit commun : chaque telechargement passe a son tour, donc ils se partagent la vitesse.
fn pace(n: usize) {
    static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
    let mbit = RATE.load(Relaxed);
    if mbit <= 0 {
        return;
    }
    let wait = {
        let mut g = NEXT.lock().unwrap_or_else(|p| p.into_inner());
        let t = Instant::now();
        // un petit retard se rattrape : sans ca, chaque reveil un peu tardif du systeme ferait perdre du debit
        let low = t.checked_sub(Duration::from_millis(50)).unwrap_or(t);
        let at = g.filter(|x| *x > low).unwrap_or(low);
        *g = Some(at + Duration::from_secs_f64(n as f64 * 8.0 / (mbit as f64 * 1e6)));
        at.saturating_duration_since(t)
    };
    if !wait.is_zero() {
        std::thread::sleep(wait);
    }
}
/// Fichier envoye a un joueur : freine, compte, et coupe quand sa limite est atteinte (il reprendra au meme endroit)
pub struct Metered<'a> {
    pub f: std::io::Take<std::fs::File>,
    pub app: &'a App,
    pub user: i64,
    pub n: i64,
    /// sa ligne dans les transferts en cours
    pub live: i64,
}
impl Metered<'_> {
    fn flush(&mut self) -> bool {
        if self.n == 0 {
            return true;
        }
        let c = self.app.db.lock().unwrap_or_else(|p| p.into_inner());
        add(&c, self.user, self.n, 0);
        self.n = 0;
        check(&c, self.user).is_ok()
    }
}
impl Read for Metered<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if self.n >= STEP && !self.flush() {
            return Err(std::io::Error::new(std::io::ErrorKind::Other, "limite atteinte"));
        }
        let m = b.len().min(128 * 1024);
        let k = self.f.read(&mut b[..m])?;
        pace(k);
        self.n += k as i64;
        live_add(self.live, k as i64);
        Ok(k)
    }
}
impl Drop for Metered<'_> {
    fn drop(&mut self) {
        self.flush();
        live_end(self.live);
    }
}

/// Transferts en cours, pour l'admin : en memoire seulement
pub struct Live {
    pub user: i64,
    pub up: bool,
    pub done: i64,
    pub size: i64,
    pub bps: i64,
    at: Instant,
    from: (Instant, i64),
}
static LIVE: Mutex<Option<HashMap<i64, Live>>> = Mutex::new(None);
pub fn live_set(id: i64, user: i64, up: bool, done: i64, size: i64) {
    let mut g = LIVE.lock().unwrap_or_else(|p| p.into_inner());
    let t = Instant::now();
    let l = g.get_or_insert_with(HashMap::new).entry(id).or_insert(Live { user, up, done, size, bps: 0, at: t, from: (t, done) });
    if l.done > done {
        l.from = (t, done);
    }
    (l.user, l.up, l.done, l.size, l.at) = (user, up, done, size, t);
}
pub fn live_add(id: i64, n: i64) {
    let mut g = LIVE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(l) = g.as_mut().and_then(|m| m.get_mut(&id)) {
        l.done += n;
        l.at = Instant::now();
        let s = l.from.0.elapsed().as_secs_f64();
        if s >= 2.0 {
            l.bps = ((l.done - l.from.1) as f64 / s) as i64;
            l.from = (l.at, l.done);
        }
    }
}
pub fn live_end(id: i64) {
    if let Some(m) = LIVE.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        m.remove(&id);
    }
}
/// (transfert, joueur, envoi ?, fait, taille, octets par seconde)
pub fn live_list() -> Vec<(i64, i64, bool, i64, i64, i64)> {
    let mut g = LIVE.lock().unwrap_or_else(|p| p.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    // entre deux morceaux d'un envoi, rien ne passe : la ligne reste un moment
    m.retain(|_, l| l.at.elapsed() < Duration::from_secs(30));
    let mut o: Vec<_> = m.iter().map(|(k, l)| (*k, l.user, l.up, l.done.min(l.size), l.size, l.bps)).collect();
    o.sort_by_key(|x| x.0);
    o
}

/// Requetes en cours, par cle (adresse, ou joueur en attente). Se libere tout seul.
static BUSY: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
pub struct Hold(Vec<String>);
impl Drop for Hold {
    fn drop(&mut self) {
        let mut g = BUSY.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(m) = g.as_mut() {
            for k in &self.0 {
                if let Some(n) = m.get_mut(k) {
                    *n -= 1;
                    if *n == 0 {
                        m.remove(k);
                    }
                }
            }
        }
    }
}
fn hold(keys: Vec<(String, usize)>) -> Option<Hold> {
    let mut g = BUSY.lock().unwrap_or_else(|p| p.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if keys.iter().any(|(k, max)| m.get(k).copied().unwrap_or(0) >= *max) {
        return None;
    }
    for (k, _) in &keys {
        *m.entry(k.clone()).or_insert(0) += 1;
    }
    Some(Hold(keys.into_iter().map(|k| k.0).collect()))
}
pub fn hold_ip(ip: &str) -> Option<Hold> {
    hold(vec![(format!("ip:{ip}"), PER_IP)])
}
pub fn hold_wait(me: i64) -> Option<Hold> {
    hold(vec![(format!("w:{me}"), WAITS_USER), ("waits".into(), WAITS)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_par_joueur() {
        let mut s = Slots::default();
        // un joueur ne prend que 3 places, meme avec 6 telechargements ; les autres passent devant lui
        for i in 1..=3 { assert!(s.take(i, 7, 5).is_ok()); }
        for i in 4..=6 { assert!(s.take(i, 7, 5).is_err()); }
        assert!(s.take(10, 8, 5).is_ok() && s.take(11, 9, 5).is_ok());
        assert_eq!(s.take(12, 10, 5), Err(4));
        s.release(10);
        assert!(s.take(4, 7, 5).is_err(), "toujours limite");
        assert!(s.take(12, 10, 5).is_ok(), "le suivant qui a le droit passe");
        // pas plus de 2 connexions sur le meme fichier
        assert!(s.take(1, 7, 5).is_ok());
        assert!(s.take(1, 7, 5).is_err());
    }
    #[test]
    fn debit_respecte() {
        // 3 Mo a 120 Mbit/s : 0,2 s, avec tres peu de perte
        RATE.store(120, Relaxed);
        let t = Instant::now();
        for _ in 0..(3 << 20) / 8192 { pace(8192); }
        let s = t.elapsed().as_secs_f64();
        assert!(s > 0.14 && s < 0.4, "{s}");
    }
    #[test]
    fn connexions_par_adresse() {
        let l: Vec<_> = (0..PER_IP).map(|_| hold_ip("9.9.9.9").unwrap()).collect();
        assert!(hold_ip("9.9.9.9").is_none() && hold_ip("8.8.8.8").is_some());
        drop(l);
        assert!(hold_ip("9.9.9.9").is_some());
    }
}

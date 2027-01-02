//! Lecture du modele 3D de la voiture (.kn5) pour le Studio, et ecriture des livrees creees dans l'app.
//! Lecture seule sur le mod : une livree est toujours un NOUVEAU dossier dans skins/, reconnaissable a son fichier MARK.
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const MARK: &str = "accartuner_livree.json";
type R<T> = Result<T, String>;
type M4 = [f32; 16];
const ID: M4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for r in 0..4 {
        for c in 0..4 {
            o[r * 4 + c] = (0..4).map(|k| a[r * 4 + k] * b[k * 4 + c]).sum();
        }
    }
    o
}

struct Rd {
    f: std::io::BufReader<fs::File>,
    len: u64,
    pos: u64,
}
impl Rd {
    fn bytes(&mut self, n: usize) -> R<Vec<u8>> {
        if self.pos + n as u64 > self.len {
            return Err("fichier 3D incomplet ou protégé".into());
        }
        let mut b = vec![0u8; n];
        self.f.read_exact(&mut b).map_err(|e| e.to_string())?;
        self.pos += n as u64;
        Ok(b)
    }
    fn skip(&mut self, n: u64) -> R<()> {
        if self.pos + n > self.len {
            return Err("fichier 3D incomplet ou protégé".into());
        }
        self.f.seek_relative(n as i64).map_err(|e| e.to_string())?;
        self.pos += n;
        Ok(())
    }
    fn arr<const N: usize>(&mut self) -> R<[u8; N]> {
        Ok(self.bytes(N)?.try_into().unwrap())
    }
    fn i32(&mut self) -> R<i32> {
        Ok(i32::from_le_bytes(self.arr()?))
    }
    fn f32(&mut self) -> R<f32> {
        Ok(f32::from_le_bytes(self.arr()?))
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.arr::<1>()?[0])
    }
    fn count(&mut self, max: i32) -> R<usize> {
        let n = self.i32()?;
        if n < 0 || n > max { Err("modèle 3D protégé ou illisible".into()) } else { Ok(n as usize) }
    }
    fn string(&mut self) -> R<String> {
        let n = self.count(4096)?;
        Ok(String::from_utf8_lossy(&self.bytes(n)?).into_owned())
    }
}

/// Un groupe = un materiau dans une partie mobile (caisse, ou une des quatre roues)
#[derive(Default)]
struct Grp {
    v: Vec<u8>,
    n: u32,
    i: Vec<u32>,
}

pub struct Model {
    pub textures: HashMap<String, (u64, usize)>,
    pub blob: Vec<u8>,
}

const PARTS: [&str; 5] = ["body", "lf", "rf", "lr", "rr"];

fn part_of(name: &str) -> Option<usize> {
    match name.to_uppercase().as_str() {
        "WHEEL_LF" | "DISC_LF" => Some(1),
        "WHEEL_RF" | "DISC_RF" => Some(2),
        "WHEEL_LR" | "DISC_LR" => Some(3),
        "WHEEL_RR" | "DISC_RR" => Some(4),
        _ => None,
    }
}

const LOCKED: &str = "modèle 3D protégé";

/// Modele crypte (CSP) : le .kn5 ne contient que des textures vides, le reste est brouille. Lit seulement les en-tetes.
pub fn locked(path: &Path) -> bool {
    let scan = || -> R<bool> {
        let f = fs::File::open(path).map_err(|e| e.to_string())?;
        let len = f.metadata().map_err(|e| e.to_string())?.len();
        let mut r = Rd { f: std::io::BufReader::new(f), len, pos: 0 };
        if &r.arr::<6>()? != b"sc6969" {
            return Ok(true);
        }
        if r.i32()? > 5 {
            r.i32()?;
        }
        let (mut n, mut empty) = (0, 0);
        for _ in 0..r.count(4000)? {
            if r.i32()? == 0 {
                continue;
            }
            r.string()?;
            let size = r.count(i32::MAX - 1)?;
            n += 1;
            empty += (size < 128) as usize;
            r.skip(size as u64)?;
        }
        Ok(n > 3 && empty * 10 >= n * 9)
    };
    scan().unwrap_or(true)
}

/// Modele crypte par CSP et lie au data.acd : la cle depend de l'empreinte du fichier d'origine (entree « acd.checksum »).
/// Un reglage peut rendre la voiture impossible a afficher (« Failed to decrypt model »), mais pas toujours. Lit la fin du fichier et la liste des entrees.
pub fn tied(path: &Path) -> bool {
    const MARK: &[u8] = b"__AC_SHADERS_PATCH_KN5ENC_v1__";
    let scan = || -> std::io::Result<bool> {
        let mut f = fs::File::open(path)?;
        let len = f.metadata()?.len();
        let tail = (MARK.len() + 8) as u64;
        if len < tail {
            return Ok(false);
        }
        f.seek(SeekFrom::Start(len - tail))?;
        let mut t = vec![0u8; tail as usize];
        f.read_exact(&mut t)?;
        if &t[..MARK.len()] != MARK {
            return Ok(false);
        }
        let end = len - tail;
        let mut pos = u32::from_le_bytes(t[MARK.len()..MARK.len() + 4].try_into().unwrap()) as u64;
        let mut f = std::io::BufReader::new(f);
        for _ in 0..20000 {
            if pos + 8 > end {
                break;
            }
            f.seek(SeekFrom::Start(pos))?;
            let mut n = [0u8; 4];
            f.read_exact(&mut n)?;
            let nl = u32::from_le_bytes(n) as u64;
            if nl == 0 || nl > 1024 || pos + 8 + nl > end {
                break;
            }
            let mut name = vec![0u8; nl as usize];
            f.read_exact(&mut name)?;
            if name.starts_with(b"acd.checksum") {
                return Ok(true);
            }
            f.read_exact(&mut n)?;
            pos += 8 + nl + u32::from_le_bytes(n) as u64;
        }
        Ok(false)
    };
    scan().unwrap_or(false)
}

/// Un vrai modele a ses normales alignees sur ses faces ; un modele brouille, non.
fn aligned(vb: &[u8], ib: &[u8], nv: usize) -> (usize, usize) {
    let (mut ok, mut all) = (0, 0);
    let step = (ib.len() / 6 / 400).max(1) * 6;
    for t in ib.chunks_exact(6).step_by(step / 6) {
        let ix = |o: usize| u16::from_le_bytes([t[o], t[o + 1]]) as usize;
        let (a, b, c) = (ix(0), ix(2), ix(4));
        if a >= nv || b >= nv || c >= nv {
            all += 1;
            continue;
        }
        let v3 = |i: usize, o: usize| -> [f32; 3] { std::array::from_fn(|k| { let p = i * 44 + o + k * 4; f32::from_le_bytes(vb[p..p + 4].try_into().unwrap()) }) };
        let (p, q, r, n) = (v3(a, 0), v3(b, 0), v3(c, 0), v3(a, 12));
        let (u, w): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| q[k] - p[k]), std::array::from_fn(|k| r[k] - p[k]));
        let f = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let len = |x: &[f32; 3]| (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
        let l = len(&f) * len(&n);
        if l < 1e-14 {
            continue;
        }
        all += 1;
        ok += ((f[0] * n[0] + f[1] * n[1] + f[2] * n[2]).abs() / l > 0.7) as usize;
    }
    (ok, all)
}

pub fn load(path: &Path) -> R<Model> {
    let f = fs::File::open(path).map_err(|_| "Modèle 3D introuvable.".to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let mut r = Rd { f: std::io::BufReader::with_capacity(1 << 20, f), len, pos: 0 };
    if &r.arr::<6>()? != b"sc6969" {
        return Err("Ce modèle 3D n'est pas un .kn5 lisible.".into());
    }
    let ver = r.i32()?;
    if ver > 5 {
        r.i32()?;
    }
    let mut textures = HashMap::new();
    for _ in 0..r.count(4000)? {
        let active = r.i32()?;
        if active == 0 {
            continue;
        }
        let name = r.string()?;
        let size = r.count(i32::MAX - 1)?;
        textures.insert(name.to_lowercase(), (r.pos, size));
        r.skip(size as u64)?;
    }
    let mut mats = vec![];
    for _ in 0..r.count(4000)? {
        let (name, shader) = (r.string()?, r.string()?);
        let blend = r.u8()?;
        let atest = r.u8()? != 0;
        let depth = if ver > 4 { r.i32()? } else { 0 };
        let mut p = serde_json::Map::new();
        for _ in 0..r.count(500)? {
            let k = r.string()?;
            let v = r.f32()?;
            let _ = r.f32()?;
            let _ = r.f32()?;
            let v3 = [r.f32()?, r.f32()?, r.f32()?];
            r.skip(16)?;
            if k == "ksEmissive" { p.insert(k, json!(v3)); } else { p.insert(k, json!(v)); }
        }
        let mut t = serde_json::Map::new();
        for _ in 0..r.count(100)? {
            let slot = r.string()?;
            r.i32()?;
            t.insert(slot, json!(r.string()?.to_lowercase()));
        }
        mats.push(json!({"name": name, "shader": shader, "blend": blend, "atest": atest, "depth": depth, "p": p, "t": t}));
    }
    let mut groups: BTreeMap<(usize, usize), Grp> = BTreeMap::new();
    let mut pivots: [Option<[f32; 3]>; 5] = [None; 5];
    let mut tris = 0usize;
    let (mut good, mut seen) = (0usize, 0usize);
    // pile explicite : (enfants restants, matrice, partie mobile, cache)
    let mut stack: Vec<(usize, M4, usize, bool)> = vec![(1, ID, 0, false)];
    while let Some(top) = stack.last_mut() {
        if top.0 == 0 {
            stack.pop();
            continue;
        }
        top.0 -= 1;
        let (pm, ppart, phid) = (top.1, top.2, top.3);
        if stack.len() > 400 {
            return Err("modèle 3D protégé ou illisible".into());
        }
        let ty = r.i32()?;
        let name = r.string()?;
        let kids = r.count(100_000)?;
        let active = r.u8()? != 0;
        let up = name.to_uppercase();
        let hid = phid || !active || up.contains("BLUR") || up == "COCKPIT_LR" || up == "STEER_LR" || up.starts_with("COLLIDER");
        match ty {
            1 => {
                let b = r.arr::<64>()?;
                let mut m = ID;
                for k in 0..16 {
                    m[k] = f32::from_le_bytes(b[k * 4..k * 4 + 4].try_into().unwrap());
                }
                let w = mul(&m, &pm);
                let part = match part_of(&name) {
                    Some(p) if ppart == 0 => {
                        if up.starts_with("WHEEL") || pivots[p].is_none() {
                            pivots[p] = Some([w[12], w[13], w[14]]);
                        }
                        p
                    }
                    _ => ppart,
                };
                stack.push((kids, w, part, hid));
            }
            2 | 3 => {
                let _cast = r.u8()?;
                let vis = r.u8()? != 0;
                let _tr = r.u8()?;
                if ty == 3 {
                    for _ in 0..r.count(4000)? {
                        r.string()?;
                        r.skip(64)?;
                    }
                }
                let nv = r.count(5_000_000)?;
                let stride = if ty == 2 { 44 } else { 76 };
                let vb = r.bytes(nv * stride)?;
                let ni = r.count(30_000_000)?;
                let ib = r.bytes(ni * 2)?;
                let mat = r.i32()?;
                r.skip(4)?;
                let show;
                if ty == 2 {
                    r.skip(8 + 16)?;
                    show = r.u8()? != 0;
                } else {
                    r.skip(8)?;
                    show = true;
                }
                // les pieces articulees (ceintures, pilote) ne servent pas ici
                if !hid && vis && show && ty == 2 && mat >= 0 && (mat as usize) < mats.len() && nv > 0 {
                    let (a, b) = aligned(&vb, &ib, nv);
                    good += a;
                    seen += b;
                    let g = groups.entry((ppart, mat as usize)).or_default();
                    let first = g.n;
                    g.v.reserve(nv * 24);
                    for v in vb.chunks_exact(44) {
                        let fl = |o: usize| f32::from_le_bytes(v[o..o + 4].try_into().unwrap());
                        let (x, y, z) = (fl(0), fl(4), fl(8));
                        let (nx, ny, nz) = (fl(12), fl(16), fl(20));
                        let t = |c: usize| x * pm[c] + y * pm[4 + c] + z * pm[8 + c] + pm[12 + c];
                        let q = |c: usize| nx * pm[c] + ny * pm[4 + c] + nz * pm[8 + c];
                        let (p, mut n) = ([t(0), t(1), t(2)], [q(0), q(1), q(2)]);
                        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
                        for k in n.iter_mut() {
                            *k = (*k / l * 127.0).clamp(-127.0, 127.0);
                        }
                        for k in p {
                            g.v.extend_from_slice(&(if k.is_finite() { k } else { 0.0 }).to_le_bytes());
                        }
                        g.v.extend_from_slice(&[n[0] as i8 as u8, n[1] as i8 as u8, n[2] as i8 as u8, 0]);
                        g.v.extend_from_slice(&v[24..32]);
                    }
                    g.n += nv as u32;
                    for t in ib.chunks_exact(6) {
                        let ix = |o: usize| u16::from_le_bytes([t[o], t[o + 1]]) as u32;
                        if (ix(0) as usize) < nv && (ix(2) as usize) < nv && (ix(4) as usize) < nv {
                            g.i.extend_from_slice(&[first + ix(0), first + ix(2), first + ix(4)]);
                        }
                    }
                    tris += ni / 3;
                    if tris > 6_000_000 {
                        return Err("Ce modèle est trop lourd pour l'aperçu 3D.".into());
                    }
                }
                stack.push((kids, pm, ppart, hid));
            }
            _ => return Err("modèle 3D protégé ou illisible".into()),
        }
    }
    if tris < 200 {
        return Err(LOCKED.into());
    }
    if good * 100 < seen * 75 {
        return Err(LOCKED.into());
    }
    let (mut vo, mut io) = (0usize, 0usize);
    let mut list = vec![];
    for ((part, mat), g) in &groups {
        list.push(json!({"part": PARTS[*part], "mat": mat, "vo": vo, "vn": g.n, "io": io, "in": g.i.len()}));
        vo += g.v.len();
        io += g.i.len() * 4;
    }
    let names: Vec<&String> = textures.keys().collect();
    let mut head = json!({"mats": mats, "groups": list, "vbytes": vo, "ibytes": io, "tris": tris, "textures": names,
        "pivots": {"lf": pivots[1], "rf": pivots[2], "lr": pivots[3], "rr": pivots[4]}}).to_string().into_bytes();
    while head.len() % 4 != 0 {
        head.push(b' ');
    }
    let mut blob = Vec::with_capacity(4 + head.len() + vo + io);
    blob.extend_from_slice(&(head.len() as u32).to_le_bytes());
    blob.extend_from_slice(&head);
    for g in groups.values() {
        blob.extend_from_slice(&g.v);
    }
    for g in groups.values() {
        for i in &g.i {
            blob.extend_from_slice(&i.to_le_bytes());
        }
    }
    Ok(Model { textures, blob })
}

pub fn read_at(path: &Path, at: (u64, usize)) -> Option<Vec<u8>> {
    let mut f = fs::File::open(path).ok()?;
    f.seek(SeekFrom::Start(at.0)).ok()?;
    let mut b = vec![0; at.1];
    f.read_exact(&mut b).ok()?;
    Some(b)
}

// ---------------------------------------------------------------- livrees

/// Nom de fichier ou de dossier simple : jamais de chemin
pub fn safe_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 120 && s != "." && s != ".." && !s.ends_with(['.', ' ']) && !s.chars().any(|c| (c as u32) < 32 || "/\\:*?\"<>|".contains(c))
}

/// Fichier d'un dossier sans tenir compte des majuscules
pub fn find_ci(dir: &Path, name: &str) -> Option<PathBuf> {
    if !safe_name(name) {
        return None;
    }
    let p = dir.join(name);
    if p.is_file() {
        return Some(p);
    }
    let low = name.to_lowercase();
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.is_file() && p.file_name().map_or(false, |n| n.to_string_lossy().to_lowercase() == low))
}

pub fn skins(car: &Path) -> Vec<Value> {
    let mut v: Vec<PathBuf> = fs::read_dir(car.join("skins")).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
    v.into_iter().take(600).map(|p| {
        let id = p.file_name().unwrap().to_string_lossy().into_owned();
        let name = fs::read(p.join("ui_skin.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|j| j["skinname"].as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).unwrap_or_else(|| id.replace('_', " "));
        let recipe = fs::read(p.join(MARK)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let files: Vec<String> = fs::read_dir(&p).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).filter(|n| [".dds", ".png", ".jpg"].iter().any(|x| n.ends_with(x)) && n != "livery.png" && n != "preview.jpg").collect()).unwrap_or_default();
        json!({"id": id, "name": name, "preview": p.join("preview.jpg").is_file(), "icon": p.join("livery.png").is_file(), "mine": recipe.is_some(), "recipe": recipe, "files": files})
    }).collect()
}

fn half(px: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut o = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..4 {
                let g = |dx: usize, dy: usize| px[(((y * 2 + dy).min(h - 1)) * w + (x * 2 + dx).min(w - 1)) * 4 + c] as u32;
                o[(y * nw + x) * 4 + c] = ((g(0, 0) + g(1, 0) + g(0, 1) + g(1, 1) + 2) / 4) as u8;
            }
        }
    }
    (o, nw, nh)
}

/// DDS avec mipmaps : DXT5 pour les grandes textures, brut pour les petites (comme Content Manager)
pub fn dds(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    let dxt = w >= 64 && h >= 64 && w % 4 == 0 && h % 4 == 0;
    let mut levels = 1;
    let (mut a, mut b) = (w, h);
    while a > 1 || b > 1 {
        a = (a / 2).max(1);
        b = (b / 2).max(1);
        levels += 1;
    }
    let mut o = b"DDS ".to_vec();
    let mut u = |v: &[u32]| v.iter().for_each(|x| o.extend_from_slice(&x.to_le_bytes()));
    let pitch = if dxt { (w / 4) * (h / 4) * 16 } else { w * 4 } as u32;
    u(&[124, if dxt { 0xA1007 } else { 0x2100F }, h as u32, w as u32, pitch, 0, levels]);
    u(&[0; 11]);
    if dxt {
        u(&[32, 4, u32::from_le_bytes(*b"DXT5"), 0, 0, 0, 0, 0]);
    } else {
        u(&[32, 0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000]); // BGRA, comme Content Manager
    }
    u(&[0x401008, 0, 0, 0, 0]);
    let (mut cur, mut cw, mut ch) = (px.to_vec(), w, h);
    loop {
        if dxt {
            let f = texpresso::Format::Bc3;
            let mut out = vec![0u8; f.compressed_size(cw, ch)];
            f.compress(&cur, cw, ch, texpresso::Params { algorithm: texpresso::Algorithm::RangeFit, ..Default::default() }, &mut out);
            o.extend_from_slice(&out);
        } else {
            cur.chunks_exact(4).for_each(|p| o.extend_from_slice(&[p[2], p[1], p[0], p[3]]));
        }
        if cw == 1 && ch == 1 {
            return o;
        }
        (cur, cw, ch) = half(&cur, cw, ch);
    }
}

pub fn png(px: &[u8], w: usize, h: usize) -> Vec<u8> {
    use std::io::Write;
    let mut raw = Vec::with_capacity((w * 4 + 1) * h);
    for row in px.chunks_exact(w * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::fast());
    let _ = z.write_all(&raw);
    let data = z.finish().unwrap_or_default();
    let mut o = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |k: &[u8], d: &[u8]| {
        o.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut c = flate2::Crc::new();
        c.update(k);
        c.update(d);
        o.extend_from_slice(k);
        o.extend_from_slice(d);
        o.extend_from_slice(&c.sum().to_be_bytes());
    };
    let mut ih = vec![];
    ih.extend_from_slice(&(w as u32).to_be_bytes());
    ih.extend_from_slice(&(h as u32).to_be_bytes());
    ih.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ih);
    chunk(b"IDAT", &data);
    chunk(b"IEND", &[]);
    o
}

/// Corps : [taille du json u32][json][pixels RGBA des textures, bout a bout]
pub fn save(car: &Path, known: &HashMap<String, (u64, usize)>, h: &Value, px: &[u8]) -> R<String> {
    use base64::Engine;
    let sk = car.join("skins");
    let name: String = h["name"].as_str().unwrap_or("").trim().chars().filter(|c| (*c as u32) >= 32).take(60).collect();
    if name.is_empty() {
        return Err("Donne un nom à ta livrée.".into());
    }
    let own = |p: &Path| p.join(MARK).is_file();
    // modifier une livree de l'app : meme dossier. Sinon : nouveau dossier, jamais celui d'un autre
    let edit = h["edit"].as_str().filter(|e| safe_name(e) && own(&sk.join(e))).map(|e| e.to_string());
    let id = match edit {
        Some(e) => e,
        None => {
            let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect::<String>().split('_').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("_");
            let slug = format!("act_{}", if slug.is_empty() { "livree" } else { &slug });
            (1..500).map(|n| if n == 1 { slug.clone() } else { format!("{slug}_{n}") }).find(|s| !sk.join(s).exists()).ok_or("Trop de livrées avec ce nom.")?
        }
    };
    let tmp = sk.join(format!("{id}.tmp_act"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("Dossier skins protégé en écriture ({e})."))?;
    let w = |n: &str, b: &[u8]| fs::write(tmp.join(n), b).map_err(|e| format!("Écriture impossible : {e}"));
    let go = || -> R<()> {
        if let Some(b) = h["base"].as_str().filter(|b| safe_name(b)) {
            for f in fs::read_dir(sk.join(b)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()) {
                let n = f.file_name().unwrap().to_string_lossy().to_lowercase();
                if !["preview.jpg", "livery.png", "ui_skin.json", "cm_skin.json", MARK].contains(&n.as_str()) {
                    fs::copy(&f, tmp.join(f.file_name().unwrap())).map_err(|e| e.to_string())?;
                }
            }
        }
        let mut at = 0usize;
        for t in h["files"].as_array().into_iter().flatten() {
            let n = t["name"].as_str().unwrap_or("").to_lowercase();
            let (tw, th) = (t["w"].as_u64().unwrap_or(0) as usize, t["h"].as_u64().unwrap_or(0) as usize);
            let size = tw * th * 4;
            if !safe_name(&n) || !known.contains_key(&n) || tw == 0 || th == 0 || tw > 4096 || th > 4096 || at + size > px.len() {
                return Err("Livrée invalide.".into());
            }
            let img = &px[at..at + size];
            at += size;
            if let Some(old) = find_ci(&tmp, &n) {
                let _ = fs::remove_file(old);
            }
            w(&n, &if n.ends_with(".png") { png(img, tw, th) } else { dds(img, tw, th) })?;
        }
        for (k, f, max) in [("preview", "preview.jpg", 3_000_000), ("icon", "livery.png", 500_000)] {
            if let Ok(b) = base64::engine::general_purpose::STANDARD.decode(h[k].as_str().unwrap_or("")) {
                let ok = if f.ends_with("jpg") { b.starts_with(&[0xff, 0xd8]) } else { b.starts_with(b"\x89PNG") };
                if ok && b.len() <= max {
                    w(f, &b)?;
                }
            }
        }
        w("ui_skin.json", &serde_json::to_vec_pretty(&json!({"skinname": name, "drivername": "", "country": "", "team": "", "number": "0", "priority": 0})).unwrap_or_default())?;
        w(MARK, &serde_json::to_vec(&json!({"name": name, "base": h["base"], "recipe": h["recipe"]})).unwrap_or_default())
    };
    if let Err(e) = go() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let dst = sk.join(&id);
    let old = sk.join(format!("{id}.old_act"));
    let _ = fs::remove_dir_all(&old);
    if dst.exists() {
        fs::rename(&dst, &old).map_err(|_| { let _ = fs::remove_dir_all(&tmp); "Livrée utilisée par un autre programme : ferme le jeu et réessaie.".to_string() })?;
    }
    if let Err(e) = fs::rename(&tmp, &dst) {
        let _ = fs::rename(&old, &dst);
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("Écriture impossible : {e}"));
    }
    let _ = fs::remove_dir_all(&old);
    Ok(id)
}

pub fn delete(car: &Path, id: &str) -> R<()> {
    let p = car.join("skins").join(id);
    if !safe_name(id) || !p.join(MARK).is_file() || fs::symlink_metadata(&p).map_or(true, |m| m.file_type().is_symlink()) {
        return Err("Seules les livrées créées ici peuvent être supprimées.".into());
    }
    fs::remove_dir_all(&p).map_err(|e| format!("Suppression impossible : {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dds_sizes() {
        // meme taille que les petites textures de Content Manager
        assert_eq!(dds(&[128; 64], 4, 4).len(), 212);
        let b = dds(&vec![200; 64 * 64 * 4], 64, 64);
        assert_eq!(&b[84..88], b"DXT5");
        assert_eq!(b.len(), 128 + 4096 + 1024 + 256 + 64 + 16 + 16 + 16);
    }
    #[test]
    fn livery_is_contained() {
        let d = std::env::temp_dir().join(format!("act_liv_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("skins/origine")).unwrap();
        fs::write(d.join("skins/origine/roue.dds"), b"x").unwrap();
        let known: HashMap<String, (u64, usize)> = [("metal_detail.dds".to_string(), (0, 1))].into();
        let h = json!({"name": "Bleu nuit ../..", "base": "origine", "files": [{"name": "metal_detail.dds", "w": 4, "h": 4}]});
        let id = save(&d, &known, &h, &[9; 64]).unwrap();
        assert_eq!(id, "act_bleu_nuit");
        assert!(d.join("skins/act_bleu_nuit/roue.dds").is_file() && d.join("skins/act_bleu_nuit/metal_detail.dds").is_file());
        assert_ne!(save(&d, &known, &h, &[9; 64]).unwrap(), id);
        for bad in ["../x.dds", "autre.dds", ""] {
            assert!(save(&d, &known, &json!({"name": "a", "files": [{"name": bad, "w": 4, "h": 4}]}), &[9; 64]).is_err());
        }
        for bad in ["origine", "..", "../skins/act_bleu_nuit", ""] {
            assert!(delete(&d, bad).is_err());
        }
        delete(&d, &id).unwrap();
        assert!(d.join("skins/origine/roue.dds").is_file());
        assert!(!fs::read_dir(d.join("skins")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("_act")));
        let _ = fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod tied_tests {
    #[test]
    fn linked_to_data() {
        let d = std::env::temp_dir().join(format!("act_tied_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let e = |n: &str, v: &[u8]| [&(n.len() as u32).to_le_bytes()[..], n.as_bytes(), &(v.len() as u32).to_le_bytes(), v].concat();
        let make = |names: &[&str]| {
            let mut b = vec![0u8; 50];
            names.iter().for_each(|n| b.extend(e(n, &[7; 84])));
            b.extend(b"__AC_SHADERS_PATCH_KN5ENC_v1__");
            b.extend(50u32.to_le_bytes());
            b.extend(3u32.to_le_bytes());
            b
        };
        let t = |b: &[u8]| { let p = d.join("m.kn5"); std::fs::write(&p, b).unwrap(); super::tied(&p) };
        assert!(t(&make(&["met.user.a", "acd.checksum.e", "ver.x.i"])));
        assert!(!t(&make(&["met.user.a", "ver.x.i"])));
        let mut bad = make(&["ver.x.i"]);
        let n = bad.len();
        bad[n - 8..n - 4].fill(255);
        assert!(!t(&bad) && !t(b"") && !t(&[0; 400]) && !super::tied(&d.join("absent")));
        let _ = std::fs::remove_dir_all(&d);
    }
}

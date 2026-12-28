//! Mise a jour partielle : on compare ce PC a l'archive du groupe sans la telecharger (sa table des matieres suffit),
//! puis on n'envoie ou on ne prend que les fichiers qui changent.
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Un fichier de l'archive du groupe
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// chemin dans le mod, sans son dossier
    pub rel: String,
    pub crc: u32,
    pub size: u64,
    /// place dans l'archive : debut, fin (en-tete compris)
    pub from: u64,
    pub to: u64,
}
fn u16_(b: &[u8], i: usize) -> Option<u64> {
    b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as u64)
}
fn u32_(b: &[u8], i: usize) -> Option<u64> {
    b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as u64)
}
fn u64_(b: &[u8], i: usize) -> Option<u64> {
    b.get(i..i + 8).map(|x| u64::from_le_bytes(x.try_into().unwrap()))
}
/// Table des matieres : (debut, longueur). `tail` : les derniers octets de l'archive, `at` : leur position.
pub fn table(tail: &[u8], at: u64) -> Option<(u64, u64)> {
    let e = (0..=tail.len().checked_sub(22)?).rev().find(|i| tail[*i..].starts_with(b"PK\x05\x06"))?;
    let (mut len, mut from) = (u32_(tail, e + 12)?, u32_(tail, e + 16)?);
    if len == 0xFFFF_FFFF || from == 0xFFFF_FFFF || u16_(tail, e + 10)? == 0xFFFF {
        let l = e.checked_sub(20).filter(|l| tail[*l..].starts_with(b"PK\x06\x07"))?;
        let z = usize::try_from(u64_(tail, l + 8)?.checked_sub(at)?).ok()?;
        if !tail.get(z..)?.starts_with(b"PK\x06\x06") {
            return None;
        }
        (len, from) = (u64_(tail, z + 40)?, u64_(tail, z + 48)?);
    }
    (from.checked_add(len)? <= at + tail.len() as u64).then_some((from, len))
}
/// Fichiers de l'archive. `dir` : sa table des matieres, `from` : ou elle commence. None : archive inattendue, on prend tout.
pub fn entries(dir: &[u8], from: u64, item: &str) -> Option<Vec<Entry>> {
    let mut o: Vec<Entry> = vec![];
    let mut i = 0;
    while i < dir.len() {
        if !dir[i..].starts_with(b"PK\x01\x02") || o.len() > 20000 {
            return None;
        }
        let (n, x, c) = (u16_(dir, i + 28)? as usize, u16_(dir, i + 30)? as usize, u16_(dir, i + 32)? as usize);
        let name = std::str::from_utf8(dir.get(i + 46..i + 46 + n)?).ok()?.replace('\\', "/");
        let (mut size, csize, mut at) = (u32_(dir, i + 24)?, u32_(dir, i + 20)?, u32_(dir, i + 42)?);
        // grandes tailles : dans le champ zip64
        let ex = dir.get(i + 46 + n..i + 46 + n + x)?;
        let mut k = 0;
        while k + 4 <= ex.len() {
            let (id, l) = (u16_(ex, k)?, u16_(ex, k + 2)? as usize);
            if id == 1 {
                let mut p = k + 4;
                for (v, big) in [(&mut size, true), (&mut { csize }, true), (&mut at, true)] {
                    if big && *v == 0xFFFF_FFFF {
                        *v = u64_(ex, p)?;
                        p += 8;
                    }
                }
            }
            k += 4 + l;
        }
        let (top, rel) = name.split_once('/')?;
        if !top.eq_ignore_ascii_case(item) {
            return None;
        }
        // chemins propres seulement : ces noms viennent du serveur
        if rel.split('/').any(|c| c == ".." || c == "." || c.contains(':')) || rel.starts_with('/') || rel.contains("//") {
            return None;
        }
        // un dossier : garde le temps de calculer les places
        o.push(Entry { rel: rel.to_string(), crc: u32_(dir, i + 16)? as u32, size, from: at, to: 0 });
        i += 46 + n + x + c;
    }
    let mut p: Vec<u64> = o.iter().map(|e| e.from).collect();
    p.push(from);
    p.sort();
    for e in &mut o {
        e.to = *p.iter().find(|x| **x > e.from)?;
    }
    o.retain(|e| !e.rel.is_empty() && !e.rel.ends_with('/'));
    (!o.is_empty()).then_some(o)
}
pub fn crc_of(p: &Path, stop: &dyn Fn() -> bool) -> Option<u32> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = crc32fast::Hasher::new();
    let mut b = vec![0u8; 1 << 20];
    loop {
        if stop() {
            return None;
        }
        match f.read(&mut b).ok()? {
            0 => return Some(h.finalize()),
            n => h.update(&b[..n]),
        }
    }
}
fn same(e: &Entry, p: &Path, stop: &dyn Fn() -> bool) -> bool {
    p.metadata().map_or(false, |m| m.is_file() && m.len() == e.size) && crc_of(p, stop) == Some(e.crc)
}
/// Pour envoyer : (mes fichiers nouveaux ou changes, noms qui disparaissent du groupe)
pub fn to_send(group: &[Entry], mine: &[(String, PathBuf)], stop: &dyn Fn() -> bool) -> (Vec<(String, PathBuf)>, Vec<String>) {
    let g: HashMap<String, &Entry> = group.iter().map(|e| (e.rel.to_lowercase(), e)).collect();
    let have: std::collections::HashSet<String> = mine.iter().map(|m| m.0.to_lowercase()).collect();
    let new = mine.iter().filter(|(r, p)| g.get(&r.to_lowercase()).map_or(true, |e| !same(e, p, stop))).cloned().collect();
    (new, group.iter().filter(|e| !have.contains(&e.rel.to_lowercase())).map(|e| e.rel.clone()).collect())
}
/// Pour installer : ce qui manque ou differe dans mon dossier
pub fn to_take(group: &[Entry], dir: &Path, ok: fn(&Path) -> bool, stop: &dyn Fn() -> bool) -> Vec<Entry> {
    group.iter().filter(|e| ok(Path::new(&e.rel)) && !same(e, &dir.join(&e.rel), stop)).cloned().collect()
}
/// Morceaux a telecharger : les fichiers voisins d'un seul coup, au plus une centaine de demandes
pub fn ranges(l: &[Entry]) -> Vec<(u64, u64)> {
    let mut v: Vec<(u64, u64)> = l.iter().map(|e| (e.from, e.to)).collect();
    v.sort();
    let mut gap = 64 * 1024;
    loop {
        let mut o: Vec<(u64, u64)> = vec![];
        for (a, b) in &v {
            match o.last_mut() {
                Some(x) if *a <= x.1 + gap => x.1 = x.1.max(*b),
                _ => o.push((*a, *b)),
            }
        }
        if o.len() <= 100 {
            return o;
        }
        gap *= 4;
    }
}
/// Morceaux ranges a la suite dans un fichier, lus comme s'ils etaient a leur place dans l'archive. Le reste se lit comme des zeros.
pub struct Pieces {
    pub f: std::fs::File,
    /// (place dans l'archive, longueur, place dans le fichier)
    pub map: Vec<(u64, u64, u64)>,
    pub size: u64,
    pub pos: u64,
}
impl Read for Pieces {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.size || b.is_empty() {
            return Ok(0);
        }
        let Some((a, l, p)) = self.map.iter().find(|m| self.pos >= m.0 && self.pos < m.0 + m.1).copied() else {
            // trou : des zeros jusqu'au morceau suivant, jamais pris pour un fichier (en-tete et somme de controle faux)
            let next = self.map.iter().map(|m| m.0).filter(|a| *a > self.pos).min().unwrap_or(self.size);
            let n = (b.len() as u64).min(next - self.pos) as usize;
            b[..n].fill(0);
            self.pos += n as u64;
            return Ok(n);
        };
        let k = self.pos - a;
        self.f.seek(SeekFrom::Start(p + k))?;
        let n = (b.len() as u64).min(l - k) as usize;
        let n = self.f.read(&mut b[..n])?;
        self.pos += n as u64;
        Ok(n)
    }
}
impl Seek for Pieces {
    fn seek(&mut self, s: SeekFrom) -> std::io::Result<u64> {
        let p = match s {
            SeekFrom::Start(x) => x as i128,
            SeekFrom::End(x) => self.size as i128 + x as i128,
            SeekFrom::Current(x) => self.pos as i128 + x as i128,
        };
        if p < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "position"));
        }
        self.pos = p as u64;
        Ok(self.pos)
    }
}
fn mv(a: &Path, b: &Path) -> Result<(), String> {
    if let Some(d) = b.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if std::fs::rename(a, b).is_ok() {
        return Ok(());
    }
    // autre disque : copie, puis efface
    std::fs::copy(a, b).map_err(|e| e.to_string())?;
    std::fs::remove_file(a).map_err(|e| {
        let _ = std::fs::remove_file(b);
        format!("fichier verrouillé (jeu ouvert ?) : {e}")
    })
}
/// Met en place les fichiers prepares dans `stage`. Ce qu'ils remplacent, et `out` (a retirer), va dans `keep`. Au moindre souci, tout est remis.
pub fn apply(stage: &Path, dir: &Path, keep: &Path, rels: &[String], out: &[String]) -> Result<(), String> {
    let mut undo: Vec<(PathBuf, PathBuf, bool)> = vec![];
    let r = (|| -> Result<(), String> {
        for (rel, put) in out.iter().map(|r| (r, false)).chain(rels.iter().map(|r| (r, true))) {
            let (dst, old) = (dir.join(rel), keep.join(rel));
            let had = dst.is_file();
            if had {
                mv(&dst, &old)?;
            }
            undo.push((dst.clone(), old, had));
            if put {
                mv(&stage.join(rel), &dst)?;
            }
        }
        Ok(())
    })();
    if r.is_err() {
        for (dst, old, had) in undo.iter().rev() {
            let _ = std::fs::remove_file(dst);
            if *had {
                let _ = mv(old, dst);
            }
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn archive_et_morceaux() {
        let t = std::env::temp_dir().join(format!("actuner_part_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let d = t.join("m");
        std::fs::create_dir_all(d.join("ui")).unwrap();
        let big: Vec<u8> = (0..900_000u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        for (n, b) in [("m.kn5", &big[..]), ("models.ini", b"un"), ("ui/fiche.json", b"{}"), ("z.kn5", &big[..500_000])] {
            std::fs::write(d.join(n), b).unwrap();
        }
        let z = t.join("a.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
        for n in ["m.kn5", "models.ini", "ui/fiche.json", "z.kn5"] {
            w.start_file(format!("M/{n}"), zip::write::SimpleFileOptions::default().large_file(true)).unwrap();
            w.write_all(&std::fs::read(d.join(n)).unwrap()).unwrap();
        }
        w.finish().unwrap();
        let a = std::fs::read(&z).unwrap();
        let at = a.len() - 5000;
        let (f, l) = table(&a[at..], at as u64).unwrap();
        let e = entries(&a[f as usize..(f + l) as usize], f, "m").unwrap();
        assert_eq!(e.len(), 4);
        let no = || false;
        assert!(to_take(&e, &d, |_| true, &no).is_empty());
        // un fichier change, un disparait
        std::fs::write(d.join("models.ini"), b"deux").unwrap();
        std::fs::remove_file(d.join("ui/fiche.json")).unwrap();
        std::fs::write(d.join("neuf.ini"), b"n").unwrap();
        let mine: Vec<(String, PathBuf)> = ["m.kn5", "models.ini", "z.kn5", "neuf.ini"].map(|n| (n.to_string(), d.join(n))).to_vec();
        let (new, gone) = to_send(&e, &mine, &no);
        assert_eq!((new.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), gone), (vec!["models.ini", "neuf.ini"], vec!["ui/fiche.json".to_string()]));
        // dans l'autre sens : deux fichiers a prendre, sans les gros
        let need = to_take(&e, &d, |_| true, &no);
        let r = ranges(&need);
        assert!(need.len() == 2 && r.iter().map(|x| x.1 - x.0).sum::<u64>() < 1000, "{r:?}");
        let pf = t.join("p");
        let (mut o, mut map, mut p) = (std::fs::File::create(&pf).unwrap(), vec![], 0u64);
        for (x, y) in r.iter().copied().chain([(f, a.len() as u64)]) {
            o.write_all(&a[x as usize..y as usize]).unwrap();
            map.push((x, y - x, p));
            p += y - x;
        }
        let mut z = open(Pieces { f: std::fs::File::open(&pf).unwrap(), map, size: a.len() as u64, pos: 0 }).unwrap();
        let mut s = String::new();
        z.by_name("M/models.ini").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "un");
        assert!(z.by_name("M/m.kn5").is_err(), "pas telecharge");
        // pose avec retour en arriere : le deuxieme fichier manque, le premier est remis
        let (st, k) = (t.join("st"), t.join("k"));
        std::fs::create_dir_all(&st).unwrap();
        std::fs::write(st.join("models.ini"), b"un").unwrap();
        assert!(apply(&st, &d, &k, &["models.ini".into(), "absent".into()], &["neuf.ini".into()]).is_err());
        assert!(std::fs::read(d.join("models.ini")).unwrap() == b"deux" && d.join("neuf.ini").is_file());
        std::fs::write(st.join("models.ini"), b"un").unwrap();
        apply(&st, &d, &k, &["models.ini".into()], &["neuf.ini".into()]).unwrap();
        assert!(std::fs::read(d.join("models.ini")).unwrap() == b"un" && !d.join("neuf.ini").exists() && std::fs::read(k.join("models.ini")).unwrap() == b"deux");
        let _ = std::fs::remove_dir_all(&t);
    }
}
pub fn open(p: Pieces) -> Result<zip::ZipArchive<Pieces>, String> {
    zip::ZipArchive::with_config(zip::read::Config { archive_offset: zip::read::ArchiveOffset::Known(0) }, p).map_err(|e| e.to_string())
}

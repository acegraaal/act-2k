//! Ou ouvrir la fenetre : au meme endroit que la derniere fois, sur le meme ecran, et toujours visible.
//! Tout est en pixels reels, dans le repere commun a tous les ecrans (un ecran a gauche a des positions negatives).
#![cfg_attr(not(windows), allow(dead_code))]

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mon {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
}
/// Fenetre en taille normale, agrandie ou non, et un point de l'ecran ou elle etait agrandie
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geo {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub max: bool,
    pub at: (f64, f64),
}
/// Barre des taches
const BAR: f64 = 48.0;
/// Barre de titre et bord du bas, en plus de la zone utile
const FRAME: f64 = 40.0;

/// Surface de la fenetre visible sur cet ecran
fn over(g: &Geo, m: &Mon) -> f64 {
    let w = (g.x + g.w).min(m.x + m.w) - g.x.max(m.x);
    let h = (g.y + g.h).min(m.y + m.h) - g.y.max(m.y);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}
fn holds(m: &Mon, p: (f64, f64)) -> bool {
    p.0 >= m.x && p.0 < m.x + m.w && p.1 >= m.y && p.1 < m.y + m.h
}
/// La fenetre se voit encore quelque part ?
pub fn seen(g: &Geo, mons: &[Mon]) -> bool {
    mons.iter().map(|m| over(g, m)).sum::<f64>() >= g.w * g.h * 0.15
}
/// Premiere ouverture, ou ecran debranche : au milieu, agrandie si l'ecran est petit
pub fn fresh(m: &Mon) -> Geo {
    let (aw, ah) = (m.w, m.h - BAR * m.scale);
    let (w, h) = (1380.0 * m.scale, 900.0 * m.scale);
    let max = w + 40.0 * m.scale > aw || h + 60.0 * m.scale > ah;
    let (w, h) = if max { (w.min(aw * 0.85), h.min(ah * 0.85)) } else { (w, h) };
    Geo { x: (m.x + (aw - w) / 2.0).round(), y: (m.y + (ah - h) / 2.0).round(), w: w.round(), h: h.round(), max, at: (m.x + m.w / 2.0, m.y + m.h / 2.0) }
}
/// `mons` : tous les ecrans branches, le principal en premier
pub fn place(saved: Option<Geo>, mons: &[Mon]) -> Option<Geo> {
    let first = mons.first()?;
    let Some(mut g) = saved else { return Some(fresh(first)) };
    if g.max {
        // agrandie : elle se rouvre agrandie sur le meme ecran
        let Some(m) = mons.iter().find(|m| holds(m, g.at)) else { return Some(fresh(first)) };
        // ancien fichier : la taille notee est celle du plein ecran
        if over(&g, m) < g.w * g.h * 0.5 || g.w > m.w * 0.97 && g.h > m.h * 0.85 {
            g = fresh(m);
        }
        g.max = true;
        return Some(g);
    }
    if !seen(&g, mons) {
        return Some(fresh(first));
    }
    let all: f64 = mons.iter().map(|m| over(&g, m)).sum();
    let top = mons.iter().any(|m| holds(m, (g.x + g.w / 2.0, g.y + 12.0)));
    if all >= g.w * g.h * 0.97 && top {
        return Some(g); // telle quelle, meme a cheval sur deux ecrans
    }
    // elle depasse : ramenee en entier sur l'ecran ou on la voyait le plus
    let m = mons.iter().max_by(|a, b| over(&g, a).total_cmp(&over(&g, b)))?;
    g.w = g.w.min(m.w);
    g.h = g.h.min(m.h - (BAR + FRAME) * m.scale);
    g.x = g.x.clamp(m.x, m.x + m.w - g.w);
    g.y = g.y.clamp(m.y, m.y + m.h - (BAR + FRAME) * m.scale - g.h);
    Some(g)
}
pub fn write(g: &Geo) -> String {
    format!("{} {} {} {} {} {} {}", g.x, g.y, g.w, g.h, g.max as u8, g.at.0, g.at.1)
}
/// Les anciennes versions n'ecrivaient que 5 nombres ; agrandie, c'etait la position et la taille plein ecran
pub fn read(t: &str) -> Option<Geo> {
    let v: Vec<f64> = t.split_whitespace().map(|x| x.parse::<f64>().ok().filter(|n| n.is_finite() && n.abs() < 1e6)).collect::<Option<_>>()?;
    if v.len() != 5 && v.len() != 7 || v[2] < 300.0 || v[3] < 200.0 {
        return None;
    }
    let at = if v.len() == 7 { (v[5], v[6]) } else { (v[0] + v[2] / 2.0, v[1] + v[3] / 2.0) };
    Some(Geo { x: v[0], y: v[1], w: v[2], h: v[3], max: v[4] == 1.0, at })
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Mon = Mon { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0, scale: 1.0 };
    const B: Mon = Mon { x: -2560.0, y: -180.0, w: 2560.0, h: 1440.0, scale: 1.25 };
    fn g(x: f64, y: f64, w: f64, h: f64, max: bool) -> Geo {
        Geo { x, y, w, h, max, at: (x + w / 2.0, y + h / 2.0) }
    }
    #[test]
    fn meme_place_sur_le_deuxieme_ecran() {
        let s = g(-2000.0, 100.0, 1400.0, 900.0, false);
        assert_eq!(place(Some(s), &[A, B]), Some(s));
        assert_eq!(read(&write(&s)), Some(s));
        // a cheval sur les deux : gardee aussi
        let s = g(-600.0, 50.0, 1400.0, 900.0, false);
        assert_eq!(place(Some(s), &[A, B]), Some(s));
    }
    #[test]
    fn agrandie_sur_le_bon_ecran() {
        let mut s = g(-2000.0, 100.0, 1400.0, 900.0, true);
        assert_eq!(place(Some(s), &[A, B]), Some(s));
        // taille normale gardee sur A, mais agrandie sur B
        (s.x, s.y) = (100.0, 60.0);
        let p = place(Some(s), &[A, B]).unwrap();
        assert!(p.max && over(&p, &B) == p.w * p.h, "{p:?}");
        // ancien fichier : position plein ecran
        let p = place(read("-2568 -188 2560 1377 1"), &[A, B]).unwrap();
        assert!(p.max && holds(&B, (p.x, p.y)), "{p:?}");
    }
    #[test]
    fn ecran_debranche_ou_valeurs_bizarres() {
        let p = place(Some(g(-2000.0, 100.0, 1400.0, 900.0, false)), &[A]).unwrap();
        assert!(seen(&p, &[A]) && over(&p, &A) == p.w * p.h && !p.max, "{p:?}");
        let p = place(Some(g(-2000.0, 100.0, 1400.0, 900.0, true)), &[A]).unwrap();
        assert!(over(&p, &A) == p.w * p.h, "{p:?}");
        // position d'une fenetre reduite
        assert!(seen(&place(Some(g(-32000.0, -32000.0, 1400.0, 900.0, false)), &[A, B]).unwrap(), &[A, B]));
        // titre au-dessus de l'ecran, ou fenetre plus grande que l'ecran
        for s in [g(100.0, -300.0, 1400.0, 900.0, false), g(1500.0, 700.0, 1400.0, 900.0, false), g(-50.0, 0.0, 3000.0, 2000.0, false)] {
            let p = place(Some(s), &[A]).unwrap();
            assert!(p.y >= 0.0 && p.x >= 0.0 && p.x + p.w <= 1920.0 && p.y + p.h <= 1080.0, "{s:?} {p:?}");
        }
        for t in ["", "1 2 3", "a b c d e", "0 0 10 10 0", "nan 0 1400 900 0", "1e99 0 1400 900 0"] {
            assert_eq!(read(t), None, "{t}");
        }
        assert!(place(None, &[A]).is_some() && place(None, &[]).is_none());
        assert!(fresh(&Mon { x: 0.0, y: 0.0, w: 1366.0, h: 768.0, scale: 1.0 }).max);
    }
}

//! Limites conseillees, calculees pour chaque voiture a partir de ses propres valeurs.
//!
//! `lo..hi` : zone conseillee. `min..max` : au-dela, la voiture devient vraiment instable.
//! Le menu de reglages du jeu (setup.ini) a ses propres unites : N/mm pour les ressorts, 0,1 mm pour la hauteur,
//! mm pour le debattement, 0,01 mm pour le pincement ; les amortisseurs et barres sont en valeur brute.

use crate::core::{get_value, resolve, Edits, Files};
use crate::util::num;
use serde_json::{json, Value};

const SF: &str = "suspensions.ini";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lim {
    pub min: f64,
    pub lo: f64,
    pub hi: f64,
    pub max: f64,
}

/// Arrondi a 3 chiffres utiles : des bornes lisibles
fn r3(x: f64) -> f64 {
    if x == 0.0 {
        return 0.0;
    }
    let p = 10f64.powf(x.abs().log10().floor() - 2.0);
    let v = (x / p).round() * p;
    (v * 1e6).round() / 1e6
}

fn ratio(b: f64, min: f64, lo: f64, hi: f64, max: f64) -> Lim {
    Lim { min: r3(b * min), lo: r3(b * lo), hi: r3(b * hi), max: r3(b * max) }
}
fn delta(b: f64, min: f64, lo: f64, hi: f64, max: f64) -> Lim {
    let r = |x: f64| (x * 1e6).round() / 1e6;
    Lim { min: r(b + min), lo: r(b + lo), hi: r(b + hi), max: r(b + max) }
}

/// Limites d'un reglage de suspension, en unites de suspensions.ini. `base` = valeur d'origine de cette voiture
pub fn limits(files: &Files, axle: &str, key: &str) -> Option<Lim> {
    let v = |s: &str, k: &str| get_value(files, SF, s, k).and_then(|x| num(&x));
    let b = v(axle, key)?;
    let (a, k) = (axle.to_uppercase(), key.to_uppercase());
    let pos = |l: Lim| if b > 0.0 { Some(l) } else { None };
    match (a.as_str(), k.as_str()) {
        ("ARB", "FRONT" | "REAR") => pos(ratio(b, 0.25, 0.5, 1.7, 2.5)),
        ("BASIC", "CG_LOCATION") => Some(delta(b, -0.08, -0.04, 0.04, 0.08)),
        ("FRONT" | "REAR", _) => match k.as_str() {
            "SPRING_RATE" => pos(ratio(b, 0.6, 0.75, 1.4, 1.7)),
            "DAMP_BUMP" | "DAMP_FAST_BUMP" | "DAMP_REBOUND" | "DAMP_FAST_REBOUND" => pos(ratio(b, 0.5, 0.7, 1.5, 2.0)),
            "BUMP_STOP_RATE" => pos(ratio(b, 0.4, 0.6, 1.8, 2.5)),
            "PACKER_RANGE" => pos(ratio(b, 0.6, 0.75, 1.1, 1.25)),
            "ROD_LENGTH" => {
                // moins de debattement = moins de marge pour baisser la caisse
                let t = v(axle, "PACKER_RANGE").filter(|t| (0.02..0.4).contains(t)).unwrap_or(0.09);
                let d = (t * 0.25).clamp(0.012, 0.030);
                Some(delta(b, -d * 1.5, -d, 0.025, 0.045))
            }
            "TRACK" => pos(delta(b, -0.08, -0.03, 0.04, 0.09)),
            "PROGRESSIVE_SPRING_RATE" => pos(ratio(b, 0.0, 0.4, 2.0, 4.0)),
            "STATIC_CAMBER" => Some(delta(b, -2.5, -1.5, 1.0, 2.0)),
            "TOE_OUT" => Some(delta(b, -0.0015, -0.0007, 0.0007, 0.0015)),
            _ => None,
        },
        _ => None,
    }
}

/// Limites de n'importe quel reglage rapide, toujours a partir de la valeur d'origine de la voiture
pub fn field_limits(files: &Files, file: &str, sec: &str, key: &str) -> Option<Lim> {
    let f = file.to_lowercase();
    if f == SF {
        return limits(files, sec, key);
    }
    let b = num(&get_value(files, file, sec, key)?)?;
    let (k, su) = (key.to_uppercase(), sec.to_uppercase());
    if f == "drivetrain.ini" && matches!(su.as_str(), "DIFFERENTIAL" | "AWD" | "AWD2") {
        // blocages de 0 a 1 (certains mods les ecrivent en %), part avant toujours en %
        let u = if k == "FRONT_SHARE" || b > 1.5 { 100.0 } else { 1.0 };
        let span = |a: f64, c: f64, top: f64| Lim { min: 0.0, lo: (((b / u - a).max(0.0) * 1e4).round() / 1e4) * u, hi: (((b / u + c).min(top) * 1e4).round() / 1e4) * u, max: top * u };
        return match k.as_str() {
            "FRONT_SHARE" => Some(Lim { max: 95.0_f64.max(b), ..span(0.15, 0.15, 0.95) }),
            _ if k.ends_with("PRELOAD") => (b > 0.0).then(|| ratio(b, 0.0, 0.4, 2.0, 5.0)),
            _ if k.ends_with("POWER") || k.ends_with("COAST") => Some(span(0.25, 0.35, 1.0)).filter(|_| (0.0..=u).contains(&b)),
            _ => None,
        };
    }
    if k == "DEFAULT_TURBO_ADJUSTMENT" {
        return (0.0..=1.0).contains(&b).then(|| Lim { min: 0.0, lo: (b - 0.5).max(0.0), hi: 1.0, max: 1.0 });
    }
    if f == "aero.ini" && k == "ANGLE" {
        return Some(delta(b, -8.0, -4.0, 5.0, 12.0));
    }
    if f == "brakes.ini" && k.ends_with("_MAX_GLOW") {
        return (b >= 0.0).then(|| Lim { min: 0.0, lo: 0.0, hi: b.max(100.0), max: (b * 1.5).max(200.0) });
    }
    if f == "car.ini" && k == "FUEL" {
        let top = num(&get_value(files, file, sec, "MAX_FUEL")?)?.max(b);
        return (b > 0.0 && top > 2.0).then(|| Lim { min: 1.0_f64.min(b), lo: 5.0_f64.min(b), hi: top, max: top });
    }
    if f == "car.ini" && k == "STEER_RATIO" && b < 0.0 {
        let l = ratio(-b, 0.5, 0.75, 1.2, 1.5);
        return Some(Lim { min: -l.max, lo: -l.hi, hi: -l.lo, max: -l.min });
    }
    if !(b > 0.0) {
        return None;
    }
    if f == "engine.ini" && k.starts_with("LAG_") {
        // le temps de reponse suit l'ecart a 1, pas la valeur
        let d = 1.0 - b;
        let r = |x: f64| ((1.0 - d * x) * 1e6).round() / 1e6;
        return (d > 1e-5 && d < 0.5).then(|| Lim { min: r(3.0), lo: r(1.8), hi: r(0.65), max: r(0.35) });
    }
    let l = match (f.as_str(), k.as_str()) {
        ("car.ini", "TOTALMASS") => ratio(b, 0.6, 0.75, 1.25, 1.6),
        ("engine.ini", "LIMITER") => ratio(b, 0.7, 0.85, 1.15, 1.3),
        ("engine.ini", "MINIMUM") => ratio(b, 0.6, 0.8, 1.4, 2.0),
        ("engine.ini", "INERTIA") => ratio(b, 0.4, 0.6, 1.4, 2.0),
        ("brakes.ini", "MAX_TORQUE") => ratio(b, 0.5, 0.7, 1.5, 2.2),
        ("brakes.ini", "HANDBRAKE_TORQUE") => ratio(b, 0.4, 0.7, 2.0, 4.0),
        ("brakes.ini", "FRONT_SHARE") => delta(b, -0.15, -0.08, 0.08, 0.15),
        ("tyres.ini", "DY0" | "DX0" | "DY_REF" | "DX_REF") => ratio(b, 0.7, 0.85, 1.15, 1.35),
        ("tyres.ini", "WIDTH") => ratio(b, 0.75, 0.88, 1.15, 1.35),
        ("tyres.ini", "RADIUS") => ratio(b, 0.93, 0.97, 1.03, 1.07),
        ("tyres.ini", "PRESSURE_STATIC") => {
            // sans sortir du menu du jeu, qui rabote ce qui depasse
            let mut l = delta(b, -10.0, -5.0, 4.0, 10.0);
            let w = if sec.to_uppercase().starts_with("FRONT") { "PRESSURE_LF" } else { "PRESSURE_LR" };
            let g = |k: &str| get_value(files, "setup.ini", w, k).and_then(|x| num(&x));
            if let Some(m) = g("MIN").filter(|m| *m < b && *m > l.min) {
                l.min = m;
                l.lo = l.lo.max(m + (b - m) * 0.25);
            }
            if let Some(m) = g("MAX").filter(|m| *m > b && *m < l.max) {
                l.max = m;
                l.hi = l.hi.min(m - (m - b) * 0.25);
            }
            l
        }
        ("tyres.ini", "RATE") => ratio(b, 0.6, 0.8, 1.25, 1.6),
        ("tyres.ini", "FRICTION_K") => ratio(b, 0.4, 0.6, 1.1, 1.3),
        ("engine.ini", "MAX_BOOST" | "WASTEGATE") => ratio(b, 0.4, 0.7, 1.35, 1.8),
        ("drivetrain.ini", g) if g.starts_with("GEAR_") => ratio(b, 0.7, 0.85, 1.18, 1.4),
        ("engine.ini", "TORQUE") => ratio(b, 0.2, 0.6, 1.6, 2.5),
        ("engine.ini", "REFERENCE_RPM") => ratio(b, 0.5, 0.75, 1.25, 1.6),
        ("engine.ini", "RPM_THRESHOLD") => ratio(b, 0.8, 0.95, 1.4, 2.0),
        ("engine.ini", "TURBO_BOOST_THRESHOLD") => ratio(b, 0.6, 0.95, 2.0, 4.0),
        ("drivetrain.ini", "CHANGE_UP_TIME" | "CHANGE_DN_TIME") => ratio(b, 0.2, 0.5, 1.4, 2.0),
        ("drivetrain.ini", "MAX_TORQUE") => ratio(b, 0.5, 0.9, 2.5, 5.0),
        ("electronics.ini", "SLIP_RATIO_LIMIT") => ratio(b, 0.5, 0.75, 1.4, 2.0),
        ("electronics.ini", "RATE_HZ") => ratio(b, 0.3, 0.6, 1.5, 2.5),
        ("brakes.ini", "TORQUE_K") => ratio(b, 0.3, 0.6, 1.2, 1.8),
        ("brakes.ini", "COOL_TRANSFER") => ratio(b, 0.5, 0.8, 1.8, 3.0),
        ("tyres.ini", "PRESSURE_IDEAL") => delta(b, -8.0, -3.0, 3.0, 8.0),
        ("car.ini", "STEER_LOCK") => ratio(b, 0.5, 0.7, 1.4, 2.0),
        ("car.ini", "STEER_RATIO") => ratio(b, 0.5, 0.75, 1.2, 1.5),
        ("car.ini", "FFMULT") => ratio(b, 0.3, 0.6, 1.4, 2.0),
        ("car.ini", "MAX_FUEL") => ratio(b, 0.3, 0.6, 1.5, 2.5),
        ("car.ini", "CONSUMPTION") => ratio(b, 0.0, 0.5, 1.4, 2.5),
        ("aero.ini", "CL_GAIN") => ratio(b, 0.2, 0.6, 1.6, 3.0),
        ("aero.ini", "CD_GAIN") => ratio(b, 0.2, 0.6, 1.3, 2.0),
        ("drivetrain.ini", "FINAL") => ratio(b, 0.6, 0.8, 1.3, 1.6),
        _ => return None,
    };
    let top = if k == "FRONT_SHARE" { 0.95 } else { f64::MAX };
    Some(Lim { min: l.min, lo: l.lo, hi: l.hi.min(top), max: l.max.min(top) })
}

fn fr(x: f64, unit: &str) -> String {
    let s = if x.abs() >= 1000.0 { format!("{:.0}", x) } else { format!("{}", (x * 1e4).round() / 1e4) };
    let s = s.replace('.', ",");
    if unit.is_empty() { s } else { format!("{s} {unit}") }
}

/// Deux reglages peuvent porter le meme nom dans le jeu : celui dont l'effet est a expliquer
pub fn effect_key<'a>(sec: &str, key: &'a str) -> &'a str {
    match (sec.to_uppercase().as_str(), key.to_uppercase().as_str()) {
        ("AWD" | "AWD2", "FRONT_SHARE") => "AWD_SHARE",
        ("CLUTCH", "MAX_TORQUE") => "CLUTCH",
        ("ABS" | "ABS_V2", "SLIP_RATIO_LIMIT") => "ABS",
        _ => key,
    }
}

/// Ce qui arrive quand on va trop loin, en clair
pub fn effect(key: &str, high: bool) -> &'static str {
    match (key.to_uppercase().as_str(), high) {
        ("SPRING_RATE", true) => "la voiture saute sur les bosses et perd du grip",
        ("SPRING_RATE", false) => "la caisse s'écrase et tape en butée",
        ("DAMP_BUMP" | "DAMP_FAST_BUMP" | "DAMP_REBOUND" | "DAMP_FAST_REBOUND", true) => "la roue ne suit plus la route",
        ("DAMP_BUMP" | "DAMP_FAST_BUMP" | "DAMP_REBOUND" | "DAMP_FAST_REBOUND", false) => "la voiture rebondit sans s'arrêter",
        ("FRONT" | "REAR", true) => "la roue intérieure se lève en virage",
        ("FRONT" | "REAR", false) => "la voiture penche beaucoup",
        ("ROD_LENGTH", true) => "la voiture est trop haute et peut se retourner",
        ("ROD_LENGTH", false) => "elle touche le sol",
        ("BUMP_STOP_RATE" | "PACKER_RANGE", _) => "la suspension tape trop fort ou trop tôt",
        ("STATIC_CAMBER", _) => "le pneu ne touche plus le sol à plat, elle perd du grip",
        ("TOE_OUT", _) => "la voiture devient nerveuse et freine toute seule",
        ("CG_LOCATION", _) => "l'équilibre de la voiture change complètement",
        ("TOTALMASS", true) => "la voiture devient très lourde et freine mal",
        ("LIMITER", true) => "le moteur n'a plus de couple à ce régime",
        ("LIMITER", false) => "le moteur coupe trop tôt",
        ("MAX_TORQUE", true) => "les roues bloquent tout de suite",
        ("MAX_TORQUE", false) => "la voiture ne freine presque plus",
        ("FRONT_SHARE", true) => "l'avant bloque et la voiture va tout droit au freinage",
        ("FRONT_SHARE", false) => "l'arrière bloque et part en tête-à-queue",
        ("DY0" | "DX0" | "DY_REF" | "DX_REF", true) => "la voiture colle à la route de façon irréelle",
        ("DY0" | "DX0" | "DY_REF" | "DX_REF", false) => "la voiture glisse partout",
        ("WIDTH" | "RADIUS", _) => "la roue ne correspond plus au modèle 3D",
        ("PRESSURE_STATIC", true) => "le pneu touche moins le sol et glisse",
        ("PRESSURE_STATIC", false) => "le pneu s'écrase et chauffe",
        ("CLUTCH", true) => "plus d'effet au-delà",
        ("CLUTCH", false) => "l'embrayage patine à pleine charge",
        ("ABS", true) => "les roues bloquent avant qu'il agisse",
        ("ABS", false) => "elle freine beaucoup moins fort",
        ("SLIP_RATIO_LIMIT", true) => "il ne sert presque plus à rien",
        ("SLIP_RATIO_LIMIT", false) => "il coupe tout le temps le moteur",
        ("RATE_HZ", _) => "le freinage devient irrégulier",
        ("TORQUE", true) => "l'arrière peut partir dès que tu lèves le pied",
        ("TORQUE", false) => "la voiture ne ralentit plus sans freiner",
        ("REFERENCE_RPM", true) => "le turbo souffle trop tard",
        ("REFERENCE_RPM", false) => "toute la puissance arrive dès le bas",
        ("LAG_UP" | "LAG_DN", true) => "le turbo met une éternité à réagir",
        ("LAG_UP" | "LAG_DN", false) => "le turbo n'a plus aucun temps de réponse",
        ("RPM_THRESHOLD" | "TURBO_BOOST_THRESHOLD", true) => "le moteur ne casse plus jamais",
        ("RPM_THRESHOLD" | "TURBO_BOOST_THRESHOLD", false) => "le moteur casse très vite",
        ("CHANGE_UP_TIME" | "CHANGE_DN_TIME", true) => "les vitesses passent très lentement",
        ("CHANGE_UP_TIME" | "CHANGE_DN_TIME", false) => "les vitesses passent d'un coup, sans aucun temps",
        ("TORQUE_K", true) => "les freins surchauffent tout de suite",
        ("TORQUE_K", false) => "les freins restent froids",
        ("COOL_TRANSFER", true) => "les freins restent froids",
        ("COOL_TRANSFER", false) => "les freins surchauffent",
        ("FRONT_MAX_GLOW" | "REAR_MAX_GLOW", _) => "les disques éblouissent",
        ("PRESSURE_IDEAL", _) => "le pneu n'atteint jamais sa bonne pression",
        ("TRACK", true) => "les roues sortent des ailes",
        ("TRACK", false) => "les roues rentrent dans la caisse",
        ("PROGRESSIVE_SPRING_RATE", _) => "la suspension durcit d'un coup",
        ("STEER_LOCK" | "STEER_RATIO", true) => "il faut tourner énormément le volant",
        ("STEER_LOCK" | "STEER_RATIO", false) => "la direction devient trop nerveuse",
        ("FFMULT", true) => "le volant est dur partout et tu ne sens plus rien",
        ("FFMULT", false) => "tu ne sens plus la route",
        ("MAX_FUEL" | "FUEL", true) => "la voiture devient lourde",
        ("MAX_FUEL" | "FUEL", false) => "tu tombes vite en panne",
        ("CONSUMPTION", _) => "la consommation n'a plus rien de normal",
        ("ANGLE" | "CL_GAIN", true) => "elle colle au sol à haute vitesse et l'équilibre change",
        ("ANGLE" | "CL_GAIN", false) => "elle devient légère à haute vitesse",
        ("CD_GAIN", true) => "elle plafonne très tôt en ligne droite",
        ("CD_GAIN", false) => "l'air ne la freine presque plus",
        ("TOTALMASS", false) => "la voiture devient trop légère pour ses suspensions et saute",
        ("AWD_SHARE", true) => "elle tire tout droit comme une traction",
        ("AWD_SHARE", false) => "l'arrière part comme sur une propulsion",
        ("MINIMUM", _) => "le ralenti n'a plus rien de normal",
        ("INERTIA", true) => "le moteur monte très lentement en régime",
        ("INERTIA", false) => "le régime s'affole au moindre coup d'accélérateur",
        ("HANDBRAKE_TORQUE", true) => "l'arrière bloque d'un coup",
        ("HANDBRAKE_TORQUE", false) => "le frein à main ne sert plus à rien",
        ("RATE", true) => "le pneu devient dur comme du bois et la voiture saute",
        ("RATE", false) => "le pneu s'écrase et la voiture flotte",
        ("FRICTION_K", true) => "les pneus surchauffent tout de suite",
        ("FRICTION_K", false) => "les pneus restent froids et accrochent moins",
        ("MAX_BOOST" | "WASTEGATE", true) => "la puissance arrive d'un coup et les pneus ne suivent plus",
        ("MAX_BOOST" | "WASTEGATE", false) => "le turbo ne pousse presque plus",
        (g, true) if g.starts_with("GEAR_") => "cette vitesse est trop courte, tu changes tout de suite",
        (g, false) if g.starts_with("GEAR_") => "cette vitesse est trop longue, le moteur tombe à bas régime",
        (d, true) if d.ends_with("POWER") || d.ends_with("COAST") || d.ends_with("PRELOAD") => "la voiture tourne beaucoup moins",
        (d, false) if d.ends_with("POWER") || d.ends_with("COAST") || d.ends_with("PRELOAD") => "une roue peut patiner toute seule",
        ("FINAL", true) => "les vitesses sont trop courtes",
        ("FINAL", false) => "les vitesses sont trop longues, elle n'accélère plus",
        _ => "la voiture devient instable",
    }
}

const WATCH: [(&str, &str, &str, &str); 21] = [
    ("ARB", "FRONT", "Barre antiroulis avant", "Nm/k"),
    ("ARB", "REAR", "Barre antiroulis arrière", "Nm/k"),
    ("BASIC", "CG_LOCATION", "Répartition de masse", "ratio"),
    ("FRONT", "SPRING_RATE", "Ressorts avant", "N/m"),
    ("REAR", "SPRING_RATE", "Ressorts arrière", "N/m"),
    ("FRONT", "DAMP_BUMP", "Compression lente avant", "Ns/m"),
    ("REAR", "DAMP_BUMP", "Compression lente arrière", "Ns/m"),
    ("FRONT", "DAMP_FAST_BUMP", "Compression rapide avant", "Ns/m"),
    ("REAR", "DAMP_FAST_BUMP", "Compression rapide arrière", "Ns/m"),
    ("FRONT", "DAMP_REBOUND", "Détente lente avant", "Ns/m"),
    ("REAR", "DAMP_REBOUND", "Détente lente arrière", "Ns/m"),
    ("FRONT", "DAMP_FAST_REBOUND", "Détente rapide avant", "Ns/m"),
    ("REAR", "DAMP_FAST_REBOUND", "Détente rapide arrière", "Ns/m"),
    ("FRONT", "ROD_LENGTH", "Hauteur avant", "m"),
    ("REAR", "ROD_LENGTH", "Hauteur arrière", "m"),
    ("FRONT", "BUMP_STOP_RATE", "Butée avant", "N/m"),
    ("REAR", "BUMP_STOP_RATE", "Butée arrière", "N/m"),
    ("FRONT", "STATIC_CAMBER", "Carrossage avant", "°"),
    ("REAR", "STATIC_CAMBER", "Carrossage arrière", "°"),
    ("FRONT", "TOE_OUT", "Pincement avant", "m"),
    ("REAR", "TOE_OUT", "Pincement arrière", "m"),
];

/// Avertissements sur les suspensions modifiees, par rapport aux limites de cette voiture
pub fn warnings(base: &Files, files: &Files) -> Vec<String> {
    let v = |f: &Files, s: &str, k: &str| get_value(f, SF, s, k).and_then(|x| num(&x));
    let mut out = vec![];
    for (s, k, name, unit) in WATCH {
        let (Some(b), Some(a), Some(l)) = (v(base, s, k), v(files, s, k), limits(base, s, k)) else { continue };
        if (a - b).abs() < 1e-9 {
            continue;
        }
        let tol = (l.max - l.min) * 2e-3; // l'arrondi d'ecriture n'est pas un depassement
        let high = a > l.max + tol;
        if high || a < l.min - tol {
            let val = |x: f64| crate::core::unit_show(unit).map_or_else(|| fr(x, ""), |(k, _)| crate::core::short(x * k));
            out.push(format!("{name} {} : {}. Conseillé pour cette voiture : {} à {}.", if high { "trop haut" } else { "trop bas" }, effect(k, high), val(l.lo), { let u = crate::core::unit_show(unit).map_or(unit, |x| x.1); format!("{}{}{u}", val(l.hi), if u.is_empty() { "" } else { " " }) }));
        }
    }
    // ressorts et amortisseurs doivent aller ensemble : amortissement relatif compare a l'origine
    for (ax, name) in [("FRONT", "avant"), ("REAR", "arrière")] {
        let r = |k: &str| Some(v(files, ax, k)? / v(base, ax, k).filter(|b| *b > 0.0)?);
        if let (Some(k), Some(c)) = (r("SPRING_RATE").filter(|x| *x > 0.0), r("DAMP_REBOUND")) {
            let z = c / k.sqrt();
            if (k - 1.0).abs() > 0.01 && z < 0.8 {
                out.push(format!("Ressorts {name} plus durs mais amortisseurs presque pas : la voiture va rebondir. Monte aussi la détente {name}."));
            }
        }
    }
    out
}

/// (prefixe de section, cle suspensions.ini, valeur du menu pour 1 unite de suspensions.ini, nom, unite affichee, valeur affichee pour 1 du menu)
const MENU: [(&str, &str, f64, &str, &str, f64); 10] = [
    ("SPRING_RATE", "SPRING_RATE", 1e-3, "Ressort", "N/mm", 1.0),
    ("ROD_LENGTH", "ROD_LENGTH", 1e4, "Hauteur", "mm", 0.1),
    ("DAMP_BUMP", "DAMP_BUMP", 1.0, "Compression lente", "", 1.0),
    ("DAMP_FAST_BUMP", "DAMP_FAST_BUMP", 1.0, "Compression rapide", "", 1.0),
    ("DAMP_REBOUND", "DAMP_REBOUND", 1.0, "Détente lente", "", 1.0),
    ("DAMP_FAST_REBOUND", "DAMP_FAST_REBOUND", 1.0, "Détente rapide", "", 1.0),
    ("PACKER_RANGE", "PACKER_RANGE", 1e3, "Débattement", "mm", 1.0),
    ("BUMP_STOP_RATE", "BUMP_STOP_RATE", 1e-3, "Butée", "N/mm", 1.0),
    ("CAMBER", "STATIC_CAMBER", 1.0, "Carrossage", "°", 1.0),
    ("TOE_OUT", "TOE_OUT", 1e5, "Pincement", "mm", 0.01),
];

fn short(x: f64) -> String {
    let v = (x * 1e8).round() / 1e8;
    format!("{}", if v == 0.0 { 0.0 } else { v })
}

/// Compare chaque plage du menu du jeu a ce que la voiture supporte. Ne fait que resserrer ce qui est demesure,
/// ou elargir juste assez pour contenir une valeur que le joueur a changee.
pub fn menu(base: &Files, files: &Files) -> Vec<Value> {
    let Some(sf) = resolve(base, "setup.ini") else { return vec![] };
    let mut out = vec![];
    let get = |s: &str, k: &str| get_value(base, &sf, s, k).and_then(|x| num(&x));
    let now = |s: &str, k: &str| get_value(files, &sf, s, k).and_then(|x| num(&x));
    let mut one = |sec: String, twin: Option<String>, ax: &str, key: &str, u: f64, name: String, unit: &str, disp: f64| {
        let (Some(min0), Some(max0), Some(mut step)) = (get(&sec, "MIN"), get(&sec, "MAX"), get(&sec, "STEP")) else { return };
        if key == "STATIC_CAMBER" {
            step *= 0.1; // un clic de carrossage = 0,1 degre par unite de STEP
        }
        if !(step > 0.0 && max0 > min0) {
            return;
        }
        let Some(l) = limits(base, ax, key) else { return };
        let (Some(b), Some(c)) = (get_value(base, SF, ax, key).and_then(|x| num(&x)), get_value(files, SF, ax, key).and_then(|x| num(&x))) else { return };
        let (b, c) = (b * u, c * u);
        let changed = (b - c).abs() > 1e-6 * b.abs().max(1e-3);
        // mod dont la valeur d'origine est hors de son propre menu : on part du bord, comme le jeu
        let mid = b.clamp(min0, max0);
        let (mut lo, mut hi) = (l.min * u + (mid - b), l.max * u + (mid - b));
        let eps = step * 1e-6;
        lo = lo.max(min0);
        hi = hi.min(max0);
        let mut out_of = false;
        if changed {
            out_of = c < min0 - eps || c > max0 + eps;
            lo = lo.min(c);
            hi = hi.max(c);
        }
        // on reste sur les crans du mod
        let snap = |x: f64, up: bool| { let n = (x - min0) / step; min0 + step * if up { (n - 1e-6).ceil() } else { (n + 1e-6).floor() } };
        let (mut a, mut z) = (snap(lo, changed && c < min0 || false), snap(hi, false));
        if !(changed && c < min0) {
            a = snap(lo, true);
        }
        if changed && lo >= c - eps {
            a = snap(c, false);
        }
        if changed && hi <= c + eps {
            z = snap(c, true);
        }
        if (hi - max0).abs() < eps {
            z = max0;
        }
        if (z - a) / step < 2.0 - 1e-6 {
            return;
        }
        // un petit depassement n'est pas un probleme : on ne touche qu'a ce qui deborde nettement
        let tol = (z - a) * 0.12;
        if !out_of {
            if a - min0 < tol {
                a = min0;
            }
            if max0 - z < tol {
                z = max0;
            }
        }
        let same = |x: f64, y: f64| (x - y).abs() < (step * 1e-3).max(1e-7);
        let state = if same(a, min0) && same(z, max0) { "ok" } else if out_of { "out" } else { "wide" };
        let (cm, cx) = (now(&sec, "MIN").unwrap_or(min0), now(&sec, "MAX").unwrap_or(max0));
        let done = state != "ok" && same(cm, a) && same(cx, z);
        let mut secs = vec![sec.clone()];
        secs.extend(twin.filter(|t| get(t, "MIN").is_some() && get(t, "MAX").is_some()));
        out.push(json!({"name": name, "secs": secs, "file": sf, "unit": unit, "state": state, "done": done,
            "min": short(a), "max": short(z), "from": [min0 * disp, max0 * disp], "to": [a * disp, z * disp], "now": [cm * disp, cx * disp], "value": c * disp}));
    };
    for (ax, nm) in [("FRONT", "avant"), ("REAR", "arrière")] {
        one(format!("ARB_{ax}"), None, "ARB", ax, 1.0, format!("Barre antiroulis {nm}"), "", 1.0);
    }
    for (pre, key, u, name, unit, disp) in MENU {
        for (ax, l, r, nm) in [("FRONT", "LF", "RF", "avant"), ("REAR", "LR", "RR", "arrière")] {
            one(format!("{pre}_{l}"), Some(format!("{pre}_{r}")), ax, key, u, format!("{name} {nm}"), unit, disp);
        }
    }
    out
}

/// Avertissements du menu du jeu : valeur choisie dans l'app mais impossible a atteindre dans le jeu
/// Reglages poses par l'app (assistant, preset adapte) : le menu du jeu suit, sinon le jeu rabote la valeur
pub fn fit_out(base: &Files, files: &Files, e: &mut Edits) -> Vec<(String, String, String)> {
    let txt = |v: &Value| v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string());
    let n = |v: &Value| format!("{}", (v.as_f64().unwrap_or(0.0) * 100.0).round() / 100.0).replace('.', ",");
    let rng = |v: &Value, u: &str| format!("{} à {} {u}", n(&v[0]), n(&v[1])).trim_end().to_string();
    let mut out = vec![];
    let rows = menu(base, files);
    // valeur revenue dans le menu d'origine : l'elargissement n'a plus de raison d'etre
    for r in rows.iter().filter(|r| r["state"] != "out") {
        let f = |k: &str, i: usize| r[k][i].as_f64().unwrap_or(0.0);
        let eps = (f("from", 1) - f("from", 0)).abs() * 1e-6;
        if f("now", 0) < f("from", 0) - eps || f("now", 1) > f("from", 1) + eps {
            for s in r["secs"].as_array().into_iter().flatten() {
                e.remove(&txt(&r["file"]), &txt(s), "MIN");
                e.remove(&txt(&r["file"]), &txt(s), "MAX");
            }
        }
    }
    for r in rows.iter().filter(|r| blocked(r)) {
        let f = |k: &str, i: usize| r[k][i].as_f64().unwrap_or(0.0);
        let v = r["value"].as_f64().unwrap_or(0.0);
        // seul le cote depasse bouge
        let (side, i) = if v < f("now", 0) { ("MIN", 0) } else { ("MAX", 1) };
        for s in r["secs"].as_array().into_iter().flatten() {
            e.set(&txt(&r["file"]), &txt(s), side, &txt(&r[if i == 0 { "min" } else { "max" }]));
        }
        let u = txt(&r["unit"]);
        let mut to = r["now"].clone();
        to[i] = r["to"][i].clone();
        out.push((format!("Menu du jeu · {}", txt(&r["name"])), rng(&r["now"], &u), rng(&to, &u)));
    }
    out
}
/// La valeur est hors de ce que permet le menu du jeu, qui la raboterait
fn blocked(r: &Value) -> bool {
    let f = |i: usize| r["now"][i].as_f64().unwrap_or(0.0);
    let (v, eps) = (r["value"].as_f64().unwrap_or(0.0), (f(1) - f(0)).abs() * 1e-6);
    r["state"] == "out" && (v < f(0) - eps || v > f(1) + eps)
}
pub fn menu_warnings(base: &Files, files: &Files, _e: &Edits) -> Vec<String> {
    let l: Vec<String> = menu(base, files).iter().filter(|r| blocked(r)).map(|r| r["name"].as_str().unwrap_or("").to_lowercase()).collect();
    if l.is_empty() {
        return vec![];
    }
    vec![format!("Plus loin que le menu de réglages du jeu : {}. L'app élargit ce menu toute seule quand tu appliques.", l.join(", "))]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn car(setup: &str) -> Files {
        let mut f = Files::new();
        f.insert(SF.into(), b"[BASIC]\r\nCG_LOCATION=0.5\r\n[ARB]\r\nFRONT=20000\r\nREAR=10000\r\n[FRONT]\r\nSPRING_RATE=50000\r\nROD_LENGTH=0.050\r\nPACKER_RANGE=0.1\r\nDAMP_REBOUND=5000\r\nSTATIC_CAMBER=-2.0\r\nTOE_OUT=0.0002\r\n[REAR]\r\nSPRING_RATE=40000\r\nROD_LENGTH=0.035\r\nDAMP_REBOUND=4000\r\n".to_vec());
        f.insert("setup.ini".into(), setup.as_bytes().to_vec());
        f
    }
    fn set(f: &Files, sec: &str, k: &str, v: &str) -> Files {
        let mut g = f.clone();
        let t = String::from_utf8(f[SF].clone()).unwrap();
        g.insert(SF.into(), crate::core::set_ini_value(&t, sec, k, v).unwrap().0.into_bytes());
        g
    }
    fn find<'a>(v: &'a [Value], n: &str) -> &'a Value {
        v.iter().find(|r| r["name"] == n).unwrap()
    }

    #[test]
    fn menu_is_narrowed_around_the_car() {
        let f = car("[SPRING_RATE_LF]\r\nMIN=10\r\nMAX=200\r\nSTEP=10\r\n[SPRING_RATE_RF]\r\nMIN=10\r\nMAX=200\r\nSTEP=10\r\n[ROD_LENGTH_LR]\r\nMIN=600\r\nMAX=1500\r\nSTEP=10\r\n[CAMBER_LF]\r\nMIN=-3\r\nMAX=-1\r\nSTEP=1\r\n[TOE_OUT_LF]\r\nMIN=-1200\r\nMAX=1200\r\nSTEP=10\r\n");
        let m = menu(&f, &f);
        let s = find(&m, "Ressort avant");
        assert_eq!((s["state"].as_str(), s["min"].as_str(), s["max"].as_str()), (Some("wide"), Some("30"), Some("80")));
        assert_eq!(s["secs"], json!(["SPRING_RATE_LF", "SPRING_RATE_RF"]));
        // la valeur d'origine (350) est hors du menu du mod (600 mini) : le bord ne bouge pas
        let r = find(&m, "Hauteur arrière");
        assert_eq!((r["min"].as_str(), r["max"].as_str()), (Some("600"), Some("1050")));
        assert_eq!(find(&m, "Carrossage avant")["state"], "ok");
        assert_eq!((find(&m, "Pincement avant")["min"].as_str(), find(&m, "Pincement avant")["max"].as_str()), (Some("-130"), Some("170")));
    }

    #[test]
    fn menu_includes_a_changed_value() {
        let f = car("[SPRING_RATE_LF]\r\nMIN=40\r\nMAX=60\r\nSTEP=5\r\n");
        assert_eq!(find(&menu(&f, &f), "Ressort avant")["state"], "ok");
        let g = set(&f, "FRONT", "SPRING_RATE", "71000");
        let m = menu(&f, &g);
        let s = find(&m, "Ressort avant");
        assert_eq!((s["state"].as_str(), s["min"].as_str(), s["max"].as_str()), (Some("out"), Some("40"), Some("75")));
        assert_eq!(menu_warnings(&f, &g, &Edits::default()).len(), 1);
        let g = set(&f, "FRONT", "SPRING_RATE", "31000");
        let m = menu(&f, &g);
        assert_eq!((find(&m, "Ressort avant")["min"].as_str(), find(&m, "Ressort avant")["max"].as_str()), (Some("30"), Some("60")));
    }

    #[test]
    fn big_preset_is_shrunk_for_friends() {
        use base64::Engine;
        let raw: Vec<u8> = (0..340_000u32).map(|i| if i % 4 == 0 { (i / 4 * 7 % 200) as u8 } else { 0 }).collect();
        let b64 = base64::engine::general_purpose::STANDARD.encode(&raw);
        let mut p = json!({"name": "RS3", "ops": [], "mode": "exact", "acd": b64});
        assert!(p.to_string().len() > 300_000);
        crate::core::shrink_for_share(&mut p);
        assert!(p.to_string().len() < 290_000 && p["acdz"].is_string());
        let c = crate::core::clean_preset(&p).unwrap();
        assert_eq!(c["acd"].as_str().unwrap(), b64);
        assert!(c.get("acdz").is_none());
    }

    #[test]
    fn warnings_follow_the_car() {
        let f = car("");
        assert!(warnings(&f, &f).is_empty());
        assert!(warnings(&f, &set(&f, "REAR", "SPRING_RATE", "44000")).is_empty());
        let w = warnings(&f, &set(&f, "FRONT", "SPRING_RATE", "120000"));
        assert_eq!(w.len(), 2, "{w:?}");
        assert!(w[0].contains("trop haut") && w[0].contains("37,5 à 70 N/mm"), "{w:?}");
        assert!(warnings(&f, &set(&f, "FRONT", "ROD_LENGTH", "0.005"))[0].contains("touche le sol"));
    }
}

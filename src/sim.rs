//! Acceleration estimee en ligne droite, a partir des fichiers de la voiture (couple, turbo, boite, masse, pneus, aero).
//! Modele simple : un point, transfert de charge, patinage limite par le grip. Sert a comparer, pas a chronometrer.
use crate::core::*;
use crate::util::{latin1_decode, num};
use serde_json::{json, Value};

const G: f64 = 9.81;
const DT: f64 = 0.005;

fn at(pts: &[(f64, f64)], x: f64) -> f64 {
    match pts {
        [] => 0.0,
        [p] => p.1,
        _ => {
            if x <= pts[0].0 {
                return pts[0].1;
            }
            for w in pts.windows(2) {
                if x <= w[1].0 {
                    let d = w[1].0 - w[0].0;
                    return if d.abs() < 1e-12 { w[1].1 } else { w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / d };
                }
            }
            pts[pts.len() - 1].1
        }
    }
}

struct Car {
    torque: Vec<(f64, f64)>,
    turbos: Vec<Turbo>,
    gears: Vec<f64>,
    fin: f64,
    shift: f64,
    limiter: f64,
    mass: f64,
    cg: f64,
    wb: f64,
    radius: f64,
    mu: f64,
    drive: u8, // 0 = arriere, 1 = avant, 2 = quatre
    cda: f64,
    rr: f64,
}

/// Appui d'un element a son angle de base : negatif, il souleve la voiture
pub fn wing_lift(files: &Files, sec: &str) -> Option<f64> {
    let f = resolve(files, get_value(files, "aero.ini", sec, "LUT_AOA_CL")?.trim())?;
    let a = get_value(files, "aero.ini", sec, "ANGLE").and_then(|v| num(&v)).unwrap_or(0.0);
    Some(at(&parse_lut(&latin1_decode(files.get(&f)?)), a))
}

/// Couple max du moteur, turbo compris
pub fn peak_torque(files: &Files) -> Option<f64> {
    let c = read(files)?;
    (0..=60).map(|i| c.limiter * i as f64 / 60.0).map(|r| at(&c.torque, r) * turbo_factor(&c.turbos, r)).reduce(f64::max).filter(|t| *t > 0.0)
}

fn read(files: &Files) -> Option<Car> {
    let g = |f: &str, s: &str, k: &str| get_value(files, f, s, k).and_then(|v| num(&v)).filter(|v| v.is_finite());
    let pf = power_file(files)?;
    let mut torque = parse_lut(&latin1_decode(files.get(&pf)?));
    torque.retain(|(r, t)| r.is_finite() && t.is_finite());
    if torque.len() < 2 {
        return None;
    }
    let mut gears = vec![];
    for i in 1..=10 {
        match g("drivetrain.ini", "GEARS", &format!("GEAR_{i}")) {
            Some(v) if v > 0.05 => gears.push(v),
            _ => break,
        }
    }
    let n = g("drivetrain.ini", "GEARS", "COUNT").unwrap_or(gears.len() as f64) as usize;
    gears.truncate(n.max(1));
    let fin = g("drivetrain.ini", "GEARS", "FINAL").filter(|v| *v > 0.05)?;
    if gears.is_empty() {
        return None;
    }
    let ty = get_value(files, "drivetrain.ini", "TRACTION", "TYPE").unwrap_or_default().trim().to_uppercase();
    let drive = if ty.starts_with("AWD") { 2 } else if ty.starts_with("FWD") { 1 } else { 0 };
    let ax = format!("{}{}", if drive == 1 { "FRONT" } else { "REAR" }, default_compound(files));
    let mu = grip_curve(files, &ax, false)
        .and_then(|f| files.get(&f).map(|b| at(&parse_lut(&latin1_decode(b)), 4000.0)))
        .or_else(|| g("tyres.ini", &ax, grip_key(files, &ax, false)))
        .filter(|v| *v > 0.1)
        .unwrap_or(1.2);
    // trainee : somme des ailes a leur angle de base
    let mut cda = 0.0;
    for i in 0..12 {
        let s = format!("WING_{i}");
        let Some(area) = g("aero.ini", &s, "CHORD").zip(g("aero.ini", &s, "SPAN")).map(|(a, b)| a * b) else { continue };
        let cd = get_value(files, "aero.ini", &s, "LUT_AOA_CD").and_then(|n| resolve(files, n.trim()))
            .and_then(|f| files.get(&f).map(|b| at(&parse_lut(&latin1_decode(b)), g("aero.ini", &s, "ANGLE").unwrap_or(0.0)))).unwrap_or(0.0);
        cda += area * cd * g("aero.ini", &s, "CD_GAIN").unwrap_or(1.0);
    }
    if !(0.2..=4.0).contains(&cda) {
        cda = if cda > 4.0 { 4.0 } else { 0.7 };
    }
    let top = torque.iter().filter(|p| p.1 > 0.0).map(|p| p.0).fold(0.0, f64::max);
    Some(Car {
        turbos: turbos(files),
        torque,
        gears,
        fin,
        shift: (g("drivetrain.ini", "GEARBOX", "CHANGE_UP_TIME").unwrap_or(200.0) / 1000.0).clamp(0.0, 0.8),
        limiter: g("engine.ini", "ENGINE_DATA", "LIMITER").filter(|v| *v > 500.0).unwrap_or(top).min(top.max(1000.0)),
        mass: g("car.ini", "BASIC", "TOTALMASS").filter(|v| *v > 50.0)?,
        cg: g("suspensions.ini", "BASIC", "CG_LOCATION").unwrap_or(0.5).clamp(0.2, 0.8),
        wb: g("suspensions.ini", "BASIC", "WHEELBASE").filter(|v| *v > 1.0).unwrap_or(2.6),
        radius: g("tyres.ini", &ax, "RADIUS").filter(|v| *v > 0.1).unwrap_or(0.32),
        mu,
        drive,
        cda,
        rr: 0.012,
    })
}

/// Depart arrete jusqu'a 1000 m (60 s au plus). Trace tous les 0,05 s : [distance, km/h, rapport, tr/min]
pub fn run(files: &Files) -> Option<Value> {
    let c = read(files)?;
    let tq = |rpm: f64| (at(&c.torque, rpm) * turbo_factor(&c.turbos, rpm)).max(0.0);
    let rpm_of = |v: f64, gear: usize| v / c.radius * c.gears[gear] * c.fin * 60.0 / std::f64::consts::TAU;
    // regime de depart : l'embrayage (ou le convertisseur) garde le moteur dans les tours
    let launch = c.limiter * 0.5;
    let force = |v: f64, gear: usize| {
        let r = rpm_of(v, gear);
        if r > c.limiter { 0.0 } else { tq(if gear == 0 { r.max(launch) } else { r }) * c.gears[gear] * c.fin / c.radius }
    };
    let (mut t, mut x, mut v, mut gear, mut hold, mut acc) = (0.0f64, 0.0f64, 0.0f64, 0usize, 0.0f64, 0.0f64);
    let mut trace = vec![];
    let (mut t100, mut t200, mut q, mut vmax) = (None, None, None, 0.0f64);
    let mut n = 0usize;
    let w = c.mass * G;
    while x < 1000.0 && t < 60.0 {
        if n % 10 == 0 {
            trace.push(json!([(x * 100.0).round() / 100.0, (v * 36.0).round() / 10.0, gear + 1, rpm_of(v, gear).min(c.limiter).max(if v < 1.0 { launch } else { 0.0 }).round()]));
        }
        // rapport superieur : au rupteur, ou des qu'il pousse plus fort
        if hold <= 0.0 && gear + 1 < c.gears.len() && (rpm_of(v, gear) >= c.limiter * 0.99 || (v > 5.0 && force(v, gear + 1) > force(v, gear))) {
            gear += 1;
            hold = c.shift;
        }
        let engine = if hold > 0.0 { 0.0 } else { force(v, gear) };
        // transfert de charge vers l'arriere (centre de gravite a 0,5 m)
        let tr = c.mass * acc * 0.5 / c.wb;
        let load = match c.drive { 2 => w, 1 => (w * c.cg - tr).max(0.0), _ => (w * (1.0 - c.cg) + tr).min(w) };
        let push = engine.min(load * c.mu);
        let f = push - 0.5 * 1.2 * c.cda * v * v - if v > 0.1 { c.rr * w } else { 0.0 };
        acc = f / (c.mass * 1.04);
        let nv = (v + acc * DT).max(0.0);
        let mark = |lim: f64| if v < lim && nv >= lim { Some(t + DT * (lim - v) / (nv - v)) } else { None };
        t100 = t100.or(mark(100.0 / 3.6));
        t200 = t200.or(mark(200.0 / 3.6));
        let nx = x + (v + nv) / 2.0 * DT;
        if q.is_none() && nx >= 400.0 {
            q = Some((t, v * 3.6));
        }
        x = nx;
        v = nv;
        vmax = vmax.max(v);
        hold -= DT;
        t += DT;
        n += 1;
    }
    let end = t;
    // vitesse maximale : la plus haute ou la poussee tient encore la trainee
    let mut top = vmax;
    let mut s = vmax;
    while s < 170.0 {
        let best = (0..c.gears.len()).map(|g| force(s, g)).fold(0.0, f64::max);
        if best < 0.5 * 1.2 * c.cda * s * s + c.rr * w {
            break;
        }
        top = s;
        s += 0.25;
    }
    let r2 = |v: Option<f64>| v.map(|v| (v * 100.0).round() / 100.0);
    Some(json!({"t100": r2(t100), "t200": r2(t200), "t400": r2(q.map(|a| a.0)), "v400": q.map(|a| a.1.round()),
        "t1000": if x >= 1000.0 { r2(Some(end)) } else { None }, "vmax": (top * 3.6).round(), "limiter": c.limiter, "dt": DT * 10.0, "trace": trace}))
}

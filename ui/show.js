/* ---------- ambiance de saison ---------- */
const xmasSeason = () => { const d = new Date(); return d.getMonth() === 11 || (d.getMonth() === 0 && d.getDate() <= 6); };
const isXmas = () => xmasSeason() && PREFS.xmas !== false;
const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const secs = v => v.toFixed(1).replace(".", ",") + " s";

function sv(tag, attrs, ...kids) {
  const e = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(attrs || {})) if (v !== null && v !== undefined && v !== false) { if (k.startsWith("on")) e.addEventListener(k.slice(2), v); else e.setAttribute(k, v); }
  for (const c of kids.flat(Infinity)) if (c) e.append(c.nodeType ? c : document.createTextNode(String(c)));
  return e;
}
/* boucle d'animation d'un canvas : s'arrete seule quand il quitte la page, en pause si la fenetre est cachee */
function loop(cv, draw, fps = 60) {
  let last = 0, W = 0, H = 0, g = cv.getContext("2d"), seen = false;
  const tick = now => {
    if (!cv.isConnected) { if (seen || now - (cv.__t0 ||= now) > 3000) return; return requestAnimationFrame(tick); }
    seen = true;
    if (document.hidden || now - last < 1000 / fps - 3) return requestAnimationFrame(tick);
    const dt = Math.min(.05, last ? (now - last) / 1000 : 0); last = now;
    const dpr = Math.min(2, window.devicePixelRatio || 1), w = cv.clientWidth, hh = cv.clientHeight;
    if (w && hh) {
      if (cv.width !== Math.round(w * dpr) || cv.height !== Math.round(hh * dpr)) { cv.width = Math.round(w * dpr); cv.height = Math.round(hh * dpr); }
      W = w; H = hh; g.setTransform(dpr, 0, 0, dpr, 0, 0);
      if (draw(g, W, H, dt, now / 1000) === false) return;
    }
    if (!calm()) requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}
function flakes(n) { return Array.from({ length: n }, () => ({ x: Math.random(), y: Math.random(), r: .6 + Math.random() ** 2 * 1.9, s: .4 + Math.random() * .6, p: Math.random() * 6.28 })); }
function drawFlakes(g, W, H, fl, dt, t, col = "#fff") {
  g.fillStyle = col;
  for (const f of fl) {
    f.y += f.s * dt * (18 + f.r * 14) / H; f.x += (Math.sin(t * .6 + f.p) * 6) * dt / W;
    if (f.y > 1.02) { f.y = -.02; f.x = Math.random(); } if (f.x < -.02) f.x += 1.04; if (f.x > 1.02) f.x -= 1.04;
    g.globalAlpha = .25 + f.r * .22; g.beginPath(); g.arc(f.x * W, f.y * H, f.r, 0, 6.29); g.fill();
  }
  g.globalAlpha = 1;
}
function snowOn(cv, dens = 1) { const fl = flakes(Math.round(70 * dens)); loop(cv, (g, W, H, dt, t) => { g.clearRect(0, 0, W, H); drawFlakes(g, W, H, fl, dt, t); }, 30); }
/* ambiance de Noel : couleurs, neige et lumieres floues derriere les cartes. Rien par-dessus le texte */
function ambiance() {
  const on = isXmas(), root = document.documentElement; root.toggleAttribute("data-xmas", on); document.body.classList.toggle("xmas", on);
  const old = $("#amb"); if (!on) { old?.remove(); return; } if (old) return;
  const cv = h("canvas", { id: "amb", "aria-hidden": "true" }); document.body.prepend(cv);
  const fl = flakes(110), glow = Array.from({ length: 16 }, (_, i) => ({ x: Math.random(), y: Math.random() ** 1.6, r: 30 + Math.random() * 70, p: Math.random() * 6.28, c: ["216,178,106", "176,52,60", "92,150,116"][i % 3] }));
  loop(cv, (g, W, H, dt, t) => {
    g.clearRect(0, 0, W, H); if (S.cur) return; // devant les reglages, les flocons ressemblent a des taches
    const light = root.dataset.theme === "light";
    for (const b of glow) { const a = (light ? .1 : .075) * (.55 + .45 * Math.sin(t * .5 + b.p)), q = g.createRadialGradient(b.x * W, b.y * H, 0, b.x * W, b.y * H, b.r); q.addColorStop(0, `rgba(${b.c},${a})`); q.addColorStop(.7, `rgba(${b.c},${a * .7})`); q.addColorStop(1, `rgba(${b.c},0)`); g.fillStyle = q; g.fillRect(b.x * W - b.r, b.y * H - b.r, b.r * 2, b.r * 2); }
    drawFlakes(g, W, H, fl, dt, t, light ? "#9fb0b8" : "#fff");
  }, 30);
}
/* petit nuage de flocons quand un reglage est ecrit dans le jeu */
function burst(el) {
  if (!isXmas() || calm() || !el) return;
  const r = el.getBoundingClientRect(), z = parseFloat(document.documentElement.style.zoom) || 1;
  for (let i = 0; i < 18; i++) {
    const s = h("i", { class: "flk", style: `left:${(r.left + r.width * Math.random()) / z}px;top:${(r.top + r.height / 2) / z}px` }); document.body.append(s);
    const a = -Math.PI * Math.random(), d = 40 + Math.random() * 70;
    s.animate([{ transform: "none", opacity: 1 }, { transform: `translate(${Math.cos(a) * d}px,${Math.sin(a) * d}px) scale(.9)`, opacity: 1, offset: .35, easing: "ease-in" }, { transform: `translate(${Math.cos(a) * d * 1.3}px,${Math.sin(a) * d + 130}px) scale(.3)`, opacity: 0 }], { duration: 1200 + Math.random() * 600, easing: "ease-out" }).onfinish = () => s.remove();
  }
}

/* ---------- atelier : zones ---------- */
const ZONES = [["all", "Tout"], ["engine", "Moteur"], ["trans", "Transmission"], ["susp", "Suspensions"], ["geo", "Angle des roues"], ["tyres", "Pneus"], ["brakes", "Freins"], ["aero", "Aéro"], ["steer", "Direction"], ["mass", "Poids"]];
const ZONE_TXT = { all: "Tous les réglages", engine: "Puissance, turbo, régime", trans: "Roues motrices, boîte, embrayage", susp: "Hauteur, ressorts, amortisseurs", geo: "Carrossage, pincement, voie", tyres: "Pression, grip, chauffe", brakes: "Force, ABS, disques", aero: "Appui et vitesse max", steer: "Volant et retour de force", mass: "Poids, équilibre, essence" };
const curOf = (file, sec, key) => { const f = S.cur.files?.find(x => x.toLowerCase() === file); return f ? getIni(f, sec, key) ?? baseOf.get(key3(f, sec, key)) ?? baseOf.get(key3(file, sec, key)) : undefined; };
function zoneMods() { // nombre de reglages modifies par partie
  const m = {}, add = (z, n = 1) => { if (n) m[z] = (m[z] || 0) + n; }, changed = f => { const v = getIni(f.file, f.sec, f.key); return v !== undefined && v !== null && !sameVal(v, f.base); };
  const ts = turboState(), tb = ts && (ts.any !== ts.orig || Math.abs((ts.now || 0) - (ts.origMax || 0)) > .005);
  for (const g of S.cur.groups || []) add(g.zone, g.fields.filter(changed).length);
  if (S.cur.curve && S.edits.ops.some(o => o.file === S.cur.curve.file) || S.edits.lut[S.cur.curve?.file]) add("engine");
  if (tb && !m.engine) add("engine");
  if (S.cur.traction && driveNow() !== S.cur.traction.trim().toUpperCase().replace(/^AWD.*/, "AWD")) add("trans");
  if (S.cur.heat?.length && heatNow() !== 100) add("tyres");
  return m;
}
function drawZones(root = document) {
  const box = root.querySelector("#zn"); if (!box || !S.cur?.groups) return;
  const m = zoneMods(), q = S.tq.trim(), has = new Set([...document.querySelectorAll(".atl .grid>.card"), ...root.querySelectorAll(".atl .grid>.card")].map(c => c.dataset.z));
  box.replaceChildren(...ZONES.filter(([k]) => k === "all" || has.has(k)).map(([k, l]) => h("button", { class: (!q && S.zone === k ? "on" : "") + (m[k] ? " chg" : ""), "data-z": k, onclick: () => pickZone(k) }, h("div", null, h("b", null, l), h("small", null, ZONE_TXT[k])), m[k] ? h("i", null, `${m[k]} modifié${m[k] > 1 ? "s" : ""}`) : null)));
  if (S.st?.mini) S.st.spots(m);
}
function pickZone(z) {
  S.zone = z; if (S.tq) { S.tq = ""; const i = $("#pane .tools input"); if (i) i.value = ""; }
  showZone(); const p = $("#pane"); if (p) p.scrollTop = 0;
  if (S.st?.mini) S.st.look(z);
  if (!calm()) document.querySelectorAll("#pane .atl .grid>.card").forEach((c, i) => { if (c.style.display !== "none") c.animate([{ opacity: 0, transform: "translateX(14px)" }, { opacity: 1, transform: "none" }], { duration: 260, delay: Math.min(i, 5) * 25, easing: "cubic-bezier(.2,.8,.2,1)", fill: "backwards" }); });
}
/* une seule zone affichee a la fois ; la recherche, elle, regarde partout */
function showZone(root = document) {
  const q = S.tq.trim().toLowerCase();
  if (!ZONES.some(z => z[0] === S.zone)) S.zone = "engine";
  root.querySelectorAll(".atl .f").forEach(r => r.style.display = !q || r.dataset.l.includes(q) ? "" : "none");
  root.querySelectorAll(".atl .grid>.card").forEach(c => {
    const ok = q ? c.dataset.g ? [...c.querySelectorAll(".f")].some(r => r.style.display !== "none") : (c.querySelector("h3")?.textContent || "").toLowerCase().includes(q) : S.zone === "all" || c.dataset.z === S.zone;
    c.style.display = ok ? "" : "none";
  });
  drawZones(root); requestAnimationFrame(drawChart);
}
/* ---------- performances estimees ---------- */
const perfOf = () => S.perf && S.perf.id === S.cur?.id ? S.perf : null;
async function loadPerf() {
  const d = S.cur; if (!d || d.unreadable) return;
  const key = d.id + JSON.stringify(S.edits); if (S.perfKey === key) return; S.perfKey = key;
  try { const r = await api("perf", { id: d.id, edits: S.edits }); if (S.perfKey !== key) return; S.perf = { id: d.id, ...r }; renderStats(); } catch (e) { S.perfKey = ""; }
}

/* ---------- test 400 m : les deux vraies voitures en photo, et ce qui change entre les deux ---------- */
function buildRun(pane) {
  S.run ||= { opp: "", dist: 400 };
  const D = S.run, id = S.cur.id, others = S.cars.filter(c => c.status !== "illisible" && c.id !== id); if (D.opp && !others.some(c => c.id === D.opp)) D.opp = "";
  const sel = h("select", { "aria-label": "Contre", onchange: e => { D.opp = e.target.value; load(); } }, h("option", { value: "", selected: !D.opp }, "Cette voiture d'origine"), h("optgroup", { label: "Tes autres voitures" }, others.map(c => h("option", { value: c.id, selected: D.opp === c.id }, c.name + (c.status === "modifiee" ? " (tes réglages)" : "")))));
  const dist = h("div", { class: "seg" }, [[400, "400 m"], [1000, "1 000 m"]].map(([v, l]) => h("button", { class: D.dist === v ? "on" : "", onclick: e => { D.dist = v; dist.querySelectorAll("button").forEach(b => b.classList.toggle("on", b === e.currentTarget)); stop(); lanes(); } }, l)));
  const go = h("button", { class: "btn primary", id: "runGo", onclick: () => running ? end() : start() }, "Lancer"), road = h("div", { class: "rn" }), res = h("div"), diff = h("div");
  let A = null, B = null, running = false, L = [], raf = 0, seq = 0;
  const mod = nEdits(), opp = () => S.cars.find(c => c.id === D.opp), solo = () => !D.opp && !mod;
  const at = (r, t) => { const n = r.trace.length - 1, i = t / r.dt, k = Math.min(n, Math.floor(i)), a = r.trace[k], b = r.trace[Math.min(k + 1, n)], f = Math.min(1, i - k); return { x: a[0] + (b[0] - a[0]) * f, v: a[1] + (b[1] - a[1]) * f, g: a[2] }; };
  const timeTo = (r, d) => { for (let i = 1; i < r.trace.length; i++) if (r.trace[i][0] >= d) { const a = r.trace[i - 1][0], b = r.trace[i][0]; return (i - 1 + (d - a) / (b - a || 1)) * r.dt; } return null; };
  const s2 = v => v.toFixed(2).replace(".", ",") + " s";
  const lanes = () => {
    if (!A || !B) return road.replaceChildren();
    const mk = (r, car, name) => { const fill = h("i"), big = h("b", null, "0"), sm = h("span", null, "km/h"), el = h("div", { class: "rl" }, h("img", { src: carImg(car), alt: "", onerror: e => e.target.style.visibility = "hidden" }), h("div", { class: "rt2" }, h("div", { class: "rh" }, h("span", null, name), h("div", { class: "rv" }, big, sm)), h("div", { class: "rbar" }, fill))); return { r, el, fill, big, sm, T: r["t" + D.dist] ?? timeTo(r, D.dist), name }; };
    L = [mk(A, S.cur, mod ? S.cur.name + " · tes réglages" : S.cur.name)]; if (!solo()) L.push(mk(B, opp() || S.cur, opp()?.name || S.cur.name + " · origine"));
    road.replaceChildren(...L.map(l => l.el), h("div", { class: "rk" }, [0, .25, .5, .75, 1].map(k => h("span", null, fmt(D.dist * k) + " m"))));
  };
  const show = t => { for (const l of L) { const c = at(l.r, t), done = l.T !== null && t >= l.T; l.fill.style.width = Math.min(100, c.x / D.dist * 100) + "%"; l.el.classList.toggle("ok", done && L.length > 1 && L.every(o => o === l || o.T === null || l.T < o.T - .005)); l.big.textContent = done ? s2(l.T) : fmt(c.v); l.sm.textContent = done ? `à ${fmt(at(l.r, l.T).v)} km/h` : `km/h · ${c.g || 1}e`; } };
  const last = () => Math.max(...L.map(l => l.T ?? l.r.trace.length * l.r.dt));
  const stop = () => { running = false; cancelAnimationFrame(raf); go.textContent = "Lancer"; };
  const end = () => { stop(); show(last() + 1); go.textContent = "Relancer"; };
  const start = () => { stop(); if (!L.length) return; if (calm()) return end(); running = true; go.textContent = "Passer"; const t0 = performance.now(); const tick = n => { if (!running || !pane.isConnected) return; const t = Math.max(0, (n - t0) / 1000); if (t >= last()) return end(); show(t); raf = requestAnimationFrame(tick); }; raf = requestAnimationFrame(tick); };
  const table = () => {
    if (!A || !B) return res.replaceChildren(h("div", { class: "empty" }, "Estimation impossible : il manque la courbe moteur ou la boîte de cette voiture."));
    const one = solo(), row = (l, k, u, low) => { const a = A[k], b = B[k]; if (!a && !b) return null; const s = v => v ? u === "s" ? s2(v) : fmt(v) + " " + u : "jamais", d = a && b ? a - b : 0, eq = Math.abs(d) < (u === "s" ? .01 : .5); return h("tr", null, h("td", null, l), h("td", { class: "a" }, s(a)), one ? null : h("td", { class: "b" }, s(b)), one ? null : h("td", { class: "dl" + (eq || !d ? "" : (low ? d < 0 : d > 0) ? " good" : " bad") }, eq || !d ? "=" : (d > 0 ? "+" : "−") + (u === "s" ? s2(Math.abs(d)) : fmt(Math.abs(d)) + " " + u))); };
    res.replaceChildren(h("div", { class: "card" }, h("h3", null, "Les temps", helpIcon("Calculés avec les fichiers de la voiture : puissance, poids, boîte et pneus.\nRoute sèche, pneus chauds, départ parfait.\nConseil : sers-t'en pour comparer. En jeu, la piste et le départ changent un peu les temps.")), h("div", { class: "body" }, h("table", { class: "dt" }, h("thead", null, h("tr", null, h("th", null, ""), h("th", { style: "text-align:right" }, mod ? "Tes réglages" : "Cette voiture"), one ? null : h("th", { style: "text-align:right" }, opp()?.name || "Origine"), one ? null : h("th", { style: "text-align:right" }, "Écart"))),
      h("tbody", null, row("0 à 100 km/h", "t100", "s", true), row("0 à 200 km/h", "t200", "s", true), row("400 m", "t400", "s", true), row("1 000 m", "t1000", "s", true), row("Vitesse max", "vmax", "km/h", false))))));
  };
  const load = async () => {
    const k = ++seq; stop(); go.disabled = true; A = B = null;
    try {
      const o = D.opp, me = await api("perf", { id, edits: S.edits }), r = o ? (await api("perf", { id: o })).cur : me.base, ch = mod ? await api("diff", { id, edits: S.edits }) : null; if (k !== seq || S.cur?.id !== id) return;
      A = me.cur; B = r;
      diff.replaceChildren(ch?.changes.length ? h("div", { class: "card" }, h("h3", null, "Ce que tu as changé"), h("div", { class: "body" }, changesTable(ch.changes))) : h("p", { class: "sub", style: "margin:0" }, "Aucun réglage changé. Change la puissance, le poids ou les pneus, puis reviens voir la différence."));
    } catch (e) { if (k !== seq) return; toast(e.message, true); }
    go.disabled = !(A && B); lanes(); table();
  };
  pane.append(h("div", { class: "run" }, h("div", { class: "rs" }, h("span", { class: "note" }, "Contre"), sel, dist, go), road, res, diff));
  load();
}

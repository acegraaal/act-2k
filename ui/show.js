/* ---------- decor : saison, neige, scene d'accueil, radiographie, duel ---------- */
const xmasSeason = () => { const d = new Date(); return d.getMonth() === 11 || (d.getMonth() === 0 && d.getDate() <= 6); };
const xmasDay = () => { const d = new Date(); return d.getMonth() === 11 && (d.getDate() === 24 || d.getDate() === 25); };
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
function drawFlakes(g, W, H, fl, dt, t, wind = 0) {
  g.fillStyle = "#fff";
  for (const f of fl) {
    f.y += f.s * dt * (18 + f.r * 14) / H; f.x += (Math.sin(t * .6 + f.p) * 6 - wind * f.s) * dt / W;
    if (f.y > 1.02) { f.y = -.02; f.x = Math.random(); } if (f.x < -.02) f.x += 1.04; if (f.x > 1.02) f.x -= 1.04;
    g.globalAlpha = .25 + f.r * .22; g.beginPath(); g.arc(f.x * W, f.y * H, f.r, 0, 6.29); g.fill();
  }
  g.globalAlpha = 1;
}
function snowOn(cv, dens = 1) { const fl = flakes(Math.round(70 * dens)); loop(cv, (g, W, H, dt, t) => { g.clearRect(0, 0, W, H); drawFlakes(g, W, H, fl, dt, t); }, 30); }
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

/* silhouette de coupe vue de profil, dessinee pour l'app. Longueur 100, sol a y = 0, avant vers la droite */
const SIL = "M3-9C2-14 3-18 6-20 12-22 18-23 24-24 31-30 39-33 48-33 58-33 65-29 71-23 80-22 90-20 95-16 98-14 98-10 97-6L89-5A9 9 0 0 0 71-5L31-5A9 9 0 0 0 13-5L5-5C4-6 3-7 3-9Z";
const SIL_G = "M29-23C34-28 40-30.500 48-30.500L49-23.500ZM51.500-30.500C58-30 63-27 67-22.800L52.500-23.500Z";
let SIL2D;
function silhouette() { return sv("svg", { class: "sil", viewBox: "0 -36 100 38" }, sv("path", { d: SIL, fill: "currentColor" }), sv("path", { d: SIL_G, fill: "var(--panel2)" }), [22, 80].map(x => sv("circle", { cx: x, cy: -7, r: 7, fill: "currentColor" }))); }
/* x = nez de la voiture, len = longueur en px */
function carSide(g, x, y, len, col, o = {}) {
  SIL2D ||= [new Path2D(SIL), new Path2D(SIL_G)];
  const k = len / 100;
  if (o.beam) {
    const b = g.createLinearGradient(x, 0, x + len * 1.5, 0); b.addColorStop(0, "rgba(255,240,205,.34)"); b.addColorStop(1, "rgba(255,240,205,0)");
    g.fillStyle = b; g.beginPath(); g.moveTo(x - 3 * k, y - 15 * k); g.lineTo(x + len * 1.5, y - 24 * k); g.lineTo(x + len * 1.5, y + 7 * k); g.lineTo(x - 3 * k, y - 11 * k); g.fill();
  }
  g.save(); g.translate(x - 98 * k, y); g.scale(k, k);
  g.fillStyle = "rgba(0,0,0,.35)"; g.beginPath(); g.ellipse(50, .5, 49, 2.2, 0, 0, 6.29); g.fill();
  g.save(); g.translate(0, o.bob || 0); if (o.pitch) { g.translate(50, -5); g.rotate(-o.pitch); g.translate(-50, 5); }
  if (o.tree) { // le sapin sur le toit
    g.save(); g.translate(30, -34.500); g.fillStyle = "#3f6b50"; for (let i = 0; i < 5; i++) { const s = 6.5 - i; g.beginPath(); g.moveTo(i * 7, -s); g.lineTo(i * 7 + 11, 0); g.lineTo(i * 7, s * .5); g.fill(); }
    g.fillStyle = "#6b4a36"; g.fillRect(-4, -1.6, 5, 2); g.strokeStyle = "#d9c7a0"; g.lineWidth = .7; for (const a of [9, 22]) { g.beginPath(); g.moveTo(a, -6); g.lineTo(a, 3); g.stroke(); } g.restore();
  }
  g.fillStyle = col; g.fill(SIL2D[0]);
  const sh = g.createLinearGradient(0, -33, 0, -5); sh.addColorStop(0, "rgba(255,255,255,.28)"); sh.addColorStop(.45, "rgba(255,255,255,0)"); sh.addColorStop(1, "rgba(0,0,0,.42)"); g.fillStyle = sh; g.fill(SIL2D[0]);
  g.fillStyle = "#121a24"; g.fill(SIL2D[1]);
  g.fillStyle = "#fff3d6"; g.fillRect(93, -16.5, 4, 2.4); g.fillStyle = o.brake ? "#ff4a45" : "#c03a3c"; g.fillRect(3, -18.5, 3.2, 2.6);
  g.restore();
  for (const wx of [22, 80]) {
    g.save(); g.translate(wx, -7); g.fillStyle = "#0b0d10"; g.beginPath(); g.arc(0, 0, 7.4, 0, 6.29); g.fill();
    g.rotate(o.rot || 0); g.strokeStyle = "#aeb6c1"; g.lineWidth = 1.1; g.beginPath(); g.arc(0, 0, 4.9, 0, 6.29); g.stroke();
    for (let i = 0; i < 5; i++) { g.rotate(6.2832 / 5); g.beginPath(); g.moveTo(0, 1); g.lineTo(0, 4.8); g.stroke(); } g.restore();
  }
  g.restore();
}
/* paysage de nuit en trois plans : dx fait defiler, sol a ground */
function nightScene(g, W, H, ground, dx, t, snow) {
  const sky = g.createLinearGradient(0, 0, 0, ground); sky.addColorStop(0, "#0b1119"); sky.addColorStop(.65, "#17222f"); sky.addColorStop(1, "#2a3a4a"); g.fillStyle = sky; g.fillRect(0, 0, W, ground + 1);
  g.fillStyle = "#dfe8f2"; for (let i = 0; i < 46; i++) { const x = (i * 137.5 + 31) % W, y = (i * 53.7) % (ground * .55); g.globalAlpha = .22 + .3 * Math.abs(Math.sin(t * .5 + i)); g.fillRect(x, y, 1.2, 1.2); } g.globalAlpha = 1;
  const ridge = (k, base, amp, col, cap) => {
    const f = x => base - amp * (.5 + .5 * Math.sin((x + dx * k) * .0061 + k * 9)) - amp * .35 * Math.sin((x + dx * k) * .017 + k * 40) - amp * .12 * Math.sin((x + dx * k) * .05);
    g.beginPath(); g.moveTo(0, ground); for (let x = 0; x <= W + 8; x += 8) g.lineTo(x, f(x)); g.lineTo(W + 8, ground); g.closePath(); g.fillStyle = col; g.fill();
    if (cap) { g.strokeStyle = cap; g.lineWidth = 2; g.beginPath(); for (let x = 0; x <= W + 8; x += 8) x ? g.lineTo(x, f(x) + 1) : g.moveTo(x, f(x) + 1); g.stroke(); }
  };
  ridge(.05, ground - H * .16, H * .2, "#1c2936", snow && "rgba(222,232,243,.55)"); ridge(.16, ground - H * .05, H * .1, "#141e28", snow && "rgba(222,232,243,.22)");
  // sapins : position fixe dans le monde, donc jamais de saut au defilement
  const sp = 58, a = Math.floor(dx * .5 / sp);
  for (let i = a - 1; i < a + W / sp + 2; i++) {
    const r = Math.abs(Math.sin(i * 12.9898) * 43758.5453) % 1, x = i * sp + r * 40 - dx * .5, s = H * (.09 + r * .12);
    for (let j = 0; j < 3; j++) { const y = ground + 2 - s * (.12 + j * .28), w = s * (.36 - j * .085); g.fillStyle = "#0d161d"; g.beginPath(); g.moveTo(x - w, y); g.lineTo(x, y - s * .46); g.lineTo(x + w, y); g.fill(); if (snow) { g.fillStyle = "rgba(226,235,245,.5)"; g.beginPath(); g.moveTo(x - w * .45, y - s * .25); g.lineTo(x, y - s * .46); g.lineTo(x + w * .32, y - s * .3); g.lineTo(x, y - s * .3); g.fill(); } }
  }
}
/* haut de l'accueil : une voiture traverse la nuit ; en decembre elle rentre avec le sapin */
function heroScene() {
  const cv = h("canvas", { "aria-hidden": "true" }), el = h("div", { class: "hero" }, cv), x = isXmas(), fl = x ? flakes(120) : [];
  let car = 0, dx = 0;
  loop(cv, (g, W, H, dt, t) => {
    const ground = H - 34; car += dt; dx += dt * 26; nightScene(g, W, H, ground, dx, t, x);
    const r = g.createLinearGradient(0, ground, 0, H); r.addColorStop(0, x ? "#c4d0dd" : "#1b232c"); r.addColorStop(.16, x ? "#8c9aab" : "#171e26"); r.addColorStop(1, x ? "#5d6b7c" : "#12171d"); g.fillStyle = r; g.fillRect(0, ground, W, H - ground);
    // arrive, ralentit au milieu droit, repart
    const L = Math.min(230, W * .2), c = car % 16, e = v => 1 - (1 - v) ** 3, p = c < 4 ? e(c / 4) * .74 : c < 11 ? .74 + Math.sin((c - 4) * .9) * .006 : .74 + ((c - 11) / 5) ** 2.4 * .7, v = c < 4 ? 1 - c / 4 : c > 11 ? (c - 11) / 5 : .15;
    carSide(g, -20 + p * (W + L), ground + 13, L, x ? "#a83f47" : "#8ea0b4", { beam: true, tree: x, rot: dx * .09 + p * 60, bob: Math.sin(t * 9) * .25, pitch: c < 4 ? -.02 * v : .02 * v, brake: c > 2 && c < 4.4 });
    if (x) drawFlakes(g, W, H, fl, dt, t, 14);
    const m = g.createLinearGradient(0, 0, W * .6, 0); m.addColorStop(0, "rgba(11,17,25,.72)"); m.addColorStop(1, "rgba(11,17,25,0)"); g.fillStyle = m; g.fillRect(0, 0, W * .6, H);
  });
  if (x) {
    const N = 26, X = i => i * 1440 / N, Y = i => 6 + 17 * Math.sin(Math.PI * ((i % 5) / 5 || 0)), cols = ["#d9a35a", "#b8454d", "#86b89e", "#a9bfd6"];
    let d = "M0 6"; for (let i = 0; i < N; i += 5) d += `Q${X(i + 2.5)} 38 ${X(i + 5)} 6`;
    el.append(sv("svg", { class: "garl", viewBox: "0 0 1440 38", preserveAspectRatio: "none", "aria-hidden": "true" }, sv("path", { d }), Array.from({ length: N }, (_, i) => i % 5 ? sv("circle", { cx: X(i), cy: Y(i) + 3, r: 3.4, fill: cols[i % 4], style: `animation-delay:${-(i * .71) % 3.2}s` }) : null)));
  }
  el.append(h("div", { class: "ht" })); return el;
}

/* ---------- atelier : zones et radiographie ---------- */
const ZONES = [["all", "Tout"], ["engine", "Moteur"], ["trans", "Transmission"], ["susp", "Suspensions"], ["geo", "Géométrie"], ["tyres", "Pneus"], ["brakes", "Freins"], ["mass", "Poids"]];
const ZONE_OF = n => /^poids/i.test(n) ? "mass" : /^moteur/i.test(n) ? "engine" : /^susp/i.test(n) ? "susp" : /^g.om/i.test(n) ? "geo" : /^pneu/i.test(n) ? "tyres" : /^frein/i.test(n) ? "brakes" : /^trans/i.test(n) ? "trans" : "engine";
const curOf = (file, sec, key) => { const f = S.cur.files?.find(x => x.toLowerCase() === file); return f ? getIni(f, sec, key) ?? baseOf.get(key3(f, sec, key)) ?? baseOf.get(key3(file, sec, key)) : undefined; };
function zoneMods() {
  const m = {}, changed = f => { const v = getIni(f.file, f.sec, f.key); return v !== undefined && v !== null && !sameVal(v, f.base); };
  for (const g of S.cur.groups || []) if (g.fields.some(changed)) m[ZONE_OF(g.name)] = true;
  if (S.cur.curve && S.edits.ops.some(o => o.file === S.cur.curve.file) || S.edits.lut[S.cur.curve?.file]) m.engine = true;
  const ts = turboState(); if (ts && (ts.any !== ts.orig || Math.abs((ts.now || 0) - (ts.origMax || 0)) > .005)) m.engine = true;
  if (S.cur.traction && driveNow() !== S.cur.traction.trim().toUpperCase().replace(/^AWD.*/, "AWD")) m.trans = true;
  if (S.cur.heat?.length && heatNow() !== 100) m.tyres = true;
  return m;
}
function zoneVal(z) {
  const n = v => nm(v), g = (f, s, k) => n(curOf(f, s, k)), F = (p, d = 0) => p === null || p === undefined || isNaN(p) ? "" : p.toFixed(d).replace(".", ",");
  const fld = (grp, key) => { const f = S.cur.groups.filter(x => ZONE_OF(x.name) === grp).flatMap(x => x.fields).find(x => x.key.toUpperCase() === key); return f ? n(getIni(f.file, f.sec, f.key) ?? f.base) : null; };
  const u = (v, t) => v ? v + " " + t : "";
  if (z === "engine") { const c = curveStats(); return c ? u(fmt(c.cur.hp[0]), "ch") : ""; }
  if (z === "trans") return S.cur.traction ? driveNow() : "";
  if (z === "susp") return u(F((fld("susp", "SPRING_RATE") || 0) / 1000 || null), "N/mm");
  if (z === "geo") return u(F(fld("geo", "STATIC_CAMBER"), 1), "°");
  if (z === "tyres") return u(F(fld("tyres", "PRESSURE_STATIC")), "psi");
  if (z === "brakes") { const v = fld("brakes", "FRONT_SHARE"); return v ? F(v * 100) + " % avant" : ""; }
  if (z === "mass") return u(fmt(fld("mass", "TOTALMASS") || 0), "kg");
  return "";
}
function drawZones(root = document) {
  const box = root.querySelector("#zn"); if (!box || !S.cur?.groups) return;
  const m = zoneMods(), q = S.tq.trim();
  box.replaceChildren(...ZONES.map(([k, l]) => h("button", { class: !q && S.zone === k ? "on" : "", "data-z": k, onclick: () => pickZone(k) }, l, m[k] ? h("i", { title: "Modifié" }) : null, h("span", null, zoneVal(k)))));
  root.querySelectorAll(".xr .xp").forEach(e => { e.classList.toggle("on", !q && S.zone === e.dataset.z); e.classList.toggle("mod", !!m[e.dataset.z]); });
}
function pickZone(z) {
  S.zone = z; if (S.tq) { S.tq = ""; const i = $("#pane .tools input"); if (i) i.value = ""; }
  showZone(); const p = $("#pane"); if (p) p.scrollTop = 0;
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
/* la voiture vue de dessus, aux vraies proportions (empattement, voies, repartition du poids) */
function xray() {
  const geo = S.cur.geo || {}, wb = geo.wb > 1.5 && geo.wb < 4.5 ? geo.wb : 2.6, tf = geo.tf > .8 && geo.tf < 2.2 ? geo.tf : 1.52, tr = geo.tr > .8 && geo.tr < 2.2 ? geo.tr : tf, cg = geo.cg > .2 && geo.cg < .8 ? geo.cg : .52;
  const s = 416 / (wb + 1.72), cx = 130, y0 = 22, yF = y0 + .83 * s, yR = yF + wb * s, y1 = y0 + 416, bw = Math.max(tf, tr) / 2 * s + .11 * s;
  const drive = S.cur.traction ? driveNow() : "RWD", ev = geo.gears === 1, mid = ev || (drive === "RWD" && cg < .475), fwd = drive === "FWD" || (drive === "AWD" && cg > .57);
  const P = (x, y) => `${(cx + x).toFixed(1)} ${y.toFixed(1)}`, both = f => [-1, 1].map(f);
  const side = k => `C${P(k * bw * .6, y0)} ${P(k * bw * .93, y0 + .1 * s)} ${P(k * bw * .97, y0 + .42 * s)}C${P(k * bw * 1.02, yF)} ${P(k * bw, yF + .3 * s)} ${P(k * bw * .95, yF + wb * .3 * s)}C${P(k * bw * .93, yF + wb * .6 * s)} ${P(k * bw * 1.02, yR - .3 * s)} ${P(k * bw, yR + .1 * s)}C${P(k * bw * .98, y1 - .3 * s)} ${P(k * bw * .82, y1)} ${P(0, y1)}`;
  const c0 = yF + (mid ? .1 : .5) * s, c1 = yR + (mid ? -.42 : .06) * s, cw = bw * .8;
  const zone = (z, label, ...k) => sv("g", { class: "xp", "data-z": z, onclick: () => pickZone(z) }, sv("title", null, label), ...k);
  const hit = (x, y, w, hh) => sv("rect", { x, y, width: w, height: hh, fill: "transparent" });
  const eY = mid ? yR - .62 * s : fwd ? yF - .36 * s : yF - .2 * s, eW = fwd ? .72 * s : .46 * s, eH = fwd ? .4 * s : .72 * s, gY = fwd ? eY + eH * .3 : eY + eH, ts = turboState();
  const wheels = [[-1, yF, tf], [1, yF, tf], [-1, yR, tr], [1, yR, tr]], ww = .23 * s, wh = .64 * s, wx = (k, t) => cx + k * t / 2 * s;
  const shaft = [], out = fwd ? yF : mid ? yR : null;
  if (drive !== "FWD" && !mid) shaft.push(`M${cx} ${gY + .4 * s}V${yR}`);
  if (drive === "AWD" && mid) shaft.push(`M${cx} ${yR}V${yF}`);
  const axle = (y, t) => both(k => shaft.push(`M${cx} ${y}H${wx(k, t) - k * ww / 2}`));
  if (drive !== "RWD") axle(yF, tf); if (drive !== "FWD") axle(yR, tr);
  const coil = (x, y) => { let d = `M${x - 6} ${y - 13}`; for (let i = 0; i < 5; i++) d += `L${x + (i % 2 ? -6 : 6)} ${y - 9 + i * 5}`; return d + `L${x + 6} ${y + 14}`; };
  const cgY = yF + (1 - cg) * wb * s;
  return sv("svg", { viewBox: "0 0 260 460", role: "img", "aria-label": "Schéma de la voiture : clique sur une partie pour la régler" },
    sv("defs", null, sv("linearGradient", { id: "scang", x1: 0, y1: 0, x2: 0, y2: 1 }, sv("stop", { offset: 0, "stop-color": "var(--accent)", "stop-opacity": 0 }), sv("stop", { offset: 1, "stop-color": "var(--accent)", "stop-opacity": .28 }))),
    sv("path", { class: "bodyl", d: `M${cx} ${y0}${side(1)}M${cx} ${y0}${side(-1)}` }),
    sv("path", { class: "glass", d: `M${P(-cw, c0 + .28 * s)}Q${P(0, c0 - .1 * s)} ${P(cw, c0 + .28 * s)}L${P(cw * .8, c0 + .62 * s)}Q${P(0, c0 + .44 * s)} ${P(-cw * .8, c0 + .62 * s)}Z` }),
    sv("path", { class: "glass", d: `M${P(-cw * .78, c1 - .28 * s)}Q${P(0, c1 - .16 * s)} ${P(cw * .78, c1 - .28 * s)}L${P(cw * .86, c1)}Q${P(0, c1 + .14 * s)} ${P(-cw * .86, c1)}Z` }),
    zone("mass", "Poids et répartition", hit(cx - 26, cgY - 24, 52, 48), sv("circle", { class: "s", cx, cy: cgY, r: 9 }), sv("path", { class: "s", d: `M${cx - 14} ${cgY}H${cx + 14}M${cx} ${cgY - 14}V${cgY + 14}` }), sv("text", { x: cx + 18, y: cgY + 4, fill: "currentColor", "font-size": 10.5 }, `${Math.round(cg * 100)}/${100 - Math.round(cg * 100)}`)),
    zone("trans", "Transmission", hit(cx - 16, gY, 32, .4 * s), ev ? null : sv("path", { class: "a", d: `M${cx - 13} ${gY}H${cx + 13}L${cx + 8} ${gY + .38 * s}H${cx - 8}Z` }), sv("path", { class: "s", d: shaft.join("") }), drive !== "FWD" ? sv("circle", { class: "a", cx, cy: yR, r: 8 }) : null, drive !== "RWD" ? sv("circle", { class: "a", cx, cy: yF, r: 7 }) : null),
    sv("path", { class: "flow", d: shaft.join("") }),
    zone("engine", "Moteur", sv("rect", { class: "a", x: cx - eW / 2, y: eY, width: eW, height: eH, rx: 7 }), Array.from({ length: 4 }, (_, i) => sv("circle", { class: "s", r: 4.6, cx: fwd ? cx - eW / 2 + eW * (i + .5) / 4 : cx, cy: fwd ? eY + eH / 2 : eY + eH * (i + .5) / 4 })),
      ts?.any ? sv("g", null, sv("circle", { class: "a", cx: cx + eW / 2 + 13, cy: eY + eH * .4, r: 9 }), sv("path", { class: "s", d: `M${cx + eW / 2 + 13} ${eY + eH * .4 - 5}a5 5 0 1 1-5 5M${cx + eW / 2} ${eY + eH * .4 - 7}h13` })) : null),
    zone("susp", "Suspensions", wheels.map(([k, y, t]) => { const x = wx(k, t) - k * (ww / 2 + 12); return [hit(x - 10, y - 32, 20, 26), sv("path", { class: "s", d: coil(x, y - 19) })]; })),
    zone("geo", "Géométrie", wheels.map(([k, y, t]) => { const x = wx(k, t) - k * (ww / 2 + 12); return [hit(x - 10, y + 8, 20, 26), sv("path", { class: "s", d: `M${x + k * 8} ${y + 13}L${x - k * 9} ${y + 22}L${x + k * 8} ${y + 31}` })]; })),
    zone("tyres", "Pneus", wheels.map(([k, y, t]) => sv("rect", { class: "a", x: wx(k, t) - ww / 2, y: y - wh / 2, width: ww, height: wh, rx: 6 }))),
    zone("brakes", "Freins", wheels.map(([k, y, t]) => { const x = wx(k, t) - k * (ww / 2 - 5); return [hit(x - 6, y - 14, 12, 28), sv("path", { class: "s", "stroke-width": 3, d: `M${x} ${y - 12}V${y + 12}` })]; })),
    S.enterX ? sv("rect", { class: "scan", x: 0, y: 0, width: 260, height: 110 }) : null);
}

/* ---------- performances estimees et duel ---------- */
const perfOf = () => S.perf && S.perf.id === S.cur?.id ? S.perf : null;
async function loadPerf() {
  const d = S.cur; if (!d || d.unreadable) return;
  const key = d.id + JSON.stringify(S.edits); if (S.perfKey === key) return; S.perfKey = key;
  try { const r = await api("perf", { id: d.id, edits: S.edits }); if (S.perfKey !== key) return; S.perf = { id: d.id, ...r }; renderStats(); if (S.tab === "duel" && !S.race) window.__duelRefresh?.(); } catch (e) { S.perfKey = ""; }
}
function buildDuel(pane) {
  S.duel ||= { opp: "", dist: 400 }; S.race = false;
  const D = S.duel, id = S.cur.id, readable = S.cars.filter(c => c.status !== "illisible" && c.id !== id); if (D.opp && !readable.some(c => c.id === D.opp)) D.opp = "";
  const sel = h("select", { "aria-label": "Adversaire", onchange: e => { D.opp = e.target.value; load(); } }, h("option", { value: "", selected: !D.opp }, "Cette voiture d'origine"), h("optgroup", { label: "Tes autres voitures" }, readable.map(c => h("option", { value: c.id, selected: D.opp === c.id }, c.name + (c.status === "modifiee" ? " (tes réglages)" : "")))));
  const dist = h("div", { class: "seg" }, [[400, "400 m"], [1000, "1 000 m"]].map(([v, l]) => h("button", { class: D.dist === v ? "on" : "", onclick: e => { D.dist = v; dist.querySelectorAll("button").forEach(b => b.classList.toggle("on", b === e.target)); reset(); } }, l)));
  const go = h("button", { class: "btn primary", id: "duelGo", onclick: () => S.race ? skip() : start() }, "Lancer le duel"), hint = h("span", { class: "note" }), cv = h("canvas"), res = h("div", { class: "card", style: "padding:14px 18px" });
  let A = null, B = null, t0 = 0, T = -1, done = false, trail = [];
  const bName = () => D.opp ? S.cars.find(c => c.id === D.opp)?.name || D.opp : "Origine", aName = () => nEdits() ? "Tes réglages" : S.cur.name;
  const at = (r, t) => { const i = t / r.dt, k = Math.floor(i), a = r.trace[Math.min(k, r.trace.length - 1)], b = r.trace[Math.min(k + 1, r.trace.length - 1)], f = Math.min(1, i - k); return { x: a[0] + (b[0] - a[0]) * f, v: a[1] + (b[1] - a[1]) * f, g: a[2], rpm: a[3] }; };
  const timeTo = (r, d) => { for (let i = 1; i < r.trace.length; i++) if (r.trace[i][0] >= d) { const a = r.trace[i - 1][0], b = r.trace[i][0]; return (i - 1 + (d - a) / (b - a || 1)) * r.dt; } return r.trace.length * r.dt; };
  const table = () => {
    if (!A || !B) return res.replaceChildren(h("p", { class: "note", style: "margin:0" }, "Estimation impossible : il manque la courbe moteur ou la boîte de cette voiture."));
    const row = (l, k, unit, low) => {
      const a = A[k], b = B[k]; if (!a && !b) return []; const s = v => v ? unit === "s" ? secs(v) : fmt(v) + " " + unit : "jamais", eq = a && b && Math.abs(a - b) < (unit === "s" ? .05 : .5), win = eq ? 0 : (low ? (a || 1e9) < (b || 1e9) : a > b) ? 1 : 2, m = Math.max(a || 0, b || 0);
      const cell = (v, w) => h("div", { class: "v" + (w ? " w" : "") }, s(v), h("div", { class: "bar" }, h("i", { style: `width:${v ? Math.max(4, v / m * 100) : 0}%` })));
      const d = a && b && !eq ? a - b : 0;
      return [h("div", null, l), cell(a, win === 1), cell(b, win === 2), h("div", { class: "dlt" }, d ? (d > 0 ? "+" : "−") + (unit === "s" ? Math.abs(d).toFixed(1).replace(".", ",") + " s" : fmt(Math.abs(d))) : "=")];
    };
    res.replaceChildren(h("div", { class: "dres" }, h("div", { class: "hd" }), h("div", { class: "hd", title: aName() }, aName()), h("div", { class: "hd", title: bName() }, bName()), h("div", { class: "hd dlt" }, "Écart"),
      row("0 à 100 km/h", "t100", "s", true), row("0 à 200 km/h", "t200", "s", true), row("400 m", "t400", "s", true), row("1 000 m", "t1000", "s", true), row("Vitesse max", "vmax", "km/h", false)),
      h("p", { class: "note", style: "margin:12px 0 0" }, "Estimation calculée avec les fichiers de la voiture, sur route sèche et pneus chauds. En jeu, le départ et la piste changent le résultat."));
  };
  const reset = () => { T = -1; done = false; S.race = false; trail = []; go.textContent = "Lancer le duel"; };
  const load = async () => {
    reset(); go.disabled = true;
    try {
      const o = D.opp, me = await api("perf", { id, edits: S.edits }), r = o ? (await api("perf", { id: o })).cur : me.base;
      if (S.cur?.id !== id || D.opp !== o) return; A = me.cur; B = r;
    } catch (e) { A = B = null; toast(e.message, true); }
    if (!pane.isConnected) return;
    go.disabled = !(A && B); hint.textContent = !D.opp && !nEdits() ? "Même voiture des deux côtés : change un réglage ou choisis un adversaire." : ""; table();
  };
  window.__duelRefresh = () => { if (pane.isConnected && !D.opp) load(); };
  const start = () => { reset(); S.race = true; T = 0; t0 = 0; go.textContent = "Passer"; };
  const skip = () => { T = 2.6 + Math.max(timeTo(A, D.dist), timeTo(B, D.dist)) + .4; };
  const x = isXmas(), fl = flakes(90), skid = [];
  loop(cv, (g, W, H, dt, t) => {
    if (T >= 0 && !done) T += dt;
    const run = Math.max(0, T - 2.6), dA = D.dist, ok = A && B, tA = ok ? timeTo(A, dA) : 0, tB = ok ? timeTo(B, dA) : 0;
    const a = ok ? at(A, run) : { x: 0, v: 0, g: 1 }, b = ok ? at(B, run) : { x: 0, v: 0, g: 1 }, lead = Math.max(a.x, b.x), speed = Math.max(a.v, b.v) / 3.6;
    if (ok && T > 0 && !done && run > Math.max(tA, tB) + .3) { done = true; S.race = false; go.textContent = "Revanche"; burst(go); }
    const ground = H * .42, L = Math.min(190, W * .2), ppm = L / 4.4, sh = T >= 0 && speed > 45 ? Math.sin(t * 47) * (speed - 45) * .018 : 0;
    g.save(); g.translate(0, sh); nightScene(g, W, H, ground, lead * ppm * .55, t, x);
    const road = g.createLinearGradient(0, ground, 0, H); road.addColorStop(0, "#1f272f"); road.addColorStop(1, "#13181e"); g.fillStyle = road; g.fillRect(0, ground, W, H - ground + 4);
    if (x) { g.fillStyle = "#b9c6d4"; g.fillRect(0, ground - 1, W, 5); }
    const nose = W * .64, X = m => nose + (m - lead) * ppm, mid = ground + (H - ground) * .47;
    const sd = g.createLinearGradient(0, 0, 260, 0); sd.addColorStop(0, "rgba(11,17,25,.78)"); sd.addColorStop(1, "rgba(11,17,25,0)"); g.fillStyle = sd; g.fillRect(0, 0, 260, ground + 40);
    // bornes et ligne d'arrivee
    g.textAlign = "center"; g.font = "600 11px 'Segoe UI', sans-serif";
    for (let m = Math.max(0, Math.floor((lead - nose / ppm) / 50) * 50); m < lead + (W - nose) / ppm + 5; m += 50) { const px = X(m); if (m > dA) break; g.fillStyle = "rgba(236,239,245,.5)"; g.fillRect(px, ground - 20, 2, 22); if (m % 100 === 0) g.fillText(m + " m", px, ground - 25); }
    const fx = X(dA); if (fx < W + 40) for (let i = 0; i < 12; i++) for (let j = 0; j < 2; j++) { g.fillStyle = (i + j) % 2 ? "#eef1f5" : "#1a1f26"; g.fillRect(fx + j * 9, ground + i * (H - ground) / 12, 9, (H - ground) / 12 + 1); }
    g.fillStyle = "rgba(236,239,245,.38)"; const gap = 64, off = (lead * ppm) % gap; for (let i = -1; i < W / gap + 1; i++) g.fillRect(i * gap - off, mid, 30, 2);
    if (speed > 18) { g.strokeStyle = "rgba(210,224,240,.16)"; g.lineWidth = 1; for (let i = 0; i < speed * .5; i++) { const yy = ground * .5 + ((i * 71.3) % (H - ground * .5)), l = speed * (1 + i % 3), xx = W - ((t * speed * ppm * (.7 + (i % 5) * .12) + i * 211) % (W + l)); g.beginPath(); g.moveTo(xx, yy); g.lineTo(xx + l, yy); g.stroke(); } }
    const lane = (c, name, y, col, k) => {
      const acc = T > 2.6 && !done ? Math.max(0, 1 - c.v / 220) : 0, px = Math.max(L * .2, X(c.x)), spin = T > 2.6 && c.v < 60 && !done;
      if (spin) for (let i = 0; i < 2; i++) skid.push({ x: px - L * .8, y, a: .5, r: 3, vx: -30 - Math.random() * 60, w: x });
      carSide(g, px, y, L, col, { beam: true, rot: c.x * 3.1 + (spin ? t * 25 : 0), pitch: acc * .028, bob: T > 0 && T < 2.6 ? Math.sin(t * 60) * .18 : Math.sin(c.x * .9) * .12 });
      if (c.x < lead - 1 && X(c.x) < L) { g.fillStyle = "#ecedef"; g.textAlign = "left"; g.font = "600 12px 'Segoe UI', sans-serif"; g.fillText("−" + Math.round(lead - c.x) + " m", 16, y + 20); }
      g.textAlign = "left"; g.fillStyle = "rgba(236,239,245,.72)"; g.font = "500 12px 'Segoe UI', sans-serif"; g.fillText(name.length > 26 ? name.slice(0, 25) + "…" : name, 16, k ? 58 + 24 : 24);
      g.fillStyle = "#f3f5f8"; g.font = "650 25px 'Segoe UI', sans-serif"; g.fillText(Math.round(c.v) + "", 16, (k ? 58 : 0) + 50); const w = g.measureText(Math.round(c.v) + "").width;
      g.font = "500 11px 'Segoe UI', sans-serif"; g.fillStyle = "rgba(236,239,245,.6)"; g.fillText("km/h  ·  " + (c.g || 1) + "e", 21 + w, (k ? 58 : 0) + 50);
    };
    const css = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim() || "#a9bfd6";
    lane(b, bName(), ground + (H - ground) * .36, "#7b8592", 1); lane(a, aName(), ground + (H - ground) * .88, css, 0);
    for (let i = skid.length - 1; i >= 0; i--) { const s = skid[i]; s.x += s.vx * dt; s.y -= 12 * dt; s.r += 26 * dt; s.a -= .55 * dt; if (s.a <= 0) { skid.splice(i, 1); continue; } g.globalAlpha = s.a * .5; g.fillStyle = s.w ? "#e6edf5" : "#aeb6c0"; g.beginPath(); g.arc(s.x, s.y, s.r, 0, 6.29); g.fill(); } g.globalAlpha = 1;
    if (x) drawFlakes(g, W, H, fl, dt, t, speed * 26);
    g.restore();
    // feux de depart, puis resultat
    if (T >= 0 && T < 3.3) for (let i = 0; i < 4; i++) { const on = T > 2.6 ? i === 3 : i < 3 && T > .4 + i * .7, col = i === 3 ? "#7fd6a4" : "#e9b25d"; g.fillStyle = on ? col : "#2a323c"; if (on) { g.shadowColor = col; g.shadowBlur = 22; } g.beginPath(); g.arc(W / 2 - 60 + i * 40, 34, 11, 0, 6.29); g.fill(); g.shadowBlur = 0; }
    else if (T > 3.3 && !done) { g.fillStyle = "#f3f5f8"; g.textAlign = "center"; g.font = "650 22px 'Segoe UI', sans-serif"; g.fillText(run.toFixed(1).replace(".", ",") + " s", W / 2, 36); }
    if (done) { const d = Math.abs(tA - tB), win = d < .02 ? "Égalité" : (tA < tB ? aName() + (nEdits() ? " gagnent de " : " gagne de ") : bName() + " gagne de ") + d.toFixed(2).replace(".", ",") + " s"; g.fillStyle = "rgba(11,17,25,.72)"; g.font = "650 20px 'Segoe UI', sans-serif"; const w = g.measureText(win).width + 44; g.beginPath(); g.roundRect(W / 2 - w / 2, 16, w, 42, 21); g.fill(); g.fillStyle = "#f3f5f8"; g.textAlign = "center"; g.fillText(win, W / 2, 44); }
  });
  pane.append(h("div", { class: "duel" }, h("div", { class: "dset" }, h("b", null, aName()), h("span", { class: "note" }, "contre"), sel, dist, go, hint), h("div", { class: "track" }, cv), res));
  load();
}

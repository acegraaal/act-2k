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
    if ($("#main")?.classList.contains("stage")) return; // le studio 3D a sa propre neige
    g.clearRect(0, 0, W, H); const light = root.dataset.theme === "light";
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
const ZONES = [["all", "Tout"], ["engine", "Moteur"], ["trans", "Transmission"], ["susp", "Suspensions"], ["geo", "Géométrie"], ["tyres", "Pneus"], ["brakes", "Freins"], ["mass", "Poids"]];
const ZONE_OF = n => /^poids/i.test(n) ? "mass" : /^moteur/i.test(n) ? "engine" : /^susp/i.test(n) ? "susp" : /^g.om/i.test(n) ? "geo" : /^pneu/i.test(n) ? "tyres" : /^frein/i.test(n) ? "brakes" : /^(trans|bo)/i.test(n) ? "trans" : "engine";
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
function drawZones(root = document) {
  const box = root.querySelector("#zn"); if (!box || !S.cur?.groups) return;
  const m = zoneMods(), q = S.tq.trim();
  box.replaceChildren(...ZONES.map(([k, l]) => h("button", { class: !q && S.zone === k ? "on" : "", "data-z": k, onclick: () => pickZone(k) }, l, m[k] ? h("i", { title: "Modifié" }) : null)));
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
/* ---------- performances estimees ---------- */
const perfOf = () => S.perf && S.perf.id === S.cur?.id ? S.perf : null;
async function loadPerf() {
  const d = S.cur; if (!d || d.unreadable) return;
  const key = d.id + JSON.stringify(S.edits); if (S.perfKey === key) return; S.perfKey = key;
  try { const r = await api("perf", { id: d.id, edits: S.edits }); if (S.perfKey !== key) return; S.perf = { id: d.id, ...r }; renderStats(); } catch (e) { S.perfKey = ""; }
}

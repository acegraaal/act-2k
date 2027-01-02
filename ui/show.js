/* ---------- outils d'animation ---------- */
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

/* ---------- atelier : zones ---------- */
const ZONES = [["all", "Tout voir"], ["engine", "Moteur"], ["trans", "Transmission"], ["susp", "Suspensions"], ["tyres", "Roues et pneus"], ["brakes", "Freins"], ["aero", "Aéro"], ["steer", "Direction"], ["mass", "Poids"]];
const ZONE_TXT = { all: "Tous les réglages", engine: "Puissance, turbo, régime", trans: "Roues motrices, boîte, embrayage", susp: "Hauteur, ressorts, amortisseurs", tyres: "Pression, grip, gomme, carrossage", brakes: "Force, répartition, ABS, disques", aero: "Appui et vitesse max", steer: "Volant et retour de force", mass: "Poids, équilibre, essence" };
const curOf = (file, sec, key) => { const f = S.cur.files?.find(x => x.toLowerCase() === file); return f ? getIni(f, sec, key) ?? baseOf.get(key3(f, sec, key)) ?? baseOf.get(key3(file, sec, key)) : undefined; };
function zoneMods() { // nombre de reglages modifies par partie
  const m = {}, add = (z, n = 1) => { if (n) m[z] = (m[z] || 0) + n; }, changed = f => { const v = getIni(f.file, f.sec, f.key); return v !== undefined && v !== null && !sameVal(v, f.base); };
  const ts = turboState(), tb = ts && (ts.any !== ts.orig || Math.abs((ts.now || 0) - (ts.origMax || 0)) > .005);
  for (const g of S.cur.groups || []) add(g.zone, g.fields.filter(changed).length + (g.levels && S.edits.lut[g.levels.file] !== undefined ? 1 : 0));
  if (S.cur.curve && S.edits.ops.some(o => o.file === S.cur.curve.file) || S.edits.lut[S.cur.curve?.file]) add("engine");
  if (tb && !m.engine) add("engine");
  if (S.cur.traction && driveNow() !== S.cur.traction.trim().toUpperCase().replace(/^AWD.*/, "AWD")) add("trans");
  if (S.cur.heat?.length && heatNow() !== 100) add("tyres");
  const cp = S.cur.compounds; if (cp?.file && cp.index !== null && cp.index !== undefined) { const v = getIni(cp.file, "COMPOUND_DEFAULT", "INDEX"); if (v !== undefined && v !== null && !sameVal(v, cp.index)) add("tyres"); }
  return m;
}
function drawZones(root = document) {
  const box = root.querySelector("#zn"); if (!box || !S.cur?.groups) return;
  const m = zoneMods(), q = S.tq.trim(), has = new Set([...document.querySelectorAll(".atl .grid>.card"), ...root.querySelectorAll(".atl .grid>.card")].map(c => c.dataset.z));
  box.replaceChildren(...ZONES.filter(([k]) => k === "all" || has.has(k)).map(([k, l]) => h("button", { class: (!q && S.zone === k ? "on" : "") + (m[k] ? " chg" : ""), "data-z": k, title: ZONE_TXT[k], "aria-pressed": !q && S.zone === k ? "true" : "false", onclick: () => pickZone(k) }, h("div", null, h("b", null, l), h("small", null, ZONE_TXT[k])), m[k] ? h("i", { title: `${m[k]} réglage${m[k] > 1 ? "s" : ""} modifié${m[k] > 1 ? "s" : ""}` }, m[k]) : null)));
  if (S.st?.mini) S.st.spots(m);
}
function pickZone(z) {
  S.zone = z; if (S.tq) { S.tq = ""; const i = $("#pane .tools input"); if (i) i.value = ""; }
  showZone(); const p = $("#pane"), t = p?.querySelector(".tools"), r = p?.querySelector(".xr");
  // petite fenetre : les reglages sont sous la voiture, on y descend
  if (p) p.scrollTop = t && r && t.getBoundingClientRect().top >= r.getBoundingClientRect().bottom ? p.scrollTop + t.getBoundingClientRect().top - p.getBoundingClientRect().top - 10 : 0;
  if (S.st?.mini) S.st.look(z);
  if (!calm()) document.querySelectorAll("#pane .atl .grid>.card").forEach((c, i) => { if (c.style.display !== "none") c.animate([{ opacity: 0, transform: "translateX(14px)" }, { opacity: 1, transform: "none" }], { duration: 260, delay: Math.min(i, 5) * 25, easing: "cubic-bezier(.2,.8,.2,1)", fill: "backwards" }); });
}
/* une seule zone affichee a la fois ; la recherche, elle, regarde partout */
function showZone(root = document) {
  const q = S.tq.trim().toLowerCase();
  if (!ZONES.some(z => z[0] === S.zone)) S.zone = "all";
  root.querySelectorAll(".atl .f").forEach(r => r.style.display = !q || r.dataset.l.includes(q) ? "" : "none");
  root.querySelectorAll(".atl .fp").forEach(r => r.style.display = [...r.querySelectorAll(".f")].some(f => f.style.display !== "none") ? "" : "none");
  root.querySelectorAll(".atl .tclv").forEach(r => r.style.display = !q || r.dataset.l.includes(q) ? "" : "none");
  root.querySelectorAll(".atl .grid>.card").forEach(c => {
    const ok = q ? c.dataset.g ? [...c.querySelectorAll(".f,.tclv")].some(r => r.style.display !== "none") : (c.querySelector("h3")?.textContent || "").toLowerCase().includes(q) : S.zone === "all" || c.dataset.z === S.zone;
    c.style.display = ok ? "" : "none";
  });
  /* « Tout voir » : un titre au-dessus de chaque partie */
  root.querySelectorAll(".atl .grid>.zsep").forEach(e => { e.style.display = !q && S.zone === "all" ? "" : "none"; });
  const t = root.querySelector("#znT"); if (t) t.replaceChildren(h("h2", null, q ? "Recherche" : ZONES.find(z => z[0] === S.zone)[1]), q ? "" : h("span", null, ZONE_TXT[S.zone]));
  drawZones(root); requestAnimationFrame(drawChart);
}
/* ---------- performances estimees ---------- */
const perfOf = () => S.perf && S.perf.id === S.cur?.id ? S.perf : null;
async function loadPerf() {
  const d = S.cur; if (!d || d.unreadable) return;
  const key = d.id + JSON.stringify(S.edits); if (S.perfKey === key) return; S.perfKey = key;
  try { const r = await api("perf", { id: d.id, edits: S.edits }); if (S.perfKey !== key) return; S.perf = { id: d.id, ...r }; renderStats(); } catch (e) { S.perfKey = ""; }
}

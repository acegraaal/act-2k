/* ---------- accelerations estimees : deux barres et un tableau, tout de suite ---------- */
async function perfBox() {
  const c = S.cur; if (!c || c.unreadable) return; S.run ||= { opp: "", dist: 400 };
  const D = S.run, id = c.id, others = S.cars.filter(x => x.status !== "illisible" && x.id !== id); if (D.opp && !others.some(x => x.id === D.opp)) D.opp = "";
  const sel = h("select", { "aria-label": "Comparer avec", onchange: e => { D.opp = e.target.value; load(); } }, h("option", { value: "", selected: !D.opp }, "La même, d'origine"), h("optgroup", { label: "Tes autres voitures" }, others.map(x => h("option", { value: x.id, selected: D.opp === x.id }, x.name + (x.status === "modifiee" ? " (tes réglages)" : "")))));
  const dist = h("div", { class: "seg" }, [[400, "400 m"], [1000, "1 000 m"]].map(([v, l]) => h("button", { class: D.dist === v ? "on" : "", onclick: e => { D.dist = v; dist.querySelectorAll("button").forEach(b => b.classList.toggle("on", b === e.currentTarget)); draw(); } }, l)));
  const out = h("div", { class: "note" }, "Calcul…"), mod = nEdits(); let A = null, B = null, seq = 0;
  const s2 = v => v.toFixed(2).replace(".", ",") + " s";
  // distance parcourue au temps t
  const at = (r, t) => { const n = r.trace.length - 1, i = Math.min(n, t / r.dt), k = Math.floor(i), a = r.trace[k], b = r.trace[Math.min(k + 1, n)]; return a[0] + (b[0] - a[0]) * (i - k); };
  const draw = () => {
    if (!A || !B) return out.replaceChildren(h("p", { class: "note" }, "Estimation impossible : il manque la courbe moteur ou la boîte de cette voiture."));
    const o = others.find(x => x.id === D.opp), one = !o && !mod, k = "t" + D.dist, L = [[A, c, mod ? "Tes réglages" : "Ta voiture"]]; if (!one) L.push([B, o || c, o ? o.name : "D'origine"]);
    const T = L.map(l => l[0][k]), first = Math.min(...T.map(t => t || 1e9)), best = T.indexOf(first);
    const bars = first > 1e8 ? null : h("div", { class: "pfl" }, L.map(([r, car, name], i) => { const x = Math.min(D.dist, at(r, first)); return h("div", { class: "pfr" + (L.length > 1 && i === best && T[0] !== T[1] ? " win" : "") }, carThumb(car.id, car.name, "sm"), h("div", null, h("div", { class: "pfh" }, h("b", null, name), h("span", null, T[i] ? s2(T[i]) : "n'arrive pas au bout")), h("div", { class: "pfb" }, h("i", { style: `width:${(x / D.dist * 100).toFixed(1)}%` })), L.length > 1 && i !== best && D.dist - x >= .5 ? h("small", { class: "note" }, `${fmt(D.dist - x)} m derrière à l'arrivée`) : null)); }));
    const row = (l, key, u, low) => { const a = A[key], b = B[key]; if (!a && !b) return null; const s = v => v ? u === "s" ? s2(v) : fmt(v) + " " + u : "jamais", d = a && b ? a - b : 0, eq = Math.abs(d) < (u === "s" ? .01 : .5); return h("tr", null, h("td", null, l), h("td", { class: "a" }, s(a)), one ? null : h("td", { class: "b" }, s(b)), one ? null : h("td", { class: "dl" + (eq ? "" : (low ? d < 0 : d > 0) ? " good" : " bad") }, eq ? "=" : (d > 0 ? "+" : "−") + (u === "s" ? s2(Math.abs(d)) : fmt(Math.abs(d)) + " " + u))); };
    out.className = "run"; out.replaceChildren(bars || "", h("table", { class: "dt" }, h("thead", null, h("tr", null, h("th", null, ""), h("th", { style: "text-align:right" }, L[0][2]), one ? null : h("th", { style: "text-align:right" }, L[1][2]), one ? null : h("th", { style: "text-align:right" }, "Écart"))),
      h("tbody", null, row("0 à 100 km/h", "t100", "s", true), row("0 à 200 km/h", "t200", "s", true), row("400 m", "t400", "s", true), row("1 000 m", "t1000", "s", true), row("Vitesse max", "vmax", "km/h", false))));
  };
  const load = async () => {
    const k = ++seq; try { const me = await api("perf", { id, edits: S.edits }), r = D.opp ? (await api("perf", { id: D.opp })).cur : me.base; if (k !== seq) return; A = me.cur; B = r; draw(); } catch (e) { if (k === seq) out.textContent = e.message; }
  };
  load();
  await modal({ title: "Accélérations", wide: true, scroll: true, body: [h("div", { class: "rs" }, h("span", { class: "note" }, "Contre"), sel, dist, helpIcon("Calculées avec les fichiers de la voiture : puissance, poids, boîte et pneus.\nRoute sèche, pneus chauds, départ parfait.\nLes barres montrent où est chaque voiture quand la première passe la ligne.\nConseil : sers-t'en pour comparer. En jeu, la piste et le départ changent un peu les temps.")), out], actions: [{ label: "Fermer", kind: "primary", value: true }] });
}

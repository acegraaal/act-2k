/* ================= créer son thème =================
   Trois couleurs de départ donnent toutes les autres (TH.full, dans l'en-tête de la page).
   Chaque couleur peut ensuite être changée à la main : seules celles-là sont enregistrées en plus. */
const TH_GROUPS = [
  ["Fonds", [["bg", "Fond de l'app"], ["bar", "Barre et liste à gauche"], ["banner", "Haut de la page voiture"], ["panel", "Cartes et fenêtres"], ["panel2", "Zones à l'intérieur"], ["panel3", "Boutons et sélection"], ["hover", "Survol de la souris"], ["inset", "Cases à remplir"], ["tipbg", "Messages et bulles d'aide"], ["veil", "Voile derrière les fenêtres"]]],
  ["Textes", [["text", "Texte principal"], ["text2", "Texte courant"], ["muted", "Texte discret"], ["dim", "Texte très discret"]]],
  ["Traits", [["line", "Bord des cartes"], ["line2", "Séparations"], ["line3", "Curseurs et bords marqués"]]],
  ["Accent", [["accent", "Boutons, curseurs et courbe"], ["on-accent", "Texte sur les boutons"], ["accent-t", "Texte en couleur"]]],
  ["Couleurs d'état", [["ok", "Bon, à jour"], ["warn", "Attention"], ["danger", "Erreur, suppression"], ["info", "Information"], ["knob", "Rond des interrupteurs"]]],
  ["Voiture", [["stage", "Fond de la 3D et étiquettes des photos"]]],
  ["Courbe de puissance", [["c-hp", "Puissance"], ["c-base", "Origine"], ["c-grid", "Quadrillage"], ["c-text", "Chiffres"]]],
];
const TH_NAME = Object.fromEntries(TH_GROUPS.flatMap(g => g[1]));
const myThemes = () => PREFS.themes ||= [];
const newId = () => { let i; do i = Math.random().toString(36).slice(2, 8); while (myThemes().some(t => t.id === i)); return i; };
const freeName = n => { const has = x => myThemes().some(t => t.name.toLowerCase() === x.toLowerCase()); let x = n, i = 2; while (has(x)) x = `${n.slice(0, 26)} ${i++}`; return x; };
/* un thème en texte, à coller chez un pote */
const themeCode = t => "ACTHEME-" + btoa(String.fromCharCode(...new TextEncoder().encode(JSON.stringify({ n: t.name, s: t.s, c: t.c })))).replace(/=+$/, "");
function themeFrom(code) {
  const m = /ACTHEME-([A-Za-z0-9+/]+)/.exec(String(code).replace(/\s+/g, "")); if (!m || m[1].length > 6000) return null;
  try { const d = JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(m[1]), c => c.charCodeAt(0)))), s = TH.clean(d.s, TH.SEEDS); if (TH.SEEDS.some(k => !s[k])) return null; return { name: String(d.n || "Thème reçu").replace(/[\u0000-\u001f]/g, "").trim().slice(0, 30) || "Thème reçu", s, c: TH.clean(d.c, TH.KEYS) }; } catch (e) { return null; }
}
/* point de départ : le thème affiché en ce moment */
function themeSeed() {
  const k = skinNow(), mine = myThemes().find(t => "u:" + t.id === k); if (mine) return { s: { ...mine.s }, c: { ...mine.c } };
  const r = TH.READY.find(x => x[0] === k); return { s: r ? { bg: r[2], text: r[3], accent: PREFS.accent || r[4] } : { bg: "#0d1015", text: "#e7ebf1", accent: "#2dd4bf" }, c: {} };
}
async function themeAdd() {
  const inp = h("textarea", { placeholder: "ACTHEME-…", rows: 4 }), v = await modal({ title: "Importer un thème", body: [h("p", null, "Colle le code qu'on t'a envoyé."), inp], actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Importer", kind: "primary", value: "go" }] });
  if (v !== "go") return false; const t = themeFrom(inp.value); if (!t) { toast("Ce code n'est pas un thème, ou il en manque un bout.", true); return false; }
  if (myThemes().length >= 30) { toast("30 thèmes au maximum : supprimes-en un d'abord.", true); return false; }
  const n = { id: newId(), ...t, name: freeName(t.name) }; myThemes().push(n); setSkin("u:" + n.id); toast(`« ${n.name} » est dans tes thèmes`); return true;
}
async function themeDrop(t) {
  if (!await confirmBox("Supprimer le thème", `Supprimer « ${t.name} » ? Copie son code avant si tu veux pouvoir le remettre.`, "Supprimer")) return;
  const k = "u:" + t.id; PREFS.themes = myThemes().filter(x => x.id !== t.id);
  for (const p of ["tdark", "tlight"]) if (PREFS[p] === k) delete PREFS[p]; PREFS.theme === k ? setSkin("dark") : savePrefs(); toast(`« ${t.name} » supprimé`);
}
const themeCopy = async t => { try { await navigator.clipboard.writeText(themeCode(t)); toast("Code copié. Ton pote l'importe dans Paramètres, Apparence."); } catch (e) { modal({ title: "Code du thème", body: h("textarea", { rows: 5, readonly: true }, themeCode(t)), actions: [{ label: "Fermer", kind: "primary", value: true }] }); } };

/* une petite app, avec les vrais boutons et les vraies cartes : cliquer un morceau montre sa couleur */
function themePreview(pick) {
  const t = (k, el) => { el.dataset.t = k; return el; }, el = h("div", { class: "tpv", onclick: e => { e.preventDefault(); const x = e.target.closest("[data-t]"); if (x) pick(x.dataset.t); }, onmouseover: e => { const x = e.target.closest("[data-t]"); el.querySelectorAll(".hv").forEach(n => n.classList.remove("hv")); x?.classList.add("hv"); el.querySelector(".tpn").textContent = x ? TH_NAME[x.dataset.t] : "Clique sur une partie pour changer sa couleur"; } });
  const svg = h("div", { class: "tpc" }); svg.innerHTML = '<svg viewBox="0 0 300 92" preserveAspectRatio="none"><g data-t="c-grid" stroke="var(--c-grid)"><path d="M26 10H290M26 32H290M26 54H290M26 76H290"/></g><path d="M26 76V58C70 54 96 50 120 34S190 14 226 18S270 30 284 60V76Z" fill="var(--accent)" opacity=".2" data-t="accent"/><path data-t="accent" d="M26 58C70 54 96 50 120 34S190 14 226 18S270 30 284 60" fill="none" stroke="var(--accent)" stroke-width="2.4"/><path data-t="c-base" d="M26 62C70 59 96 56 120 43S190 25 226 28S270 40 284 66" fill="none" stroke="var(--c-base)" stroke-width="1.6" stroke-dasharray="5 4"/><path data-t="c-hp" d="M26 75C90 70 140 56 190 34S260 14 284 22" fill="none" stroke="var(--c-hp)" stroke-width="1.8"/><g data-t="c-text" fill="var(--c-text)" font-size="8"><text x="6" y="35">400</text><text x="6" y="57">200</text><text x="24" y="88">1k</text><text x="150" y="88">4k</text><text x="276" y="88">8k</text></g></svg>';
  const row = (n, tag, on) => t(on ? "panel3" : "bar", h("div", { class: "tpr" + (on ? " on" : "") }, t("panel3", h("i", null, n[0])), t(on ? "text" : "text2", h("span", null, n)), tag));
  const sl = (l, v, p, k) => h("div", { class: "tps" }, h("div", null, t("text2", h("span", null, l)), t("inset", h("b", null, v)), t("muted", h("small", null, k))), h("div", { class: "tpb" }, t("line3", h("u")), t("accent", h("u", { style: `width:${p}%` })), t("text", h("em", { style: `left:${p}%` }))));
  el.append(
    t("bar", h("div", { class: "tpl" }, t("inset", h("div", { class: "tpi" }, t("dim", h("span", null, "Rechercher…")))), row("Abarth 595", null), row("BMW M3", t("ok", h("span", { class: "tpt ok" }, "à jour"))), row("Ferrari 488", t("accent-t", h("span", { class: "tpt mo" }, "modifié")), true), row("Peugeot 207", null), t("hover", h("div", { class: "tpr hvx" }, t("panel3", h("i", null, "A")), t("text", h("span", null, "Alpine A110"))))))
    , h("div", { class: "tpm" }, t("banner", h("div", { class: "tph" }, h("b", null, "Ferrari 488 GT3"), h("span", null, h("small", null, "Masse"), " 1 340 kg"), h("span", null, h("small", null, "Puissance"), " 434 ch"))),
      h("div", { class: "tpx" }, t("text", h("b", null, "Réglages")), t("muted", h("span", null, "Assistant")), t("muted", h("span", null, "Presets")), t("accent", h("i"))),
      h("div", { class: "tpg" },
        t("panel", h("div", { class: "tpk" }, t("text", h("b", null, "Puissance")), t("text2", h("p", null, "La courbe de ton moteur.")), svg)),
        t("panel", h("div", { class: "tpk" }, t("text", h("b", null, "Turbo")), sl("Pression max", "0,90", 46, "bar"), t("line2", h("hr")), sl("Temps de montée", "1,32", 62, "s"), t("panel2", h("div", { class: "tpz" }, t("warn", h("span", null, "⚠ Au-dessus du conseillé")))))),
        h("div", { class: "tpa" }, t("accent", h("button", { class: "btn primary", tabindex: "-1" }, t("on-accent", h("span", null, "Appliquer")))), t("panel3", h("button", { class: "btn", tabindex: "-1" }, "Origine")), t("danger", h("button", { class: "btn danger", tabindex: "-1" }, "Supprimer")), t("info", h("span", { class: "tpt in" }, "Info")), t("knob", h("span", { class: "tpw" }, h("i"))), t("stage", h("span", { class: "tpo" }, "3D"))),
        t("tipbg", h("div", { class: "tpq" }, t("ok", h("i")), "Réglages appliqués")))),
    t("bg", h("div", { class: "tpn" }, "Clique sur une partie pour changer sa couleur")));
  return el;
}

/* l'éditeur. `t` : un thème à moi à modifier, ou rien pour en créer un. Rend true si enregistré */
async function themeEdit(t) {
  const start = t ? { s: { ...t.s }, c: { ...t.c } } : themeSeed(); let st = { name: t ? t.name : freeName("Mon thème"), ...start }, sure = JSON.stringify(st), past = [], next = [], lastK = "", lastT = 0;
  const name = h("input", { type: "text", maxlength: 30, value: st.name, "aria-label": "Nom du thème", class: "thn", oninput: () => { st.name = name.value; } });
  const list = h("div", { class: "thl" }), warn = h("div", { class: "thw" }), undo = h("button", { class: "btn ghost", title: "Annuler (Ctrl+Z)", onclick: () => step(past, next) }, "↶"), redo = h("button", { class: "btn ghost", title: "Refaire (Ctrl+Y)", onclick: () => step(next, past) }, "↷");
  const rows = {}, pv = themePreview(k => show(k)), snap = () => JSON.stringify({ s: st.s, c: st.c });
  /* glisser dans la palette ne compte que pour un seul retour en arrière */
  const keep = k => { if (k !== lastK || Date.now() - lastT > 900) { past.push(snap()); if (past.length > 100) past.shift(); next = []; } lastK = k; lastT = Date.now(); };
  const step = (from, to) => { if (!from.length) return; to.push(snap()); Object.assign(st, JSON.parse(from.pop())); lastK = ""; paint(); };
  const set = (k, v) => { if (!TH.HEX.test(v)) return; v = v.toLowerCase(); keep(k); if (TH.SEEDS.includes(k)) { st.s[k] = v; delete st.c[k]; } else st.c[k] = v; paint(); };
  const show = k => { const r = rows[k]; if (!r) return; r.closest("details").open = true; r.scrollIntoView({ block: "center", behavior: calm() ? "auto" : "smooth" }); list.querySelectorAll(".sel").forEach(x => x.classList.remove("sel")); r.classList.add("sel"); r.querySelector("input[type=color]").focus({ preventScroll: true }); };
  const line = k => {
    const c = h("input", { type: "color", "aria-label": TH_NAME[k], oninput: () => set(k, c.value) }), x = h("input", { type: "text", maxlength: 7, spellcheck: "false", "aria-label": TH_NAME[k] + ", code", oninput: () => { let v = x.value.trim(); if (v && v[0] !== "#") v = "#" + v; if (/^#[0-9a-f]{3}$/i.test(v)) return; if (TH.HEX.test(v)) set(k, v); }, onblur: () => { const v = x.value.trim().replace(/^#?/, "#"); if (/^#[0-9a-f]{3}$/i.test(v)) set(k, "#" + [...v.slice(1)].map(d => d + d).join("")); paint(); } });
    const back = TH.SEEDS.includes(k) ? null : h("button", { class: "thr", title: "Revenir à la couleur calculée", "aria-label": "Revenir à la couleur calculée : " + TH_NAME[k], onclick: () => { keep("-" + k); delete st.c[k]; paint(); } }, "↺");
    const r = h("div", { class: "thc", "data-k": k }, c, h("span", null, TH_NAME[k]), back, x); r.put = v => { c.value = v; if (document.activeElement !== x) x.value = v; if (back) back.style.visibility = k in st.c ? "" : "hidden"; }; rows[k] = r; return r;
  };
  const ready = h("div", { class: "thp" }, TH.READY.map(([k, n, bg, tx, ac]) => h("button", { title: n, "aria-label": "Partir de " + n, "data-from": k, style: `background:${bg};color:${tx}`, onclick: () => { keep("from" + k); st.s = { bg, text: tx, accent: ac }; st.c = {}; paint(); } }, h("i", { style: `background:${ac}` }), n)));
  const main = TH_GROUPS.map(([, l]) => l.map(x => x[0])).flat().filter(k => TH.SEEDS.includes(k));
  list.append(h("div", { class: "thh" }, "Partir de"), ready, h("details", { open: true, class: "thd" }, h("summary", null, "Couleurs principales", helpIcon("Change ces trois-là : toutes les autres suivent toutes seules.\n• Un fond clair donne un thème clair.\n• Plus bas, tu peux changer chaque couleur à la main. Elle ne bouge plus ensuite, sauf si tu cliques sur ↺.")), main.map(line)),
    ...TH_GROUPS.map(([g, l]) => h("details", { class: "thd" }, h("summary", null, g, h("em")), l.filter(x => !TH.SEEDS.includes(x[0])).map(x => line(x[0])))));
  /* textes illisibles : on le dit, et un bouton arrange */
  const PAIRS = [["text", "bg", 4.5], ["text", "panel", 4.5], ["text2", "panel", 4.5], ["muted", "panel", 3], ["muted", "bg", 3], ["on-accent", "accent", 3], ["accent-t", "panel", 3], ["accent", "panel", 1.6]];
  const paint = () => {
    const v = TH.full(st.s, st.c); pv.style.cssText = TH.decl(v); pv.dataset.light = TH.light(v) ? "1" : "";
    for (const k in rows) rows[k].put(v[k]);
    list.querySelectorAll(".thd").forEach(d => { const n = [...d.querySelectorAll(".thc")].filter(r => r.dataset.k in st.c).length, e = d.querySelector("em"); if (e) e.textContent = n ? `${n} changée${n > 1 ? "s" : ""}` : ""; });
    ready.querySelectorAll("button").forEach((b, i) => { const q = TH.READY[i]; b.classList.toggle("on", !Object.keys(st.c).length && q[2] === st.s.bg && q[3] === st.s.text && q[4] === st.s.accent); });
    const bad = PAIRS.filter(([a, b, m]) => TH.ratio(v[a], v[b]) < m);
    warn.hidden = !bad.length; warn.replaceChildren(h("span", null, bad.length ? `Difficile à lire : ${[...new Set(bad.map(b => TH_NAME[b[0]].toLowerCase()))].join(", ")}.` : ""), h("button", { class: "btn", onclick: () => { keep("fix"); for (let i = 0; i < 3; i++) { const w = TH.full(st.s, st.c); for (const [a, b, m] of PAIRS) if (TH.ratio(w[a], w[b]) < m) { const c = w[a] = TH.readable(w[a], w[b], m + .15); if (TH.SEEDS.includes(a)) st.s[a] = c; else st.c[a] = c; } } paint(); } }, "Arranger"));
    undo.disabled = !past.length; redo.disabled = !next.length;
  };
  /* toute l'app avec ces couleurs, tant que le bouton est tenu */
  const real = on => { const o = body.closest(".ov"); if (!o) return; o.classList.toggle("peek", on); on ? applyTheme({ id: "essai", ...st }) : applyPrefs(); };
  const peek = h("button", { class: "btn", title: "Garde appuyé pour voir toute l'app", onpointerdown: e => { e.currentTarget.setPointerCapture?.(e.pointerId); real(true); }, onpointerup: () => real(false), onpointercancel: () => real(false), onkeydown: e => { if (e.key === " " && !e.repeat) { e.preventDefault(); real(true); } }, onkeyup: e => { if (e.key === " ") real(false); }, onblur: () => real(false) }, "Voir en grand");
  const body = h("div", { class: "the", onkeydown: e => { if (!(e.ctrlKey || e.metaKey) || e.target.matches("input[type=text]")) return; const k = e.key.toLowerCase(); if (k === "z" && !e.shiftKey) { e.preventDefault(); step(past, next); } else if (k === "y" || k === "z") { e.preventDefault(); step(next, past); } } },
    h("div", { class: "thx" }, h("div", { class: "tht" }, name, undo, redo, peek), pv), h("div", { class: "ths" }, list, warn));
  paint();
  for (;;) {
    const v = await modal({ title: t ? "Modifier le thème" : "Créer un thème", body, actions: [...(t ? [{ label: "Enregistrer une copie", kind: "ghost", value: "copy" }] : []), { label: "Annuler", kind: "ghost", value: null }, { label: "Enregistrer", kind: "primary", value: "save" }] }); applyPrefs();
    if (v !== "save" && v !== "copy") { if (JSON.stringify(st) === sure || await confirmBox("Fermer sans enregistrer", "Tes couleurs ne sont pas enregistrées : elles seront perdues.", "Fermer")) return false; continue; }
    const nm_ = st.name.trim() || "Mon thème", other = myThemes().find(x => x.name.toLowerCase() === nm_.toLowerCase() && (v === "copy" || x !== t));
    if ((v === "copy" || !t) && myThemes().length >= 30) { toast("30 thèmes au maximum : supprimes-en un d'abord.", true); continue; }
    if (other && v === "save") { toast(`Tu as déjà un thème « ${other.name} » : choisis un autre nom.`, true); continue; }
    let x = t; if (v === "copy" || !t) myThemes().push(x = { id: newId() }); Object.assign(x, { name: v === "copy" ? freeName(nm_) : nm_, s: { ...st.s }, c: { ...st.c } });
    setSkin("u:" + x.id); toast(`« ${x.name} » enregistré`); return true;
  }
}

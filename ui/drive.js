/* ---------- serveurs : le drive de mods de chaque groupe ---------- */
const DV = FR.dv = { g: 0, items: null, space: null, q: "", kind: "all", sort: "new", miss: false, pics: {}, since: 0, err: "" };
/* acces donne par l'admin : 0 aucun, 1 installer, 2 ajouter aussi. Absent = serveur trop ancien */
const driveLv = () => FR.me?.drive || 0, driveOk = () => FR.me?.drive !== undefined, driveSee = () => driveLv() > 0 || !!FR.me?.admin;
const driveNew = g => g.status === "member" && g.mods && (g.mods_at || 0) > (PREFS.driveSeen?.[g.id] || 0);
const jobLive = j => !["done", "error", "cancelled"].includes(j.phase);
const trackImg = id => `/img/${TOKEN}/track/${encodeURIComponent(id)}`;
const gio = n => Math.round(n / 2 ** 30) + " Go", driveStale = g => DV.g !== g.id || !DV.items || DV.items.length !== g.mods || Math.max(0, ...DV.items.map(i => i.updated)) !== g.mods_at;
const inTime = t => { const s = t - Date.now() / 1000; return s < 3600 ? "dans moins d'une heure" : s < 86400 ? `dans ${Math.round(s / 3600)} h` : `dans ${Math.round(s / 86400)} jour${Math.round(s / 86400) > 1 ? "s" : ""}`; };
const modWord = (n, k) => `${n} ${k === "track" ? "map" : k === "car" ? "voiture" : "mod"}${n > 1 ? "s" : ""}`;

/* ---------- serveur de jeu allumé dans le groupe ---------- */
const liveOf = id => { const g = FR.offline ? null : FR.groups.find(x => x.id === id); return g?.live; }; // undefined : serveur d'amis trop ancien
const liveSame = (a, b) => a.name === b.name && a.track === b.track && a.max === b.max;
const plural = (n, a, b) => n > 1 ? b : a;
/* ce que demande un serveur, et où j'en suis pour chaque mod */
function liveNeeds(x) {
  const L = [...x.cars.map(id => ({ kind: "car", id })), ...(x.track ? [{ kind: "track", id: x.track }] : [])], low = s => s.toLowerCase();
  return L.map(n => {
    const it = (DV.items || []).find(i => i.kind === n.kind && low(i.item) === low(n.id)), own = n.kind === "car" ? S.cars.find(c => low(c.id) === low(n.id)) : (FR.local?.tracks || []).find(t => low(t.id) === low(n.id));
    return { ...n, it, own, name: it?.name || own?.name || n.id, st: it && own ? driveState(it) : own ? "have" : n.kind === "track" && !FR.local ? "have" : "miss" };
  });
}
async function liveCheck(tell) {
  try { const r = await api("live_mine", { tell: !!tell }); DV.host = r.servers; liveDraw(); } catch (e) { }
}
async function liveShow(g, on) {
  const s = new Set(PREFS.liveShow || []); on ? s.add(g) : s.delete(g); PREFS.liveShow = [...s];
  await api("prefs", PREFS); await liveCheck(true); await frRefresh(); frListRefresh(true); driveDraw();
}
const liveJoin = x => api("cm_join", { host: x.join.host, port: x.join.port }).catch(e => toast(e.message, true));
function liveCard(x) {
  const N = liveNeeds(x), miss = N.filter(n => n.st === "miss"), get = miss.filter(n => n.it), none = miss.filter(n => !n.it), diff = N.filter(n => n.st === "diff"), names = L => L.slice(0, 4).map(n => n.name).join(", ") + (L.length > 4 ? ` et ${L.length - 4} ${plural(L.length - 4, "autre", "autres")}` : "");
  const add = x.mine && driveLv() > 1 ? N.filter(n => !n.it && n.own && !n.own.kunos && n.own.status !== "illisible") : [], busy = FR.jobs.some(j => j.kind === "dget" && jobLive(j)), size = get.reduce((a, n) => a + n.it.size, 0);
  const line = x.mine ? null : !DV.items ? null : miss.length || diff.length ? h("p", { class: "lvw" }, [get.length ? `Il te manque ${names(get)}.` : "", none.length ? `${names(none)} : ${plural(none.length, "pas installé chez toi, et pas partagé ici", "pas installés chez toi, et pas partagés ici")}.` : "", diff.length ? `${names(diff)} : ta version est différente.` : ""].filter(Boolean).join("\n")) : h("p", { class: "lvo" }, "Tu as tout ce qu'il faut.");
  return h("div", { class: "lv on" }, h("div", { class: "lvh" }, h("i", { class: "lvd" }), h("div", null, h("b", null, x.name), h("small", null, [x.track ? (N.find(n => n.kind === "track")?.name || x.track) + (x.layout ? " · " + x.layout : "") : "", `${x.clients}/${x.max} joueurs`, modWord(x.cars.length, "car"), x.pass ? "mot de passe" : "", x.mine ? "chez toi" : "chez " + x.by].filter(Boolean).join(" · "))),
    h("div", { class: "lvb" }, get.length && !x.mine ? h("button", { class: "btn" + (x.join ? "" : " primary"), disabled: busy || FR.offline, title: fmtSize(size), onclick: () => driveGet(get.map(n => n.it)) }, busy ? "Installation…" : `Installer ${plural(get.length, "le mod", `les ${get.length} mods`)}`) : null,
      x.join && !x.mine ? h("button", { class: "btn primary", title: "Ouvre Content Manager sur ce serveur", onclick: () => liveJoin(x) }, "Rejoindre") : null,
      x.mine ? h("button", { class: "btn ghost", onclick: () => liveShow(DV.g, false) }, "Ne plus le montrer") : null)),
    line, add.length ? h("p", { class: "lvw" }, `${modWord(add.length)} de ton serveur ${plural(add.length, "n'est pas partagé", "ne sont pas partagés")} ici : ${names(add)}. `, h("button", { class: "btn xs", disabled: !feat("drive") || FR.jobs.some(j => j.kind === "dput" && jobLive(j)), onclick: () => driveAdd(DV.g, add.map(n => ({ kind: n.kind, id: n.own.id }))) }, plural(add.length, "L'ajouter", "Les ajouter"))) : null,
    x.mine && !x.join ? h("p", { class: "lvw" }, "Pas d'adresse pour te rejoindre : écris-la dans Paramètres.") : null);
}
/* il tourne chez moi, mais ce groupe ne le sait pas encore */
function liveOffer(x) {
  const ip = h("input", { type: "text", placeholder: "Adresse : automatique", value: PREFS.srvHost || "", maxlength: 100, "aria-label": "Adresse de ton serveur" });
  return h("div", { class: "lv" }, h("div", { class: "lvh" }, h("i", { class: "lvd" }), h("div", null, h("b", null, `Ton serveur « ${x.name || "sans nom"} » tourne`), h("small", null, "Ce groupe ne le voit pas encore.")),
    h("div", { class: "lvb" }, h("div", { class: "fx" }, ip), helpIcon("L'adresse que tes potes utilisent pour te rejoindre.\nVide : l'app prend ton adresse internet. Il faut que les ports du serveur soient ouverts sur ta box.\nAvec Tailscale ou Radmin : mets l'adresse qu'il te donne.\nSeuls les membres du groupe la voient."),
      h("button", { class: "btn primary", onclick: async e => {
        const v = ip.value.trim(); if (v && !/^[A-Za-z0-9.\-:[\]]{1,100}$/.test(v)) return toast("Cette adresse n'est pas valide.", true);
        e.target.disabled = true; PREFS.srvHost = v; try { await liveShow(DV.g, true); toast("Ton groupe voit ton serveur. Ce sera automatique les prochaines fois."); } catch (er) { toast(er.message, true); e.target.disabled = false; }
      } }, "Le montrer au groupe"))));
}
function liveDraw(root) {
  const el = (root || document).querySelector?.("#dvLive"); if (!el || el.contains(document.activeElement) && document.activeElement.matches("input")) return;
  const L = liveOf(DV.g); if (L === undefined) return el.replaceChildren();
  const shown = L.filter(x => x.mine), hid = (DV.host || []).filter(x => !shown.some(s => liveSame(s, x))), show = (PREFS.liveShow || []).includes(DV.g);
  el.replaceChildren(...L.map(liveCard), ...(show ? [] : hid.map(liveOffer)), ...(L.length || (hid.length && !show) ? [] : [h("div", { class: "lvn" }, h("i", { class: "lvd" }), "Aucun serveur de jeu allumé", helpIcon("Quand un membre lance un serveur Assetto Corsa sur son PC, l'app le voit toute seule et l'affiche ici : la map, les joueurs, et un bouton pour rejoindre.\nTu peux partager des mods même sans serveur."))]));
}

function driveListEl() {
  const L = FR.groups.filter(g => g.status === "member").sort((a, b) => (b.mods_at || 0) - (a.mods_at || 0) || a.name.localeCompare(b.name));
  return [h("div", { class: "lrow" }, h("h5", null, "Serveurs", helpIcon("Chaque groupe a son serveur de mods, comme un drive. Tous les membres y mettent leurs voitures et leurs maps, et les autres les installent d'un clic.\nConseil : crée un groupe, invite tes potes, puis ajoute tes mods.")), feat("groups") && driveLv() > 1 ? h("button", { class: "btn ghost xs", disabled: FR.offline, onclick: () => frNewGroup("drive"), title: "Créer un groupe et son serveur de mods" }, "+ Serveur") : null),
    L.length ? L.map(g => h("div", { class: "fi conv" + (FR.gsel === g.id && FR.view === "drive" ? " on" : ""), onclick: () => frSelectGroup(g.id, "drive") }, h("div", { class: "av sm grp" }, g.name[0].toUpperCase()),
      h("div", { class: "t" }, h("div", { class: "tl" }, h("b", null, g.name)), h("small", null, liveOf(g.id)?.length ? h("span", { class: "lvt" }, h("i", { class: "lvd" }), `Allumé · ${g.live[0].clients}/${g.live[0].max}`) : null, liveOf(g.id)?.length ? " · " : "", g.mods ? modWord(g.mods) + (liveOf(g.id)?.length ? "" : ` · ${ago(g.mods_at)}`) : liveOf(g.id)?.length ? "pas de mod" : "Vide")), driveNew(g) ? h("span", { class: "dvn", title: "Nouveaux mods" }) : null))
      : h("div", { class: "empty", style: "padding:24px 10px" }, driveLv() > 1 ? "Crée un serveur pour partager tes mods avec tes potes." : "Rejoins un groupe pour voir ses mods.")];
}
/* mon exemplaire : "miss" absent, "diff" autre version, "have" le meme */
function driveState(it) {
  const id = it.item.toLowerCase(), L = it.kind === "car" ? S.cars.find(c => c.id.toLowerCase() === id) : (FR.local?.tracks || []).find(t => t.id.toLowerCase() === id); if (!L) return "miss";
  const fp = it.kind === "car" ? (FR.local?.cars || []).find(c => c.id.toLowerCase() === id)?.fp : L.sig; return it.fp && fp && fp !== it.fp ? "diff" : "have";
}
async function driveLoad(g) {
  if (DV.g !== g) Object.assign(DV, { g, items: null, space: null, q: "", kind: "all", miss: false, since: PREFS.driveSeen?.[g] || 0, err: "" });
  if (!driveOk() || DV.busy === g) return; DV.busy = g;
  try {
    const [r, l] = await Promise.all([frCall("POST", "/v1/drive/list", { id: g }), FR.local ? null : api("fr_sync", { upload: false })]); if (l) FR.local = l.local;
    if (DV.g !== g) return; if (!r) { DV.err = "Serveur injoignable. Réessaie plus tard."; return driveDraw(); }
    DV.items = r.items; DV.space = r.space; DV.err = ""; const at = Math.max(0, ...r.items.map(i => i.updated)), G = FR.groups.find(x => x.id === g); if (G) { G.mods = r.items.length; G.mods_at = at; frListRefresh(true); }
    if (S.page === "friends" && FR.gsel === g && FR.view === "drive" && at > (PREFS.driveSeen?.[g] || 0)) { PREFS.driveSeen = { ...(PREFS.driveSeen || {}), [g]: at }; savePrefs(); frListRefresh(true); }
    driveDraw(); drivePics(g);
  } catch (e) { DV.err = e.message; driveDraw(); } finally { DV.busy = 0; }
}
/* images par paquets, dans l'ordre affiche ; gardees tant que l'app est ouverte */
async function drivePics(g) {
  if (DV.pic) return; DV.pic = true;
  try {
    for (;;) {
      const want = driveShown().filter(i => i.pic && DV.pics[i.id] === undefined).slice(0, 24).map(i => i.id); if (!want.length || DV.g !== g) break;
      const r = await frCall("POST", "/v1/drive/pics", { id: g, items: want }); if (!r) break;
      for (const id of want) { const p = r.pics[id]; DV.pics[id] = typeof p === "string" && /^\/9j\/[A-Za-z0-9+/=]+$/.test(p) ? "data:image/jpeg;base64," + p : ""; const im = document.querySelector(`.dvc[data-id="${id}"] .dvi`); if (im && DV.pics[id]) im.replaceChildren(h("img", { src: DV.pics[id], alt: "" })); }
    }
  } catch (e) { } finally { DV.pic = false; }
}
function driveShown() {
  const q = DV.q.trim().toLowerCase(), L = (DV.items || []).filter(i => (DV.kind === "all" || i.kind === DV.kind) && (!DV.miss || driveState(i) !== "have") && (!q || (i.name + " " + i.item + " " + (i.by || "") + " " + (i.info?.brand || "") + " " + (i.info?.place || "")).toLowerCase().includes(q)));
  return L.sort(DV.sort === "name" ? (a, b) => a.name.localeCompare(b.name) : DV.sort === "size" ? (a, b) => b.size - a.size : (a, b) => b.updated - a.updated || b.id - a.id);
}
function dvCard(it) {
  const job = FR.jobs.find(j => j.key === "dget:" + it.id), live = job && jobLive(job), I = it.info || {}, st = job?.phase === "done" ? "have" : driveState(it), fresh = st !== "have" && !it.mine && it.updated > DV.since;
  const sub = [it.kind === "track" ? [I.place, I.length && /^\d+(\.\d+)?$/.test(I.length) ? (I.length / 1000).toFixed(1).replace(".", ",") + " km" : I.length].filter(Boolean).join(" · ") : [I.brand, I.year && I.year !== "0" ? I.year : ""].filter(Boolean).join(" · ")].join("");
  const act = live ? h("div", { class: "dva" }, progressEl(job), h("button", { class: "btn ghost xs", onclick: () => api("fr_cancel", { key: job.key }).then(frJobsTick) }, "Annuler"))
    : h("div", { class: "dva" }, st === "miss" ? h("button", { class: "btn primary", disabled: FR.offline, onclick: () => driveGet([it]) }, job?.phase === "error" ? "Réessayer" : "Installer")
      : st === "diff" ? h("button", { class: "btn", disabled: FR.offline, title: "Ta version est différente de celle du serveur", onclick: () => driveReplace(it) }, "Autre version…")
      : h("span", { class: "dvok" }, "Installée"));
  // va bientot partir : ceux qui le veulent ont le temps de l'installer
  const left = it.del ? it.del - Date.now() / 1000 : 0, bye = it.del && left < 14 * 86400 ? h("small", { class: "dvbye", title: "Il disparaît du serveur. Ceux qui l'ont installé le gardent." }, "Retiré du serveur " + inTime(it.del)) : null;
  return h("div", { class: "dvc", "data-id": it.id }, h("div", { class: "dvi" + (it.kind === "track" ? " tr" : "") }, DV.pics[it.id] ? h("img", { src: DV.pics[it.id], alt: "" }) : h("span", null, it.name[0]?.toUpperCase() || "?")),
    h("div", { class: "dvtags" }, h("span", { class: "tag" }, it.kind === "track" ? "Map" : "Voiture"), fresh ? h("span", { class: "tag new" }, "Nouveau") : null),
    it.can && !FR.offline ? h("button", { class: "dvx", title: "Retirer du serveur", "aria-label": "Retirer " + it.name + " du serveur", onclick: () => driveDrop(it) }, "×") : null,
    h("div", { class: "dvb" }, h("b", { title: it.item }, it.name), sub ? h("small", null, sub) : null, h("small", { title: "Ajouté le " + hhmm(it.created) + (it.updated !== it.created ? "\nMis à jour le " + hhmm(it.updated) : "") }, `${it.mine ? "Toi" : it.by || "Compte supprimé"} · ${it.updated - it.created > 60 ? "mis à jour " : ""}${ago(it.updated)} · ${fmtSize(it.size)}`), bye, act));
}
function driveView(g) {
  if (!driveOk()) return h("div", { class: "empty" }, "Le serveur d'amis doit être mis à jour (1.14.0) pour avoir les serveurs de mods.");
  const q = h("input", { type: "text", placeholder: "Rechercher un mod", value: DV.g === g.id ? DV.q : "", oninput: e => { DV.q = e.target.value; driveDraw(); drivePics(g.id); } });
  const box = h("div", { class: "dv", id: "drive" }, h("div", { id: "dvLive" }), h("div", { class: "dvtop" }, q, h("div", { class: "seg", id: "dvKind" }), h("select", { "aria-label": "Trier", onchange: e => { DV.sort = e.target.value; driveDraw(); } }, [["new", "Plus récents"], ["name", "Nom"], ["size", "Taille"]].map(([v, l]) => h("option", { value: v, selected: DV.sort === v }, l))),
    driveLv() < 2 ? null : h("button", { class: "btn primary", id: "dvAdd", disabled: FR.offline || !feat("drive"), title: feat("drive") ? "" : "L'ajout est désactivé pour le moment", onclick: () => driveAddBox(g) }, "Ajouter des mods")), h("div", { id: "dvMsg" }), h("div", { id: "dvUp" }), h("div", { class: "dvg", id: "dvGrid" }), h("div", { class: "note", id: "dvSpace" }));
  if (driveStale(g)) driveLoad(g.id);
  liveCheck(); driveDraw(box); if (DV.items) drivePics(g.id); return box;
}
function driveDraw(root) {
  const box = root || document.getElementById("drive"); if (!box) return; const tb = document.querySelector('.tab[data-t="drive"]'); if (tb && DV.items && !root) tb.textContent = "Mods" + (DV.items.length ? " " + DV.items.length : ""); const $$ = s => box.querySelector(s), A = DV.items; liveDraw(box);
  if (!A) { $$("#dvGrid").replaceChildren(h("div", { class: "note" }, DV.err || "Chargement…")); return; }
  const n = k => A.filter(i => i.kind === k).length, miss = A.filter(i => driveState(i) === "miss" && FR.jobs.find(j => j.key === "dget:" + i.id)?.phase !== "done"), size = miss.reduce((a, i) => a + i.size, 0), L = driveShown();
  $$("#dvKind").replaceChildren(...[["all", `Tout ${A.length}`], ["car", `Voitures ${n("car")}`], ["track", `Maps ${n("track")}`]].map(([k, l]) => h("button", { class: DV.kind === k ? "on" : "", onclick: () => { DV.kind = k; driveDraw(); drivePics(DV.g); } }, l)));
  const going = FR.jobs.filter(j => j.kind === "dget" && jobLive(j)).length;
  $$("#dvMsg").replaceChildren(miss.length || DV.miss ? h("div", { class: "dvmiss" }, h("span", null, miss.length ? h("b", null, `Il te manque ${modWord(miss.length)}`) : h("b", null, "Tu as tous les mods"), miss.length ? h("small", null, fmtSize(size)) : null),
    h("label", { class: "ck" }, h("input", { type: "checkbox", checked: DV.miss, onchange: e => { DV.miss = e.target.checked; driveDraw(); drivePics(DV.g); } }), "Ne voir que ceux-là"),
    going ? h("button", { class: "btn", onclick: () => driveStop("dget") }, "Tout arrêter") : miss.length ? h("button", { class: "btn primary", id: "dvAll", disabled: FR.offline, onclick: async () => { if (miss.length === 1 || await confirmBox("Tout installer", `Télécharger et installer ${modWord(miss.length)} (${fmtSize(size)}) ? Tu peux continuer à utiliser l'app pendant ce temps.`, "Tout installer")) driveGet(miss); } }, "Tout installer") : null) : "");
  driveUp(box);
  /* serveur allumé : ses mods d'abord, le reste après */
  const LV = liveOf(DV.g) || [], use = new Set(LV.flatMap(x => [...x.cars.map(c => "car:" + c.toLowerCase()), "track:" + x.track.toLowerCase()])), of = i => use.has(i.kind + ":" + i.item.toLowerCase()), P = L.filter(of), Q = L.filter(i => !of(i)), sec = t => h("h5", { class: "dvs" }, t);
  $$("#dvGrid").replaceChildren(...(P.length ? [sec(LV.length > 1 ? "Pour les serveurs allumés" : `Pour « ${LV[0].name} »`), ...P.map(dvCard), ...(Q.length ? [sec("Autres mods"), ...Q.map(dvCard)] : [])] : L.length ? L.map(dvCard) : [h("div", { class: "empty", style: "grid-column:1/-1" }, A.length ? "Aucun mod ne correspond." : driveLv() > 1 ? "Aucun mod pour l'instant. Ajoute les voitures et les maps que tu veux partager, même sans rapport avec un serveur : tes potes les installent d'un clic." : "Aucun mod pour l'instant.")]));
  $$("#dvSpace").textContent = DV.space ? (DV.space.low ? "Disque du serveur presque plein : plus d'ajout possible pour le moment." : `Place utilisée sur le serveur : ${DV.space.used ? fmtSize(DV.space.used) : "0"} sur ${gio(DV.space.quota)}`) : "";
}
/* mes ajouts en cours */
function driveUp(root) {
  const el = (root || document).querySelector?.("#dvUp"); if (!el) return; const up = FR.jobs.filter(j => j.kind === "dput" && j.group === DV.g && jobLive(j)), cur = up.find(j => j.phase !== "wait") || up[0];
  el.replaceChildren(cur ? h("div", { class: "dvup" }, h("div", null, h("b", null, `Ajout de « ${cur.car} »`), up.length > 1 ? h("small", null, `encore ${modWord(up.length - 1)} après`) : null, progressEl(cur)), h("button", { class: "btn ghost", onclick: () => driveStop("dput") }, up.length > 1 ? "Tout arrêter" : "Annuler")) : "");
}
async function driveStop(kind) { for (const j of FR.jobs.filter(j => j.kind === kind && jobLive(j))) await api("fr_cancel", { key: j.key }).catch(() => {}); frJobsTick(); }
async function driveGet(items, replace = false) {
  try { await api("drive_get", { items: items.map(i => ({ id: i.id, kind: i.kind, item: i.item, name: i.name, size: i.size, sha: i.sha })), replace }); await frJobsTick(); driveDraw(); } catch (e) { toast(e.message, true); }
}
async function driveReplace(it) {
  const mod = it.kind === "car" && S.cars.find(c => c.id.toLowerCase() === it.item.toLowerCase())?.status === "modifiee";
  const v = await modal({ title: it.name, body: [h("p", null, `Ta version n'est pas la même que celle du serveur, ajoutée par ${it.mine ? "toi" : it.by || "un ancien membre"} ${ago(it.updated)}.`), h("p", null, mod ? "Tes réglages sont appliqués sur cette voiture : remets-la d'origine avant de prendre celle du serveur." : "Si tu prends celle du serveur, la tienne est gardée de côté.")],
    actions: [{ label: "Annuler", kind: "ghost", value: null }, ...(it.can && feat("drive") ? [{ label: "Mettre la mienne sur le serveur", kind: "", value: "put" }] : []), ...(mod ? [] : [{ label: "Prendre celle du serveur", kind: "primary", value: "get" }])] });
  if (v === "get") driveGet([it], true); else if (v === "put") driveAdd(DV.g, [{ kind: it.kind, id: it.kind === "car" ? S.cars.find(c => c.id.toLowerCase() === it.item.toLowerCase()).id : FR.local.tracks.find(t => t.id.toLowerCase() === it.item.toLowerCase()).id }]);
}
async function driveDrop(it) {
  if (!await confirmBox("Retirer du serveur", `Retirer « ${it.name} » ? Ceux qui l'ont déjà installé${it.kind === "track" || it.kind === "car" ? "e" : ""} la gardent.`, "Retirer")) return;
  try { if (await frCall("POST", "/v1/drive/delete", { id: it.id })) { DV.items = DV.items.filter(x => x.id !== it.id); driveDraw(); toast(`« ${it.name} » retirée du serveur`); frRefresh(); } } catch (e) { toast(e.message, true); }
}
/* petite image du mod, faite sur ce PC */
const drivePic = src => new Promise(res => {
  const im = new Image(); im.onerror = () => res(""); im.onload = () => {
    try { const c = document.createElement("canvas"), W = c.width = 384, H = c.height = 216, k = Math.max(W / im.width, H / im.height), g = c.getContext("2d"); g.fillStyle = "#14171c"; g.fillRect(0, 0, W, H); g.drawImage(im, (W - im.width * k) / 2, (H - im.height * k) / 2, im.width * k, im.height * k); for (const q of [.78, .6, .4]) { const d = c.toDataURL("image/jpeg", q).split(",")[1]; if (d.length <= 58000) return res(d); } res(""); } catch (e) { res(""); }
  }; im.src = src;
});
async function driveAdd(g, items) {
  const out = []; for (const { img, ...i } of items) out.push({ ...i, pic: img === "" ? "" : await drivePic(img || (i.kind === "track" ? trackImg(i.id) : `/img/${TOKEN}/preview/${encodeURIComponent(i.id)}`)) });
  try { const r = await api("drive_add", { group: g, items: out }); if (r.count) toast(r.count > 1 ? `Ajout de ${r.count} mods lancé` : "Ajout lancé"); await frJobsTick(); driveUp(); } catch (e) { toast(e.message, true); }
}
/* ouvre un zip ou un 7z sur ce PC : rend les mods trouvés dedans */
async function modZip(f) {
  const r = await fetch("/api/mod_zip", { method: "POST", headers: { "X-Token": TOKEN, "X-Name": encodeURIComponent(f.name) }, body: f }), j = await r.json().catch(() => ({ error: "Réponse invalide" }));
  if (!r.ok) throw new Error(j.error || "Erreur"); return j;
}
async function driveAddBox(g, first) {
  const sel = new Map(), zips = [], toks = new Set(); let kind = "car", q = "", reading = 0, closed = false;
  const grid = h("div", { class: "dvp" }), seg = h("div", { class: "seg" }), note = h("div", { class: "note" }), all = h("button", { class: "chipb" }), search = h("input", { type: "text", placeholder: "Rechercher…", oninput: () => { q = search.value.trim().toLowerCase(); draw(); } });
  const key = i => i.kind + ":" + i.id, inDrive = i => (DV.items || []).find(x => x.kind === i.kind && x.item.toLowerCase() === i.id.toLowerCase());
  const mine = k => (k === "car" ? S.cars.filter(c => !c.kunos && c.status !== "illisible").map(c => ({ kind: "car", id: c.id, name: c.name, img: carImg(c) })) : (FR.local?.tracks || []).filter(t => !t.kunos).map(t => ({ kind: "track", id: t.id, name: t.name, img: trackImg(t.id) }))).map(i => { const d = inDrive(i); return { ...i, d, st: d ? driveState(d) : "" }; });
  /* un mod sorti d'un zip passe avant celui du jeu qui a le même dossier */
  const fromZip = k => zips.filter(i => i.kind === k).map(i => { const d = inDrive(i); return { ...i, d, st: d ? d.fp && i.sig === d.fp ? "have" : "diff" : "" }; });
  const list = k => { const Z = fromZip(k), has = new Set(Z.map(i => i.id.toLowerCase())); return [...Z, ...mine(k).filter(i => !has.has(i.id.toLowerCase()))]; };
  const zmsg = h("div", { class: "dvz", hidden: true }), file = h("input", { type: "file", multiple: true, accept: ".zip,.7z,.rar", style: "display:none", onchange: () => { const f = [...file.files]; file.value = ""; take(f); } });
  const imp = h("button", { class: "chipb", title: "Tu peux aussi déposer le zip dans la fenêtre", onclick: () => file.click() }, "Importer un zip…");
  const say = (t, bad) => { zmsg.hidden = !t; zmsg.textContent = t; zmsg.classList.toggle("bad", !!bad); };
  const take = async files => {
    const bad = []; let last = null;
    for (const f of files) {
      reading++; say(`Ouverture de « ${f.name} » (${fmtSize(f.size)})…`); draw();
      try {
        const r = await modZip(f); if (closed) { api("mod_zip_close", { zips: r.mods.map(m => m.zip) }).catch(() => {}); return; }
        for (const m of r.mods) {
          toks.add(m.zip);
          const old = zips.findIndex(z => key(z) === key(m)); if (old >= 0) zips.splice(old, 1); zips.unshift(m); sel.delete(key(m));
          const i = fromZip(m.kind).find(x => key(x) === key(m)); if (can(i)) { sel.set(key(i), i); last ||= m.kind; } else bad.push(`« ${m.name} » : ${i.st === "have" ? "déjà sur le serveur" : "déjà ajouté par " + (i.d.by || "un autre membre")}`);
        }
        bad.push(...r.no.map(x => `« ${x.name} » : ${x.why}`));
      } catch (e) { bad.push(`${f.name} : ${e.message}`); } finally { reading--; }
    }
    if (closed) return; if (last) { kind = last; q = search.value = ""; } say(bad.join("\n"), true); draw(); grid.scrollTop = 0;
  };
  const can = i => !i.d || i.st === "diff" && i.d.can;
  const draw = () => {
    const A = list(kind), L = A.filter(i => can(i) && (!q || (i.name + " " + i.id).toLowerCase().includes(q))).sort((a, b) => !!b.zip - !!a.zip || a.name.localeCompare(b.name)), hid = A.length - A.filter(can).length;
    seg.replaceChildren(...[["car", "Voitures"], ["track", "Maps"]].map(([k, l]) => { const n = [...sel.keys()].filter(x => x.startsWith(k + ":")).length; return h("button", { class: kind === k ? "on" : "", onclick: () => { kind = k; draw(); } }, l + (n ? ` · ${n}` : "")); }));
    const every = L.length && L.every(i => sel.has(key(i))); all.textContent = every ? "Tout décocher" : "Tout cocher"; all.disabled = !L.length; all.onclick = () => { for (const i of L) every ? sel.delete(key(i)) : sel.set(key(i), i); draw(); };
    grid.replaceChildren(...(L.length ? L.map(i => h("button", { class: "dvq" + (sel.has(key(i)) ? " on" : ""), "aria-pressed": sel.has(key(i)) ? "true" : "false", title: i.id, onclick: () => { sel.has(key(i)) ? sel.delete(key(i)) : sel.set(key(i), i); draw(); } }, h("div", { class: "dvi" + (i.kind === "track" ? " tr" : "") }, h("img", { src: i.img, loading: "lazy", alt: "", onerror: e => e.target.replaceWith(h("span", null, i.name[0]?.toUpperCase() || "?")) })), h("span", null, i.name), i.zip || i.d ? h("small", { class: i.d ? "" : "z" }, [i.zip ? `Zip · ${fmtSize(i.size)}` : "", i.d ? "Mettre à jour" : ""].filter(Boolean).join(" · ")) : null)) : [h("div", { class: "note" }, FR.local || kind === "car" ? "Rien à ajouter ici." : "Chargement…")]));
    note.textContent = [hid ? `${modWord(hid, kind)} déjà sur le serveur.` : "", kind === "car" ? "Les voitures du jeu et les mods protégés ne sont pas dans la liste." : "Les maps du jeu ne sont pas dans la liste."].filter(Boolean).join(" ");
    const b = grid.closest(".ov")?.querySelector(".ma .btn.primary"); if (b) { b.disabled = !sel.size || reading > 0; b.textContent = sel.size ? `Ajouter ${modWord(sel.size)}` : "Ajouter"; }
  };
  if (!FR.local) api("fr_sync", { upload: false }).then(l => { FR.local = l.local; draw(); }).catch(() => {});
  const p = modal({ title: `Ajouter à « ${g.name} »`, wide: true, body: [h("div", { class: "dvtop" }, seg, h("div", { class: "fx", style: "flex:1" }, search), all, imp, file), zmsg, grid, h("p", { class: "note" }, note, " Tes réglages ne partent pas : c'est la voiture d'origine qui est envoyée.")], actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Ajouter", kind: "primary", value: "go" }] });
  grid.take = take; draw(); search.focus(); if (first?.length) take(first);
  const go = await p === "go" && sel.size; closed = true;
  if (go) await driveAdd(g.id, [...sel.values()].map(i => ({ kind: i.kind, id: i.id, ...(i.zip ? { zip: i.zip, img: i.img } : {}) })));
  if (toks.size) api("mod_zip_close", { zips: [...toks] }).catch(() => {});
}
/* fin d'un ajout ou d'une installation : un seul message pour tout un lot */
async function driveDone(fin) {
  const D = fin.filter(j => j.kind === "dput" || j.kind === "dget"); if (D.length) for (const j of D) { const m = DV.lot ||= { dput: [], dget: [] }; if (j.phase === "done") m[j.kind].push(j); }
  driveUp(); if (!D.length) return document.getElementById("drive") && FR.jobs.some(j => j.kind === "dget" && jobLive(j) && !document.querySelector(`.prog[data-key="${j.key}"]`)) ? driveDraw() : null;
  for (const k of ["dput", "dget"]) {
    const l = DV.lot?.[k] || []; if (!l.length || FR.jobs.some(j => j.kind === k && jobLive(j))) continue; DV.lot[k] = [];
    toast(k === "dget" ? (l.length > 1 ? `${l.length} mods installés` : `« ${l[0].car} » installée`) : l.length > 1 ? `${l.length} mods ajoutés au serveur` : l[0].same ? `« ${l[0].car} » est déjà sur le serveur` : `« ${l[0].car} » ajoutée au serveur`);
    if (k === "dget") try { if (l.some(j => j.mod === "car")) applyInit(await api("rescan")); FR.local = (await api("fr_sync", { upload: true })).local; } catch (e) { }
  }
  if (S.page === "friends" && FR.view === "drive" && FR.gsel) { if (D.some(j => j.kind === "dput")) await driveLoad(FR.gsel); driveDraw(); }
}

/* ---------- admin : qui a acces, et la place sur le disque ---------- */
const DLV = [[0, "Aucun"], [1, "Installer"], [2, "Installer et ajouter"]];
const driveAccess = (u, get, after) => { const el = h("div", { class: "seg" }), d = () => el.replaceChildren(...DLV.map(([v, l]) => h("button", { class: get() === v ? "on" : "", "aria-pressed": get() === v ? "true" : "false", onclick: async () => { if (get() === v) return; try { if (await frCall("POST", "/v1/admin/drive/access", { name: u.name, level: v })) { after(v); d(); toast(v ? `${u.name} a accès aux serveurs` : `${u.name} n'a plus accès aux serveurs`); } } catch (e) { toast(/route inconnue/i.test(e.message) ? OLD_SRV : e.message, true); } } }, l))); d(); return el; };
async function driveAdminLoad() {
  const A = FR.admin; try { const r = await frCall("POST", "/v1/admin/drive"); if (r) { A.drive = r; A.driveOld = false; } } catch (e) { if (/route inconnue/i.test(e.message)) A.driveOld = true; else toast(e.message, true); }
  const b = $(".adm-body"); if (b && FR.view === "admin" && ["drive", "mods"].includes(A.tab)) { const t = b.scrollTop, n = frAdminBody(); b.replaceWith(n); n.scrollTop = t; }
}
function driveGauge(D) {
  const sp = D.space, pct = sp.total ? Math.round(100 * (sp.total - sp.free) / sp.total) : 0, room = Math.max(0, Math.min(sp.quota - sp.used, sp.free - Math.max(sp.min_free, sp.total / 10)));
  return fsec("Place sur le disque", null, h("div", null, h("div", { class: "pb big" }, h("i", { style: `width:${pct}%;background:${pct > 85 ? "var(--danger)" : "var(--accent)"}` })), h("div", { class: "note", style: "margin-top:8px" }, `Disque : ${gio(sp.free)} libres sur ${gio(sp.total)}`), h("div", { class: "note" }, `Mods : ${sp.used ? fmtSize(sp.used) : "0"} sur ${gio(sp.quota)} · encore ${room >= 2 ** 30 ? gio(room - 2 ** 29) : fmtSize(room)} possibles`), h("div", { class: "note" }, `Le serveur garde toujours au moins ${Math.ceil(Math.max(sp.min_free, sp.total / 10) / 2 ** 30)} Go de libre.`)));
}
function driveAdminEl(num, tog, se) {
  const A = FR.admin, D = A.drive; if (A.driveOld || !("drive_gb" in se)) return h("div", { class: "note" }, OLD_SRV); if (!D) { driveAdminLoad(); return h("div", { class: "note" }, "Chargement…"); }
  const q = h("input", { type: "text", placeholder: "Rechercher un joueur", value: A.dq || "", oninput: () => { A.dq = q.value; rows(); } }), list = h("div");
  const rows = () => { const t = (A.dq || "").trim().toLowerCase(), L = D.users.filter(u => !t || u.name.toLowerCase().includes(t)); list.replaceChildren(...(L.length ? L.map(u => h("div", { class: "srow", "data-u": u.name }, avatar(u.name, Date.now() / 1000 - u.last_seen < 120, true), h("div", { class: "l" }, u.name, h("small", null, u.mods ? `${modWord(u.mods)} · ${fmtSize(u.size)}` : "Aucun mod ajouté")), u.admin ? h("span", { class: "tag mod" }, "admin : accès complet") : driveAccess(u, () => u.level, v => { u.level = v; }))) : [h("div", { class: "note" }, "Aucun joueur trouvé.")])); }; rows();
  return [
    driveGauge(D),
    fsec("Qui a accès", "Personne au départ, sauf toi. Sans accès, un joueur ne voit pas les serveurs.", h("div", null, h("div", { class: "fx", style: "margin-bottom:8px" }, q), list)),
    fsec("Limites", null, h("div", null, tog("drive_on", "Ajout de mods", "Coupé : on peut encore installer ceux qui sont là"), num("drive_gb", "Place max pour tous les mods", "Go", 1, 4000), num("min_free_gb", "Espace toujours laissé libre sur le disque", "Go", 1, 500), num("drive_user_gb", "Place max par joueur", "Go", 1, 4000)))];
}

/* ---------- admin : gestionnaire de mods ---------- */
const dayAt = n => Math.round(Date.now() / 1000 + n * 86400);
function driveManager(num, tog, se) {
  const A = FR.admin, D = A.drive; if (A.driveOld || !("drive_idle_days" in se)) return h("div", { class: "note" }, OLD_SRV); if (!D) { driveAdminLoad(); return h("div", { class: "note" }, "Chargement…"); }
  const M = A.mg ||= { q: "", grp: "", by: "", st: "", sort: "size", sel: new Set() }; for (const id of M.sel) if (!D.mods.some(m => m.id === id)) M.sel.delete(id);
  const list = h("div", { class: "mgl", onscroll: () => { M.top = list.scrollTop; } }), bar = h("div", { class: "mgbar" }), now = Date.now() / 1000;
  const uniq = k => [...new Set(D.mods.map(m => m[k] || ""))].sort((a, b) => a.localeCompare(b));
  const pick = (k, all, opts) => h("select", { "aria-label": all, onchange: e => { M[k] = e.target.value; draw(); } }, h("option", { value: "" }, all), opts.map(([v, l]) => h("option", { value: v, selected: M[k] === v }, l)));
  const shown = () => { const q = M.q.trim().toLowerCase(); return D.mods.filter(m => (!q || (m.name + " " + m.item).toLowerCase().includes(q)) && (!M.grp || m.group === M.grp) && (!M.by || (m.by || "?") === M.by) && (!M.st || (M.st === "plan" ? m.del : M.st === "keep" ? m.keep : M.st === "never" ? !m.dl : m.kind === M.st)))
    .sort({ size: (a, b) => b.size - a.size, used: (a, b) => a.used - b.used, new: (a, b) => b.updated - a.updated, name: (a, b) => a.name.localeCompare(b.name) }[M.sort]); };
  const act = async (what, ids, extra, ok) => { try { const r = await frCall("POST", "/v1/admin/drive/act", { do: what, ids, ...extra }); if (!r) return; toast(ok(r.count)); if (what === "delete") M.sel.clear(); await driveAdminLoad(); } catch (e) { toast(e.message, true); } };
  const s = n => n > 1 ? "s" : "";
  const drop = async ids => { const L = D.mods.filter(m => ids.includes(m.id)); if (await confirmBox("Supprimer du serveur", `Supprimer ${L.length > 1 ? modWord(L.length) : `« ${L[0].name} »`} (${fmtSize(L.reduce((a, m) => a + m.size, 0))}) ? Ceux qui les ont installés les gardent.`, "Supprimer")) act("delete", ids, {}, n => `${modWord(n)} supprimé${s(n)}`); };
  const plan = async ids => {
    const pad = n => String(n).padStart(2, "0"), d = new Date(Date.now() + 7 * 864e5), inp = h("input", { type: "datetime-local", value: `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}` });
    const v = await modal({ title: ids.length > 1 ? `Programmer la suppression de ${modWord(ids.length)}` : "Programmer la suppression", body: [h("p", null, "Les membres du groupe voient la date sur le mod."), h("div", { class: "btnrow" }, [[1, "Demain"], [3, "3 jours"], [7, "1 semaine"], [30, "1 mois"]].map(([n, l]) => h("button", { class: "chipb", onclick: () => { const t = new Date(Date.now() + n * 864e5); inp.value = `${t.getFullYear()}-${pad(t.getMonth() + 1)}-${pad(t.getDate())}T${pad(t.getHours())}:${pad(t.getMinutes())}`; } }, l))), h("div", { class: "fx", style: "margin-top:12px" }, inp)],
      actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Programmer", kind: "primary", value: "go" }] });
    if (v !== "go") return; const at = Math.round(new Date(inp.value).getTime() / 1000); if (!(at > Date.now() / 1000)) return toast("Choisis une date à venir.", true);
    act("plan", ids, { at }, n => `${modWord(n)} programmé${s(n)} pour le ${hhmm(at)}`);
  };
  const draw = () => {
    const L = shown(), S_ = D.mods.filter(m => M.sel.has(m.id)), ids = S_.map(m => m.id), every = L.length > 0 && L.every(m => M.sel.has(m.id));
    const all = h("input", { type: "checkbox", checked: every, disabled: !L.length, "aria-label": "Tout sélectionner", onchange: () => { for (const m of L) every ? M.sel.delete(m.id) : M.sel.add(m.id); draw(); } });
    bar.className = "mgbar" + (ids.length ? " on" : ""); bar.replaceChildren(h("label", { class: "ck" }, all, ids.length ? h("b", null, `${modWord(ids.length)} · ${fmtSize(S_.reduce((a, m) => a + m.size, 0))}`) : `${modWord(L.length)} · ${fmtSize(L.reduce((a, m) => a + m.size, 0))}`),
      ...(ids.length ? [h("button", { class: "btn danger", onclick: () => drop(ids) }, "Supprimer"), h("button", { class: "btn", onclick: () => plan(ids) }, "Programmer…"), S_.some(m => m.plan) ? h("button", { class: "btn", onclick: () => act("unplan", S_.filter(m => m.plan).map(m => m.id), {}, () => "Suppression annulée") }, "Annuler la date") : "",
        S_.every(m => m.keep) ? h("button", { class: "btn", onclick: () => act("unkeep", ids, {}, () => "Protection enlevée") }, "Ne plus protéger") : h("button", { class: "btn", title: "Jamais supprimé automatiquement", onclick: () => act("keep", ids, {}, n => `${modWord(n)} protégé${s(n)}`) }, "Protéger"), h("button", { class: "btn ghost", onclick: () => { M.sel.clear(); draw(); } }, "Désélectionner")] : []));
    list.replaceChildren(...(L.length ? L.slice(0, 400).map(m => h("label", { class: "mgr" + (M.sel.has(m.id) ? " on" : ""), "data-m": m.id }, h("input", { type: "checkbox", checked: M.sel.has(m.id), "aria-label": m.name, onchange: () => { M.sel.has(m.id) ? M.sel.delete(m.id) : M.sel.add(m.id); draw(); } }),
      h("div", { class: "l" }, h("b", null, m.name), h("small", null, `${m.kind === "track" ? "Map" : "Voiture"} · ${m.group} · ${m.by || "compte supprimé"} · ajouté ${ago(m.updated)}`)),
      h("div", { class: "mgs" }, m.keep ? h("span", { class: "tag" }, "Protégé") : m.del ? h("span", { class: "tag warn", title: hhmm(m.del) + (m.plan === m.del ? " · date choisie" : " · plus utilisé") }, "Supprimé " + inTime(m.del)) : null, h("small", { title: m.dl ? "Dernier téléchargement " + ago(m.used) : "" }, m.dl ? `${m.dl} téléchargement${s(m.dl)}` : "Jamais téléchargé")),
      h("span", { class: "mgz" }, fmtSize(m.size)))) : [h("div", { class: "note", style: "padding:14px" }, D.mods.length ? "Aucun mod ne correspond." : "Aucun mod sur le serveur pour l'instant.")]));
  };
  draw(); const top = M.top || 0; if (top) requestAnimationFrame(() => { list.scrollTop = top; });
  const days = h("select", { "aria-label": "Suppression des mods plus utilisés", onchange: async e => { const n = +e.target.value, k = n ? D.mods.filter(m => !m.keep && m.used + n * 86400 < now).length : 0; if (n && k && !await confirmBox("Suppression automatique", `${modWord(k)} ${k > 1 ? "sont déjà concernés" : "est déjà concerné"} : ${k > 1 ? "ils partiront" : "il partira"} dans 24 h. Protège ceux que tu veux garder.`, "Activer")) { e.target.value = se.drive_idle_days; return; } set({ drive_idle_days: n }); } },
    [...new Set([0, 14, 30, 60, 90, 180, se.drive_idle_days])].sort((a, b) => a - b).map(n => h("option", { value: n, selected: se.drive_idle_days === n }, n ? `Après ${n} jours` : "Jamais")));
  const set = async b => { try { const r = await frCall("POST", "/v1/admin/settings", b); if (r) { FR.admin.stats.settings = r.settings; toast("Enregistré"); driveAdminLoad(); } } catch (e) { toast(e.message, true); } };
  return [driveGauge(D),
    fsec("Mods", null, h("div", { class: "mg" }, h("div", { class: "dvtop" }, h("input", { type: "text", placeholder: "Rechercher un mod", value: M.q, oninput: e => { M.q = e.target.value; draw(); } }), pick("st", "Tous", [["car", "Voitures"], ["track", "Maps"], ["never", "Jamais téléchargés"], ["plan", "Bientôt supprimés"], ["keep", "Protégés"]]), pick("grp", "Tous les serveurs", uniq("group").map(g => [g, g])), pick("by", "Tous les joueurs", uniq("by").map(g => [g || "?", g || "Compte supprimé"])),
      h("select", { "aria-label": "Trier", onchange: e => { M.sort = e.target.value; draw(); } }, [["size", "Plus lourds"], ["used", "Moins utilisés"], ["new", "Plus récents"], ["name", "Nom"]].map(([v, l]) => h("option", { value: v, selected: M.sort === v }, l)))), bar, list)),
    fsec("Suppression automatique", "Un mod protégé n'est jamais concerné.", h("div", null, h("div", { class: "srow" }, h("div", { class: "l" }, "Mods que plus personne ne télécharge", h("small", null, "Compte à partir du dernier téléchargement, ou de l'ajout. La date s'affiche sur le mod avant.")), days),
      tog("drive_auto", "Faire de la place quand c'est plein", "Quand un ajout ne rentre pas, les mods les moins utilisés partent. Jamais ceux de moins de 3 jours."))),
    fsec("Supprimés récemment", null, D.log?.length ? h("div", null, D.log.map(x => h("div", { class: "srow" }, h("div", { class: "l" }, x.name, h("small", null, `${x.group} · ${fmtSize(x.size)} · ${ago(x.at)}`)), h("span", { class: "note" }, cap(x.why))))) : h("div", { class: "note" }, "Rien pour l'instant."))];
}

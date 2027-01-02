/* ---------- mods partagés : le drive de chaque groupe ---------- */
const DV = FR.dv = { g: 0, items: null, space: null, q: "", kind: "all", sort: "new", miss: false, pics: {}, since: 0, err: "" };
/* acces donne par l'admin : 0 aucun, 1 installer, 2 ajouter aussi. Absent = serveur trop ancien */
const driveLv = () => FR.me?.drive || 0, driveOk = () => FR.me?.drive !== undefined, driveSee = () => driveLv() > 0 || !!FR.me?.admin;
const driveNew = g => g.status === "member" && g.mods && (g.mods_at || 0) > (PREFS.driveSeen?.[g.id] || 0);
const jobLive = j => !["done", "error", "cancelled"].includes(j.phase);
const trackImg = id => `/img/${TOKEN}/track/${encodeURIComponent(id)}`;
const gio = n => Math.round(n / 2 ** 30) + " Go", driveStale = g => DV.g !== g.id || !DV.items || DV.items.length !== g.mods || Math.max(0, ...DV.items.map(i => i.updated)) !== g.mods_at;
const inTime = t => { const s = t - Date.now() / 1000; return s < 3600 ? "dans moins d'une heure" : s < 86400 ? `dans ${Math.round(s / 3600)} h` : `dans ${Math.round(s / 86400)} jour${Math.round(s / 86400) > 1 ? "s" : ""}`; };
const modWord = (n, k) => `${n} ${k === "track" ? "map" : k === "car" ? "voiture" : k === "sound" ? "son" : k === "preset" ? "preset" : "mod"}${n > 1 ? "s" : ""}`;

/* ---------- serveurs de jeu : ceux des groupes (allumés) et ceux de ce PC (allumés ou non) ---------- */
const SV = FR.sv = { cfg: null, items: {}, key: "", busy: {}, geo: false };
const plural = (n, a, b) => n > 1 ? b : a, low = s => String(s || "").toLowerCase();
const liveOf = id => { const g = FR.offline ? null : FR.groups.find(x => x.id === id); return g?.live; }; // undefined : serveur d'amis trop ancien
const liveSame = (a, b) => a.name === b.name && a.track === b.track && a.max === b.max;
/* serveur joignable seulement par un VPN de jeu que je n'ai pas allumé : son nom, sinon "" */
const vpnOff = host => { const n = /^26\.\d/.test(host) ? "Radmin VPN" : /^25\.\d/.test(host) ? "Hamachi" : ""; return n && DV.nets && !DV.nets.some(v => v.name === n) ? n : ""; };
const liveJoin = x => api("cm_join", { host: x.join.host, port: x.join.port }).catch(e => toast(e.message, true));
async function liveCheck(tell, gone) {
  try { const r = await api("live_mine", { tell: !!tell, gone }), was = JSON.stringify(DV.host); DV.host = r.servers; const nw = JSON.stringify(r.nets) !== JSON.stringify(DV.nets); DV.nets = r.nets || []; if (nw || JSON.stringify(DV.host) !== was) { frListRefresh(); srvDraw(); } } catch (e) { }
}
async function srvCfg() { try { SV.cfg = (await api("ac_servers")).servers || []; } catch (e) { SV.cfg = []; } frListRefresh(); srvDraw(); }
/* tous les serveurs, une seule ligne par serveur même s'il est montré à plusieurs groupes */
function srvAll() {
  const out = [], host = [...(DV.host || [])];
  for (const c of SV.cfg || []) {
    // plusieurs configs partagent souvent le même port : la map et les voitures disent laquelle tourne
    const n = host.findIndex(x => x.port === c.http_port && x.track === c.track && x.layout === c.layout && x.cars.length === new Set(c.cars.map(low)).size && x.cars.every(k => c.cars.some(z => low(z) === low(k)))), run = n >= 0 ? host.splice(n, 1)[0] : null;
    out.push({ ...c, ...(run || {}), cars: [...new Set(c.cars)], name: run?.name || c.name, key: "m:" + c.folder + ":" + c.name, mine: true, on: !!run, groups: [] });
  }
  for (const x of host) out.push({ ...x, name: x.name || "Mon serveur", key: "h:" + x.port + ":" + x.name, mine: true, on: true, groups: [] });
  for (const g of FR.offline ? [] : FR.groups) for (const x of (g.status === "member" && g.live) || []) {
    const k = x.mine ? out.find(o => o.mine && o.on && liveSame(o, x)) : out.find(o => !o.mine && o.by === x.by && liveSame(o, x));
    if (k) k.groups.push(g.id); else if (!x.mine) out.push({ ...x, key: "l:" + x.by + ":" + x.name + ":" + x.track, on: true, groups: [g.id] });
  }
  /* partagés mais éteints : visibles aussi, pour préparer ses mods à l'avance */
  for (const g of FR.offline ? [] : FR.groups) for (const x of (g.status === "member" && g.srv_off) || []) {
    if (x.mine) continue; const k = out.find(o => !o.mine && o.by === x.by && o.name === x.name && o.track === x.track);
    if (k) { if (!k.groups.includes(g.id)) k.groups.push(g.id); } else out.push({ ...x, key: "l:" + x.by + ":" + x.name + ":" + x.track, on: false, clients: 0, max: 0, groups: [g.id] });
  }
  return out.sort((a, b) => b.on - a.on || !!a.mine - !!b.mine || a.name.localeCompare(b.name));
}
/* pour les serveurs de mes potes : je leur dis combien de mods il me manque (le nombre seulement) */
const srvId = x => {
  let n = 5381; for (const c of [...new Set((x.cars || []).slice(0, 100).map(low))].sort().join(",")) n = (n * 33 ^ c.codePointAt(0)) >>> 0;
  return [low(x.name || "").replace(/[^a-z0-9]/g, "").slice(0, 40), low(x.track || ""), low(x.layout || ""), n.toString(36)].join("|").slice(0, 200);
};
/* Vérification continue. Chez l'hôte : les empreintes de son serveur partent au groupe quand elles changent.
   Chez les autres : l'app compare toute seule ses fichiers, et dit à l'hôte ce qui bloque. */
const chkOf = (x, g) => g.chk?.find(c => c.by === x.by && c.srv === srvId(x));
async function srvWatch() {
  if (SV.watch || FR.offline || !S.found || !FR.st?.logged || !driveSee() || !FR.groups.some(g => g.chk)) return; SV.watch = true;
  try {
    let mine = false; const me = FR.st.name, show = (PREFS.liveShow || []).filter(id => FR.groups.some(g => g.id === id && g.chk && g.status === "member")), sent = SV.sent ||= {};
    if (show.length) {
      if (!SV.cfg) SV.cfg = (await api("ac_servers")).servers || [];
      for (const [i, c] of SV.cfg.slice(0, 16).entries()) {
        const x = srvAll().find(a => a.key === "m:" + c.folder + ":" + c.name); if (!x) continue; const r = await api("chk", { server: i, folder: c.folder, quick: true }).catch(() => null); if (!r?.code) continue;
        for (const id of show) { const k = me + ":" + id + ":" + srvId(x); if (sent[k] === r.code && FR.groups.find(g => g.id === id)?.chk.some(z => z.by === me && z.srv === srvId(x))) continue; if (await frCall("POST", "/v1/drive/chk_set", { id, srv: srvId(x), code: r.code }).catch(() => null)) { sent[k] = r.code; mine = true; } }
      }
    }
    if (mine) await frRefresh(); const M = SV.me ||= {}, codes = SV.codes ||= {}; let ch = false;
    for (const x of srvAll().filter(x => !x.mine)) {
      const g = FR.groups.find(g => x.groups.includes(g.id) && chkOf(x, g)), w = g && chkOf(x, g), k = x.by + ":" + srvId(x); if (!w) { if (M[k]) { delete M[k]; ch = true; } continue; }
      if (codes[k]?.h !== w.h) { const r = await frCall("POST", "/v1/drive/chk", { id: g.id, by: x.by, srv: srvId(x) }).catch(() => null); if (!r) continue; codes[k] = r; }
      const r = await api("chk", { text: codes[k].code }).catch(() => null); if (!r?.rows) continue;
      const bad = r.rows.filter(y => y.state === "diff" || y.state === "missing"), v = { h: codes[k].h, bad }; if (JSON.stringify(M[k]) !== JSON.stringify(v)) { M[k] = v; ch = true; }
    }
    srvReport(); if (ch || mine) srvDraw();
  } catch (e) { } finally { SV.watch = false; }
}
setInterval(srvWatch, 12000);
let watchT = 0; const srvWatchSoon = () => { clearTimeout(watchT); watchT = setTimeout(srvWatch, 400); };
function srvReport() {
  if (FR.offline || !driveSee() || !FR.groups.some(g => g.ready)) return; const me = FR.st?.name, done = FR.rdy ||= {};
  for (const x of srvAll().filter(x => !x.mine)) {
    srvGroups(x).forEach(srvItems); if (!FR.local) { if (!FR.localing) { FR.localing = true; api("fr_sync", { upload: false }).then(l => { FR.local = l.local; }).catch(() => {}).finally(() => { FR.localing = false; if (FR.local) srvReport(); }); } return; }
    if (srvGroups(x).some(g => driveOk() && !SV.items[g] && FR.groups.find(z => z.id === g)?.mods)) continue; // la liste des mods arrive
    const N = srvNeeds(x), miss = N.filter(n => n.st === "miss").length, diff = N.filter(n => n.st === "diff").length, M = SV.me?.[x.by + ":" + srvId(x)];
    if (x.groups.some(id => chkOf(x, FR.groups.find(g => g.id === id) || {})) && !M) { srvWatchSoon(); continue; } // les fichiers se comparent
    const probs = (M?.bad || []).filter(y => y.why !== "folder").slice(0, 12).map(y => ({ car: y.id, kind: y.kind, why: y.why, t: !!y.tuned })), body = { by: x.by, srv: srvId(x), miss, diff, h: M?.h || "", probs }, v = JSON.stringify(body);
    for (const g of x.groups) { const k = me + ":" + g + ":" + x.by + ":" + srvId(x); if (done[k] === v) continue; done[k] = v; frCall("POST", "/v1/drive/ready", { id: g, ...body }).catch(() => { delete done[k]; }); }
  }
}
const chkName = p => p.kind === "system" ? "Assetto Corsa" : p.kind === "track" ? trackLabel(p.car || p.id, "") : S.cars.find(c => low(c.id) === low(p.car || p.id))?.name || p.car || p.id;
const tunedHere = id => S.cars.find(c => low(c.id) === low(id))?.status === "modifiee";
/* un pote d'un groupe n'est pas toujours dans mes amis : dans ce cas, le preset part dans le groupe */
const tuneTo = (x, who) => FR.friends.some(f => f.name === who && f.state === "friend") ? { to: who } : { group: FR.groups.find(g => (x.mine ? (PREFS.liveShow || []).includes(g.id) : x.groups.includes(g.id)) && g.members.some(m => m.name === who && m.status === "member")) || FR.groups[0] };
/* chez celui qui héberge : qui peut entrer, et sinon pourquoi */
function whyHost(p, who) {
  if (p.kind === "track") return "la map n'est pas la même version que sur ton serveur.";
  if (p.kind === "system") return "un fichier du jeu a été changé. Steam › Vérifier l'intégrité des fichiers.";
  if (p.why === "open" || p.why === "packed" || p.why === "file") return "il lui manque le data.acd. Son app peut le refaire en un clic, ou envoie-lui ta version.";
  if (p.why === "tuned_me" || p.t && !tunedHere(p.car)) return "il a un preset, pas ton serveur. Il t'envoie son preset, ou il remet la voiture d'origine.";
  if (p.why === "tune") return tunedHere(p.car) ? (p.t ? "vous n'avez pas le même preset." : "tu as un preset, pas lui.") : "ton serveur a un preset sur cette voiture, pas lui.";
  return p.kind === "car" ? "pas le même fichier que ton serveur. Envoie-lui ta version." : "pas la même version que toi. Mets la tienne dans les mods du groupe pour qu'il l'installe.";
}
function srvWho(x) {
  const id = srvId(x), show = new Set(PREFS.liveShow || []), G = FR.groups.filter(g => show.has(g.id) && g.ready && g.status === "member"); if (FR.offline || !G.length) return null; const seen = new Set(), me = FR.st?.name;
  const L = G.flatMap(g => g.members.filter(m => m.status === "member" && m.name !== me && !seen.has(m.name) && seen.add(m.name)).map(m => ({ m, r: g.ready.find(r => r.who === m.name && r.srv === id), h: g.chk?.find(c => c.by === me && c.srv === id)?.h }))); if (!L.length) return null;
  const st = ({ m, r, h: now }) => !r ? ["", "Pas encore vérifié"] : now && r.h && r.h !== now ? ["", m.online ? "Vérification…" : "À revérifier quand il ouvrira l'app"] : r.miss ? ["lvw", `Il lui manque ${modWord(r.miss)}`] : r.probs?.length ? ["bad", `Refusé avec ${r.probs.length > 1 ? r.probs.length + " fichiers" : chkName(r.probs[0])}`] : r.h ? ["ok", "✓ Mêmes fichiers que ton serveur"] : r.diff ? ["lvw", `${modWord(r.diff)} dans une autre version`] : ["ok", "✓ A tout installé"];
  const S1 = L.map(l => [l, st(l)]), ok = S1.filter(s => s[1][0] === "ok").length;
  return h("div", { class: "lv", id: "srvWho" }, h("div", { class: "svt" }, h("h3", null, "Qui peut entrer", helpIcon("L'app de chaque pote compare ses fichiers à ceux de ton serveur, toute seule et en continu, tant qu'elle est ouverte.\nTu vois ici ce qui bloque et comment le régler. Après un changement sur ton serveur, relance-le.")), h("small", null, `${ok} sur ${L.length}`)),
    S1.map(([{ m, r }, [c, t]]) => h("div", { class: "svw" }, h("div", { class: "svr" }, h("i", { class: "lvd" + (m.online ? "" : " off"), title: m.online ? "App ouverte" : "App fermée" }), h("b", null, m.name), h("small", { class: c, title: r ? "Vérifié " + ago(r.at) : "" }, t)),
      t.startsWith("Vérif") || t.startsWith("À rev") ? null : (r?.probs || []).map(p => h("div", { class: "svp" }, h("span", null, h("b", null, chkName(p)), " : ", whyHost(p, m.name)), p.kind === "car" && (tunedHere(p.car) || p.why !== "tuned_me" && !p.t) ? h("button", { class: "btn xs", title: "Il reçoit un preset à appliquer : sa voiture aura le même fichier que la tienne", onclick: sendBtnDo(() => frSendTune(tuneTo(x, m.name), p.car, true), "Envoyé") }, tunedHere(p.car) ? "Lui envoyer mon preset" : "Lui envoyer ma version") : null)))));
}
/* chez celui qui rejoint : ce qui le ferait refuser, et le bouton pour le régler */
function srvMe(x) {
  const g = FR.groups.find(g => x.groups.includes(g.id) && chkOf(x, g)); if (!g) return null; const M = SV.me?.[x.by + ":" + srvId(x)]; if (!M) { srvWatchSoon(); return null; }
  const bad = M.bad.filter(y => y.why !== "folder"); if (!bad.length) return h("p", { class: "svok", id: "srvMe" }, `✓ Tes fichiers sont les mêmes que sur le serveur de ${x.by}`);
  const it = y => { const k = FR.groups.flatMap(g => SV.items[g.id]?.L || []).find(i => low(i.item) === low(y.id)); return k && driveState(k) !== "have" ? k : null; };
  const why = y => {
    if (y.kind === "system") return "un fichier du jeu a été changé. Steam › Propriétés › Fichiers installés › Vérifier l'intégrité.";
    if (y.why === "tuned_me") return `tu as un preset, pas le serveur de ${x.by}. Remets-la d'origine, ou envoie-lui ton preset.`;
    if (y.why === "tune") return y.tuned ? `tu n'as pas le même preset que ${x.by}.` : `${x.by} a un preset sur cette voiture. Demande-lui de te l'envoyer, puis applique-le.`;
    if (y.tuned) return `tu as un preset, et ton fichier n'est pas celui de ${x.by}. Remets-la d'origine d'abord.`;
    return (y.why === "open" || y.why === "packed" || y.why === "file" ? `il te manque le data.acd que ${x.by} a sur son serveur.` : `ce n'est pas la même version que ${x.by}.`) + (y.why === "open" || y.why === "packed" ? " L'app peut le refaire à partir de ton dossier data." : it(y) ? "" : ` ${y.kind === "car" ? "Demande-lui de t'envoyer la sienne depuis la page de son serveur, ou envoie-lui la tienne." : "Demande-lui de la mettre dans les mods du groupe."}`);
  };
  const noAcd = y => y.kind === "car" && ["open", "packed"].includes(y.why);
  const pack = y => async e => {
    e.target.disabled = true;
    try {
      const r = await api("pack_data", { id: S.cars.find(c => low(c.id) === low(y.id)).id }); applyRow(r.row); frResync(); await srvWatch(); srvDraw(true);
      const left = SV.me?.[x.by + ":" + srvId(x)]?.bad.some(b => low(b.id) === low(y.id) && b.kind === "car");
      toast(left ? `data.acd refait, mais ta version n'est pas celle de ${x.by}. Il faut la sienne.` : "C'est réglé : ton data.acd est le même que sur le serveur.", left);
    } catch (er) { toast(er.message, true); e.target.disabled = false; }
  };
  const orig = y => async e => { e.target.disabled = true; try { const r = await api("reset", { id: S.cars.find(c => low(c.id) === low(y.id)).id }); applyRow(r.row); frResync(); toast("Voiture remise d'origine. Ton preset est gardé."); await srvWatch(); srvDraw(true); } catch (er) { toast(er.message, true); e.target.disabled = false; } };
  return h("div", { class: "lv", id: "srvMe" }, h("div", { class: "svt" }, h("h3", null, "Le serveur te refuserait", helpIcon("L'app compare tes fichiers à ceux du serveur, toute seule. Dès que c'est réglé, ce cadre disparaît."))),
    bad.slice(0, 12).map(y => h("div", { class: "svp" }, h("span", null, h("b", null, chkName(y)), " : ", why(y)),
      y.kind === "car" && y.tuned ? [h("button", { class: "btn xs", onclick: orig(y) }, "Remettre d'origine"), h("button", { class: "btn xs", onclick: sendBtnDo(() => frSendTune(tuneTo(x, x.by), y.id), "Envoyé") }, "Envoyer mon preset")] : noAcd(y) ? h("button", { class: "btn xs", title: "Comme « Pack data » dans Content Manager, à partir de ton dossier data", onclick: pack(y) }, "Refaire le data.acd") : y.kind !== "system" && it(y) ? h("button", { class: "btn xs", disabled: FR.offline, onclick: () => driveReplace(it(y)) }, "Installer sa version") : y.kind === "car" && y.why !== "tune" ? h("button", { class: "btn xs", onclick: sendBtnDo(() => frSendTune(tuneTo(x, x.by), y.id, true), "Envoyée") }, "Envoyer ma version") : null)));
}
/* mes fichiers et ceux que mon serveur compare : un vieux fichier resté là, et tout le monde est refusé */
async function srvCheck(x, force) {
  const i = (SV.cfg || []).findIndex(c => x.key === "m:" + c.folder + ":" + c.name), o = SV.chk ||= {}; if (i < 0 || !force && o[x.key] && Date.now() - o[x.key].at < 60000) return; o[x.key] = { ...(o[x.key] || {}), at: Date.now() };
  try { const r = await api("chk", { server: i, folder: SV.cfg[i].folder }), bad = r.on_server ? (r.rows || []).filter(y => (y.state === "diff" || y.state === "missing" && (y.kind === "track" && y.why === "file" || y.why === "open")) && !["tuned_me", "tune"].includes(y.why)) : []; const ch = JSON.stringify(o[x.key].bad || []) !== JSON.stringify(bad); o[x.key] = { at: Date.now(), bad, i, folder: SV.cfg[i].folder }; if (ch) srvDraw(true); } catch (e) { }
}
const srvChkBtn = x => h("button", { class: "btn", title: "Trouver le fichier qui bloque la connexion", onclick: () => checksumBox(!x ? {} : x.mine ? { server: Math.max(0, (SV.cfg || []).findIndex(c => x.key === "m:" + c.folder + ":" + c.name)) } : { tab: "join", key: x.key }) }, "Checksum failed ?");
function srvStale(x) {
  const c = SV.chk?.[x.key]; if (!c?.bad?.length) return null; const L = [...new Set(c.bad.map(y => y.name || y.id || "Assetto Corsa"))];
  return h("div", { class: "lv", id: "srvStale" }, h("div", { class: "svt" }, h("h3", null, "Ton serveur a gardé d'anciens fichiers"), h("small", { class: "lvw" }, "Tout le monde serait refusé avec « Checksum failed »."), h("button", { class: "btn primary", onclick: async e => {
    e.target.disabled = true; try { const r = await api("chk_push", { server: c.i, folder: c.folder, safe: true }); toast(`${r.done.length} fichier${r.done.length > 1 ? "s" : ""} mis à jour. ${x.on ? "Relance ton serveur maintenant." : "Tu peux lancer ton serveur."}`); } catch (er) { toast(er.message, true); } srvCheck(x, true); srvWatchSoon(); } }, "Corriger")),
    h("small", { class: "note" }, "À remettre à jour : " + L.join(", ") + ". Les anciens fichiers sont gardés dans le dossier de l'app."));
}
/* plus de voitures que de places de départ : celles en trop tombent n'importe où sur la map */
function srvPits(x) {
  const n = x.late?.length; if (!n || !x.pits) return null; const names = [...new Set(x.late)].map(id => carOf(id)?.name || id);
  return h("div", { class: "lv", id: "srvPits" }, h("div", { class: "svt" }, h("h3", null, "Trop de voitures pour cette map"), h("small", { class: "lvw" }, `${x.pits} places de départ, ${x.pits + n} voitures`)),
    h("small", { class: "note" }, `${names.join(", ")} ${plural(names.length, "peut", "peuvent")} apparaître au mauvais endroit. Dans Content Manager, enlève ${n} ${plural(n, "voiture", "voitures")} de la liste du serveur, puis relance-le.`));
}
/* mods partagés d'un groupe, gardés tant qu'il n'a pas changé */
async function srvItems(id) {
  const g = FR.groups.find(x => x.id === id); if (!g || !driveOk() || SV.busy[id]) return; const v = `${g.mods}:${g.mods_at}`; if (SV.items[id]?.v === v) return; SV.busy[id] = true;
  try { const r = await frCall("POST", "/v1/drive/list", { id }); if (r) { SV.items[id] = { v, L: r.items }; srvDraw(); frListRefresh(); srvReport(); } } catch (e) { } finally { SV.busy[id] = false; }
}
const trackOf = id => (FR.local?.tracks || []).find(t => low(t.id) === low(id)), carOf = id => S.cars.find(c => low(c.id) === low(id));
const srvGroups = x => [...new Set([...x.groups, ...(FR.offline ? [] : FR.groups.filter(g => g.status === "member" && g.mods).map(g => g.id))])];
/* ce que demande un serveur, et où j'en suis pour chaque mod */
function srvNeeds(x) {
  /* les mods de ses groupes d'abord, puis ceux de tous les miens */
  const G = srvGroups(x).flatMap(g => SV.items[g]?.L || []);
  return [...(x.track ? [{ kind: "track", id: x.track }] : []), ...x.cars.map(id => ({ kind: "car", id }))].map(n => {
    const it = G.find(i => i.kind === n.kind && low(i.item) === low(n.id)), own = n.kind === "car" ? carOf(n.id) : trackOf(n.id), wait = n.kind === "track" && !FR.local;
    return { ...n, it, own, name: it?.name || own?.name || n.id, st: wait ? "wait" : own ? (it ? driveState(it) : "have") : "miss" };
  });
}
const srvMap = x => x.track ? (trackOf(x.track)?.name || x.groups.flatMap(g => SV.items[g]?.L || []).find(i => i.kind === "track" && low(i.item) === low(x.track))?.name || x.track) + (x.layout ? " · " + x.layout : "") : "";
/* « Mods » dans la barre de gauche : droit aux mods du dernier groupe ouvert, sinon celui qui a du nouveau, sinon le plus rempli */
const modGroups = () => driveSee() && driveOk() && FR.st?.logged ? FR.groups.filter(g => g.status === "member") : [];
const onMods = () => S.page === "friends" && FR.view === "drive" && !!FR.gsel;
function modsBtn() {
  const b = $("#modsBtn"); if (!b) return; const L = modGroups(); b.hidden = !L.length; b.classList.toggle("on", onMods()); b.querySelector(".dvn").hidden = !L.some(driveNew);
  if (onMods()) FR.modG = FR.gsel;
}
async function goMods() {
  if (onMods()) return; if (S.page !== "friends") { const v = FR.view, s = FR.sel, G = FR.gsel; await goFriends(); if (S.page !== "friends") { FR.view = v; FR.sel = s; FR.gsel = G; return; } }
  const L = modGroups(); if (!L.length) return;
  const g = L.find(x => x.id === FR.modG) || L.find(driveNew) || [...L].sort((a, b) => (b.mods || 0) - (a.mods || 0))[0];
  FR.ltab = "msgs"; frSelectGroup(g.id, "drive");
}
function goSrv(key) { FR.ltab = "drive"; FR.sel = null; FR.gsel = null; FR.view = "srv"; if (key) SV.key = key; renderMain(); srvCfg(); liveCheck(); }
async function liveShow(g, on) {
  const s = new Set(PREFS.liveShow || []); on ? s.add(g) : s.delete(g); PREFS.liveShow = [...s];
  await api("prefs", PREFS); await liveCheck(true, on ? undefined : g); await frRefresh(); frListRefresh(true); srvDraw(true);
}
function srvView() {
  if (!FR.local) api("fr_sync", { upload: false }).then(l => { FR.local = l.local; srvDraw(); }).catch(() => {});
  if (SV.cfg === null) { SV.cfg = undefined; srvCfg(); } return h("div", { class: "frr", id: "srv" }, srvBody());
}
function srvDraw(force) {
  document.querySelector(".chkb")?.friends?.();
  const el = document.getElementById("srv"); if (!el) return; if (!force && el.contains(document.activeElement) && document.activeElement.matches("input[type=text]")) return;
  const t = el.querySelector(".bd")?.scrollTop || 0; el.replaceChildren(...srvBody()); const b = el.querySelector(".bd"); if (b) b.scrollTop = t;
}
function srvBody() {
  const A = srvAll(), x = A.find(s => s.key === SV.key) || A[0];
  if (!x) return [h("div", { class: "bd" }, h("div", { class: "empty", style: "margin-top:10vh" }, h("h3", { style: "margin:0 0 8px;color:var(--text)" }, SV.cfg ? "Aucun serveur de jeu" : "Recherche…"),
    SV.cfg ? [h("p", null, "Tes serveurs Assetto Corsa apparaissent ici, et ceux que tes potes partagent dans un groupe : la map, les joueurs, les mods qu'il faut, et un bouton pour rejoindre."), h("p", { class: "note" }, "Pour échanger des voitures et des maps, va dans un groupe, onglet « Mods »."), srvChkBtn()] : null))];
  if (x.mine && SV.cfg) srvCheck(x); srvGroups(x).forEach(srvItems); const N = srvNeeds(x), miss = N.filter(n => n.st === "miss"), get = miss.filter(n => n.it), diff = N.filter(n => n.st === "diff"), none = miss.length - get.length, busy = FR.jobs.some(j => j.kind === "dget" && jobLive(j));
  const w = N.filter(n => n.it && !n.own && n.it.pic && DV.pics[n.it.id] === undefined).map(n => n.it); if (w.length) srvPics(x, w);
  const join = x.mine ? (x.on ? { host: "127.0.0.1", port: x.port } : null) : x.join, img = trackOf(x.track) ? trackImg(x.track) : "";
  const state = miss.length || diff.length ? [miss.length ? `Il te manque ${modWord(miss.length)}` + (none ? none === miss.length ? `. ${x.mine ? `Personne ne ${plural(none, "l'a partagé", "les a partagés")} dans tes groupes` : `Demande à ${x.by} de ${plural(none, "le", "les")} partager dans le groupe`}` : `, dont ${none} à demander à ${x.mine ? "tes potes" : x.by}` : "") : "", diff.length ? `${modWord(diff.length)} dans une autre version` : ""].filter(Boolean).join(" · ") : N.some(n => n.st === "wait") ? "Vérification…" : x.mine ? "Tu as tous les mods de ce serveur" : "Tu as tout ce qu'il faut";
  return [h("div", { class: "hd" }, h("div", { class: "svi" }, img ? h("img", { src: img, alt: "", onerror: e => e.target.remove() }) : null), h("div", { style: "flex:1;min-width:0" }, h("h2", null, x.name), h("div", { class: "note" }, h("span", { class: "svs" + (x.on ? " on" : "") }, h("i", { class: "lvd" }), x.on ? "Allumé" : "Éteint"), " · ", [srvMap(x), x.on ? `${x.clients}/${x.max} joueurs` : "", x.pass ? "mot de passe" : "", x.mine ? "sur ton PC" : "chez " + x.by].filter(Boolean).join(" · "))),
      join ? h("button", { class: "btn primary", title: "Ouvre Content Manager sur ce serveur", onclick: () => liveJoin({ join }) }, "Rejoindre") : null, srvChkBtn(x)),
    h("div", { class: "bd" }, h("div", { class: "sv" }, h("div", { id: "srvUp" }, txLines(FR.jobs)), x.mine ? [srvStale(x), srvPits(x), srvWho(x), srvShare(x, N)] : srvMe(x), !x.mine && !x.on ? h("p", { class: "note", style: "margin:0;font-size:13px" }, `Éteint pour l'instant. ${get.length ? "Installe déjà les mods : l" : "L"}e bouton « Rejoindre » apparaîtra quand ${x.by} l'allumera.`) : null, !x.mine && x.join && vpnOff(x.join.host) ? h("p", { class: "lvw", style: "margin:0;font-size:13px" }, `Ce serveur passe par ${vpnOff(x.join.host)}. Allume-le et rejoins le même réseau que ${x.by} pour pouvoir jouer.`) : null,
      h("div", { class: "svt" }, h("h3", null, "Ce qu'il faut pour jouer"), h("small", { class: miss.length || diff.length ? "lvw" : "" }, state), get.length ? h("button", { class: "btn primary", id: "svGet", disabled: busy || FR.offline, onclick: () => driveGet(get.map(n => n.it)) }, busy ? "Installation…" : `Installer ${plural(get.length, "le mod", `les ${get.length} mods`)} · ${fmtSize(get.reduce((a, n) => a + n.it.size, 0))}`) : null),
      h("div", { class: "svg" }, N.map(n => {
        const job = n.it && FR.jobs.find(j => j.key === "dget:" + n.it.id && jobLive(j)), src = n.own ? (n.kind === "track" ? trackImg(n.own.id) : carImg(n.own)) : n.it ? DV.pics[n.it.id] : "";
        return h("div", { class: "svm", title: n.id }, h("div", { class: "dvi" + (n.kind === "track" ? " tr" : "") }, src ? h("img", { src, loading: "lazy", alt: "", onerror: e => e.target.replaceWith(h("span", null, n.name[0]?.toUpperCase() || "?")) }) : h("span", null, n.name[0]?.toUpperCase() || "?")),
          h("b", null, n.name), job ? progressEl(job, true) : n.st === "have" ? h("small", { class: "ok" }, "✓ " + (n.kind === "track" ? "Map installée" : "Installée")) : n.st === "wait" ? h("small", null, "…") : n.st === "diff" ? h("button", { class: "btn xs", onclick: () => driveReplace(n.it) }, n.it.mine ? "Installer cette version" : "Mettre à jour") : n.it ? h("button", { class: "btn xs", disabled: FR.offline, onclick: () => driveGet([n.it]) }, "Installer") : h("small", { class: "lvw" }, "Pas installée"));
      }))))];
}
async function srvPics(x, items) {
  if (SV.pic) return; SV.pic = true;
  try { for (const g of srvGroups(x)) { const want = items.filter(i => SV.items[g]?.L.some(k => k.id === i.id)).slice(0, 30).map(i => i.id); if (!want.length) continue; const r = await frCall("POST", "/v1/drive/pics", { id: g, items: want }); if (r) for (const id of want) { const p = r.pics[id]; DV.pics[id] = typeof p === "string" && /^\/9j\/[A-Za-z0-9+/=]+$/.test(p) ? "data:image/jpeg;base64," + p : ""; } } srvDraw(); } catch (e) { } finally { SV.pic = false; }
}
/* mon serveur : quels groupes le voient, et ce qui n'y est pas encore partagé */
function srvShare(x, N) {
  const G = FR.groups.filter(g => g.status === "member"), show = new Set(PREFS.liveShow || []); if (FR.offline || !driveSee() || !G.length) return null;
  if (G.some(g => g.live === undefined)) return h("p", { class: "note" }, "Mets à jour le serveur d'amis pour montrer ton serveur à tes potes.");
  const nets = DV.nets || [], cur = PREFS.srvHost || "", known = !cur || nets.some(n => n.ip === cur), auto = nets.find(n => n.auto), setHost = async v => { PREFS.srvHost = v; await api("prefs", PREFS).catch(() => {}); await liveCheck(true); toast("Adresse enregistrée"); srvDraw(true); };
  const ip = h("select", { "aria-label": "Adresse pour te rejoindre", onchange: async e => {
    if (e.target.value !== "?") return setHost(e.target.value); const inp = h("input", { type: "text", maxlength: 100, value: known ? "" : cur, placeholder: "ex. 26.10.20.30 ou maison.ddns.net", "data-auto": 1 });
    if (await modal({ title: "Adresse de ton serveur", body: h("div", { class: "fx" }, inp), actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Enregistrer", kind: "primary", value: "go" }] }) !== "go") return srvDraw(true);
    const v = inp.value.trim(); if (!/^[A-Za-z0-9.\-:[\]]{1,100}$/.test(v)) { toast("Cette adresse n'est pas valide.", true); return srvDraw(true); } setHost(v); } },
    [["", "Automatique : " + (auto ? auto.name : "adresse internet")], ...nets.map(n => [n.ip, `${n.name} · ${n.ip}`]), ...(known ? [] : [[cur, cur]]), ["?", "Autre adresse…"]].map(([v, l]) => h("option", { value: v, selected: v === cur }, l)));
  return h("div", { class: "lv" }, h("div", { class: "svt" }, h("h3", null, "Qui voit tes serveurs", helpIcon("Choisis les groupes. Leurs membres voient tes serveurs et les mods qu'il faut, même quand ils sont éteints.\nQuand tu en lances un, il passe en « Allumé » chez eux, avec le bouton « Rejoindre ». L'app doit rester ouverte pendant que tu héberges."))),
    G.map(g => {
      const on = show.has(g.id), L = SV.items[g.id]?.L; if (on) srvItems(g.id);
      const add = on && L && driveLv() > 1 ? N.filter(n => n.own && !n.own.kunos && n.own.status !== "illisible" && !L.some(i => i.kind === n.kind && low(i.item) === low(n.id))) : [], going = FR.jobs.some(j => j.kind === "dput" && jobLive(j));
      return h("label", { class: "svr" }, h("input", { type: "checkbox", checked: on, onchange: async e => { e.target.disabled = true; try { await liveShow(g.id, e.target.checked); toast(e.target.checked ? `« ${g.name} » voit tes serveurs quand ils sont allumés` : `« ${g.name} » ne les voit plus`); } catch (er) { toast(er.message, true); } srvDraw(true); } }), h("b", null, g.name),
        !on || !L ? null : going ? h("small", null, "Envoi en cours…") : add.length ? h("button", { class: "btn xs ghost", title: "Pour ceux du groupe à qui il en manque", disabled: !feat("drive"), onclick: e => { e.preventDefault(); srvPut(g, add); } }, "Partager les mods…") : h("small", null, "Ses mods sont partagés"));
    }),
    G.some(g => show.has(g.id)) ? h("div", { class: "svr" }, h("span", null, "Adresse pour te rejoindre"), ip, helpIcon("L'adresse que tes potes utilisent. Seuls les groupes cochés la voient.\nAvec Radmin VPN ou Hamachi : l'app la trouve toute seule, il suffit d'être dans le même réseau que tes potes.\nPar internet : les ports du serveur doivent être ouverts sur ta box.")) : h("small", { class: "note" }, "Personne pour l'instant. En cochant un groupe, ses membres voient ton adresse pour pouvoir te rejoindre."));
}
/* dans les mods d'un groupe : juste une ligne si un serveur y est allumé */
function liveDraw(root) {
  const el = (root || document).querySelector?.("#dvLive"); if (!el) return; const L = liveOf(DV.g) || [];
  el.replaceChildren(...L.map(x => h("button", { class: "lvn", onclick: () => { const k = srvAll().find(s => s.groups.includes(DV.g) && liveSame(s, x)); goSrv(k?.key); } }, h("i", { class: "lvd" }), h("b", null, x.name), `est allumé · ${x.clients}/${x.max} joueurs`, h("span", null, "Voir le serveur"))));
}

function driveListEl() {
  const A = srvAll(), cur = A.find(s => s.key === SV.key) || A[0], on = A.filter(x => x.on), offG = A.filter(x => !x.on && !x.mine), offM = A.filter(x => !x.on && x.mine);
  const miss = x => { if (x.mine) return ""; const n = srvNeeds(x).filter(k => k.st === "miss" && k.it).length; return n ? ` · ${modWord(n)} à installer` : ""; };
  const row = x => h("div", { class: "fi conv" + (FR.view === "srv" && cur === x ? " on" : ""), onclick: () => { SV.key = x.key; FR.view === "srv" ? (frListRefresh(true), srvDraw(true)) : goSrv(x.key); } }, h("i", { class: "lvd" + (x.on ? "" : " off") }),
    h("div", { class: "t" }, h("div", { class: "tl" }, h("b", null, x.name)), h("small", null, (x.on ? `${x.clients}/${x.max} joueurs · ${x.mine ? "sur ton PC" : "chez " + x.by}` : [x.mine ? "" : "chez " + x.by, miss(x) ? "" : srvMap(x) || "Éteint"].filter(Boolean).join(" · ")) + miss(x))));
  return [h("div", { class: "lrow" }, h("h5", null, "Allumés", helpIcon("Les serveurs Assetto Corsa de tes groupes, et les tiens. L'app voit toute seule quand ils s'allument ou se coupent.\nLes voitures et les maps à partager sont dans chaque groupe, onglet « Mods »."))),
    on.length ? on.map(row) : h("div", { class: "note", style: "padding:2px 12px 8px" }, "Aucun serveur allumé."), offG.length ? [h("h5", null, "Éteints, chez tes potes"), offG.map(row)] : null, offM.length ? [h("h5", null, "Éteints, sur ton PC"), offM.map(row)] : null];
}
/* mon exemplaire : "miss" absent, "diff" autre version, "have" le meme */
/* même version ? un code d'avant la 2.11.13 n'a pas la partie après le point */
const sameV = (a, b) => { const [x, p] = (a || "").split("."), [y, q] = (b || "").split("."); return x === y && (!p || !q || p === q); };
/* « Mes sons », sur ce PC : un son du groupe y est rangé, puis se met sur la voiture qu'on veut */
async function sndLoad() { try { const r = await api("sound_lib"); DV.snd = r.lib; DV.sndOn = r.on || {}; } catch (e) { DV.snd = []; } }
const KIND = { car: "Voiture", track: "Map", sound: "Son", preset: "Preset" }, masc = k => k === "sound" || k === "preset";
/* presets partagés seuls dans les mods d'un groupe */
const prOk = () => !!FR.me?.features?.drive_presets, prMine = it => S.presets.find(p => p.skey === it.item), prFor = it => (DV.items || []).filter(x => x.kind === "preset" && (x.tips?.length ? x.tips.some(t => low(t.id) === low(it.item)) : low(x.info?.place || "") === low(it.item)));
const prCars = () => S.cars.filter(c => !["arepare", "illisible"].includes(c.status));
const sndOk = () => FR.groups.some(g => g.chk);
/* voitures de ce PC qui ont ce son en ce moment */
const sndOn = it => S.cars.filter(c => c.extra?.includes("son") && DV.sndOn?.[c.id] === it.item);
const sndCars = () => S.cars.filter(c => c.status !== "arepare");
/* livrée sans son : muette tant qu'on ne lui en met pas un */
const isMute = c => !!c?.nosnd && !c.extra?.includes("son");
/* enlever le seul son d'une voiture : on prévient. Vrai : l'enlever quand même */
async function sndLast(c) {
  const v = await modal({ title: "Cette voiture n'a pas de son d'origine", body: h("p", null, `« ${c.name} » est livrée sans son. Si tu enlèves celui-ci, on n'entendra plus rien.`), actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Enlever quand même", value: "go" }, { label: "Mettre un autre son…", kind: "primary", value: "pick" }] });
  if (v === "pick") sndPick(c); return v === "go";
}
async function sndAgain(it) {
  if (await confirmBox("Réinstaller la voiture", `Reprendre « ${it.name} » depuis le groupe${partOk() ? "" : ` (${fmtSize(it.size)})`} ? Utile si quelqu'un l'a remise en ligne avec son son. La tienne est gardée de côté.`, "Réinstaller")) driveGet([it], true);
}
/* choisir un son pour une voiture : les miens, puis ceux du groupe (téléchargés au besoin) */
async function sndPick(c) {
  await sndLoad(); const mine = new Set((DV.snd || []).map(s => s.key)), now = DV.sndOn?.[c.id];
  const R = [...(DV.snd || []).filter(s => s.key !== now).map(s => ({ key: s.key, name: s.name, from: s.from })), ...(FR.offline ? [] : DV.items || []).filter(i => i.kind === "sound" && !mine.has(i.item)).map(i => ({ it: i, key: i.item, name: i.name, from: i.info?.place, tip: i.tips?.some(t => low(t.id) === low(c.id)) }))].map(r => ({ ...r, tip: r.tip || (DV.items || []).some(i => i.item === r.key && i.tips?.some(t => low(t.id) === low(c.id))) })).map(r => ({ ...r, f: soundFit(r.name, r.from, c) }));
  if (!R.length) return toast("Aucun son disponible. Dépose un zip de son dans l'onglet « Son et effets » de la voiture.", true);
  R.sort((a, b) => !!b.tip - !!a.tip || b.f.lv - a.f.lv || b.f.n - a.f.n || a.name.localeCompare(b.name));
  const r = await pickList(`Quel son pour « ${c.name} » ?`, R.map(r => ({ v: r, l: r.name, s: r.it ? `Dans le groupe · ${fmtSize(r.it.size)}` : "Dans tes sons", g: r.tip || r.f.lv > 1 ? "Conseillés pour cette voiture" : "Les autres" })), R.length > 8); if (!r) return;
  if (r.it) { DV.then = { id: r.it.id, car: c.id }; return driveGet([r.it]); } sndSet(c, r.key, r.name);
}
async function sndSet(c, key, name) {
  try { const r = await api("sound_set", { id: c.id, do: "install", key }); setExtra(c.id, r.extra); toast(`« ${name} » est sur ${c.name}. Relance la session pour l'entendre.`); await sndLoad(); driveDraw(); if (S.cur?.id === c.id && S.tab === "fx") renderMain(); } catch (e) { toast(cap1(e.message), true); }
}
async function sndRestore(c) {
  if (c.nosnd && !await sndLast(c)) return;
  try { const r = await api("sound_set", { id: c.id, do: "restore" }); setExtra(c.id, r.extra); toast(c.nosnd ? `Son enlevé de ${c.name}` : `Son d'origine remis sur ${c.name}. Relance la session pour l'entendre.`); await sndLoad(); driveDraw(); if (S.cur?.id === c.id && S.tab === "fx") renderMain(); } catch (e) { toast(cap1(e.message), true); }
}
async function sndOff(it) {
  const L = sndOn(it); if (!L.length) return; const c = L.length > 1 ? await pickList("Enlever ce son de quelle voiture ?", L.map(c => ({ v: c, l: c.name, k: c.id, car: c.id })), L.length > 8) : L[0]; if (c) sndRestore(c);
}
async function sndPut(it) {
  const from = it.info?.place || (DV.snd || []).find(s => s.key === it.item && s.from !== "groupe")?.from, has = new Set(sndOn(it).map(c => c.id)), rows = soundCars(it.name, from, sndCars(), it.tips, it.tip_by);
  for (const r of rows) if (has.has(r.v.id)) r.s = "A déjà ce son";
  const miss = tipMiss(it);
  const c = await pickList(`Mettre « ${it.name} » sur quelle voiture ?`, [...miss, ...rows], true); if (!c) return; if (c.get) return driveGet([c.get]);
  sndSet(c, it.item, it.name);
}
/* conseillée, pas installée, mais dans les mods du groupe : on propose de l'installer */
const tipMiss = it => (it.tips || []).filter(t => !carOf(t.id)).map(t => (DV.items || []).find(x => x.kind === "car" && low(x.item) === low(t.id))).filter(Boolean).map(x => ({ v: { get: x }, l: x.name, k: x.item, s: "Pas installée. Clique pour l'installer depuis le groupe.", g: it.tip_by ? `Conseillées par ${it.tip_by}` : "Conseillées par l'auteur" }));
/* preset du groupe : on choisit la voiture, il se télécharge au besoin, puis l'app montre ce qui va changer */
async function prPut(it) {
  const c = await pickList(`Mettre « ${it.name} » sur quelle voiture ?`, [...tipMiss(it), ...soundCars(it.info?.car || it.info?.place || "", it.info?.place, prCars(), it.tips, it.tip_by, "Conseillées pour ce preset")], true); if (!c) return; if (c.get) return driveGet([c.get]);
  const p = prMine(it); if (p) return prUse(p, c); if (FR.offline) return toast("Serveur injoignable. Réessaie plus tard.", true); DV.then = { id: it.id, car: c.id }; driveGet([it]);
}
async function prUse(p, c) { S.tab = "presets"; if (S.cur?.id !== c.id) await openCar(c.id); else renderMain(); if (S.cur?.id === c.id) loadPreset(p, "normal"); }
/* ajouter un preset à une voiture déjà dans le groupe, sans renvoyer la voiture */
async function prAdd(it) {
  await prSync(); const has = new Set((DV.items || []).filter(x => x.kind === "preset").map(x => x.item)), L = S.presets.filter(p => p.skey && !has.has(p.skey)), mine = p => low(p.source || "") === low(it.item), row = p => ({ v: p, l: p.name, k: (p.source_name || "") + " " + (p.source || ""), s: mine(p) ? [p.auto ? "automatique" : "", p.description, p.created].filter(Boolean).join(" · ") : p.source_name || p.source, g: mine(p) ? "Pour cette voiture" : "Faits sur une autre voiture" });
  const M = L.filter(mine), O = L.filter(p => !mine(p)).sort((a, b) => a.name.localeCompare(b.name)); if (!L.length) return toast(S.presets.length ? "Tes presets sont déjà tous dans le groupe." : "Tu n'as pas encore de preset. Règle la voiture, puis enregistre-le dans l'onglet « Presets ».", true);
  const p = await pickList(`Ajouter quel preset à « ${it.name} » ?`, [...M, ...O].map(row), true); if (p) driveAdd(DV.g, [{ kind: "preset", id: p.skey, preset: p.name, tips: [{ id: it.item, name: it.name }], img: prImg(p, it.item) }]);
}
const prImg = (p, id) => { const c = carOf(id || p.source || "") || carOf(p.source || ""); return c ? carImg(c) : ""; };
/* la liste des presets, relue : un preset changé depuis n'a plus la même empreinte */
async function prSync() { try { S.presets = (await api("presets_auto")).presets; } catch (e) { } }
/* les voitures que je conseille pour un son : des pastilles à ajouter ou retirer */
function tipsEdit(name, from, L, pre) {
  const el = h("div", { class: "tips" }), draw = () => el.replaceChildren(...L.map(t => h("button", { class: "chipb x", title: "Retirer", onclick: () => { L.splice(L.indexOf(t), 1); draw(); } }, t.name)),
    L.length < 8 ? h("button", { class: "chipb", onclick: async () => { const on = new Set(L.map(t => low(t.id))), c = await pickList(`« ${name} » va avec quelle voiture ?`, soundCars(pre ? pre.car || "" : name, from, (pre ? prCars : sndCars)().filter(c => !on.has(low(c.id))), null, null, pre && "Conseillées pour ce preset"), true); if (c) { L.push({ id: c.id, name: c.name }); draw(); } } }, L.length ? "+ Une autre" : "+ Choisir une voiture") : "");
  draw(); return el;
}
const TIPS_HELP = "Dis à tes potes avec quelles voitures ce son va bien. Elles seront en premier quand ils le mettent, avec ton pseudo.";
const PRE_HELP = "La voiture prévue pour ce preset : elle sera en premier quand tes potes le mettent.\nTu peux en mettre plusieurs, ou aucune : chacun choisit alors sa voiture. Sur une autre voiture que celle d'origine, l'app adapte les réglages et montre ce qui change avant de charger.";
async function driveTips(it) {
  const pre = it.kind === "preset";
  const L = (it.tips || []).map(t => ({ ...t })); if (await modal({ title: pre ? `Voiture prévue pour « ${it.name} »` : `Voitures conseillées pour « ${it.name} »`, body: [h("p", null, pre ? PRE_HELP : TIPS_HELP), tipsEdit(it.name, it.info?.place, L, pre && { car: it.info?.car })], actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Enregistrer", kind: "primary", value: "go" }] }) !== "go") return;
  try { if (await frCall("POST", "/v1/drive/tips", { id: it.id, cars: L })) { toast(pre ? "Enregistré" : L.length ? "Conseil enregistré" : "Conseil retiré"); driveLoad(DV.g); } } catch (e) { toast(e.message, true); }
}
window.addEventListener("focus", () => { if (document.getElementById("drive") && DV.items) localAgain(); });
/* les deux versions diffèrent : laquelle a changé depuis la dernière fois qu'elles étaient pareilles ? */
const modKey = it => it.kind + ":" + low(it.item), myMod = it => it.kind === "car" ? (FR.local?.cars || []).find(c => low(c.id) === low(it.item)) : trackOf(it.item), mySig = it => myMod(it)?.sig;
function newerMine(it) {
  if (driveState(it) !== "diff") return false; const ms = myMod(it)?.set; if (it.set?.length && ms?.length && ms.every(x => it.set.includes(x))) return false; // il me manque juste un fichier
  const s = PREFS.modSync?.[modKey(it)], me = mySig(it); if (!s) return (myMod(it)?.mt || 0) > it.updated + 60; // jamais vues pareilles : la date des fichiers
  const i = s.indexOf(":"); return s.slice(0, i) === it.sha.slice(0, 12) && s.slice(i + 1) !== me;
}
function modSync() {
  const m = { ...(PREFS.modSync || {}) }; let ch = false;
  for (const it of DV.items || []) if ((it.kind === "car" || it.kind === "track") && driveState(it) === "have") { const me = mySig(it), v = it.sha.slice(0, 12) + ":" + me; if (me && it.fp && sameV(me, it.fp) && m[modKey(it)] !== v) { m[modKey(it)] = v; ch = true; } }
  if (ch) { PREFS.modSync = m; savePrefs(); }
}
/* un mod mis à jour ailleurs (Content Manager…) pendant que l'app est ouverte : on relit ce PC, une fois par minute au plus */
async function localAgain() {
  if (DV.locBusy || Date.now() - (DV.locAt || BOOT * 1000) < 60000 || FR.jobs.some(j => (j.kind === "dget" || j.kind === "dput") && jobLive(j))) return; DV.locBusy = true;
  try { FR.local = (await api("fr_sync", { upload: false })).local; modSync(); driveDraw(); } catch (e) { } finally { DV.locAt = Date.now(); DV.locBusy = false; }
}
function driveState(it) {
  if (it.kind === "preset") return prMine(it) ? "have" : "miss";
  if (it.kind === "sound") return (DV.snd || []).some(s => s.key === it.item) ? "have" : "miss";
  const id = it.item.toLowerCase(), L = it.kind === "car" ? S.cars.find(c => c.id.toLowerCase() === id) : (FR.local?.tracks || []).find(t => t.id.toLowerCase() === id); if (!L) return "miss";
  const fp = it.kind === "car" ? (FR.local?.cars || []).find(c => c.id.toLowerCase() === id)?.sig : L.sig; if (!it.fp || !fp || sameV(fp, it.fp)) return "have";
  /* tous les fichiers du groupe sont chez moi : c'est bien cette version, même s'il en reste d'une ancienne */
  const mine = it.kind === "car" ? (FR.local?.cars || []).find(c => c.id.toLowerCase() === id)?.set : L.set;
  return it.set?.length && mine?.length && it.set.every(x => mine.includes(x)) || PREFS.modOk?.[it.kind + ":" + id] === it.sha.slice(0, 12) + ":" + fp ? "have" : "diff";
}
async function driveLoad(g) {
  if (DV.g !== g) Object.assign(DV, { g, items: null, space: null, q: "", kind: "all", miss: false, since: PREFS.driveSeen?.[g] || 0, err: "" });
  if (!driveOk() || DV.busy === g) return; DV.busy = g;
  try {
    const [r, l] = await Promise.all([frCall("POST", "/v1/drive/list", { id: g }), FR.local ? null : api("fr_sync", { upload: false }), sndLoad()]); if (l) FR.local = l.local;
    if (DV.g !== g) return; if (!r) { DV.err = "Serveur injoignable. Réessaie plus tard."; return driveDraw(); }
    /* mis en ligne avec une app plus ancienne : la mienne ajoute ce qu'il faut pour bien le reconnaître */
    for (const i of r.items) if (i.mine && i.set && !i.set.length && i.fp) { const o = i.kind === "car" ? (FR.local?.cars || []).find(c => low(c.id) === low(i.item)) : trackOf(i.item); if (o?.set?.length && o.sig === i.fp) { i.set = o.set; frCall("POST", "/v1/drive/set", { id: i.id, sha: i.sha, set: o.set }).catch(() => {}); } }
    DV.items = r.items; DV.space = r.space; DV.err = ""; const at = Math.max(0, ...r.items.map(i => i.updated)), G = FR.groups.find(x => x.id === g); if (G) { G.mods = r.items.length; G.mods_at = at; frListRefresh(true); }
    if (S.page === "friends" && FR.gsel === g && FR.view === "drive" && at > (PREFS.driveSeen?.[g] || 0)) { PREFS.driveSeen = { ...(PREFS.driveSeen || {}), [g]: at }; savePrefs(); frListRefresh(true); modsBtn(); }
    if (l) DV.locAt = Date.now(); modSync(); driveDraw(); drivePics(g); localAgain();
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
  const q = DV.q.trim().toLowerCase(), L = (DV.items || []).filter(i => (DV.kind === "all" || i.kind === DV.kind) && (!DV.miss || i.kind !== "preset" && driveState(i) !== "have") && (!q || (i.name + " " + i.item + " " + (i.by || "") + " " + (i.info?.brand || "") + " " + (i.info?.place || "") + " " + (i.kind === "preset" ? (i.info?.car || "") + " " + (i.tips || []).map(t => t.name + " " + t.id).join(" ") : "")).toLowerCase().includes(q)));
  return L.sort(DV.sort === "name" ? (a, b) => a.name.localeCompare(b.name) : DV.sort === "size" ? (a, b) => b.size - a.size : (a, b) => b.updated - a.updated || b.id - a.id);
}
function dvCard(it) {
  const job = FR.jobs.find(j => j.key === "dget:" + it.id), live = job && jobLive(job), I = it.info || {}, st = job?.phase === "done" ? "have" : driveState(it), upd = it.updated > it.created + 1, fresh = st !== "have" && !it.mine && it.updated > DV.since;
  const pre = it.kind === "preset", pres = it.kind === "car" ? prFor(it) : [];
  const sub = pre ? I.car ? "Fait sur " + I.car : "" : [it.kind === "track" ? [I.place, I.length && /^\d+(\.\d+)?$/.test(I.length) ? (I.length / 1000).toFixed(1).replace(".", ",") + " km" : I.length].filter(Boolean).join(" · ") : [I.brand, I.year && I.year !== "0" ? I.year : ""].filter(Boolean).join(" · ")].join("");
  const act = live ? h("div", { class: "dva" }, progressEl(job, true), h("button", { class: "btn ghost xs", onclick: () => api("fr_cancel", { key: job.key }).then(frJobsTick) }, "Annuler"))
    : pre ? h("div", { class: "dva" }, h("div", { class: "dvon" }, st === "have" ? h("small", null, "✓ Dans tes presets") : null, h("button", { class: "btn" + (st === "have" ? "" : " primary"), disabled: FR.offline && st !== "have", onclick: () => prPut(it) }, job?.phase === "error" ? "Réessayer…" : "Mettre sur une voiture…")))
    : h("div", { class: "dva" }, st === "miss" ? h("button", { class: "btn primary", disabled: FR.offline, onclick: () => driveGet([it]) }, job?.phase === "error" ? "Réessayer" : "Installer")
      : st === "diff" && (it.mine || it.can) && canPut(it) && feat("drive") && newerMine(it) ? h("button", { class: "btn primary", disabled: FR.offline, title: "La tienne a changé depuis. Clique pour l'envoyer au groupe.", onclick: () => drivePublish(it) }, "Envoyer ma version…")
      : st === "diff" ? h("button", { class: "btn primary", disabled: FR.offline, title: "Tu as une autre version. Clique pour installer celle du groupe.", onclick: () => driveReplace(it) }, it.mine ? "Installer cette version" : "Mettre à jour")
      : it.kind === "sound" ? h("div", { class: "dvon" }, sndOn(it).length ? h("small", null, "✓ Sur " + sndOn(it).map(c => c.name).join(", ")) : null, h("button", { class: "btn", onclick: () => sndPut(it) }, sndOn(it).length ? "Autre voiture…" : "Mettre sur une voiture…"), sndOn(it).length ? h("button", { class: "btn ghost", title: "Remet le son d'origine de la voiture", onclick: () => sndOff(it) }, "Enlever") : null) : it.kind === "car" && isMute(carOf(it.item)) ? h("div", { class: "dvon" }, h("small", { class: "dvmute" }, "Installée, mais livrée sans son"), h("button", { class: "btn", onclick: () => sndPick(carOf(it.item)) }, "Mettre un son…"), h("button", { class: "btn ghost", disabled: FR.offline, title: "Reprend la voiture du groupe, si quelqu'un l'a remise avec son son", onclick: () => sndAgain(it) }, "Réinstaller")) : h("span", { class: "dvok" }, "Installée"));
  // va bientot partir : ceux qui le veulent ont le temps de l'installer
  const left = it.del ? it.del - Date.now() / 1000 : 0, bye = it.del && left < 14 * 86400 ? h("small", { class: "dvbye", title: "Il ne sera plus téléchargeable. Ceux qui l'ont installé le gardent." }, "Retiré du groupe " + inTime(it.del)) : null;
  return h("div", { class: "dvc", "data-id": it.id }, h("div", { class: "dvi" + (it.kind === "track" ? " tr" : "") }, DV.pics[it.id] ? h("img", { src: DV.pics[it.id], alt: "" }) : h("span", null, it.kind === "sound" ? "♪" : pre ? "⚙" : it.name[0]?.toUpperCase() || "?")),
    h("div", { class: "dvtags" }, h("span", { class: "tag" }, KIND[it.kind] || "Mod"), fresh ? h("span", { class: "tag new" }, "Nouveau") : null),
    h("button", { class: "dvx", title: "Plus d'actions", "aria-label": "Actions sur " + it.name, "aria-haspopup": "menu", onclick: e => { const r = e.currentTarget.getBoundingClientRect(); ctxOpen(ctxMod(it), r.right, r.bottom + 4, true); } }, "⋯"),
    h("div", { class: "dvb" }, h("b", { title: it.item }, it.name), sub ? h("small", null, sub) : null, it.kind === "car" && I.preset ? h("small", { class: "dvpr", title: "Ce preset arrive dans ta liste avec la voiture. Il n'est pas appliqué tout seul." }, "Avec le preset « " + I.preset + " »") : null, it.tips?.length ? h("small", { class: "dvpr", title: it.tips.map(t => t.name).join("\n") }, `${pre ? "Pour" : "Conseillé pour"} ${it.tips.slice(0, 2).map(t => t.name).join(", ")}${it.tips.length > 2 ? ` et ${it.tips.length - 2} autre${it.tips.length > 3 ? "s" : ""}` : ""}`) : pre ? h("small", { class: "dvpr" }, "Pour la voiture de ton choix") : null,
      pres.length ? h("button", { class: "dvpr", title: pres.map(p => p.name).join("\n"), onclick: () => { DV.kind = "preset"; DV.q = it.name; const q = document.querySelector("#drive .dvtop input"); if (q) q.value = it.name; driveDraw(); drivePics(DV.g); } }, pres.length > 1 ? `Voir ses ${pres.length} presets` : `Voir son preset « ${pres[0].name} »`) : null, h("small", null, [verOf(I.version), fmtSize(it.size)].filter(Boolean).join(" · ")),
      h("small", { class: "dvby", title: `Ajouté par ${it.first || it.by || "un ancien membre"} ${quand(it.created)}` + (upd ? `\nMis à jour par ${it.mine ? "toi" : it.by || "un ancien membre"} ${quand(it.updated)}` : "") }, `${upd ? "Mis à jour" : "Ajouté"} par ${it.mine ? "toi" : it.by || "un ancien membre"} ${quand(it.updated)}`),
      it.note ? h("div", { class: "dvnote", title: it.note }, it.note) : null, bye, act));
}
function driveView(g) {
  if (!driveOk()) return h("div", { class: "empty" }, "Le serveur d'amis doit être mis à jour (1.14.0) pour partager des mods.");
  const q = h("input", { type: "text", placeholder: "Rechercher un mod", value: DV.g === g.id ? DV.q : "", oninput: e => { DV.q = e.target.value; driveDraw(); drivePics(g.id); } });
  const box = h("div", { class: "dv", id: "drive" }, h("div", { id: "dvLive" }), h("div", { class: "dvtop" }, q, h("div", { class: "seg", id: "dvKind" }), h("select", { "aria-label": "Trier", onchange: e => { DV.sort = e.target.value; driveDraw(); } }, [["new", "Plus récents"], ["name", "Nom"], ["size", "Taille"]].map(([v, l]) => h("option", { value: v, selected: DV.sort === v }, l))),
    driveLv() < 2 ? null : h("button", { class: "btn primary", id: "dvAdd", disabled: FR.offline || !feat("drive"), title: feat("drive") ? "" : "L'ajout est désactivé pour le moment", onclick: () => driveAddBox(g) }, "Ajouter des mods")), h("div", { id: "dvMsg" }), h("div", { id: "dvUp" }), h("div", { class: "dvg", id: "dvGrid" }), h("div", { class: "note", id: "dvSpace" }));
  if (driveStale(g)) driveLoad(g.id);
  driveDraw(box); if (DV.items) drivePics(g.id); return box;
}
function driveDraw(root) {
  const box = root || document.getElementById("drive"); if (!box) return; const tb = document.querySelector('.tab[data-t="drive"]'); if (tb && DV.items && !root) tb.textContent = "Mods" + (DV.items.length ? " " + DV.items.length : ""); const $$ = s => box.querySelector(s), A = DV.items; liveDraw(box);
  if (!A) { $$("#dvGrid").replaceChildren(h("div", { class: "note" }, DV.err || "Chargement…")); return; }
  const n = k => A.filter(i => i.kind === k).length, miss = A.filter(i => i.kind !== "preset" && driveState(i) === "miss" && FR.jobs.find(j => j.key === "dget:" + i.id)?.phase !== "done"), size = miss.reduce((a, i) => a + i.size, 0), L = driveShown();
  $$("#dvKind").replaceChildren(...[["all", `Tout ${A.length}`], ["car", `Voitures ${n("car")}`], ["track", `Maps ${n("track")}`], ...(n("sound") ? [["sound", `Sons ${n("sound")}`]] : []), ...(n("preset") ? [["preset", `Presets ${n("preset")}`]] : [])].map(([k, l]) => h("button", { class: DV.kind === k ? "on" : "", onclick: () => { DV.kind = k; driveDraw(); drivePics(DV.g); } }, l)));
  const going = FR.jobs.filter(j => j.kind === "dget" && jobLive(j)).length;
  /* mods que j'ai dans une version plus ancienne, sauf les miens et les voitures avec des réglages appliqués */
  const mineNew = canPut({ put: driveLv() > 1 }) && feat("drive") ? A.filter(i => (i.mine || i.can) && canPut(i) && newerMine(i) && !FR.jobs.some(j => j.kind === "dput" && jobLive(j) && low(j.car_id || "") === low(i.item))) : [];
  const old = A.filter(i => !i.mine && !newerMine(i) && driveState(i) === "diff" && !(i.kind === "car" && carOf(i.item)?.status === "modifiee") && !FR.jobs.some(j => j.key === "dget:" + i.id && (jobLive(j) || j.phase === "done")));
  const upd = old.length > 1 ? h("div", { class: "dvmiss" }, h("span", null, h("b", null, `${modWord(old.length)} à mettre à jour`), h("small", null, fmtSize(old.reduce((a, i) => a + i.size, 0)))), h("button", { class: "btn primary", id: "dvUpd", disabled: FR.offline || !!going, onclick: async () => { if (await confirmBox("Tout mettre à jour", `Mettre à jour ${modWord(old.length)} ? Tes versions actuelles ne sont pas supprimées : l'app en garde une copie sur ton PC.`, "Tout mettre à jour")) driveGet(old, true); } }, "Tout mettre à jour")) : "";
  const send = mineNew.length ? h("div", { class: "dvmiss", id: "dvMine" }, h("span", null, h("b", null, mineNew.length > 1 ? `Tu as une nouvelle version de ${mineNew.length} mods` : `Tu as une nouvelle version de « ${mineNew[0].name} »`), h("small", null, "Le groupe a encore l'ancienne. Tes potes ne pourront pas te rejoindre avec une version différente.")), h("button", { class: "btn primary", disabled: FR.offline, onclick: async () => { const it = mineNew.length > 1 ? await pickList("Mettre à jour quel mod du groupe ?", mineNew.map(i => ({ v: i, l: i.name, k: i.item, car: i.kind === "car" ? i.item : null }))) : mineNew[0]; if (it) drivePublish(it); } }, "Mettre à jour le groupe…")) : "";
  $$("#dvMsg").replaceChildren(send, upd, miss.length || DV.miss ? h("div", { class: "dvmiss" }, h("span", null, miss.length ? h("b", null, `Il te manque ${modWord(miss.length)}`) : h("b", null, "Tu as tous les mods"), miss.length ? h("small", null, fmtSize(size)) : null),
    h("label", { class: "ck" }, h("input", { type: "checkbox", checked: DV.miss, onchange: e => { DV.miss = e.target.checked; driveDraw(); drivePics(DV.g); } }), "Ne voir que ceux-là"),
    going ? h("button", { class: "btn", onclick: () => txStop(["dget"]) }, "Tout annuler") : miss.length ? h("button", { class: "btn primary", id: "dvAll", disabled: FR.offline, onclick: async () => { if (miss.length === 1 || await confirmBox("Tout installer", `Télécharger et installer ${modWord(miss.length)} (${fmtSize(size)}) ? Tu peux continuer à utiliser l'app pendant ce temps.`, "Tout installer")) driveGet(miss); } }, "Tout installer") : null) : "");
  driveUp(box);
  /* serveur allumé : ses mods d'abord, le reste après */
  const LV = liveOf(DV.g) || [], use = new Set(LV.flatMap(x => [...x.cars.map(c => "car:" + c.toLowerCase()), "track:" + x.track.toLowerCase()])), of = i => use.has(i.kind + ":" + i.item.toLowerCase()), P = L.filter(of), Q = L.filter(i => !of(i)), sec = t => h("h5", { class: "dvs" }, t);
  $$("#dvGrid").replaceChildren(...(P.length ? [sec(LV.length > 1 ? "Pour les serveurs allumés" : `Pour « ${LV[0].name} »`), ...P.map(dvCard), ...(Q.length ? [sec("Autres mods"), ...Q.map(dvCard)] : [])] : L.length ? L.map(dvCard) : [h("div", { class: "empty", style: "grid-column:1/-1" }, A.length ? "Aucun mod ne correspond." : driveLv() > 1 ? "Aucun mod pour l'instant. Ajoute les voitures et les maps que tu veux partager, même sans rapport avec un serveur : tes potes les installent d'un clic." : "Aucun mod pour l'instant.")]));
  $$("#dvSpace").textContent = DV.space ? (DV.space.low ? "Disque du serveur presque plein : plus d'ajout possible pour le moment." : `Place utilisée sur le serveur : ${DV.space.used ? fmtSize(DV.space.used) : "0"} sur ${gio(DV.space.quota)}`) : "";
}
/* ce qui part et ce qui s'installe : une ligne chacun, avec de quoi tout annuler d'un coup */
const txLines = J => [["dput", "Ajout"], ["dget", "Installation"]].map(([k, l]) => {
  const L = J.filter(j => j.kind === k && jobLive(j)), cur = L.find(j => j.phase !== "wait") || L[0]; if (!cur || k === "dget" && L.length < 2) return null;
  const now = L.filter(j => j.phase !== "wait").slice(0, 4), say = txSay(txSum(k === "dput"));
  return h("div", { class: "dvup", "data-k": k + (L.length > 1) }, h("div", null, h("b", null, L.length > 1 ? `${l} de ${modWord(L.length)}` : `${cur.share === false ? "Installation" : l} de « ${cur.car} »`), L.length > 1 && say ? h("small", null, say) : null,
    (now.length ? now : [cur]).map(j => h("div", { class: "txl", "data-k": "l" + j.key }, L.length > 1 ? h("small", null, j.car) : null, progressEl(j)))), h("button", { class: "btn ghost", onclick: () => txStop([k]) }, L.length > 1 ? "Tout annuler" : "Annuler"));
}).filter(Boolean);
async function txStop(kinds = []) { try { const r = await api("fr_cancel_all", { kinds }); if (r.count) toast(r.count > 1 ? `${r.count} transferts annulés` : "Transfert annulé"); } catch (e) { toast(e.message, true); } frJobsTick(); }
function driveUp(root) {
  const q = s => (root || document).querySelector?.(s), a = q("#dvUp"), b = q("#srvUp");
  const put = (el, J) => { const n = el.cloneNode(false); n.append(...txLines(J)); morph(el, n); };
  if (a) put(a, FR.jobs.filter(j => j.kind === "dget" || j.group === DV.g)); if (b) put(b, FR.jobs);
}
async function srvPut(g, add) {
  const n = add.length, what = n > 1 ? `les ${n} mods de ce serveur` : `« ${add[0].name} »`;
  const v = await modal({ title: `Partager dans « ${g.name} »`, body: [h("p", null, `Envoyer ${what} au groupe ? Tu les as déjà : c'est pour ceux à qui il en manque, ils pourront les installer depuis l'app.`.replace("Tu les as déjà", n > 1 ? "Tu les as déjà" : "Tu l'as déjà").replace("il en manque, ils pourront les", n > 1 ? "il en manque, ils pourront les" : "il manque, ils pourront l'").replace("l' installer", "l'installer")), h("p", { class: "note" }, add.map(x => x.name).join(", "))], actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Partager", kind: "primary", value: "go" }] });
  if (v === "go") { await driveAdd(g.id, add.map(x => ({ kind: x.kind, id: x.own.id }))); srvDraw(true); driveUp(); }
}
async function driveGet(items, replace = false, full = false) {
  try { await api("drive_get", { items: items.map(i => ({ id: i.id, kind: i.kind, item: i.item, name: i.name, size: i.size, sha: i.sha, full })), replace }); await frJobsTick(); driveDraw(); } catch (e) { toast(e.message, true); }
}
/* installer la version du groupe à la place de la mienne ; publier la mienne est une autre action (drivePublish) */
async function driveReplace(it) {
  const car = it.kind === "car", c = car && carOf(it.item), mod = c?.status === "modifiee", map = car ? "voiture" : "map";
  const from = h("p", { class: "note" }, `Version du groupe : ${it.updated - it.created > 60 ? "mise à jour" : "ajoutée"} par ${it.mine ? "toi" : it.by || "un ancien membre"} ${ago(it.updated)} · ${fmtSize(it.size)}`);
  if (mod) { if (await modal({ title: `Installer « ${it.name} »`, body: [h("p", null, "Tu as des réglages appliqués sur cette voiture. Remets-la d'origine, puis installe la version du groupe."), from], actions: [{ label: "Fermer", kind: "ghost", value: null }, { label: "Ouvrir la voiture", kind: "primary", value: "go" }] }) === "go") openCar(c.id); return; }
  const how = partOk() ? partPick(it, false) : null;
  const v = await modal({ title: `Installer « ${it.name} »`, body: [newerMine(it) ? h("div", { class: "warnbox", style: "margin-top:0" }, h("b", null, "La tienne est plus récente"), h("p", { style: "margin:4px 0 0" }, "Elle a changé sur ton PC depuis. Installer celle du groupe te ferait revenir en arrière.")) : null, h("p", null, `Tu as déjà cette ${map}, mais ses fichiers ne sont pas les mêmes que ceux du groupe. Celle du groupe va prendre sa place dans ton jeu.`), h("p", null, "Ta version actuelle n'est pas supprimée : l'app en garde une copie sur ton PC."), from, how?.el], actions: [{ label: "J'ai déjà la bonne version", kind: "ghost", value: "ok" }, { label: "Annuler", kind: "ghost", value: null }, { label: "Installer", kind: "primary", value: "go" }] });
  if (v === "go") driveGet([it], true, !!how?.full);
  if (v === "ok") { const id = low(it.item), fp = car ? (FR.local?.cars || []).find(c => low(c.id) === id)?.sig : trackOf(id)?.sig; PREFS.modOk = { ...(PREFS.modOk || {}), [it.kind + ":" + id]: it.sha.slice(0, 12) + ":" + fp }; savePrefs(); driveDraw(); srvDraw(); toast("Compris. L'app te préviendra à la prochaine mise à jour."); }
}
const verOf = v => { v = (v || "").trim().replace(/^v(?=[\d ])\s*/i, "").slice(0, 24); return v ? "v" + v : ""; };
const quand = t => "le " + new Date(t * 1000).toLocaleDateString("fr-FR", { day: "2-digit", month: "2-digit" }) + " à " + new Date(t * 1000).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
const canPut = it => it.put ?? it.can;
const noteBox = v => h("div", { class: "fx dvn2" }, h("label", null, "Note pour le groupe (facultatif)"), h("textarea", { rows: 3, maxlength: 300, placeholder: "Ex. : à installer pour le serveur de ce soir, ajout de poteaux…" }, v || ""));
/* preset à joindre à une voiture que je partage : au choix, aucun par défaut */
const myPresets = id => presetsForCars([id]).sort((a, b) => (b.auto ? 1 : 0) - (a.auto ? 1 : 0) || a.name.localeCompare(b.name));
const joinSel = (id, cur, on) => h("select", { "aria-label": "Preset à joindre", onchange: e => on(e.target.value) }, h("option", { value: "" }, "Sans preset"), myPresets(id).map(p => h("option", { value: p.name, selected: p.name === cur }, "Avec « " + p.name + " »")));
/* seulement ce qui change, ou tout le mod. `put` : pour l'envoyer au groupe */
const partOk = () => !!FR.me?.features?.drive_part;
function partPick(it, put, look = true, plus = () => false) {
  let full = false, auto = false, D = null, err = "", el = h("div", { class: "dvsrc", style: "margin-top:14px;padding-top:12px;border-top:1px solid var(--line2)" }), all = it.kind === "track" ? "Toute la map" : "Toute la voiture";
  const opt = (on, l, t, off) => h("label", { class: "ck" + (off ? " off" : "") }, h("input", { type: "radio", name: "dvpart", checked: full === on, disabled: !!off, onchange: () => { full = on; auto = false; } }), h("span", null, h("b", null, l), t ? h("small", { title: !on && D ? D.names.join("\n") : null }, t) : null));
  const draw = () => {
    const add = plus(), none = !!D && !D.files && !add, big = !!D && !put && D.bytes > it.size * .8; const off = !!err || none && put || big; if (off) full = auto = true; else if (auto) full = auto = false;
    el.replaceChildren(h("small", { class: "note", style: "margin-bottom:-4px" }, put ? "Quoi envoyer ?" : "Quoi télécharger ?"), opt(false, "Seulement ce qui a changé", err ? "Comparaison impossible" : !look ? "L'app compare le zip avec la version du groupe" : !D ? "Comparaison en cours…" : none ? "Rien n'a changé" : big ? "Presque tout a changé" : !D.files ? "Le preset seulement" : `${D.files} ${plural(D.files, "fichier", "fichiers")} · ${put ? "moins de " : ""}${fmtSize(Math.max(D.bytes, 1024))}${D.gone ? ` · dont ${D.gone} ${plural(D.gone, "retiré", "retirés")} du groupe` : ""}`, off), opt(true, all, fmtSize(it.size)));
  };
  draw(); if (look) api("drive_diff", { item: { id: it.id, size: it.size, kind: it.kind, item: it.item }, put }).then(d => { D = d; draw(); }).catch(e => { err = e.message; draw(); });
  return { el, draw, get full() { return full; } };
}
/* mettre une nouvelle version en ligne : la mienne, ou un zip */
async function drivePublish(it) {
  const g = DV.g, c = it.kind === "car" ? carOf(it.item) : null, own = it.kind === "car" ? (c && !c.kunos && c.status !== "illisible" ? c : null) : trackOf(it.item), same = own && driveState(it) === "have", ver = own ? (await api("mod_version", { kind: it.kind, id: own.id }).catch(() => ({}))).version : "";
  let join = "", src = own && !same ? "own" : "zip", m = null, busy = false, here = true, closed = false; const toks = new Set(), note = noteBox(it.note), box = h("div", { class: "dvsrc" }), file = h("input", { type: "file", accept: ".zip,.7z,.rar", style: "display:none" }), msg = h("div", { class: "dvz", hidden: true });
  const again = it.kind === "car" && own && !own.nosnd;
  const say = (t, bad) => { msg.hidden = !t; msg.textContent = t || ""; msg.classList.toggle("bad", !!bad); };
  const opt = (k, l, t, off) => h("label", { class: "ck" + (off ? " off" : "") }, h("input", { type: "radio", name: "dvsrc", checked: src === k, disabled: !!off, onchange: () => { src = k; draw(); if (k === "zip" && !m) file.click(); } }), h("span", null, h("b", null, l), t ? h("small", null, t) : null));
  const parts = h("div"), HW = {}, how = () => HW[src], isPart = () => partOk() && (it.kind === "car" || it.kind === "track");
  const draw = () => {
    if (isPart()) { if (HW[src]) HW[src].draw(); else HW[src] = partPick(it, true, src === "own", () => !!join); if (parts.firstChild !== HW[src].el) parts.replaceChildren(HW[src].el); }
    const pre = it.kind === "car" && own && myPresets(own.id).length;
    box.replaceChildren(!own ? "" : opt("own", "La version installée dans mon jeu", same && again ? "Même version. À renvoyer s'il manquait un fichier dans le groupe, comme le son" : same && !pre ? "Identique à celle du groupe" : same ? "Identique, pour ajouter un preset" : verOf(ver), same && !pre && !again), it.kind === "car" && own?.nosnd ? h("small", { class: "dvmute" }, "Sur ton PC, cette voiture n'a pas de son d'origine : elle sera muette chez tes potes. Réinstalle le mod complet d'abord, ou envoie son zip.") : "",
      src === "own" && pre ? h("div", { class: "dvsz" }, joinSel(own.id, join, v => { join = v; draw(); })) : "",
      opt("zip", "Un fichier zip", m ? [m.file, verOf(m.version), fmtSize(m.size)].filter(Boolean).join(" · ") : ""),
      src === "zip" ? h("div", { class: "dvsz" }, h("button", { class: "btn xs", disabled: busy, onclick: () => file.click() }, busy ? "Ouverture…" : m ? "Changer de fichier…" : "Choisir le fichier…"), m ? h("label", { class: "ck" }, h("input", { type: "checkbox", checked: here, onchange: e => { here = e.target.checked; } }), h("span", null, "L'installer aussi dans mon jeu")) : null) : "");
    const b = box.closest(".ov")?.querySelector(".ma .btn.primary"); if (b) b.disabled = busy || src === "zip" && !m || src === "own" && same && !join && !again;
  };
  file.onchange = async () => {
    const f = file.files[0]; file.value = ""; if (!f) return; busy = true; m = null; say(`Ouverture de « ${f.name} » (${fmtSize(f.size)})…`); draw();
    try {
      const r = await modZip(f); r.mods.forEach(x => toks.add(x.zip)); const x = r.mods.find(x => x.kind === it.kind && low(x.id) === low(it.item));
      if (!x) say(r.mods.length ? `Ce zip contient « ${r.mods[0].name} », pas « ${it.name} ». Le dossier doit s'appeler « ${it.item} ».` : r.no[0]?.why || "Ce zip ne contient pas ce mod.", true);
      else if (x.lock) say("Cette voiture est protégée par son auteur : elle ne peut pas être partagée.", true);
      else if (it.fp && x.sig && sameV(x.sig, it.fp) && it.kind !== "car") say("C'est la même version que celle du groupe.", true); else { m = { ...x, file: f.name }; say(it.fp && x.sig && sameV(x.sig, it.fp) ? "Même version que celle du groupe. Utile s'il manquait un fichier, comme le son." : ""); }
    } catch (e) { say(e.message, true); }
    busy = false; if (closed) { api("mod_zip_close", { zips: [...toks] }).catch(() => {}); return; } draw();
  };
  const p = modal({ title: `Mettre à jour « ${it.name} »`, body: [h("p", null, "Ta version remplace celle du groupe. Les autres sont prévenus et peuvent l'installer."), h("p", { class: "note" }, "En ligne maintenant : " + [verOf(it.info?.version), `${it.updated > it.created + 1 ? "mise à jour" : "ajoutée"} par ${it.mine ? "toi" : it.by || "un ancien membre"} ${quand(it.updated)}`].filter(Boolean).join(", ")), box, file, msg, parts, note], actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Mettre en ligne", kind: "primary", value: "go" }] });
  draw(); const go = await p === "go", part = partOk() && !how()?.full; closed = true;
  if (go) await driveAdd(g, [{ kind: it.kind, id: src === "own" ? own.id : m.id, note: note.querySelector("textarea").value.trim(), ...(part ? { base: { id: it.id, sha: it.sha, size: it.size } } : {}), ...(src === "zip" ? { zip: m.zip, img: m.img, share: true, here } : join ? { preset: join } : {}) }]);
  if (toks.size && !busy) api("mod_zip_close", { zips: [...toks] }).catch(() => {});
}
async function driveNote(it) {
  const n = noteBox(it.note), t = n.querySelector("textarea"), p = modal({ title: `Note sur « ${it.name} »`, body: [n], actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Enregistrer", kind: "primary", value: "go" }] }); t.focus();
  if (await p !== "go" || t.value.trim() === it.note) return;
  try { if (await frCall("POST", "/v1/drive/note", { id: it.id, note: t.value.trim() })) { toast(t.value.trim() ? "Note enregistrée" : "Note retirée"); driveLoad(DV.g); } } catch (e) { toast(e.message, true); }
}
async function driveDrop(it) {
  if (!await confirmBox("Retirer du groupe", `Retirer « ${it.name} » ? Ceux qui l'ont déjà ${masc(it.kind) ? "le" : "la"} gardent.`, "Retirer")) return;
  try { if (await frCall("POST", "/v1/drive/delete", { id: it.id })) { DV.items = DV.items.filter(x => x.id !== it.id); driveDraw(); toast(`« ${it.name} » ${masc(it.kind) ? "retiré" : "retirée"} du groupe`); frRefresh(); } } catch (e) { toast(e.message, true); }
}
/* petite image du mod, faite sur ce PC */
const drivePic = src => new Promise(res => {
  const im = new Image(); im.onerror = () => res(""); im.onload = () => {
    try { const c = document.createElement("canvas"), W = c.width = 384, H = c.height = 216, k = Math.max(W / im.width, H / im.height), g = c.getContext("2d"); g.fillStyle = "#14171c"; g.fillRect(0, 0, W, H); g.drawImage(im, (W - im.width * k) / 2, (H - im.height * k) / 2, im.width * k, im.height * k); for (const q of [.78, .6, .4]) { const d = c.toDataURL("image/jpeg", q).split(",")[1]; if (d.length <= 58000) return res(d); } res(""); } catch (e) { res(""); }
  }; im.src = src;
});
async function driveAdd(g, items) {
  const out = []; for (const { img, ...i } of items) out.push({ ...i, pic: img === "" || i.kind === "sound" ? "" : await drivePic(img || (i.kind === "track" ? trackImg(i.id) : `/img/${TOKEN}/preview/${encodeURIComponent(i.id)}`)) });
  try { const r = await api("drive_add", { group: g, items: out }); if (r.count) toast(items.every(i => i.share === false) ? "Installation…" : r.count > 1 ? `Ajout de ${r.count} mods lancé` : "Ajout lancé"); await frJobsTick(); driveUp(); } catch (e) { toast(e.message, true); }
}
/* ouvre un zip ou un 7z sur ce PC : rend les mods trouvés dedans */
async function modZip(f) {
  const r = await fetch("/api/mod_zip", { method: "POST", headers: { "X-Token": TOKEN, "X-Name": encodeURIComponent(f.name) }, body: f }), j = await r.json().catch(() => ({ error: "Réponse invalide" }));
  if (!r.ok) throw new Error(j.error || "Erreur"); return j;
}
async function driveAddBox(g, first) {
  const nb = noteBox("");
  const sel = new Map(), zips = [], toks = new Set(), seen = new Set(); let kind = "car", q = "", reading = 0, closed = false;
  const grid = h("div", { class: "dvp" }), seg = h("div", { class: "seg" }), note = h("div", { class: "note" }), all = h("button", { class: "chipb" }), search = h("input", { type: "text", placeholder: "Rechercher…", oninput: () => { q = search.value.trim().toLowerCase(); draw(); } });
  const key = i => i.kind + ":" + i.id, inDrive = i => (DV.items || []).find(x => x.kind === i.kind && x.item.toLowerCase() === i.id.toLowerCase());
  if (!DV.snd) sndLoad().then(() => draw()); if (prOk()) prSync().then(() => { if (!closed) draw(); });
  const mine = k => k === "preset" ? [...new Map(S.presets.filter(p => p.skey).map(p => [p.skey, p])).values()].map(p => ({ kind: "preset", id: p.skey, name: p.name, p, sub: p.source_name || p.source || "", img: prImg(p) })).map(i => { const d = inDrive(i); return { ...i, d, st: d ? "have" : "" }; }) : k === "sound" ? (DV.snd || []).map(s => ({ kind: "sound", id: s.key, name: s.name, img: "", size: s.size })).map(i => { const d = inDrive(i); return { ...i, d, st: d ? "have" : "" }; }) : (k === "car" ? S.cars.filter(c => !c.kunos && c.status !== "illisible").map(c => ({ kind: "car", id: c.id, name: c.name, img: carImg(c) })) : (FR.local?.tracks || []).filter(t => !t.kunos).map(t => ({ kind: "track", id: t.id, name: t.name, img: trackImg(t.id) }))).map(i => { const d = inDrive(i); return { ...i, d, st: d ? driveState(d) : "" }; });
  /* un mod sorti d'un zip passe avant celui du jeu qui a le même dossier */
  const fromZip = k => zips.filter(i => i.kind === k).map(i => { const d = inDrive(i); return { ...i, d, st: d ? d.fp && i.sig && sameV(i.sig, d.fp) ? "have" : "diff" : "" }; });
  const list = k => { const Z = fromZip(k), has = new Set(Z.map(i => i.id.toLowerCase())); return [...Z, ...mine(k).filter(i => !has.has(i.id.toLowerCase()))]; };
  const zmsg = h("div", { class: "dvz", hidden: true }), file = h("input", { type: "file", multiple: true, accept: ".zip,.7z,.rar", style: "display:none", onchange: () => { const f = [...file.files]; file.value = ""; take(f); } });
  const imp = h("button", { class: "chipb", title: "Tu peux aussi déposer le zip dans la fenêtre", onclick: () => file.click() }, "Importer un zip…");
  const say = (t, bad) => { zmsg.hidden = !t; zmsg.textContent = t; zmsg.classList.toggle("bad", !!bad); };
  const take = async files => {
    const bad = []; let last = null;
    for (const f of files) {
      const id = f.name + ":" + f.size + ":" + f.lastModified; if (seen.has(id)) { bad.push(`« ${f.name} » est déjà ouvert.`); continue; }
      reading++; say(`Ouverture de « ${f.name} » (${fmtSize(f.size)})…`); draw();
      try {
        const r = await modZip(f); if (closed) { api("mod_zip_close", { zips: r.mods.map(m => m.zip) }).catch(() => {}); return; }
        seen.add(id);
        if (r.sounds?.length) {
          if (!sndOk()) { bad.push(`« ${f.name} » est un son. Le serveur d'amis doit être mis à jour (1.20.0) pour les partager.`); continue; }
          await sndLoad(); for (const s of r.sounds) { const i = mine("sound").find(x => x.id === s.key); if (i && can(i)) sel.set(key(i), i); else if (i) bad.push(`« ${s.name} » est déjà dans le groupe.`); } last ||= "sound"; continue;
        }
        for (const m of r.mods) {
          toks.add(m.zip);
          const old = zips.findIndex(z => key(z) === key(m)); const gone = old >= 0 ? zips.splice(old, 1)[0].zip : ""; zips.unshift(m); if (gone && !zips.some(z => z.zip === gone)) { toks.delete(gone); api("mod_zip_close", { zips: [gone] }).catch(() => {}); } sel.delete(key(m));
          const i = fromZip(m.kind).find(x => key(x) === key(m)); sel.set(key(i), i); last ||= m.kind;
        }
        bad.push(...r.no.map(x => `« ${x.name} » : ${x.why}`));
      } catch (e) { bad.push(`${f.name} : ${e.message}`); } finally { reading--; }
    }
    if (closed) return; if (last) { kind = last; q = search.value = ""; } say(bad.join("\n"), true); draw(); grid.scrollTop = 0;
  };
  const can = i => !!i.zip || !i.d || i.st === "diff" && canPut(i.d);
  /* où ça va : au groupe, et pour un zip dans mon jeu aussi */
  let share = true, here = true; const where = h("div", { class: "dvw", hidden: true });
  const joins = {}, withS = {}, jbox = h("div", { class: "dvj", hidden: true });
  const tips = {}, drawTips = () => {
    const L = [...sel.values()].filter(i => i.kind === "sound"); jbox.hidden = !L.length || !FR.me?.features?.drive_tips; if (jbox.hidden) return;
    jbox.replaceChildren(h("b", null, "Voitures conseillées", helpIcon(TIPS_HELP + "\nTu peux laisser vide.")), ...L.map(i => h("div", { class: "tipr" }, h("span", null, i.name), tipsEdit(i.name, (DV.snd || []).find(s => s.key === i.id && s.from !== "groupe")?.from, tips[i.id] ||= []))));
  };
  const drawPre = () => {
    const L = [...sel.values()].filter(i => i.kind === "preset"); jbox.hidden = !L.length; if (jbox.hidden) return;
    jbox.replaceChildren(h("b", null, "Pour quelle voiture ?", helpIcon(PRE_HELP)), ...L.map(i => h("div", { class: "tipr" }, h("span", null, i.name), tipsEdit(i.name, i.p.source, tips[i.id] ||= i.p.source ? [{ id: i.p.source, name: i.p.source_name || i.p.source }] : [], { car: i.p.source_name }))));
  };
  const drawJoin = () => {
    if (kind === "sound") return drawTips(); if (kind === "preset") return drawPre();
    const C = [...sel.values()].filter(i => i.kind === "car" && !i.zip), L = C.filter(i => myPresets(i.id).length), N = C.filter(i => carOf(i.id)?.nosnd); jbox.hidden = !L.length && !N.length || kind !== "car"; if (jbox.contains(document.activeElement)) return;
    jbox.replaceChildren(...N.map(i => { const k = DV.sndOn?.[i.id], s = k && sndOk() && !inDrive({ kind: "sound", id: k }) && (DV.snd || []).find(x => x.key === k), t = `« ${i.name} » n'a pas de son d'origine sur ton PC : elle sera muette chez tes potes.`; return s ? h("label", { class: "ck" }, h("input", { type: "checkbox", checked: !!withS[i.id], onchange: e => { withS[i.id] = e.target.checked ? s : null; } }), h("span", null, h("b", null, `Partager aussi le son « ${s.name} »`), h("small", null, t))) : h("small", { class: "note" }, t + (k ? "" : " Conseille-leur un son du groupe.")); }), L.length ? h("b", null, "Presets", helpIcon("La voiture part toujours d'origine. Si tu joins un preset, il arrive dans la liste de tes potes avec la voiture, et ils choisissent de l'appliquer ou non.")) : "", ...L.map(i => h("div", { class: "svr" }, h("span", null, i.name), joinSel(i.id, joins[i.id], v => { joins[i.id] = v; }))));
  };
  const minePc = i => { const o = i.kind === "car" ? (FR.local?.cars || []).find(c => low(c.id) === low(i.id)) || carOf(i.id) : trackOf(i.id); return !o ? "new" : i.sig && o.sig && sameV(i.sig, o.sig) ? "same" : "old"; };
  const plan = () => [...sel.values()].map(i => ({ i, share: share && !i.lock && (!i.d || i.st === "diff" && canPut(i.d)), here: !!i.zip && here && minePc(i) !== "same" })).filter(x => x.share || x.here);
  const drawWhere = () => {
    const Z = [...sel.values()].filter(i => i.zip); where.hidden = !Z.length; if (!Z.length) { share = true; return; }
    const c = k => Z.filter(i => minePc(i) === k).length, n = c("new"), o = c("old"), s = c("same"), rep = Z.filter(i => !i.lock && i.d && i.st === "diff" && canPut(i.d)).length, inG = Z.filter(i => !i.lock && i.d && !(i.st === "diff" && canPut(i.d))).length;
    const box = (on, set, l, t) => h("label", { class: "ck" }, h("input", { type: "checkbox", checked: on, onchange: e => { set(e.target.checked); draw(); } }), h("span", null, h("b", null, l), t ? h("small", null, t) : null));
    where.replaceChildren(box(share, v => { share = v; }, `Partager dans « ${g.name} »`, [rep ? `${modWord(rep)} ${plural(rep, "remplace la version", "remplacent les versions")} du groupe` : "", inG ? `${modWord(inG)} y ${plural(inG, "est", "sont")} déjà` : ""].filter(Boolean).join(" · ")), box(here, v => { here = v; }, "Installer dans mon Assetto Corsa", [n ? `${n} ${plural(n, "nouveau", "nouveaux")}` : "", o ? `${o} mis à jour, une copie de l'ancienne est gardée` : "", s ? `${s} déjà à jour` : ""].filter(Boolean).join(" · ")));
  };
  const draw = () => {
    const A = list(kind), L = A.filter(i => can(i) && (!q || (i.name + " " + (i.sub ?? i.id) + " " + (i.p?.source || "")).toLowerCase().includes(q))).sort((a, b) => !!b.zip - !!a.zip || a.name.localeCompare(b.name)), hid = A.length - A.filter(can).length;
    seg.replaceChildren(...[["car", "Voitures"], ["track", "Maps"], ...(sndOk() ? [["sound", "Sons"]] : []), ...(prOk() ? [["preset", "Presets"]] : [])].map(([k, l]) => { const n = [...sel.keys()].filter(x => x.startsWith(k + ":")).length; return h("button", { class: kind === k ? "on" : "", onclick: () => { kind = k; draw(); } }, l + (n ? ` · ${n}` : "")); }));
    const T = L.filter(i => i.zip || !i.d), every = T.length && T.every(i => sel.has(key(i))); /* remplacer un mod du groupe se coche à la main */ all.textContent = every ? "Tout décocher" : "Tout cocher"; all.disabled = !T.length; all.onclick = () => { for (const i of T) every ? sel.delete(key(i)) : sel.set(key(i), i); draw(); };
    grid.replaceChildren(...(L.length ? L.map(i => h("button", { class: "dvq" + (sel.has(key(i)) ? " on" : ""), "aria-pressed": sel.has(key(i)) ? "true" : "false", title: i.sub ?? i.id, onclick: () => { sel.has(key(i)) ? sel.delete(key(i)) : sel.set(key(i), i); draw(); } }, h("div", { class: "dvi" + (i.kind === "track" ? " tr" : "") }, i.kind === "sound" || !i.img ? h("span", null, i.kind === "sound" ? "♪" : i.name[0]?.toUpperCase() || "?") : h("img", { src: i.img, loading: "lazy", alt: "", onerror: e => e.target.replaceWith(h("span", null, i.name[0]?.toUpperCase() || "?")) })), h("span", null, i.name), i.sub && !i.d ? h("small", { class: "z" }, i.sub) : i.zip || i.d ? h("small", { class: i.d ? "" : "z" }, [i.lock ? "Protégé, sur ton PC seulement" : i.zip ? "Zip" + (i.size ? ` · ${fmtSize(i.size)}` : "") : "", i.d ? i.st === "diff" && canPut(i.d) ? "Remplace la version du groupe" : i.st === "diff" ? "Déjà ajouté par " + (i.d.by || "un membre") : "Déjà dans le groupe" : ""].filter(Boolean).join(" · ")) : null)) : [h("div", { class: "note" }, kind === "sound" ? "Aucun son. Importe un zip : son .bank et son GUIDs.txt." : kind === "preset" ? "Aucun preset à ajouter. Règle une voiture, puis enregistre-le dans son onglet « Presets »." : FR.local || kind === "car" ? "Rien à ajouter ici." : "Chargement…")]));
    drawWhere(); drawJoin(); note.textContent = [hid ? `${modWord(hid, kind)} déjà dans le groupe.` : "", kind === "car" ? "Les voitures du jeu et les mods protégés ne sont pas dans la liste. La voiture est envoyée d'origine : tes réglages ne partent que si tu joins un preset." : kind === "sound" ? "Ce sont les sons de ta liste « Mes sons ». Tes potes choisissent ensuite la voiture qui le reçoit." : kind === "preset" ? "Un preset ne contient que des réglages, pas la voiture. Rien ne s'applique tout seul chez tes potes." : "Les maps du jeu ne sont pas dans la liste."].filter(Boolean).join(" ");
    const b = grid.closest(".ov")?.querySelector(".ma .btn.primary"); if (b) { const P = plan(), up = P.length && P.every(x => !x.share); b.disabled = !P.length || reading > 0; b.textContent = !P.length ? "Ajouter" : `${up ? P.every(x => minePc(x.i) === "old") ? "Mettre à jour" : "Installer" : "Ajouter"} ${modWord(P.length)}`; }
  };
  if (!FR.local) api("fr_sync", { upload: false }).then(l => { FR.local = l.local; draw(); }).catch(() => {});
  const p = modal({ title: `Ajouter à « ${g.name} »`, wide: true, body: [h("div", { class: "dvtop" }, seg, h("div", { class: "fx", style: "flex:1" }, search), all, imp, file), zmsg, grid, jbox, where, FR.me?.features?.drive_note ? nb : null, h("p", { class: "note" }, note)], actions: [{ label: "Annuler", kind: "ghost", value: null }, { label: "Ajouter", kind: "primary", value: "go" }] });
  grid.take = take; draw(); search.focus(); if (first?.length) take(first);
  const go = await p === "go" && plan().length; closed = true;
  const nt = nb.querySelector("textarea").value.trim();
  const plus = go ? plan().filter(x => x.share && x.i.kind === "car" && !x.i.zip && withS[x.i.id] && !sel.has("sound:" + withS[x.i.id].key)).map(x => ({ kind: "sound", id: withS[x.i.id].key, tips: [{ id: x.i.id, name: x.i.name }] })) : [];
  if (go) await driveAdd(g.id, plan().map(({ i, share, here }) => ({ kind: i.kind, id: i.id, ...(nt ? { note: nt } : {}), ...(i.zip ? { zip: i.zip, img: i.img, share, here } : i.kind === "preset" ? { preset: i.p.name, img: i.img, tips: tips[i.id] ?? (i.p.source ? [{ id: i.p.source, name: i.p.source_name || i.p.source }] : []) } : i.kind === "sound" && tips[i.id]?.length ? { tips: tips[i.id] } : joins[i.id] && i.kind === "car" ? { preset: joins[i.id] } : {}) })).concat(plus));
  if (toks.size) api("mod_zip_close", { zips: [...toks] }).catch(() => {});
}
/* fin d'un ajout ou d'une installation : un seul message pour tout un lot */
async function driveDone(fin) {
  const D = fin.filter(j => j.kind === "dput" || j.kind === "dget"); if (D.length) for (const j of D) { const m = DV.lot ||= { dput: [], dget: [] }; if (j.phase === "done") m[j.kind].push(j); }
  driveUp(); const mu = document.getElementById("mgUp"); if (mu) { const n = mu.cloneNode(false); n.append(mgUp()); morph(mu, n); if (D.some(j => j.kind === "dput")) driveAdminLoad(); }
  /* la page n'est redessinée que si la liste des installations a changé : avant, elle clignotait à chaque passage */
  const sig = FR.jobs.filter(j => j.kind === "dget" && jobLive(j)).map(j => j.key).sort().join(), moved = sig !== DV.sig; DV.sig = sig;
  if (FR.view === "srv" && (D.length || moved)) srvDraw();
  if (!D.length) return document.getElementById("drive") && moved ? driveDraw() : null;
  for (const k of ["dput", "dget"]) {
    const l = DV.lot?.[k] || []; if (!l.length || FR.jobs.some(j => j.kind === k && jobLive(j))) continue; DV.lot[k] = [];
    const put = k === "dput" ? l.filter(j => j.put) : [], lone = k === "dput" && l.every(j => j.share === false), pcs = put.length ? put.every(j => j.upd) ? "mis à jour sur ton PC" : "installé sur ton PC" : "";
    for (const j of l) if (j.put_err) toast(`« ${j.car} » n'a pas pu être installé sur ton PC : ${j.put_err}`, true);
    if (lone || put.length && l.length === 1) toast(l.length > 1 ? `${l.length} mods ${put.every(j => j.upd) ? "mis à jour" : "installés"} sur ton PC` : `« ${l[0].car} » : ${lone ? pcs : (l[0].same ? "déjà dans le groupe" : l[0].gupd ? "mis à jour dans le groupe" : "ajouté au groupe") + ", " + pcs}`);
    else toast(k === "dget" ? (l.length > 1 ? `${l.length} mods installés` : l[0].mod === "sound" ? `« ${l[0].car} » est dans « Mes sons ». Mets-le sur une voiture.` : l[0].mod === "preset" ? `« ${l[0].preset || l[0].car} » est dans tes presets` : `« ${l[0].car} » installée` + (l[0].preset ? `, avec le preset « ${l[0].preset} » dans ta liste` : "")) : l.length > 1 ? `${l.length} mods ajoutés au groupe` : l[0].same ? `« ${l[0].car} » est déjà dans le groupe` : `« ${l[0].car} » ${l[0].gupd ? "mise à jour dans le" : masc(l[0].mod) ? "ajouté au" : "ajoutée au"} groupe`);
    if (l.some(j => j.mod === "sound")) await sndLoad();
    if (k === "dget" && l.some(j => j.mod === "preset")) await prSync();
    const nosnd = k === "dget" ? l.filter(j => j.mod === "car").map(j => j.car_id) : [];
    if (k === "dget" && l.some(j => masc(j.mod) === false) || put.length) try { if (l.some(j => j.mod === "car")) { applyInit(await api("rescan")); if (l.some(j => j.preset)) S.presets = (await api("presets_auto")).presets; } FR.local = (await api("fr_sync", { upload: true })).local; DV.locAt = Date.now(); modSync(); } catch (e) { }
    for (const id of nosnd) if (isMute(carOf(id))) toast(`« ${carOf(id).name} » est livrée sans son. Mets-en un depuis sa carte dans « Mods ».`, true);
  }
  if (FR.view === "srv") { await frRefresh(); srvDraw(); }
  /* preset pris pour une voiture précise : il est là, on l'ouvre dessus */
  const T = DV.then, tj = T && D.find(j => j.key === "dget:" + T.id && !jobLive(j)); if (tj) { DV.then = null; const it = (DV.items || []).find(x => x.id === T.id), p = it && prMine(it), c = carOf(T.car); if (tj.phase === "done" && it?.kind === "sound" && c) { await sndSet(c, it.item, it.name); return; } if (tj.phase === "done" && p && c) return prUse(p, c); }
  if (S.page === "friends" && FR.view === "drive" && FR.gsel) { if (D.some(j => j.kind === "dput")) await driveLoad(FR.gsel); driveDraw(); }
}

/* ---------- admin : qui a acces, et la place sur le disque ---------- */
const DLV = [[0, "Aucun"], [1, "Installer"], [2, "Installer et ajouter"]];
const driveAccess = (u, get, after) => { const el = h("div", { class: "seg" }), d = () => el.replaceChildren(...DLV.map(([v, l]) => h("button", { class: get() === v ? "on" : "", "aria-pressed": get() === v ? "true" : "false", onclick: async () => { if (get() === v) return; try { if (await frCall("POST", "/v1/admin/drive/access", { name: u.name, level: v })) { after(v); d(); toast(v ? `${u.name} a accès aux mods partagés` : `${u.name} n'a plus accès aux mods partagés`); } } catch (e) { toast(/route inconnue/i.test(e.message) ? OLD_SRV : e.message, true); } } }, l))); d(); return el; };
async function driveAdminLoad() {
  const A = FR.admin; try { const r = await frCall("POST", "/v1/admin/drive"); if (r) { A.drive = r; A.driveOld = false; } } catch (e) { if (/route inconnue/i.test(e.message)) A.driveOld = true; else toast(e.message, true); }
  if (FR.view === "admin" && A.tab === "mods") admDraw();
}
/* la barre ne montre que les mods ; 100 % = ce qu'ils ont le droit d'occuper */
function driveGauge(D) {
  const sp = D.space, G = n => n >= 2 ** 30 ? String(Math.floor(n / 2 ** 30 * 10) / 10).replace(".", ",") + " Go" : n > 0 ? fmtSize(n) : "0 Mo";
  const keep = Math.max(sp.min_free || 0, (sp.total || 0) / 10), byDisk = Math.max(0, sp.free - keep), left = Math.max(0, sp.quota - sp.used), room = Math.min(left, byDisk), cap = Math.max(1, sp.used + room), tight = byDisk < left;
  const sum = k => D.mods.filter(m => m.kind === k).reduce((a, m) => a + m.size, 0), n = k => D.mods.filter(m => m.kind === k).length;
  /* le même fichier dans deux groupes ne prend la place qu'une fois : on ramène à ce qui est vraiment occupé */
  const c = sum("car"), t = sum("track"), so = sum("sound"), pr = sum("preset"), al = c + t + so + pr, z = al > sp.used && al ? sp.used / al : 1, up = Math.max(0, sp.used - al * z), full = room < 2 ** 30 / 2, pct = v => `width:${Math.max(0, 100 * v / cap).toFixed(3)}%`;
  const L = [["car", "Voitures", c * z, n("car")], ["track", "Maps", t * z, n("track")], ...(so ? [["sound", "Sons", so * z, n("sound")]] : []), ...(pr ? [["preset", "Presets", pr * z, n("preset")]] : []), ...(up > 2 ** 20 ? [["up", "Envois en cours", up, 0]] : [])];
  return fsec("Place pour les mods", null, h("div", { class: "mgp" + (full ? " full" : "") },
    h("div", { class: "mgpt" }, h("b", null, `${G(sp.used)} utilisés`), h("span", null, full && !room ? "Plus de place" : `Il reste ${G(room)}`)),
    h("div", { class: "mgpb", role: "img", "aria-label": `${G(sp.used)} utilisés sur ${G(tight ? cap : sp.quota)}` }, L.map(([k, , v]) => v > 0 ? h("i", { class: k, style: pct(v) }) : null)),
    h("div", { class: "mgpl" }, L.map(([k, l, v, q]) => h("span", null, h("i", { class: k }), l + (q ? ` (${q})` : ""), h("b", null, G(v)))), h("span", null, h("i"), "Libre", h("b", null, G(room))), h("span", { class: "tot" }, `Total : ${G(tight ? cap : sp.quota)}`, helpIcon("La place réservée aux mods de tous les groupes. Tu la règles dans « Place et nettoyage ».\nLe même mod dans deux groupes ne prend la place qu'une fois."))),
    tight ? h("p", { class: "note lvw" }, `Tu as réservé ${G(sp.quota)}, mais le disque du serveur n'a pas assez de place : ${G(sp.free)} libres, dont ${G(keep)} gardés pour qu'il reste stable.`) : full ? h("p", { class: "note lvw" }, "Supprime des mods, ou augmente la place réservée dans « Place et nettoyage ».") : null));
}
function driveAdminEl() {
  const A = FR.admin, D = A.drive, se = A.stats.settings; if (A.driveOld || !("drive_gb" in se)) return h("div", { class: "note" }, OLD_SRV); if (!D) { driveAdminLoad(); return h("div", { class: "note" }, "Chargement…"); }
  const q = h("input", { type: "text", placeholder: "Rechercher un joueur", value: A.dq || "", oninput: () => { A.dq = q.value; rows(); } }), list = h("div");
  const rows = () => { const t = (A.dq || "").trim().toLowerCase(), L = D.users.filter(u => !t || u.name.toLowerCase().includes(t)); list.replaceChildren(...(L.length ? L.map(u => h("div", { class: "srow", "data-u": u.name }, avatar(u.name, Date.now() / 1000 - u.last_seen < 120, true), h("div", { class: "l" }, u.name, h("small", null, u.mods ? `${modWord(u.mods)} · ${fmtSize(u.size)}` : "Aucun mod ajouté")), u.admin ? h("span", { class: "tag mod" }, "admin : tous les droits") : driveAccess(u, () => u.level, v => { u.level = v; }))) : [h("div", { class: "note" }, "Aucun joueur trouvé.")])); }; rows();
  return [
    fsec("Qui a accès", "Personne au départ, sauf toi. Sans accès, un joueur ne voit ni les mods partagés, ni les serveurs.", h("div", null, h("div", { class: "fx", style: "margin-bottom:8px" }, q), list))];
}

/* ---------- admin : gestionnaire de mods ---------- */
/* ce qui part de ce PC en ce moment : n'est dans la liste qu'une fois arrivé */
const mgUp = () => { const L = FR.jobs.filter(j => j.kind === "dput" && j.share !== false && jobLive(j)); return L.length ? h("div", { class: "dvup" }, h("div", null, L.map(j => h("div", null, h("b", null, `« ${j.car} » est en train d'arriver`), progressEl(j))))) : ""; };
function driveManager() {
  const A = FR.admin, D = A.drive, se = A.stats.settings; if (A.driveOld || !("drive_idle_days" in se)) return h("div", { class: "note" }, OLD_SRV); if (!D) { driveAdminLoad(); return h("div", { class: "note" }, "Chargement…"); }
  const M = A.mg ||= { q: "", grp: "", by: "", st: "", sort: "size", sel: new Set() }; for (const id of M.sel) if (!D.mods.some(m => m.id === id)) M.sel.delete(id);
  const list = h("div", { class: "mgl", onscroll: () => { M.top = list.scrollTop; } }), bar = h("div", { class: "mgbar" });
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
    bar.className = "mgbar" + (ids.length ? " on" : ""); bar.replaceChildren(h("label", { class: "ck" }, all, ids.length ? h("b", null, `${modWord(ids.length)} · ${fmtSize(S_.reduce((a, m) => a + m.size, 0))}`) : L.length ? `${modWord(L.length)} · ${fmtSize(L.reduce((a, m) => a + m.size, 0))}` : "0 mod"),
      ...(ids.length ? [h("button", { class: "btn danger", onclick: () => drop(ids) }, "Supprimer"), h("button", { class: "btn", onclick: () => plan(ids) }, "Programmer…"), S_.some(m => m.plan) ? h("button", { class: "btn", onclick: () => act("unplan", S_.filter(m => m.plan).map(m => m.id), {}, () => "Suppression annulée") }, "Annuler la date") : "",
        S_.every(m => m.keep) ? h("button", { class: "btn", onclick: () => act("unkeep", ids, {}, () => "Protection enlevée") }, "Ne plus protéger") : h("button", { class: "btn", title: "Jamais supprimé automatiquement", onclick: () => act("keep", ids, {}, n => `${modWord(n)} protégé${s(n)}`) }, "Protéger"), h("button", { class: "btn ghost", onclick: () => { M.sel.clear(); draw(); } }, "Désélectionner")] : []));
    list.replaceChildren(...(L.length ? L.slice(0, 400).map(m => h("label", { class: "mgr" + (M.sel.has(m.id) ? " on" : ""), "data-m": m.id }, h("input", { type: "checkbox", checked: M.sel.has(m.id), "aria-label": m.name, onchange: () => { M.sel.has(m.id) ? M.sel.delete(m.id) : M.sel.add(m.id); draw(); } }),
      h("div", { class: "l" }, h("b", null, m.name), h("small", null, `${KIND[m.kind] || "Mod"} · ${m.group} · ${m.by || "compte supprimé"} · ${ago(m.updated)}`)),
      h("div", { class: "mgs" }, m.keep ? h("span", { class: "tag" }, "Protégé") : m.del ? h("span", { class: "tag warn", title: hhmm(m.del) + (m.plan === m.del ? " · date choisie" : " · plus utilisé") }, "Supprimé " + inTime(m.del)) : null, h("small", { title: m.dl ? "Dernier téléchargement " + ago(m.used) : "" }, m.dl ? `${m.dl} téléchargement${s(m.dl)}` : "Jamais téléchargé")),
      h("span", { class: "mgz" }, fmtSize(m.size)))) : [h("div", { class: "note", style: "padding:14px" }, D.mods.length ? "Aucun mod ne correspond." : "Aucun mod sur le serveur pour l'instant.")]));
  };
  draw(); const top = M.top || 0; if (top) requestAnimationFrame(() => { list.scrollTop = top; });
  return [driveGauge(D),
    fsec("Mods", null, h("div", { class: "mg" }, h("div", { class: "dvtop" }, h("input", { type: "text", placeholder: "Rechercher un mod", value: M.q, oninput: e => { M.q = e.target.value; draw(); } }), pick("st", "Tous", [["car", "Voitures"], ["track", "Maps"], ["sound", "Sons"], ["preset", "Presets"], ["never", "Jamais téléchargés"], ["plan", "Bientôt supprimés"], ["keep", "Protégés"]]), pick("grp", "Tous les groupes", uniq("group").map(g => [g, g])), pick("by", "Tous les joueurs", uniq("by").map(g => [g || "?", g || "Compte supprimé"])),
      h("select", { "aria-label": "Trier", onchange: e => { M.sort = e.target.value; draw(); } }, [["size", "Plus lourds"], ["used", "Moins utilisés"], ["new", "Plus récents"], ["name", "Nom"]].map(([v, l]) => h("option", { value: v, selected: M.sort === v }, l)))), h("div", { id: "mgUp" }, mgUp()), bar, list)),
    fsec("Supprimés récemment", null, D.log?.length ? h("div", null, D.log.map(x => h("div", { class: "srow" }, h("div", { class: "l" }, x.name, h("small", null, `${x.group} · ${fmtSize(x.size)} · ${ago(x.at)}`)), h("span", { class: "note" }, cap(x.why))))) : h("div", { class: "note" }, "Rien pour l'instant."))];
}
/* admin : combien de place, et ce qui part tout seul */
function driveRules() {
  const A = FR.admin, D = A.drive, se = A.stats.settings, now = Date.now() / 1000; if (A.driveOld || !("drive_idle_days" in se)) return h("div", { class: "note" }, OLD_SRV); if (!D) { driveAdminLoad(); return h("div", { class: "note" }, "Chargement…"); }
  const cur = admVal("drive_idle_days"), days = h("select", { "aria-label": "Suppression des mods plus utilisés", "data-set": "drive_idle_days", onchange: async e => { const n = +e.target.value, k = n ? D.mods.filter(m => !m.keep && m.used + n * 86400 < now).length : 0; if (n && k && !await confirmBox("Suppression automatique", `${modWord(k)} ${k > 1 ? "sont déjà concernés" : "est déjà concerné"} : ${k > 1 ? "ils partiront" : "il partira"} 24 h après l'enregistrement. Protège ceux que tu veux garder.`, "D'accord")) { e.target.value = admVal("drive_idle_days"); return; } admPut("drive_idle_days", n); } },
    [...new Set([0, 14, 30, 60, 90, 180, cur])].sort((a, b) => a - b).map(n => h("option", { value: n, selected: cur === n }, n ? `Après ${n} jours` : "Jamais")));
  return [driveGauge(D),
    fsec("Place", null, h("div", null, admNum("drive_gb", "Pour tous les mods", "Go", 1, 4000, null, 5), admNum("drive_user_gb", "Par joueur", "Go", 1, 4000, null, 5), admNum("min_free_gb", "Toujours laissé libre sur le disque", "Go", 1, 500, "Les envois de voitures et les ajouts de mods s'arrêtent avant.", 1))),
    fsec("Nettoyage", "Un mod protégé ne part jamais.", h("div", null, admRow("drive_idle_days", "Supprimer les mods que plus personne ne télécharge", "La date s'affiche sur le mod avant.", days), admTog("drive_auto", "Faire de la place quand c'est plein", "Les mods les moins utilisés partent. Jamais ceux de moins de 3 jours.")))];
}

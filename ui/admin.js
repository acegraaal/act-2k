/* ================= administration du serveur d'amis =================
   Deux sortes de choses, jamais mélangées :
   - les réglages : rien ne part avant « Enregistrer », une seule barre pour tous ;
   - les actions (annonce, arrêt, suppression) : elles ont leur bouton et agissent tout de suite. */
const OLD_SRV = "Ton serveur est trop ancien pour cette fonction : installe la dernière version avec serveur.bat.";
/* proprietaire du serveur, ou admin qu'il a nomme (serveur ancien : un seul role) */
const isBoss = () => FR.me?.boss !== false;
const ADM = [["home", "Aperçu"], ["users", "Joueurs"], ["mods", "Mods partagés"], ["tx", "Transferts"], ["rules", "Règles"], ["upd", "Mises à jour"], ["maint", "Annonce et arrêt"], ["rep", "Rapports"]];
const admTabs = () => ADM.filter(t => isBoss() || !["rules", "upd", "maint"].includes(t[0]));
// un serveur plus ancien accepte la demande mais ignore ce qu'il ne connait pas : on ne dit pas « Enregistré »
const lacks = (se, body) => Object.keys(body).some(k => ({ maint_in_min: "maint_at", announce_hours: "announce_until" }[k] || k) in se === false);

async function frAdminLoad(what) {
  const A = FR.admin; let badge = false;
  try {
    const jobs = [], all = !what;
    if (all || what === "stats") jobs.push(frCall("POST", "/v1/admin/stats").then(r => { if (r) A.stats = r; }));
    if (all || what === "users") jobs.push(frCall("POST", "/v1/admin/users", { q: A.q || "" }).then(r => { if (r) A.users = r.users; }));
    if (all || what === "tx") jobs.push(frCall("POST", "/v1/admin/transfers").then(r => { if (r) { A.transfers = r.transfers; A.txLive = r.live ? { live: r.live, queue: r.queue || [] } : null; } }));
    // demande a part : un serveur plus ancien ne connait pas les rapports. Les ouvrir les marque comme lus.
    if (all || what === "rep") { const open = A.tab === "rep"; jobs.push(frCall("POST", "/v1/admin/reports", { seen: open }).then(r => { if (!r) return; A.reports = r; A.repOld = false; if (open && FR.me?.reports) { FR.me.reports = 0; badge = true; } }).catch(e => { if (/route inconnue/i.test(e.message)) A.repOld = true; else throw e; })); }
    await Promise.all(jobs);
  } catch (e) { toast(e.message, true); }
  if (S.page !== "friends" || FR.view !== "admin") return;
  if (badge) { frBadge(); admNav(); }
  /* la recherche d'un joueur ne redessine que la liste : le champ garde le curseur */
  if (what === "users" && A.tab === "users" && document.getElementById("admUsers")) return admUsers();
  admDraw();
}
/* redessine la page sans bouger : même défilement, même champ */
function admDraw() {
  const b = $(".adm-body"); if (!b) return renderMain();
  const t = b.scrollTop, k = b.contains(document.activeElement) ? document.activeElement.dataset.set : null, n = frAdminBody();
  b.replaceWith(n); n.scrollTop = t; if (k) n.querySelector(`[data-set="${k}"]`)?.focus({ preventScroll: true });
}
function admGo(k, sub) {
  const A = FR.admin; A.tab = k; A.user = null; if (sub) A.sub = sub; admNav(); const b = $(".adm-body"); if (!b) return renderMain(); const n = frAdminBody(); b.replaceWith(n);
  if (k === "rep" || k === "tx" || k === "users") frAdminLoad(k); if (k === "mods") driveAdminLoad();
}
function admNav() { const n = document.getElementById("admNav"); if (n) n.replaceChildren(...admNavEl()); }
const admNavEl = () => admTabs().map(([k, l]) => h("button", { class: FR.admin.tab === k ? "on" : "", "data-adm": k, "aria-current": FR.admin.tab === k ? "page" : null, onclick: () => admGo(k) }, l, k === "rep" && FR.me?.reports ? h("i", null, FR.me.reports) : null));
function frAdmin() {
  const A = FR.admin; A.tab = { features: "rules", drive: "mods" }[A.tab] || A.tab || "home"; if (!admTabs().some(t => t[0] === A.tab)) A.tab = "home";
  return h("div", { class: "frr adm" },
    h("div", { class: "hd" }, h("div", { style: "flex:1;min-width:0" }, h("h2", null, "Administration"), h("div", { class: "note" }, isBoss() ? "Ton serveur d'amis" : "Tu gères les joueurs, les mods et les rapports. Les réglages sont au propriétaire.")),
      h("button", { class: "btn ghost", onclick: () => { frAdminLoad(); if (A.tab === "mods") driveAdminLoad(); } }, IC_REFRESH(), "Actualiser"), frCloseBtn()),
    h("div", { class: "admw" }, h("nav", { id: "admNav", "aria-label": "Administration" }, admNavEl()), h("div", { class: "admc" }, frAdminBody(), admBar())));
}

/* ---------- réglages : brouillon + une barre « Enregistrer » ---------- */
const admVal = k => { const d = FR.admin.draft ||= {}; return k in d ? d[k] : FR.admin.stats.settings[k]; };
function admPut(k, v) {
  const d = FR.admin.draft ||= {}; if (v === FR.admin.stats.settings[k]) delete d[k]; else d[k] = v;
  document.querySelectorAll(`.srow[data-r="${k}"]`).forEach(r => r.classList.toggle("chg", k in d)); document.getElementById("admBar")?.draw();
}
function admBar() {
  const A = FR.admin, el = h("div", { id: "admBar", class: "admb" });
  el.draw = () => {
    const n = Object.keys(A.draft || {}).length; el.classList.toggle("on", n > 0);
    if (n) el.replaceChildren(h("span", null, n > 1 ? `${n} réglages modifiés` : "1 réglage modifié"), h("button", { class: "btn ghost", onclick: () => { A.draft = {}; el.draw(); admDraw(); } }, "Annuler"), h("button", { class: "btn primary", onclick: async e => { const b = e.currentTarget; b.disabled = true; await admSave({ ...A.draft }, true); b.disabled = false; } }, "Enregistrer"));
  };
  el.draw(); return el;
}
/* envoie au serveur, puis remet la page à jour sur place */
async function admSave(body, form) {
  const A = FR.admin, st = A.stats;
  try {
    const r = await frCall("POST", "/v1/admin/settings", body); if (!r) return toast(FR.maint || "Serveur injoignable.", true);
    const old = lacks(r.settings, body); st.settings = r.settings; st.storage = r.storage || st.storage; if (r.net) st.net = r.net; if (r.drive) st.drive = r.drive;
    if (form) for (const k of Object.keys(body)) if (A.draft[k] === body[k]) delete A.draft[k];
    toast(old ? OLD_SRV : "Enregistré", old); document.getElementById("admBar")?.draw(); admDraw(); if (A.tab === "mods") driveAdminLoad(); frRefresh(); return true;
  } catch (e) { toast(e.message, true); }
}
const admRow = (k, l, sub, ...x) => h("div", { class: "srow" + (k in (FR.admin.draft || {}) ? " chg" : ""), "data-r": k }, h("div", { class: "l" }, l, sub ? h("small", null, sub) : null), x);
const admTog = (k, l, sub) => { const el = admRow(k, l, sub, swt(!!admVal(k), e => admPut(k, e.target.checked))); el.querySelector("input").dataset.set = k; return el; };
/* un nombre : − et + (garder appuyé), ou on l'écrit. `zero` : ce que veut dire 0 */
function admNum(k, l, unit, min, max, sub, step = 1, zero, say) {
  const i = h("input", { type: "text", inputmode: "numeric", value: String(admVal(k)), "data-set": k, "aria-label": `${l}, en ${unit}` }), tip = h("small", { class: "now" });
  const hint = () => { const v = admVal(k); tip.textContent = v === 0 && zero ? zero : say ? say(v) || "" : ""; };
  const put = (v, w) => { v = Math.max(min, Math.min(max, Math.round(v))); if (w) i.value = String(v); admPut(k, v); hint(); };
  /* du cran vers le cran : 298 puis + donne 300 */
  const go = n => { const v = admVal(k); put(n > 0 ? (Math.floor(v / step) + n) * step : (Math.ceil(v / step) + n) * step, true); };
  i.addEventListener("input", () => { const t = i.value.replace(/\D/g, ""); if (t !== i.value) i.value = t; if (t) put(+t); });
  i.addEventListener("blur", () => { i.value = String(admVal(k)); });
  i.addEventListener("keydown", e => { if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); go((e.key === "ArrowUp" ? 1 : -1) * (e.shiftKey ? 10 : 1)); } else if (e.key === "Enter") document.querySelector("#admBar.on .btn.primary")?.click(); });
  let t = 0; const stop = () => { clearTimeout(t); t = 0; };
  const b = (c, d, w) => h("button", { type: "button", "aria-label": `${w} : ${l}`, onpointerdown: e => { if (e.button) return; e.preventDefault(); stop(); const el = e.currentTarget, run = ms => { if (!el.isConnected) return; go(d); t = setTimeout(run, ms, Math.max(60, ms * .9)); }; go(d); t = setTimeout(run, 450, 140); }, onpointerup: stop, onpointerleave: stop, onpointercancel: stop, onkeydown: e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); go(d); } } }, c);
  hint(); const el = admRow(k, l, sub, h("div", { class: "admn" }, b("−", -1, "Baisser"), i, b("+", 1, "Augmenter")), h("span", { class: "un" }, unit)); el.querySelector(".l").append(tip); return el;
}

/* ---------- pages ---------- */
const admDate = t => new Date(t * 1000).toLocaleString("fr-FR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
function frAdminBody() {
  const A = FR.admin, wrap = (...x) => h("div", { class: "bd fx adm-body" }, h("div", { class: "admp" }, x));
  if (!A.stats) return wrap(h("div", { class: "skel", style: "height:120px" }), h("div", { class: "skel", style: "height:200px" }));
  return wrap(({ home: admHome, users: admPlayers, mods: admMods, tx: admTx, rules: admRules, upd: admUpd, maint: admMaint, rep: frAdminReports }[A.tab] || admHome)());
}
/* le disque du serveur, et la part des voitures qui attendent */
function admDisk() {
  const sto = FR.admin.stats.storage, p = sto.total ? Math.round(100 * (sto.total - sto.free) / sto.total) : 0;
  return h("div", { class: "admd" }, h("div", { class: "pb big" }, h("i", { style: `width:${p}%;background:${p > 85 ? "var(--danger)" : "var(--accent)"}` })), h("div", { class: "note" }, `${fmtSize(sto.free)} libres sur ${fmtSize(sto.total)}`));
}
/* ce qui demande un geste, avec le bouton qui y mène */
function admTodo() {
  const A = FR.admin, st = A.stats, se = st.settings, sto = st.storage, L = [], add = (t, s, b, k, sub) => L.push(h("div", { class: "srow" }, h("div", { class: "l" }, t, s ? h("small", null, s) : null), b ? h("button", { class: "btn", onclick: () => admGo(k, sub) }, b) : null));
  if (se.maintenance) add("Le système d'amis est arrêté pour les joueurs", "Toi, tu gardes l'accès.", isBoss() ? "Voir" : null, "maint");
  if (se.maint_at > Date.now() / 1000) add("Maintenance programmée", "Elle commence le " + admDate(se.maint_at) + ".", isBoss() ? "Voir" : null, "maint");
  if (FR.me?.reports) add(FR.me.reports > 1 ? `${FR.me.reports} nouveaux rapports` : "Un nouveau rapport", null, "Lire", "rep");
  if (!sto.available) add("Les envois de voitures sont en pause", cap(sto.reason || ""), "Voir", "tx");
  const cut = [["chat_on", "discussion"], ["transfers_enabled", "envoi de voitures"], ["groups_on", "groupes"], ["friendreq_on", "demandes d'ami"], ["drive_on", "ajout de mods"], ["signup_on", "inscriptions"]].filter(([k]) => se[k] === false).map(x => x[1]);
  if (cut.length) add(cut.length > 1 ? "Fonctions coupées" : "Fonction coupée", cap(cut.join(", ")) + ".", isBoss() ? "Voir" : null, "rules");
  const w = admLink(); if (w) add("Le réseau du serveur est le frein", w, "Voir", "tx");
  return L;
}
/* la prise réseau du serveur : au-dessus de sa vitesse, le réglage ne sert à rien */
function admLink() {
  const { link: k, settings: se } = FR.admin.stats; if (!k?.mbit || k.wifi) return ""; const v = se.net_mbit || 1e9;
  return v > k.mbit ? `Sa prise réseau est à ${fmt(k.mbit)} Mbit/s, soit ${Math.round(k.mbit / 8 * .94)} Mo/s au mieux. ${k.mbit <= 100 ? "Un câble abîmé ou ancien bloque souvent à 100 : essaie un câble Cat 5e ou mieux, sur une prise 1 Gbit/s de la box." : ""}`.trim() : "";
}
function admHome() {
  const st = FR.admin.stats, todo = admTodo(), n = (v, l, sub) => h("div", null, h("b", null, fmt(v || 0)), h("span", null, l), sub ? h("small", null, sub) : null);
  return [
    fsec("À regarder", null, todo.length ? h("div", null, todo) : h("div", { class: "note" }, "Rien à signaler, tout tourne.")),
    fsec("Joueurs", null, h("div", { class: "admk" }, n(st.online, "en ligne"), n(st.active_7d, "venus cette semaine"), n(st.users, "inscrits", st.new_users_7d ? `+${st.new_users_7d} en 7 jours` : ""), n(st.messages_24h, "messages en 24 h"))),
    txLiveEl(),
    fsec("Disque", null, admDisk()),
    h("p", { class: "note", style: "margin:0" }, `Serveur ${st.version || "ancien"}`)];
}
function admUsers() {
  const el = document.getElementById("admUsers"); if (!el) return; const t = el.scrollTop; el.replaceChildren(...admUserRows()); el.scrollTop = t;
}
const admUserRows = () => { const A = FR.admin, L = A.users || []; return L.length ? L.map(u => h("div", { class: "urow" + (A.user?.name === u.name ? " on" : ""), onclick: () => frAdminUser(u.name) },
  avatar(u.name, Date.now() / 1000 - u.last_seen < 120, true),
  h("div", { class: "l" }, h("div", null, h("b", null, u.name), u.admin ? h("span", { class: "tag mod" }, u.boss ? "propriétaire" : "admin") : null, u.banned ? h("span", { class: "tag bad" }, "suspendu") : null, u.restrict ? h("span", { class: "tag warn" }, "limité") : null),
    h("small", null, `Vu ${ago(u.last_seen) || "jamais"}`)))) : [h("div", { class: "note", style: "padding:12px" }, A.users ? "Aucun joueur trouvé." : "Chargement…")]; };
function admPlayers() {
  const A = FR.admin, q = h("input", { type: "text", placeholder: "Chercher un joueur", value: A.q || "", "data-set": "q" }); let t = 0;
  q.addEventListener("input", () => { clearTimeout(t); t = setTimeout(() => { A.q = q.value.trim(); frAdminLoad("users"); }, 250); });
  return h("div", { class: "usplit" }, h("div", { class: "ucol" }, q, h("div", { class: "utab", id: "admUsers" }, admUserRows())), h("div", { class: "udet" }, A.user ? frAdminUserEl(A.user) : h("div", { class: "empty" }, "Choisis un joueur pour voir sa fiche.")));
}
async function frAdminUser(name) {
  try { const u = await frCall("POST", "/v1/admin/user", { name }); if (!u) return; FR.admin.user = u; } catch (e) { return toast(e.message, true); }
  const d = $(".udet"); if (d) { d.replaceChildren(frAdminUserEl(FR.admin.user)); admUsers(); } else admDraw();
}
/* mods : la liste, qui y a droit, et la place */
function admMods() {
  const A = FR.admin, subs = [["list", "Tous les mods"], ["acc", "Qui a accès"], ...(isBoss() ? [["set", "Place et nettoyage"]] : [])]; if (!subs.some(s => s[0] === A.sub)) A.sub = "list";
  return [h("div", { class: "seg admsub" }, subs.map(([k, l]) => h("button", { class: A.sub === k ? "on" : "", onclick: () => { A.sub = k; admGo("mods"); } }, l))), A.sub === "acc" ? driveAdminEl() : A.sub === "set" ? driveRules() : driveManager()];
}
function admTx() {
  const A = FR.admin, st = A.stats, se = st.settings, sto = st.storage, mo = v => v ? `soit ${Math.round(v / 8)} Mo/s à se partager` : "";
  return [txLiveEl(),
    isBoss() && "net_mbit" in se ? fsec("Vitesse", null, h("div", null,
      admNum("net_mbit", "Vitesse max des téléchargements", "Mbit/s", 0, 10000, null, 10, "Sans limite", mo),
      admNum("tx_slots", "Transferts en même temps", "max", 1, 20, "Les suivants attendent leur tour. Un même joueur en a 3 au plus.")),
      admLink() ? h("p", { class: "note lvw", style: "margin:0" }, admLink()) : null) : null,
    isBoss() && "net_mbit" in se ? fsec("Volume sur 24 h", "Protège ta connexion. Toi, tu n'es jamais limité.", h("div", null,
      admNum("user_day_gb", "Par joueur", "Go", 0, 10000, null, 5, "Sans limite"), admNum("all_day_gb", "Tous ensemble", "Go", 0, 100000, null, 10, "Sans limite")),
      st.net ? h("div", { class: "note" }, `Dernières 24 h : ${fmtSize(st.net.down)} téléchargés, ${fmtSize(st.net.up)} reçus.` + (st.net.top.length ? " Le plus : " + st.net.top.slice(0, 3).map(t => `${t.name} (${fmtSize(t.down + t.up)})`).join(", ") + "." : "")) : null) : null,
    fsec("Voitures en attente", "Envoyées à un ami, gardées sur le serveur jusqu'à ce qu'il les prenne.",
      isBoss() ? h("div", null, admNum("quota_gb", "Place réservée", "Go", 1, 500, `${fmtSize(sto.used)} occupés`, 5), admNum("transfer_cooldown_min", "Délai entre deux envois d'un joueur", "min", 0, 1440, null, 1, "Pas de délai")) : null,
      (A.transfers || []).length ? h("div", null, A.transfers.map(t => h("div", { class: "srow" },
        h("div", { class: "l" }, t.car_name, h("small", null, `${t.from} → ${t.to} · ${fmtSize(t.size)} · ${{ uploading: "envoi en cours", ready: "attend sa réponse", accepted: "acceptée, pas encore téléchargée", refused: "refusée" }[t.status] || t.status} · jusqu'au ${admDate(t.expires)}`)),
        h("button", { class: "btn ghost", onclick: async () => { if (await confirmBox("Supprimer l'envoi", `Supprimer « ${t.car_name} » du serveur ?`, "Supprimer")) { await frCall("POST", "/v1/admin/transfer/delete", { id: t.id }); frAdminLoad("tx"); } } }, "Supprimer")))) : h("div", { class: "note" }, "Aucune voiture en attente."))];
}
function admRules() {
  const se = FR.admin.stats.settings;
  return [
    fsec("Ce que les joueurs peuvent faire", "Coupé, c'est coupé pour tout le monde sauf toi.", h("div", null, "signup_on" in se ? admTog("signup_on", "S'inscrire", "Ceux qui ont déjà un compte ne voient aucune différence.") : null, admTog("friendreq_on", "Demander en ami"), admTog("chat_on", "Discuter"), admTog("groups_on", "Utiliser les groupes"), admTog("transfers_enabled", "Envoyer des voitures"), "drive_on" in se ? admTog("drive_on", "Ajouter des mods dans les groupes", "Coupé : ceux qui sont là restent installables.") : null)),
    fsec("Anti-spam", "Par joueur. Les admins ne sont pas limités.", h("div", null, admNum("msg_per_min", "Messages", "par min", 1, 600, null, 5), admNum("friendreq_per_hour", "Demandes d'ami", "par heure", 1, 500, null, 5)))];
}
/* ---------- mises à jour : qui a quoi, et l'installer chez qui on veut ---------- */
function admUpd() {
  const A = FR.admin, se = A.stats.settings, last = [APPV, S.update?.latest].filter(Boolean).sort(vcmp).pop(), want = () => A.upV || last, box = h("div"), all = h("div", { class: "btnrow" });
  const ver = h("input", { type: "text", value: want(), maxlength: 20, "data-set": "upv", "aria-label": "Version à installer", style: "width:100px;text-align:center", oninput: () => { const t = ver.value.trim(); A.upV = /^\d+\.\d+\.\d+$/.test(t) ? t : ""; draw(); } });
  const push = async (v, who, ok) => { try { const r = await frCall("POST", "/v1/admin/push", { version: v, ...(who ? { who } : {}) }); if (!r) return toast(FR.maint || "Serveur injoignable.", true); toast(ok); await load(); } catch (e) { toast(/route inconnue/i.test(e.message) ? OLD_SRV : e.message, true); } };
  const draw = () => {
    const U = A.upU; if (!U) return; const V = want(); if (U.length && !("app" in U[0])) return box.replaceChildren(h("div", { class: "note" }, OLD_SRV));
    const L = U.filter(u => !u.banned), due = u => u.push && vcmp(u.app || "0.0.0", u.push) < 0, late = L.filter(u => vcmp(u.app || "0.0.0", V) < 0), wait = L.filter(due);
    all.replaceChildren(h("button", { class: "btn primary", disabled: !late.length, onclick: async () => { if (await confirmBox("Installer chez tout le monde", `La ${V} s'installe tout de suite chez ceux qui ont l'app ouverte, et au prochain démarrage chez les autres. S'ils ont des changements pas appliqués, ils sont gardés dans un preset.`, "Installer")) push(V, null, "Demandé à tout le monde"); } }, "Installer chez tout le monde"), wait.length ? h("button", { class: "btn ghost", onclick: () => push("", null, "Plus rien n'est demandé") }, "Tout annuler") : "");
    morph(box, h("div", null, L.map(u => { const on = Date.now() / 1000 - u.last_seen < 120, d = due(u), old = vcmp(u.app || "0.0.0", V) < 0;
      return h("div", { class: "upu", "data-k": [u.name, d, old, V].join("|") }, h("div", { class: "l" }, u.name, h("small", { class: d ? "wait" : old ? "" : "ok" }, d ? on ? `Installe la ${u.push}…` : `Installera la ${u.push} en ouvrant l'app` : old ? on ? "En ligne" : "Vu " + (ago(u.last_seen) || "jamais") : "À jour")), h("span", { class: "v" }, u.app || "?"),
        d ? h("button", { class: "btn ghost", onclick: () => push("", [u.name], "Annulé pour " + u.name) }, "Annuler") : h("button", { class: "btn", disabled: !old, onclick: () => push(V, [u.name], "Demandé à " + u.name) }, "Installer")); })));
  };
  const load = async () => { const r = await frCall("POST", "/v1/admin/users", { q: "" }); if (r) { A.upU = r.users; if (box.isConnected) draw(); } };
  const tick = async () => { if (!box.isConnected) return; if (!document.hidden) await load().catch(() => {}); if (box.isConnected) setTimeout(tick, 4000); };
  draw(); setTimeout(tick, 30);
  const min = h("input", { type: "text", value: admVal("min_app") || "", "data-set": "min_app", style: "width:100px;text-align:center", maxlength: 20, "aria-label": "Version minimum" }); min.addEventListener("input", () => { const t = min.value.trim(); if (/^\d+\.\d+\.\d+$/.test(t)) admPut("min_app", t); });
  return [
    fsec("Installer une version chez les joueurs", "L'app ouverte se met à jour tout de suite, sans rien leur demander. Il faut déjà avoir la 2.11.30 ou plus récente.", h("div", { class: "srow" }, h("div", { class: "l" }, "Version", h("small", null, `Dernière connue : ${last}`)), ver), all, A.upU ? box : (box.append(h("div", { class: "note" }, "Chargement…")), box)),
    "min_app" in se ? fsec("Bloquer les vieilles versions", "En dessous, les amis sont coupés jusqu'à la mise à jour. Marche avec toutes les versions de l'app.", h("div", null, admRow("min_app", "Version minimum", null, h("div", { class: "btnrow" }, min, h("button", { class: "btn ghost", onclick: () => { min.value = want(); admPut("min_app", want()); } }, "Mettre la " + want()))))) : null];
}
function admMaint() {
  const A = FR.admin, st = A.stats, se = st.settings, down = () => se.maint_kind === "down", def = () => down() ? "Le système d'amis est momentanément indisponible. Réessaie un peu plus tard." : "Le système d'amis est en maintenance. Réessaie un peu plus tard.";
  const msg = h("textarea", { maxlength: 300, rows: 2, placeholder: "Ex : mise à jour du serveur, retour vers 22h", "data-set": "maintmsg" }); msg.value = A.msg ?? se.maintenance_msg ?? "";
  const gear = $("#setBtn svg").cloneNode(true); gear.setAttribute("width", "34"); gear.setAttribute("height", "34");
  const mp = h("p", { class: "mp" }, msg.value || def()), prev = h("div", { class: "mprev" }, h("div", { class: "card mcard", style: "animation:none" }, h("div", { class: "gear" }, gear), h("h2", null, down() ? "Momentanément indisponible" : "Maintenance en cours"), mp));
  msg.addEventListener("input", () => { A.msg = msg.value; mp.textContent = msg.value || def(); });
  const act = async b => { if (await admSave(b)) A.msg = undefined; }, old = ["maint_kind", "maint_at", "announce"].some(k => !(k in se)), at = se.maint_at || 0, soon = at > Date.now() / 1000;
  const min = h("select", { style: "width:auto", "aria-label": "Quand" }, [[0, "Maintenant"], ...("maint_at" in se ? [[5, "Dans 5 min"], [10, "Dans 10 min"], [15, "Dans 15 min"], [30, "Dans 30 min"], [60, "Dans 1 h"], [180, "Dans 3 h"]] : [])].map(([v, l]) => h("option", { value: v }, l)));
  const cutOff = async () => { const m = +min.value; if (m) return act({ maint_in_min: m, maintenance_msg: msg.value }); if (await confirmBox("Arrêter le système d'amis", "Les joueurs ne pourront plus discuter ni s'envoyer de voitures, jusqu'à ce que tu le rouvres. Le reste de leur app marche.", "Arrêter")) act({ maintenance: true, maintenance_msg: msg.value }); };
  return [old ? h("div", { class: "warnbox", id: "oldSrv" }, h("b", null, "Serveur à mettre à jour" + (st.version ? " (version " + st.version + ")" : "")), h("p", { style: "margin:4px 0 0" }, "Les annonces et la maintenance programmée demandent un serveur plus récent. Installe-le avec serveur.bat.")) : null,
    "announce" in se ? frAdminAnnounce(se, act) : null,
    fsec("Arrêter le système d'amis", "Pour une mise à jour ou un souci. Toi, tu gardes l'accès.",
      se.maintenance ? h("div", { class: "srow" }, h("div", { class: "l" }, h("b", null, "Arrêté en ce moment"), h("small", null, "Les joueurs voient l'écran ci-dessous.")), h("button", { class: "btn primary", onclick: () => act({ maintenance: false }) }, "Rouvrir"))
        : soon ? h("div", { class: "srow" }, h("div", { class: "l" }, h("b", null, "Prévu le " + admDate(at)), h("small", null, "Un compte à rebours s'affiche chez les joueurs.")), h("button", { class: "btn", onclick: () => act({ maint_in_min: 0 }) }, "Annuler")) : null,
      h("div", { class: "srow" }, h("div", { class: "l" }, "Écran affiché"), h("div", { class: "seg" }, [["maintenance", "Maintenance"], ["down", "Indisponible"]].map(([k, l]) => h("button", { class: (se.maint_kind || "maintenance") === k ? "on" : "", disabled: k === "down" && !("maint_kind" in se), onclick: () => admSave({ maint_kind: k }) }, l)))),
      h("div", { class: "fld" }, h("div", { class: "lb" }, "Message"), msg),
      se.maintenance ? h("div", { class: "btnrow" }, h("button", { class: "btn", onclick: () => act({ maintenance_msg: msg.value }) }, "Changer le message")) : h("div", { class: "btnrow" }, min, h("button", { class: "btn danger", onclick: cutOff }, soon ? "Reprogrammer" : "Arrêter")),
      h("details", { class: "orcode", style: "margin:0" }, h("summary", null, "Voir ce que voient les joueurs"), prev))];
}
function frAdminAnnounce(se, set) {
  const A = FR.admin, txt = h("textarea", { maxlength: 300, rows: 2, placeholder: "Ex : nouvelle map sur le serveur ce soir !", "data-set": "announce" }); txt.value = A.ann ?? se.announce ?? ""; txt.addEventListener("input", () => { A.ann = txt.value; });
  const dur = h("select", { style: "width:auto", "aria-label": "Durée" }, [[1, "1 heure"], [6, "6 heures"], [24, "24 heures"], [72, "3 jours"], [0, "Jusqu'à ce que je la retire"]].map(([v, l]) => h("option", { value: v, selected: v === 24 }, l)));
  const live = se.announce && (!se.announce_until || se.announce_until > Date.now() / 1000);
  return fsec("Annonce", "Un bandeau en haut de l'app de tous les joueurs. Chacun peut le masquer.",
    live ? h("div", { class: "srow" }, h("div", { class: "l" }, "« " + se.announce + " »", h("small", null, se.announce_until ? "Affichée jusqu'au " + admDate(se.announce_until) : "Affichée jusqu'à ce que tu la retires")),
      h("button", { class: "btn", onclick: () => { A.ann = undefined; set({ announce: "" }); } }, "Retirer")) : null,
    txt, h("div", { class: "btnrow" }, dur, h("button", { class: "btn primary", onclick: () => { const t = txt.value.trim(); if (!t) return toast("Écris l'annonce d'abord.", true); A.ann = undefined; set({ announce: t, announce_hours: +dur.value }); } }, live ? "Remplacer" : "Publier")));
}
/* ce qui passe par le serveur en ce moment, mis à jour tant que la page est ouverte */
function txLiveEl() {
  const A = FR.admin, box = h("div"), head = h("div", { class: "note" });
  const line = (t, wait) => { const p = Math.floor(100 * t.done / Math.max(1, t.size)); return h("div", { class: "srow", "data-k": [t.user, t.name, t.up, wait].join("|") }, h("div", { class: "l", style: "min-width:0" }, t.name || "mod retiré", h("small", null, [`${t.user} ${wait ? "attend son tour" : t.up ? "envoie" : "télécharge"}`, t.group ? "mods de « " + t.group + " »" : t.with ? (t.up ? "pour " : "de ") + t.with : "", wait ? "" : `${fmtSize(t.done)} sur ${fmtSize(t.size)}`, t.bps ? fmtSize(t.bps) + "/s" : "", t.bps ? "reste " + fmtEta((t.size - t.done) / t.bps) : ""].filter(Boolean).join(" · ")),
    wait ? null : h("div", { class: "txbar" }, h("i", { style: `width:${p}%` }))), wait ? null : h("b", null, p + " %")); };
  const draw = () => {
    if (!A.txLive) return box.replaceChildren(h("div", { class: "note" }, A.transfers ? OLD_SRV : "Chargement…")); const { live: L, queue: Q } = A.txLive, v = up => L.filter(t => t.up === up).reduce((a, t) => a + t.bps, 0), mb = n => `${fmtSize(n)}/s (${Math.round(n * 8 / 1e6)} Mbit/s)`;
    head.textContent = [v(false) ? mb(v(false)) + " en téléchargement" : "", v(true) ? mb(v(true)) + " en envoi" : ""].filter(Boolean).join(" · "); head.hidden = !head.textContent;
    morph(box, h("div", null, L.length || Q.length ? [...L.map(t => line(t)), ...Q.map(t => line(t, true))] : h("div", { class: "note" }, "Rien ne passe par le serveur.")));
  };
  const tick = async () => { if (!box.isConnected) return; if (!document.hidden) try { const r = await frCall("POST", "/v1/admin/transfers"); if (r?.live) { A.txLive = { live: r.live, queue: r.queue || [] }; if (box.isConnected) draw(); } } catch (e) { } if (box.isConnected) setTimeout(tick, 2000); };
  draw(); setTimeout(tick, 50); return fsec("En ce moment", null, h("div", null, box, head));
}
function frAdminReports() {
  const A = FR.admin, R = A.reports;
  if (A.repOld) return h("div", { class: "warnbox" }, OLD_SRV);
  if (!R) return h("div", { class: "skel", style: "height:90px" });
  const act = async (e, fn) => { const b = e.currentTarget; b.disabled = true; try { await fn(); } catch (x) { toast(x.message, true); } finally { b.disabled = false; } };
  return fsec("Rapports reçus", `${R.reports.length} rapport${R.reports.length > 1 ? "s" : ""} · ${fmtSize(R.used)} sur ${fmtSize(R.quota)}. Ils restent sur le serveur jusqu'à ce que tu les supprimes.`, R.reports.length ? h("div", { class: "reps" }, R.reports.map(r => h("div", { class: "rep" },
    h("div", { class: "reph" }, h("span", { class: "tag" + (r.seen ? "" : " mod") }, r.kind), h("b", null, r.from), h("small", null, [ago(r.created), r.app && "v" + r.app, r.car, fmtSize(r.size)].filter(Boolean).join(" · "))),
    h("p", null, r.text),
    h("div", { class: "btnrow" }, h("button", { class: "btn primary", onclick: e => act(e, async () => { const j = await api("fr_report_get", { id: r.id, from: r.from, sha: r.sha }); toast("Téléchargé : " + j.file); }) }, "Télécharger"),
      h("button", { class: "btn ghost", onclick: e => act(e, async () => { if (!await confirmBox("Supprimer le rapport", `Supprimer le rapport de ${r.from} du serveur ? Les copies déjà téléchargées restent sur ton PC.`, "Supprimer")) return; if (await frCall("POST", "/v1/admin/report/delete", { id: r.id })) frAdminLoad("rep"); }) }, "Supprimer")))))
    : h("div", { class: "note" }, "Aucun rapport pour l'instant."));
}

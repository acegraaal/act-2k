/* ---------- clic droit : le menu de l'app, a la place de celui du navigateur ---------- */
const ctxEl = h("div", { id: "ctx", role: "menu", hidden: true });
const ctxHide = () => { ctxEl.hidden = true; ctxEl.replaceChildren(); };
const modDir = (kind, id = "") => api("mod_dir", { kind, id }).catch(e => toast(e.message, true));
function ctxCar(c) {
  const fav = isFav(c.id), me = S.cur?.id === c.id;
  return [me ? null : ["Ouvrir", () => openCar(c.id)], ["Ouvrir le dossier", () => modDir("car", c.id)], ["Envoyer…", () => sendCarToFriend(c)], c.extra?.includes("son") ? ["Enlever le son", () => sndRestore(c)] : null, "-",
    [fav ? "Retirer des favorites" : "Ajouter aux favorites", () => toggleFav(c.id)], ["Copier le nom du dossier", () => copyText(c.id)]];
}
/* les boutons déjà affichés sur l'élément, tels quels */
const ctxBtns = (el, q) => [...el.querySelectorAll(q)].filter(b => !b.disabled).map(b => [b.textContent, () => b.click(), /^(Supprimer|Refuser)/.test(b.textContent)]);
function ctxMod(it) {
  const st = driveState(it), job = FR.jobs.find(j => j.key === "dget:" + it.id), live = job && jobLive(job), car = it.kind === "car" && carOf(it.item), snd = it.kind === "sound", pre = it.kind === "preset", here = car || (snd || pre) && st === "have" || it.kind === "track" && trackOf(it.item);
  return [live ? ["Annuler le téléchargement", () => api("fr_cancel", { key: job.key }).then(frJobsTick).catch(() => {})] : FR.offline ? null : !here ? [pre ? "Prendre dans mes presets" : "Installer", () => driveGet([it])] : st === "diff" ? ["Installer la version du groupe…", () => driveReplace(it)] : null,
    car ? ["Ouvrir", () => openCar(car.id)] : null, snd && here ? ["Mettre sur une voiture…", () => sndPut(it)] : null, pre ? ["Mettre sur une voiture…", () => prPut(it)] : null, snd && sndOn(it).length ? ["Enlever le son…", () => sndOff(it)] : null, here && !snd && !pre ? ["Ouvrir le dossier", () => modDir(it.kind, here.id)] : null, snd || pre ? null : ["Copier le nom du dossier", () => copyText(it.item)],
    ...(FR.offline ? [] : ["-", canPut(it) && !live && !snd && !pre && feat("drive") ? ["Mettre à jour…", () => drivePublish(it)] : null, it.kind === "car" && prOk() && driveLv() > 1 && feat("drive") ? ["Ajouter un preset…", () => prAdd(it)] : null, it.edit ? [it.note ? "Modifier la note…" : "Ajouter une note…", () => driveNote(it)] : null, it.edit && (snd || pre) && FR.me?.features?.drive_tips ? [pre ? "Changer la voiture prévue…" : "Conseiller des voitures…", () => driveTips(it)] : null, it.can ? ["Retirer du groupe…", () => driveDrop(it), true] : null])];
}
function ctxConv(d) {
  if (d.g) { const id = +d.g; return [["Ouvrir", () => frSelectGroup(id)], driveSee() ? ["Voir les mods", () => frSelectGroup(id, "drive")] : null, ["Voir les membres", () => frSelectGroup(id, "gmem")]]; }
  const f = FR.friends.find(x => x.name === d.f); if (!f) return null;
  return f.state === "friend" ? [["Envoyer un message", () => frSelect(f.name, "chat")], ["Voir le profil", () => frSelect(f.name, "prof")], ["Copier le pseudo", () => copyText(f.name)]] : [["Ouvrir", () => frSelect(f.name)], ["Copier le pseudo", () => copyText(f.name)]];
}
function ctxMsg(el) {
  const x = ((FR.gsel ? FR.gmsgs[FR.gsel] : FR.msgs[FR.sel]) || []).find(m => String(m.id) === el.dataset.id); if (!x) return null;
  const car = x.kind === "car" && carOf(x.content?.car_id || ""), del = el.querySelector(".mdel");
  return [typeof x.content === "string" && x.kind !== "askcol" ? ["Copier", () => copyText(x.content)] : null, car ? ["Ouvrir la voiture", () => openCar(car.id)] : null, car ? ["Ouvrir le dossier", () => modDir("car", car.id)] : null, del ? "-" : null, del ? ["Supprimer…", () => del.click(), true] : null];
}
/* champ de texte : couper, copier, coller */
function ctxText(t) {
  const pw = t.type === "password", a = t.selectionStart ?? 0, b = t.selectionEnd ?? 0, ro = t.readOnly || t.disabled, back = () => { t.focus(); try { t.setSelectionRange(a, b); } catch (e) { } };
  return [ro || pw || a === b ? null : ["Couper", () => { back(); document.execCommand("cut"); }], pw || a === b ? null : ["Copier", () => { back(); document.execCommand("copy"); }],
    ro ? null : ["Coller", async () => { try { const s = await navigator.clipboard.readText(); back(); if (s) document.execCommand("insertText", false, t.tagName === "TEXTAREA" ? s : s.replace(/[\r\n]+/g, " ")); } catch (e) { back(); toast("Utilise Ctrl+V pour coller.", true); } }],
    t.value ? ["Tout sélectionner", () => { t.focus(); t.select(); }] : null];
}
function ctxFor(t) {
  const at = q => t.closest(q); let e;
  if ((e = at("textarea,input")) && (e.tagName === "TEXTAREA" || /^(text|search|password|number|email|url)$/.test(e.type))) return ctxText(e);
  const s = getSelection(), txt = s && !s.isCollapsed && s.containsNode(t, true) ? s.toString().trim() : ""; if (txt) return [["Copier", () => copyText(txt)]];
  if ((e = at(".row[data-id],.cc[data-id]"))) { const c = S.cars.find(c => c.id === e.dataset.id); return c && ctxCar(c); }
  if ((e = at(".dvc[data-id]"))) { const i = (DV.items || []).find(i => String(i.id) === e.dataset.id); return i && ctxMod(i); }
  if ((e = at(".pmr"))) return ctxBtns(e, ".pma button");
  if ((e = at(".msg[data-id]"))) return ctxMsg(e);
  if ((e = at(".fi[data-f],.fi[data-g]"))) return ctxConv(e.dataset);
  if (at(".banner") && S.cur) { const c = S.cars.find(c => c.id === S.cur.id); return c && ctxCar(c); }
  if (at(".home:not(.ppage),#list")) return [["Actualiser la liste", () => $("#rescanBtn").click()], ["Ouvrir le dossier des voitures", () => modDir("car")]];
  if (at(".ppage")) return [["Importer…", importBox]];
  if (at("#drive")) { const a = $("#dvAdd"); return [a && !a.disabled ? ["Ajouter des mods…", () => a.click()] : null, FR.offline ? null : ["Actualiser", () => driveLoad(DV.g)], ["Ouvrir le dossier des maps", () => modDir("track")], ["Ouvrir le dossier des voitures", () => modDir("car")], ["Ouvrir mes anciennes versions", () => modDir("old")]]; }
  return null;
}
let ctxSeen = false;
function ctxShow(ev) {
  ctxSeen = true;
  ev.preventDefault(); if (ctxEl.contains(ev.target)) return;
  const t = ev.target instanceof Element ? ev.target : ev.target?.parentElement; ctxOpen(t && ctxFor(t), ev.clientX, ev.clientY);
}
/* le même menu, au clic droit ou sous un bouton « ⋯ » */
function ctxOpen(L, cx, cy, right) {
  ctxHide(); L = L?.filter(Boolean); if (!L?.some(x => x !== "-")) return;
  ctxEl.replaceChildren(...L.map((x, i) => x === "-" ? (i && i < L.length - 1 ? h("hr") : "") : h("button", { role: "menuitem", class: x[2] ? "bad" : "", onclick: () => { ctxHide(); x[1](); } }, x[0])));
  if (!ctxEl.isConnected) document.body.append(ctxEl); ctxEl.hidden = false; tipEl.style.display = "none";
  const z = parseFloat(document.documentElement.style.zoom) || 1, W = innerWidth / z, H = innerHeight / z, w = ctxEl.offsetWidth, hh = ctxEl.offsetHeight, x = cx / z - (right ? w : 0), y = cy / z;
  ctxEl.style.left = Math.max(6, x + w > W - 6 ? x - w : x) + "px"; ctxEl.style.top = Math.max(6, y + hh > H - 6 ? Math.min(y, H - 6) - hh : y) + "px";
}
document.addEventListener("contextmenu", ctxShow);
/* si la fenêtre n'envoie pas « contextmenu », le clic droit suffit */
document.addEventListener("pointerdown", e => { if (e.button === 2) ctxSeen = false; }, true);
document.addEventListener("mouseup", e => { if (e.button === 2) setTimeout(() => { if (!ctxSeen) ctxShow(e); }, 60); }, true);
document.addEventListener("pointerdown", e => { if (!ctxEl.hidden && !ctxEl.contains(e.target)) ctxHide(); }, true);
document.addEventListener("wheel", ctxHide, { capture: true, passive: true }); addEventListener("blur", ctxHide); addEventListener("resize", ctxHide);
document.addEventListener("mousedown", e => { if (ctxEl.contains(e.target)) e.preventDefault(); }, true); // le champ garde sa sélection
document.addEventListener("keydown", e => {
  if (ctxEl.hidden) return; const B = [...ctxEl.querySelectorAll("button")], i = B.indexOf(document.activeElement);
  if (e.key === "Escape") ctxHide(); else if (e.key === "ArrowDown") B[(i + 1) % B.length].focus(); else if (e.key === "ArrowUp") B[(i <= 0 ? B.length : i) - 1].focus(); else if ((e.key === "Enter" || e.key === " ") && i >= 0) return; else return ctxHide();
  e.preventDefault(); e.stopPropagation();
}, true);
/* touches du navigateur : pas d'impression, pas de rechargement de page ; F5 et Ctrl+R actualisent les voitures */
document.addEventListener("keydown", e => {
  const k = e.key.toLowerCase(), c = e.ctrlKey || e.metaKey;
  if (k === "f5" || c && k === "r") { e.preventDefault(); if (!e.repeat && !document.querySelector(".ov")) $("#rescanBtn")?.click(); }
  else if (c && ["p", "g", "j", "u"].includes(k) || k === "f7" || k === "f3") e.preventDefault();
});

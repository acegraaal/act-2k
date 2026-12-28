/* ---------- son de la voiture : zip ou voiture au choix, cockpit, volumes, petarades ---------- */
const isSoundFile = n => /\.(zip|7z|rar|bank)$/i.test(n), isGuids = n => /^guid.*\.txt$/i.test(n.split(/[\\/]/).pop());
const cap1 = t => t ? t[0].toUpperCase() + t.slice(1) : t;
/* fichiers deposes, dossiers compris (seulement ce qui concerne le son) */
async function droppedSound(dt) {
  const ent = [...(dt.items || [])].map(i => i.webkitGetAsEntry?.()).filter(Boolean), out = [];
  if (!ent.some(e => e.isDirectory)) return [...dt.files].filter(f => isSoundFile(f.name) || isGuids(f.name));
  const walk = async (e, d) => {
    if (d > 9 || out.length > 200) return;
    if (e.isFile) { if (/\.bank$/i.test(e.name) || isGuids(e.name) || d === 0 && isSoundFile(e.name)) { const f = await new Promise((ok, no) => e.file(ok, no)); f.at = e.fullPath.slice(1); out.push(f); } return; }
    const rd = e.createReader(); for (;;) { const l = await new Promise((ok, no) => rd.readEntries(ok, no)); if (!l.length) break; for (const x of l) await walk(x, d + 1); }
  };
  for (const e of ent) await walk(e, 0);
  return out;
}
async function sendSounds(files) {
  const total = files.reduce((n, f) => n + f.size, 0); if (total > 690e6) throw new Error("Trop gros : 690 Mo maximum à la fois.");
  const head = new TextEncoder().encode(JSON.stringify({ files: files.map(f => ({ name: f.at || f.name, size: f.size })) })), n = new Uint8Array(4); new DataView(n.buffer).setUint32(0, head.length, true);
  const r = await fetch("/api/sound_import", { method: "POST", headers: { "X-Token": TOKEN }, body: new Blob([n, head, ...files]) }), j = await r.json().catch(() => ({ error: "Réponse invalide" }));
  if (!r.ok) throw new Error(j.error || "Erreur " + r.status);
  return j.added;
}
/* installe ce qui vient d'arriver : direct s'il n'y a qu'un son, sinon on choisit */
async function putSound(added, id) {
  let k = added.length === 1 ? added[0] : added.find(a => a.from.toLowerCase() === id.toLowerCase());
  if (!k) k = await pickList("Quel son ?", added.map(a => ({ v: a, l: a.name, s: soundParts(a.events).join(", ") })));
  if (!k) return null;
  return api("sound_set", { id, do: "install", key: k.key });
}
/* zip lache n'importe ou dans la fenetre */
async function soundDrop(files) {
  const c = S.cur; if (!c) return toast("Ouvre d'abord la voiture qui doit recevoir ce son.", true);
  if (!files.length) return toast("Aucun son trouvé : il faut un zip, un 7z, un rar ou un .bank.", true);
  toast("Installation du son…");
  try { const r = await putSound(await sendSounds(files), c.id); if (r) setExtra(c.id, r.extra); if (r && S.cur?.id === c.id) { S.tab = "fx"; renderMain(); toast("Son installé. Relance la session pour l'entendre."); } } catch (e) { toast(cap1(e.message), true); }
}
/* quelles voitures ressemblent à ce son ? Le modèle compte (i20, fiesta, 208), puis la marque ; « rally », « r5 » ou l'année ne suffisent pas */
const SW_ALIAS = { vw: "volkswagen", merc: "mercedes", chevy: "chevrolet", lambo: "lamborghini", hyundaï: "hyundai", citroën: "citroen", mitsu: "mitsubishi", rallye: "rally", rally1: "rally", rally2: "rally", rally3: "rally", rally4: "rally", rally5: "rally" };
const SW_WEAK = /^(rally|gti|gtd|rs|amg|r[1-5]|rgt|wrc|cup|gt|gt[1-4]|gte|gtc|s[1-3]|s1600|s2000|n[1-5]|kit|kitcar|car|maxi|evo|sport|track|street|race|racing|drift|dtm|tcr|stage|tuned|tune|turbo|mk\d+|ph\d|v\d+|i\d|(19|20)\d\d|sound|sounds|son|sons|sfx|mod|mods|pack|new|the|by|and|of|for|ks|ac|assetto|corsa|edition|spec|public|final|real|hd|fmod|bank|zip)$/;
const sWords = t => [...new Set(low(t).normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/\b(rally|mk|stage|group) (\d)\b/g, "$1$2").split(/[^a-z0-9]+/).filter(w => w.length > 1).map(w => SW_ALIAS[w] || w))];
let sBrand = null, sBrandN = -1;
const sBrands = () => { if (sBrandN !== S.cars.length) { sBrandN = S.cars.length; sBrand = new Set(S.cars.flatMap(c => sWords(c.brand || ""))); } return sBrand; };
/* « i20 » et « i20n » : même modèle. « 208 » et « 2008 » : non */
const sSame = (a, b) => a === b || a.length > 2 && b.startsWith(a) && /^[a-z]{1,2}$/.test(b.slice(a.length)) && /\d$/.test(a) || b.length > 2 && a.startsWith(b) && /^[a-z]{1,2}$/.test(a.slice(b.length)) && /\d$/.test(b);
/* 3 : la voiture du son, 2 : même modèle, 1 : même marque, 0 : rien */
function soundFit(name, from, car) {
  if (from && low(from) === low(car.id)) return { lv: 3, n: 99 };
  const B = sBrands(), A = sWords(name + " " + (from || "").replace(/_/g, " ")), C = sWords(car.name + " " + car.id.replace(/_/g, " ") + " " + (car.brand || "")); let model = 0, brand = 0, weak = 0;
  for (const w of A) { if (!C.some(x => sSame(w, x))) continue; if (B.has(w)) brand++; else if (SW_WEAK.test(w)) weak++; else model++; }
  // une autre marque connue dans le nom du son : ce n'est pas le même modèle
  const other = A.some(w => B.has(w)) && !brand;
  return { lv: model && !other ? 2 : brand ? 1 : 0, n: model * 10 + brand * 3 + weak };
}
/* voitures à proposer pour un son : celles du même modèle, à défaut celles de la marque, puis toutes */
function soundCars(name, from, cars, tips, by, best3) {
  const T = new Set((tips || []).map(t => low(t.id))), said = cars.filter(c => T.has(low(c.id))), R = cars.filter(c => !T.has(low(c.id))).map(c => ({ c, f: soundFit(name, from, c) })), top = R.some(r => r.f.lv > 1) ? 2 : 1, fav = r => isFav(r.c.id) ? 1 : 0;
  const best = R.filter(r => r.f.lv >= top).sort((a, b) => b.f.lv - a.f.lv || b.f.n - a.f.n || fav(b) - fav(a) || a.c.name.localeCompare(b.c.name)), on = new Set(best.map(r => r.c.id));
  const rest = R.filter(r => !on.has(r.c.id)).sort((a, b) => fav(b) - fav(a) || a.c.name.localeCompare(b.c.name));
  const row = g => r => ({ v: r.c, l: r.c.name, k: r.c.id + " " + (r.c.brand || ""), car: r.c.id, g });
  return [...said.map(c => row(by ? `Conseillées par ${by}` : "Conseillées par l'auteur")({ c })), ...best.map(row(top > 1 ? best3 || "Conseillées pour ce son" : "De la même marque")), ...rest.map(row(best.length || said.length ? "Toutes les autres" : ""))];
}
function pickList(title, rows, search) {
  return new Promise(res => {
    let got = null; const list = h("div", { class: "cpick" + (search ? " big" : "") }), q = h("input", { type: "text", placeholder: "Rechercher…", oninput: () => draw() });
    const draw = () => { const t = q.value.trim().toLowerCase(), L = rows.filter(r => !t || (r.l + " " + (r.s || "") + " " + (r.k || "")).toLowerCase().includes(t)); let g = ""; list.replaceChildren(...(L.length ? L.slice(0, 200).flatMap(r => [r.g && r.g !== g ? h("div", { class: "cpg" }, g = r.g) : null, h("button", { class: "row", onclick: () => { got = r.v; list.closest(".ov").close(null); } }, r.car ? carThumb(r.car, r.l, "sm") : null, h("span", null, r.l, r.s ? h("small", { class: "note", style: "display:block" }, r.s) : null))]).filter(Boolean) : [h("div", { class: "note" }, "Aucun résultat.")])); };
    draw();
    modal({ title, scroll: true, body: [search ? h("div", { class: "fx" }, q) : null, list], actions: [{ label: "Annuler", kind: "ghost", value: null }] }).then(() => res(got));
    if (search) q.focus();
  });
}
const SPARTS = [["engine", "Moteur"], ["turbo", "Turbo"], ["backfire", "Pétarades"], ["transmission", "Transmission"], ["gear", "Boîte"], ["limiter", "Rupteur"], ["traction_control", "Antipatinage"], ["horn", "Klaxon"]];
const soundParts = ev => SPARTS.filter(([k]) => ev.some(e => e.startsWith(k))).map(x => x[1]);
const SVOL = [["engine_ext", "Moteur, vu de dehors", "engine_ext"], ["engine_int", "Moteur, dans le cockpit", "engine_int"], ["turbo", "Turbo", "turbo"], ["backfire", "Pétarades", "backfire"], ["trans", "Sifflement de la transmission", "transmission"],
  ["gear", "Passage des vitesses", "gear"], ["limiter", "Rupteur", "limiter"], ["tc", "Antipatinage", "traction_control"], ["skid", "Crissement des pneus"], ["wheel", "Roulement des pneus"], ["wind", "Vent"], ["body", "Bruits et chocs de caisse"], ["horn", "Klaxon", "horn"]];

function soundCard(id) {
  const box = h("div", null, h("div", { class: "note" }, "Chargement…")); let I = null, more = false, busy = false, dl = null, timer = 0;
  const alive = () => box.isConnected && S.cur?.id === id;
  /* une seule action a la fois ; la carte se redessine avec le vrai etat du disque */
  const run = async (f, ok) => {
    if (busy) return; busy = true; box.classList.add("wait");
    try { const r = await f(); if (r) { I = r; setExtra(id, r.extra); if (ok) toast(ok); } } catch (e) { toast(cap1(e.message), true); } finally { busy = false; box.classList.remove("wait"); if (alive()) draw(); }
  };
  const OK = "Son installé. Relance la session pour l'entendre.", take = files => run(async () => { const a = await sendSounds(files); return putSound(a, id); }, OK);
  const file = h("input", { type: "file", multiple: true, accept: ".zip,.7z,.rar,.bank,.txt", style: "display:none", onchange: e => { const f = [...e.target.files]; e.target.value = ""; if (f.length) take(f); } });
  const fromCar = async () => {
    let ids; try { ids = new Set((await api("sound_cars")).cars); } catch (e) { return toast(cap1(e.message), true); }
    const rows = S.cars.filter(c => c.id !== id && ids.has(c.id)).map(c => ({ v: c, l: c.name, k: c.id, car: c.id })); if (!rows.length) return toast("Aucune autre voiture avec son propre son.", true);
    const c = await pickList("Prendre le son de quelle voiture ?", rows, true); if (c) run(() => api("sound_set", { id, do: "car", from: c.id }), OK);
  };
  const myList = async () => {
    let done; const list = h("div", { class: "cpick" }), use = x => { done = x; list.closest(".ov").close(null); };
    // ceux qui vont à cette voiture d'abord
    const me = S.cars.find(c => c.id === id), fit = x => me ? soundFit(x.name, x.from, me) : { lv: 0, n: 0 }, sorted = () => I.lib.map((x, i) => ({ x, i, f: fit(x) })).sort((a, b) => (b.f.lv > 1 ? b.f.lv * 100 + b.f.n : 0) - (a.f.lv > 1 ? a.f.lv * 100 + a.f.n : 0) || a.i - b.i);
    const dr = () => list.replaceChildren(...(I.lib.length ? sorted().map(({ x, f }) => h("div", { class: "slib" }, h("div", null, h("b", null, x.name, f.lv > 1 ? h("span", { class: "tag", style: "margin-left:8px" }, "Conseillé") : null), h("small", { class: "note" }, [soundParts(x.events).join(", "), fmtSize(x.size)].filter(Boolean).join(" · "))),
      h("button", { class: "btn primary", onclick: () => use(x) }, "Mettre"), h("button", { class: "btn ghost", onclick: async () => {
        const inp = h("input", { type: "text", value: x.name, maxlength: 80, "data-auto": "1" }), p = modal({ title: "Renommer le son", body: [h("div", { class: "fx" }, inp)], actions: [{ label: "Annuler", kind: "ghost", value: false }, { label: "Renommer", kind: "primary", value: true }] });
        inp.focus(); inp.select(); if (!await p || !inp.value.trim()) return; try { I.lib = (await api("sound_rename", { key: x.key, name: inp.value })).lib; } catch (e) { toast(cap1(e.message), true); } dr();
      } }, "Renommer"), h("button", { class: "btn ghost", onclick: async () => { if (!await confirmBox("Supprimer ce son", `Retirer « ${x.name} » de ta liste ? Les voitures qui l'ont déjà le gardent.`, "Supprimer")) return; try { I.lib = (await api("sound_delete", { key: x.key })).lib; } catch (e) { toast(cap1(e.message), true); } dr(); } }, "Supprimer"))) : [h("div", { class: "note" }, "Aucun son pour l'instant.")]));
    dr(); await modal({ title: "Mes sons", scroll: true, body: [list], actions: [{ label: "Fermer", kind: "ghost", value: null }] });
    if (done) run(() => api("sound_set", { id, do: "install", key: done.key }), OK); else draw();
  };
  const drop = h("div", { class: "sdrop", role: "button", tabindex: 0, onclick: () => file.click(), onkeydown: e => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); file.click(); } } }, h("b", null, "Dépose le zip du son ici"), h("span", null, "ou clique pour le choisir. zip, 7z, rar, ou .bank avec son GUIDs.txt"));
  /* volumes : enregistres tout seuls quand on lache le curseur */
  const volume = v => { clearTimeout(timer); timer = setTimeout(async () => { try { const r = await api("sound_set", { id, do: "volume", vol: v }); if (I) I.vol = r.vol; setExtra(id, r.extra); toast("Volume enregistré. Relance la session pour l'entendre."); } catch (e) { toast(cap1(e.message), true); } }, 500); };
  const vols = () => {
    const V = { ...I.vol }, all = h("div", { class: "svol" });
    const rows = SVOL.slice(0, more ? 99 : 5).map(([k, l, ev]) => {
      const none = ev && I.events.length && !I.events.some(e => e.startsWith(ev)), v = Math.round((V[k] ?? 1) * 100), out = h("span", { class: "gv" }, none ? "absent" : v + " %");
      return h("div", { class: "vrow" + (none ? " off" : ""), title: none ? "Ce son n'a pas ce bruit" : null }, h("span", null, l), rf(h("input", { type: "range", min: 0, max: 300, step: 5, value: v, disabled: none || !I.csp, "aria-label": "Volume : " + l, oninput: e => { out.textContent = e.target.value + " %"; }, onchange: e => { V[k] = e.target.value / 100; I.vol = { ...V }; volume(V); draw(); }, ondblclick: e => { e.target.value = 100; out.textContent = "100 %"; V[k] = 1; I.vol = { ...V }; volume(V); draw(); } }), x => [x + " %", x === 100 ? "origine" : ""]), out);
    });
    all.append(...rows, h("div", { class: "btnrow" }, h("button", { class: "chipb", onclick: () => { more = !more; draw(); } }, more ? "Moins de volumes" : "Plus de volumes"), Object.values(V).some(x => Math.abs(x - 1) > .001) ? h("button", { class: "chipb", onclick: () => { I.vol = {}; volume({}); draw(); } }, "Tout remettre à 100 %") : ""));
    return all;
  };
  /* petarades : dans les fichiers de la voiture, donc a appliquer comme un reglage */
  const pops = () => {
    const P = I.pops, F = P?.file, L = I.limiter || 7000; if (!P || S.online) return h("p", { class: "note", style: "margin:0" }, S.online ? "Remets « Tunes actifs » pour les régler." : S.cur.unreadable ? "Voiture protégée : impossible de les régler." : "Ce mod n'a pas le fichier qui les déclenche (sounds.ini).");
    const cur = k => nm(getIni(F, "BACKFIRE", k)) ?? P.base[k] ?? null, set = o => { for (const k of ["MAXGAS", "TRIGGERGAS", "MINRPM", "MAXRPM"]) if (!o || o[k] === undefined || o[k] === P.base[k]) delIni(F, "BACKFIRE", k); else setIni(F, "BACKFIRE", k, String(o[k])); renderFooter(); };
    const r = x => Math.round(L * x / 100) * 100, top = Math.max(P.base.MAXRPM ?? 0, r(1.3)), M = { orig: null, less: { MAXGAS: .05, TRIGGERGAS: .9, MINRPM: r(.8), MAXRPM: top }, more: { MAXGAS: .4, TRIGGERGAS: .5, MINRPM: r(.45), MAXRPM: top }, max: { MAXGAS: .8, TRIGGERGAS: .2, MINRPM: r(.25), MAXRPM: top } };
    const same = m => m && Object.keys(m).every(k => cur(k) === m[k]), is = ["MAXGAS", "TRIGGERGAS", "MINRPM", "MAXRPM"].every(k => (getIni(F, "BACKFIRE", k) ?? null) === null) ? "orig" : Object.keys(M).find(k => same(M[k])) || "";
    const slide = (k, l, min, max, step, txt) => { const v = cur(k) ?? min, out = h("span", { class: "gv" }, txt(v)); return h("div", { class: "vrow" }, h("span", null, l), rf(h("input", { type: "range", min, max, step, value: v, "aria-label": l, oninput: e => { out.textContent = txt(+e.target.value); }, onchange: e => { setIni(F, "BACKFIRE", k, e.target.value); renderFooter(); draw(); } }), txt), out); };
    return h("div", null, h("div", { class: "seg" }, [["orig", "Origine"], ["less", "Rares"], ["more", "Souvent"], ["max", "Tout le temps"]].map(([k, l]) => h("button", { class: is === k ? "on" : "", "aria-pressed": is === k ? "true" : "false", onclick: () => { set(M[k]); draw(); toast(k === "orig" ? "Pétarades d'origine" : "Pétarades changées. Il reste à appliquer."); } }, l))),
      is === "orig" ? null : h("div", { class: "svol", style: "margin-top:10px" }, slide("MINRPM", "À partir de", 1000, Math.max(9000, r(1.1)), 100, v => fmt(v) + " tr/min"), slide("MAXGAS", "Pédale maxi pour péter", 0, 1, .05, v => Math.round(v * 100) + " %"), slide("TRIGGERGAS", "Pédale à dépasser avant", 0, 1, .05, v => Math.round(v * 100) + " %")));
  };
  const sec = (t, help, ...kids) => h("div", { class: "ssec" }, h("h4", null, t, help ? helpIcon(help) : null), ...kids);
  const draw = () => {
    const c = I.custom, parts = soundParts(I.events), gap = I.from_limiter && I.limiter && Math.abs(I.from_limiter / I.limiter - 1) > .15;
    box.replaceChildren(
      h("div", { class: "scols" },
        h("div", null,
          h("div", { class: "snow" + (c ? " on" : "") }, h("div", null, h("b", null, c ? c.name || "Son ajouté" : I.bank ? "Son d'origine" : "Cette voiture n'a pas de son"), parts.length ? h("small", { class: "note" }, parts.join(", ")) : ""),
            c || I.cabin || Object.keys(I.vol).length ? h("button", { class: "btn", title: "Remet le son livré avec la voiture et tous les volumes à 100 %", onclick: async () => { const c0 = S.cars.find(x => x.id === id); if (c && c0?.nosnd && !await sndLast(c0)) return; run(() => api("sound_set", { id, do: "restore" }), c && c0?.nosnd ? "Son enlevé" : "Son d'origine remis"); } }, c ? "Enlever ce son" : "Son d'origine") : ""),
          gap ? h("p", { class: "note" }, `Ce son vient d'un moteur qui monte à ${fmt(I.from_limiter)} tr/min, le tien coupe à ${fmt(I.limiter)}. Il peut sonner trop grave ou trop aigu.`) : "",
          drop, file,
          dl?.length ? h("div", { class: "sdl" }, h("small", { class: "note" }, "Trouvé dans tes téléchargements"), dl.map(n => h("div", { class: "slib" }, h("div", null, h("b", null, n)), h("button", { class: "btn primary", onclick: () => run(async () => { const a = (await api("sound_get", { name: n })).added, r = await putSound(a, id); if (r) { (S.dlSeen ||= []).push(n); dl = dl.filter(x => x !== n); } return r; }, OK) }, "Installer")))) : "",
          h("div", { class: "btnrow", style: "margin-top:10px" }, h("button", { class: "btn", onclick: fromCar }, "Son d'une autre voiture"), I.lib.length ? h("button", { class: "btn", onclick: myList }, `Mes sons (${I.lib.length})`) : "", h("button", { class: "btn ghost", title: "Ouvre la recherche dans ton navigateur. Télécharge, puis reviens ici.", onclick: () => api("sound_search", { id }).catch(e => toast(cap1(e.message), true)) }, "Chercher un son")),
          sec("Ce que tu entends", "Beaucoup de voitures ont deux sons : un dehors, un plus étouffé dans le cockpit.\n• Normal : chacun à sa place.\n• Dehors partout : tu entends l'échappement même au volant.\n• Cockpit partout : le son de l'intérieur, même en vue extérieure.",
            h("div", { class: "seg" }, [["", "Normal"], ["ext", "Dehors partout"], ["int", "Cockpit partout"]].map(([k, l]) => h("button", { class: I.cabin === k ? "on" : "", disabled: !I.events.length, "aria-pressed": I.cabin === k ? "true" : "false", onclick: () => { if (I.cabin !== k) run(() => api("sound_set", { id, do: "cabin", mode: k }), "Enregistré. Relance la session pour l'entendre."); } }, l)))),
          sec("Pétarades", "Les « pops » à l'échappement quand tu lèves le pied.\n• À partir de : le régime moteur minimum.\n• Pédale maxi pour péter : il faut être en dessous. Plus haut, ça pète même sans lever complètement.\n• Pédale à dépasser avant : il faut avoir accéléré au moins autant.\nÇa change les fichiers de la voiture : clique ensuite sur « Appliquer à la voiture ». Sur un serveur, il faut que tout le monde ait les mêmes réglages.", pops())),
        h("div", null, sec("Volumes", "Le volume de chaque bruit, pour cette voiture seulement.\n100 % : comme le mod l'a prévu. 0 % : coupé.\nDouble-clic sur un curseur pour revenir à 100 %.\nIl faut Custom Shaders Patch. Ça s'enregistre tout seul et ça ne change rien pour les serveurs.", I.csp ? "" : h("p", { class: "note", style: "margin:0 0 8px" }, "Il faut Custom Shaders Patch pour régler les volumes."), vols()))));
  };
  api("sound", { id }).then(r => { I = r; setExtra(id, r.extra); if (alive()) draw(); }).catch(e => { box.firstChild.textContent = e.message; });
  /* un son telecharge pendant que la carte est ouverte apparait tout seul */
  const look = async () => { try { const seen = new Set([...(S.dlSeen || []), ...(I?.lib || []).map(x => x.name)]), f = (await api("sound_downloads")).files.filter(n => !seen.has(n) && !seen.has(n.replace(/\.[^.]+$/, "").replace(/[_+]/g, " ").replace(/\s+/g, " ").trim())); if (alive() && !busy && JSON.stringify(f) !== JSON.stringify(dl)) { dl = f; if (I && !box.querySelector("input[type=range]:active")) draw(); } } catch (e) { } };
  const back = () => { if (!alive()) return window.removeEventListener("focus", back); look(); };
  setTimeout(() => { if (alive()) { look(); window.addEventListener("focus", back); } }, 50);
  return h("div", { class: "card snd", id: "sndCard" }, h("h3", null, "Son", helpIcon("Change le son de cette voiture.\n• Zip : dépose le mod tel que tu l'as téléchargé. L'app trouve les bons fichiers et les adapte à ta voiture.\n• Autre voiture : prend le son d'une voiture que tu as déjà.\n• Son d'origine : revient en un clic, l'original est toujours gardé.\nÇa marche aussi sur les voitures protégées. Toi seul entends ce son, et tu peux le joindre quand tu envoies la voiture à un ami.\nConseil : ferme la session en cours avant de changer un son.")), h("div", { class: "body", style: "padding:14px" }, box));
}

/* ---------- signaler un bug, donner son avis ---------- */
// derniers messages d'erreur, gardes en memoire pour le rapport
const ERRS = [], noteErr = m => { ERRS.push(new Date().toLocaleTimeString("fr-FR") + " · " + String(m).slice(0, 600)); if (ERRS.length > 30) ERRS.shift(); };
window.addEventListener("error", e => noteErr(`${e.message} (ligne ${e.lineno}:${e.colno})`));
window.addEventListener("unhandledrejection", e => noteErr(e.reason?.stack || e.reason));
const BUG_KINDS = [["Bug", "Un bug", "Qu'est-ce qui se passe ? Tu faisais quoi juste avant ?"], ["Avis", "Un avis", "Ce que tu aimes, ce qui te gêne…"], ["Idée", "Une idée", "Ce que tu voudrais voir dans l'app…"]];
const BUG_MAX = 1e8, fSize = n => n < 1e6 ? Math.max(1, Math.round(n / 1e3)) + " Ko" : (n / 1e6).toFixed(1).replace(".", ",") + " Mo";
function bugBox() {
  if (document.querySelector(".bugb")) return;
  // le brouillon reste tant que l'app est ouverte
  const D = S.bug ||= { kind: "Bug", text: "", files: [], logs: false };
  const box = h("div", { class: "bugb" }), pick = h("input", { type: "file", multiple: true, style: "display:none", onchange: () => { add(pick.files); pick.value = ""; } });
  const ta = h("textarea", { maxlength: 20000, "aria-label": "Ton message", value: D.text, oninput: () => { D.text = ta.value; go.disabled = !D.text.trim(); } });
  // connecte : le rapport part directement ; sinon l'app cree un fichier a transmettre
  const mode = () => {
    const on = !!FR.st?.logged; go.textContent = on ? "Envoyer" : "Créer le rapport";
    who.replaceChildren(...(on ? ["Le rapport va directement à la personne qui gère l'app. Les autres joueurs ne le voient pas."] : ["Pour l'envoyer directement, ", h("button", { class: "lnk", onclick: () => { document.querySelector(".ov")?.close(null); goFriends(); } }, "connecte-toi dans Social"), ". Sinon l'app crée un fichier à transmettre toi-même."]));
  };
  const list = h("div", { class: "bugf" }), kinds = h("div", { class: "seg" }), logs = h("label", { class: "ck" });
  const go = h("button", { class: "btn primary", onclick: () => send() }), who = h("div", { class: "bugi" });
  const add = fs => {
    for (const f of fs) {
      if (/\.(exe|dll|bat|cmd|com|msi|msix|ps1|vb[se]|jse?|wsf|scr|pif|lnk|reg|hta|cpl|jar|url)$/i.test(f.name)) { toast(f.name + " : les programmes ne sont pas acceptés.", true); continue; }
      if (D.files.length >= 20) { toast("20 fichiers au maximum.", true); break; }
      if (D.files.reduce((a, x) => a + x.size, f.size) > BUG_MAX) { toast(f.name + " : 100 Mo au maximum en tout.", true); continue; }
      if (!D.files.some(x => x.name === f.name && x.size === f.size && x.lastModified === f.lastModified)) D.files.push(f);
    }
    draw();
  };
  const draw = () => {
    kinds.replaceChildren(...BUG_KINDS.map(([k, l]) => h("button", { class: D.kind === k ? "on" : "", onclick: () => { D.kind = k; draw(); } }, l)));
    ta.placeholder = BUG_KINDS.find(k => k[0] === D.kind)[2]; go.disabled = !D.text.trim();
    list.replaceChildren(...D.files.map((f, i) => h("div", null, h("span", null, f.name), h("small", null, fSize(f.size)), h("button", { class: "icobtn", title: "Retirer", "aria-label": "Retirer " + f.name, onclick: () => { D.files.splice(i, 1); draw(); } }, "×"))));
  };
  const lg = h("input", { type: "checkbox", checked: D.logs, onchange: () => { D.logs = lg.checked; } });
  logs.append(lg, "Joindre les journaux du jeu", helpIcon("Utile si c'est le jeu qui plante ou qui refuse la voiture.\n• Ces journaux peuvent contenir ton pseudo et ton numéro Steam.\nConseil : laisse décoché si le souci est seulement dans l'app."));
  const send = async () => {
    go.disabled = true; go.textContent = "Création…";
    try {
      const d = new Date(), p = n => String(n).padStart(2, "0"), c = S.cur;
      const head = new TextEncoder().encode(JSON.stringify({ kind: D.kind, text: D.text, logs: D.logs, files: D.files.map(f => ({ name: f.name, size: f.size })), date: d.toLocaleString("fr-FR"), stamp: `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}`,
        car: c?.id || "", edits: c ? S.edits : null, screen: `${c ? "voiture, onglet " + (S.tab || "") : S.page || "accueil"}, fenêtre ${innerWidth} × ${innerHeight}, taille ${PREFS.zoom} %, 3D ${S.slow3d ? "trop lente sur ce PC" : "normale"}`, errors: ERRS }));
      const r = await fetch("/api/bug_report", { method: "POST", headers: { "X-Token": TOKEN }, body: new Blob([new Uint32Array([head.length]), head, ...D.files]) }), j = await r.json().catch(() => ({}));
      if (!r.ok) throw new Error(j.error || "Le rapport n'a pas pu être créé.");
      const rp = { kind: D.kind, text: D.text, car: c ? `${c.name} (${c.id})` : "", file: j.file, size: j.size }; S.bug = null;
      if (FR.st?.logged) await push(rp); else done(rp);
    } catch (e) { toast(/fetch/i.test(e.message) ? "Un des fichiers n'est plus lisible : retire-le et ajoute-le à nouveau." : e.message, true); go.disabled = false; mode(); }
  };
  const push = async d => {
    const pct = h("p", null, "Envoi…"), bar = h("i", { style: "width:0" }); box.add = null; go.remove(); box.replaceChildren(pct, h("div", { class: "pb big" }, bar));
    const t = setInterval(() => api("bug_progress").then(r => { bar.style.width = r.pct + "%"; if (r.pct) pct.textContent = `Envoi… ${r.pct} %`; }).catch(() => { }), 700);
    try {
      await api("bug_send", d);
      if (!box.isConnected) return toast("Rapport envoyé. Merci !");
      box.replaceChildren(h("p", { class: "bugok" }, "Rapport envoyé. Merci !"), h("p", null, "Il a bien été reçu. Une copie reste sur ton PC."), h("div", { class: "btnrow" }, h("button", { class: "btn", onclick: () => folder(d) }, "Voir la copie")));
      box.querySelector("button").focus({ preventScroll: true });
    } catch (e) { if (box.isConnected) done(d, e.message); else toast("Rapport pas envoyé : " + e.message + ". Il est gardé sur ton PC.", true); }
    finally { clearInterval(t); }
  };
  const folder = d => api("bug_folder", { file: d.file }).catch(e => toast(e.message, true));
  const done = (d, why) => {
    box.add = null; go.remove(); box.replaceChildren(
      h("p", { class: "bugok" }, why ? "Rapport créé, mais pas envoyé" : "Rapport créé."), why ? h("p", null, why[0].toUpperCase() + why.slice(1) + ".") : "",
      h("div", { class: "bugf" }, h("div", null, h("span", null, d.file), h("small", null, fSize(d.size)))),
      h("p", null, (why ? "Rien n'est perdu : réessaie, ou envoie" : "Envoie") + " ce fichier à la personne qui t'a donné l'app, par exemple sur Discord" + (S.repo ? ", ou ouvre une demande sur GitHub et glisse-le dedans. Sur GitHub, tout le monde peut le lire." : ".")),
      h("div", { class: "btnrow" }, why ? h("button", { class: "btn primary", onclick: () => push(d) }, "Réessayer") : "", h("button", { class: why ? "btn" : "btn primary", onclick: () => folder(d) }, "Ouvrir le dossier"), S.repo ? h("button", { class: "btn", onclick: () => bugGithub(d) }, "Ouvrir GitHub") : ""));
    box.querySelector("button").focus({ preventScroll: true });
  };
  // coller une capture (Ctrl+V) ou deposer des fichiers dans la fenetre
  box.addEventListener("paste", e => { const f = [...(e.clipboardData?.files || [])]; if (!f.length) return; e.preventDefault(); add(f.map((x, i) => /^image\.\w+$/.test(x.name) ? new File([x], `capture-${D.files.length + i + 1}.${x.type.split("/")[1] || "png"}`, { type: x.type, lastModified: Date.now() }) : x)); });
  box.append(kinds, ta, h("div", { class: "btnrow" }, h("button", { class: "btn", onclick: () => pick.click() }, "Ajouter des fichiers"), h("span", { class: "note" }, "ou colle une capture avec Ctrl+V"), pick), list, logs,
    h("div", { class: "bugi" }, "L'app ajoute sa version, la voiture ouverte, ses réglages modifiés et ses derniers messages d'erreur.", helpIcon("Dans le rapport : ton texte, tes fichiers, la version de l'app, de Windows et de Custom Shaders Patch, la voiture ouverte avec la liste de ses réglages modifiés, et les derniers messages d'erreur.\n• Jamais dedans : ton compte, tes amis, tes discussions, les fichiers de la voiture.")), who);
  mode(); if (!FR.st) api("fr_status").then(r => { FR.st ||= r; if (go.isConnected) mode(); }).catch(() => { });
  draw(); box.add = add;
  const m = modal({ title: "Signaler un bug ou donner ton avis", scroll: true, body: box, actions: [{ label: "Fermer", kind: "ghost", value: null }] });
  document.querySelector(".ov:last-of-type .ma")?.append(go); // toujours visible, meme quand le texte defile
  ta.focus(); return m;
}
function bugGithub(d) {
  const q = n => `https://github.com/${S.repo}/issues/new?title=${encodeURIComponent(d.kind + " : " + d.text.trim().split("\n")[0].slice(0, 70))}&body=${encodeURIComponent(d.text.slice(0, n) + (d.text.length > n ? "…" : "") + "\n\nVersion : " + S.version)}`;
  let n = 1000; while (n > 50 && q(n).length > 1900) n -= 50; // Windows coupe les adresses trop longues
  api("open_url", { url: q(n) }).catch(e => toast(e.message, true));
}
/* ---------- petit mot au premier lancement de cette version ---------- */
async function helloBox() {
  if (PREFS.hello) return;
  const fete = xmasSeason();
  const v = await modal({ title: fete ? "Bonnes fêtes de fin d'année !" : "Une app encore en bêta", body: h("div", { class: "hello" },
    fete ? h("p", null, "Profite bien de tes proches, et de belles sessions sur Assetto Corsa.") : null,
    h("p", null, "AC Car Tuner est encore en ", h("b", null, "bêta"), " : il peut rester des bugs. Le fichier d'origine de chaque voiture est toujours gardé."),
    h("p", null, "Un souci, un avis, une idée ? Clique sur ", h("b", null, "Signaler"), ", en bas à gauche.")),
    actions: [{ label: "Signaler un bug", kind: "ghost", value: "bug" }, { label: "C'est parti", kind: "primary", value: true }] });
  PREFS.hello = true; savePrefs(); if (v === "bug") bugBox();
}

/* ClipBoardRS GUI — frontend logic. Tauri invoke bridge from `window.__TAURI__`. */

const invoke = async (cmd, args = {}) => {
  const t = window.__TAURI__;
  if (!t) throw new Error("Tauri non disponible");
  return t.core.invoke(cmd, args);
};

const el = (id) => document.getElementById(id);
const state = { query: "", entries: [], stackIds: [], snippets: [], stats: null, selected: 0, imageThumbs: {} };

function toast(msg) {
  const t = el("toast");
  t.textContent = msg;
  t.classList.add("show");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => t.classList.remove("show"), 1800);
}

function confirmModal(title, text) {
  return new Promise((resolve) => {
    const m = el("confirm-modal");
    el("confirm-title").textContent = title;
    el("confirm-text").textContent = text;
    m.classList.remove("hidden");
    const cleanup = (v) => {
      m.classList.add("hidden");
      el("confirm-cancel").onclick = null;
      el("confirm-ok").onclick = null;
      resolve(v);
    };
    el("confirm-cancel").onclick = () => cleanup(false);
    el("confirm-ok").onclick = () => cleanup(true);
    m.onclick = (e) => { if (e.target === m) cleanup(false); };
    document.addEventListener("keydown", function h(e) {
      if (e.key === "Escape") { document.removeEventListener("keydown", h); cleanup(false); }
    });
  });
}

async function refresh() {
  try {
    const [entries, stackIds, stats] = await Promise.all([
      state.query.trim() ? invoke("search_entries", { query: state.query, limit: null }) : invoke("list_entries", { limit: null, kind: null, pinned: null }),
      invoke("list_stack"),
      invoke("stats"),
    ]);
    state.entries = entries;
    state.stackIds = stackIds;
    state.stats = stats;
    renderStats();
    renderEntries();
    renderStack();
    // Re-apply highlight after re-render (e.g. clip_captured refresh)
    if (document.activeElement === el("search")) {
      const items = el("entries").querySelectorAll("li.entry.selected");
      if (items[0]) items[0].scrollIntoView({ block: "nearest" });
    }
  } catch (err) {
    toast("Erreur : " + err);
  }
}

function renderStats() {
  const s = state.stats;
  if (!s) return;
  el("settings-stats").innerHTML = `
    <span class="stat"><b>${s.total}</b> entrées</span>
    <span class="stat"><b>${s.pinned}</b> épinglées</span>
    <span class="stat"><b>${s.secrets}</b> secrets</span>
    ${s.by_kind.map(([k, n]) => `<span class="stat">${escapeHtml(k)} <b>${n}</b></span>`).join("")}
  `;
}

function renderEntries() {
  const ul = el("entries");
  ul.innerHTML = "";
  const visibleIds = new Set(state.entries.map((e) => e.id));
  for (const k of Object.keys(state.imageThumbs)) {
    if (!visibleIds.has(k)) delete state.imageThumbs[k];
  }
  if (state.entries.length === 0) {
    ul.innerHTML = `<li class="stack-empty">Aucune entrée. Copiez du contenu — il apparaît automatiquement.</li>`;
    return;
  }
  if (state.selected >= state.entries.length) state.selected = state.entries.length - 1;
  if (state.selected < 0) state.selected = 0;
  state.entries.forEach((e, idx) => {
    const li = document.createElement("li");
    li.className = "entry" + (e.pinned ? " pinned" : "") + (idx === state.selected ? " selected" : "") + (e.kind === "image" ? " entry-image" : "");
    li.dataset.id = e.id;
    li.dataset.index = idx;
    const kindClass = "kind-" + (e.kind || "text").toLowerCase();
    const isImage = e.kind === "image";
    const isColor = e.kind === "color";
    const isHtml = e.kind === "html";
    const badgeText = isImage ? "image" : isHtml ? "html" : e.kind || "text";
    const swatch = isColor ? `<span class="color-swatch" style="background:${escapeAttr(e.preview)}"></span>` : "";
    li.innerHTML = `
      <span class="kind-badge ${kindClass}">${escapeHtml(badgeText)}</span>
      <div class="body">
        ${isImage
          ? `<div class="preview preview-image" title="${escapeAttr(e.preview)}"><img class="entry-thumb" alt="Image" loading="lazy" /></div>`
          : isColor
          ? `<div class="preview preview-color" title="${escapeAttr(e.preview)}">${swatch}<span class="preview-color-text">${escapeHtml(e.preview)}</span></div>`
          : isHtml
          ? `<div class="preview preview-html" title="${escapeAttr(e.preview)}"><span class="html-tag">&lt;/&gt;</span>${escapeHtml(e.preview)}</div>`
          : `<div class="preview" title="${escapeAttr(e.preview)}">${escapeHtml(e.preview)}</div>`}
        <div class="meta">${escapeHtml(e.ts_human)}</div>
      </div>
      <div class="actions">
        <button class="icon-btn ${e.pinned ? "active" : ""}" data-action="pin" title="${e.pinned ? "Désépingler" : "Épingler"}">${e.pinned ? icon("icon-star-filled") : icon("icon-star")}</button>
        <button class="icon-btn" data-action="stack" title="Ajouter à la pile de collage">${icon("icon-swap")}</button>
        <button class="icon-btn" data-action="copy" title="Copier et coller dans la saisie">${icon("icon-copy")}</button>
        <button class="icon-btn danger" data-action="delete" title="Supprimer">${icon("icon-trash")}</button>
      </div>
    `;
    if (isImage) {
      const img = li.querySelector("img.entry-thumb");
      const cached = state.imageThumbs[e.id];
      if (cached !== undefined) {
        if (cached) img.src = cached;
        else img.style.display = "none";
      } else {
        invoke("get_image", { id: e.id }).then((r) => {
          const uri = r && r.base64 ? `data:${r.mime_type};base64,${r.base64}` : null;
          state.imageThumbs[e.id] = uri;
          if (img && img.isConnected && uri) img.src = uri;
          else if (img && img.isConnected) img.style.display = "none";
        }).catch(() => {
          state.imageThumbs[e.id] = null;
          if (img && img.isConnected) img.style.display = "none";
        });
      }
    }
    if (idx === state.selected) li.scrollIntoView({ block: "nearest" });
    ul.appendChild(li);
  });
}

function icon(name) {
  return `<svg class="icon"><use href="#${name}"/></svg>`;
}

function renderStack() {
  const ul = el("stack-items");
  if (!ul) return;
  const n = state.stackIds.length;
  const badge = el("stack-badge");
  const count = el("stack-count");
  if (badge) badge.textContent = n;
  if (count) count.textContent = n;
  if (n === 0) {
    ul.innerHTML = `<li class="stack-empty">File vide — ajoutez du clip avec ${icon("icon-swap")}</li>`;
    return;
  }
  ul.innerHTML = "";
  state.stackIds.forEach((id, i) => {
    const e = state.entries.find((x) => x.id === id);
    const preview = e ? e.preview : id;
    const li = document.createElement("li");
    li.innerHTML = `
      <span class="item-num">${i + 1}</span>
      <span class="item-text" title="${escapeAttr(preview)}">${escapeHtml(preview.slice(0, 60))}</span>
      ${i === 0 ? '<span class="item-tag">Prochain</span>' : ""}
    `;
    li.title = i === 0 ? "Prochain → colle" : "";
    ul.appendChild(li);
  });
}

function renderSnippetChips(container, showEmpty) {
  if (!container) return;
  container.innerHTML = "";
  if (!state.snippets.length) {
    if (showEmpty) container.innerHTML = `<li class="stack-empty">Aucun snippet.</li>`;
    return;
  }
  for (const name of state.snippets) {
    const li = document.createElement("li");
    li.innerHTML = `<button class="chip" data-action="copy-snippet" data-name="${escapeAttr(name)}" title="Copier « ${escapeAttr(name)} »">${escapeHtml(name)}<span class="x" data-action="del-snippet" data-name="${escapeAttr(name)}" title="Supprimer">${icon("icon-close")}</span></button>`;
    container.appendChild(li);
  }
}

async function renderSnippets() {
  try {
    state.snippets = await invoke("list_snippets");
  } catch (err) {
    state.snippets = [];
  }
  const n = state.snippets.length;
  const badge = el("snippets-badge");
  const countMain = el("snippets-count");
  const viewCount = el("snippets-view-count");
  if (badge) badge.textContent = n;
  if (countMain) countMain.textContent = n;
  if (viewCount) viewCount.textContent = n;

  // Affichage dans la vue principale : seulement si des snippets existent
  const section = el("snippets-section");
  const list = el("snippets-list");
  if (section) section.classList.toggle("hidden", n === 0);
  if (list) {
    if (n === 0) list.innerHTML = "";
    else renderSnippetChips(list, false);
  }
  // Version « paramètres » (vue détaillée)
  renderSnippetChips(el("snippets-view-list"), true);
}

function moveSelection(delta) {
  const list = state.entries;
  if (!list.length) return;
  state.selected = (state.selected + delta + list.length) % list.length;
  renderEntries();
}

function pasteSelectedEntry() {
  const e = state.entries[state.selected] || state.entries[0];
  if (e) copyEntry(e.id);
}

function escapeHtml(s) {
  return String(s ?? "").replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c])
  );
}
function escapeAttr(s) { return escapeHtml(s); }

async function confirmSecretSteal(id, text) {
  const e = state.entries.find((x) => x.id === id);
  if (e && e.kind === "secret") {
    return confirmModal("Copier un secret ?", text);
  }
  return true;
}

async function copyEntry(id) {
  const ok = await confirmSecretSteal(
    id,
    "Ce clip est détecté comme un secret. Son contenu sera écrit en clair dans votre presse-papiers système et collé dans la fenêtre de saisie. Voulez-vous vraiment continuer ?"
  );
  if (!ok) return;
  try {
    // Copie + colle directement dans la fenêtre où tu saisissais
    await invoke("copy_and_paste", { id });
  } catch (err) {
    toast("Échec : " + err);
  }
}

async function togglePin(id, pinned) {
  try {
    await invoke("toggle_pin", { id });
    await refresh();
  } catch (err) {
    toast("Échec : " + err);
  }
}

async function deleteEntry(id) {
  const ok = await confirmModal("Supprimer ce clip ?", `La suppression de ${id} est irréversible.`);
  if (!ok) return;
  try {
    await invoke("delete_entry", { id });
    toast("Supprimé");
    await refresh();
  } catch (err) {
    toast("Échec : " + err);
  }
}

async function pushToStack(id) {
  try {
    if (state.stackIds.includes(id)) {
      toast("Déjà en file");
      return;
    }
    await invoke("push_to_stack", { id });
    toast("Ajouté à la pile ✓");
    await refresh();
  } catch (err) {
    toast("Échec : " + err);
  }
}

async function stackNext() {
  try {
    const top = state.stackIds[0];
    if (top) {
      const ok = await confirmSecretSteal(
        top,
        "Le premier clip de la file est un secret. Il sera copié en clair dans le presse-papiers système. Voulez-vous vraiment continuer ?"
      );
      if (!ok) return;
    }
    const id = await invoke("stack_paste_next");
    if (!id) toast("File vide");
    await refresh();
  } catch (err) {
    toast("Échec : " + err);
  }
}

async function clearStack() {
  const ok = await confirmModal("Vider la pile ?", "Tous les clips en file seront perdus.");
  if (!ok) return;
  try {
    await invoke("clear_stack");
    toast("Pile vidée");
    await refresh();
  } catch (err) {
    toast("Échec : " + err);
  }
}

async function addSnippetFromForm(nameEl, valueEl) {
  const name = nameEl.value.trim();
  const value = valueEl.value.trim();
  if (!name || !value) return;
  try {
    await invoke("add_snippet", { name, content: value });
    nameEl.value = "";
    valueEl.value = "";
    toast("Snippet « " + name + " » ajouté ✓");
    await renderSnippets();
  } catch (err) {
    toast("Échec : " + err);
  }
}

async function handleSnippetClick(e) {
  const chip = e.target.closest(".chip");
  if (!chip) return;
  const name = chip.dataset.name;
  if (e.target.closest(".x")) {
    const ok = await confirmModal("Supprimer le snippet ?", `« ${name} » sera supprimé.`);
    if (!ok) return;
    try {
      await invoke("delete_snippet", { name });
      await renderSnippets();
    } catch (err) { toast("Échec : " + err); }
    return;
  }
  try {
    await invoke("snippet_and_paste", { name });
  } catch (err) { toast("Échec : " + err); }
}

function bindEvents() {
  const search = el("search");
  let t;
  search.addEventListener("input", () => {
    state.query = search.value;
    state.selected = 0;
    clearTimeout(t);
    t = setTimeout(refresh, 120);
  });
  search.addEventListener("focus", () => { state.selected = 0; renderEntries(); });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { search.value = ""; state.query = ""; state.selected = 0; refresh(); }
    if (document.activeElement === search) {
      if (e.key === "ArrowDown") { e.preventDefault(); moveSelection(1); }
      else if (e.key === "ArrowUp") { e.preventDefault(); moveSelection(-1); }
      else if (e.key === "Enter") { e.preventDefault(); pasteSelectedEntry(); }
    }
  });

  el("entries").addEventListener("click", async (e) => {
    const btn = e.target.closest("[data-action]");
    const li = e.target.closest("li.entry");
    if (!li) return;
    const id = li.dataset.id;
    if (!btn) {
      await copyEntry(id);
      return;
    }
    const action = btn.dataset.action;
    if (action === "copy") await copyEntry(id);
    else if (action === "pin") {
      const pinned = li.classList.contains("pinned");
      await togglePin(id, pinned);
    } else if (action === "stack") await pushToStack(id);
    else if (action === "delete") await deleteEntry(id);
  });

  el("btn-stack-next").addEventListener("click", stackNext);
  el("btn-stack-clear").addEventListener("click", clearStack);

  const mainSnippets = el("snippets-list");
  if (mainSnippets) mainSnippets.addEventListener("click", handleSnippetClick);
  const viewSnippets = el("snippets-view-list");
  if (viewSnippets) viewSnippets.addEventListener("click", handleSnippetClick);

  // Drag & drop de texte dans la fenêtre → enregistre le clip
  document.addEventListener("dragover", (e) => { e.preventDefault(); document.body.classList.add("drag-over"); });
  document.addEventListener("dragleave", (e) => { if (e.relatedTarget === null) document.body.classList.remove("drag-over"); });
  document.addEventListener("drop", async (e) => {
    e.preventDefault();
    document.body.classList.remove("drag-over");
    const text = e.dataTransfer.getData("text/plain");
    if (!text || !text.trim()) return;
    try {
      await invoke("save_clip", { text });
      toast("Clip ajouté ✓");
      await refresh();
    } catch (err) {
      toast("Échec : " + err);
    }
  });
}

function fatal(msg) {
  const box = el("fatal");
  if (!box) return;
  const text = el("fatal-text");
  if (text) text.textContent = msg;
  box.classList.remove("hidden");
  console.error("Fatal:", msg);
}

async function loadDiagnostics() {
  try {
    const d = await invoke("diagnostics");
    el("diagnostics-body").textContent = [
      `Version     ${d.version}`,
      `Données     ${d.data_dir}`,
      `Entrées     ${d.entries}   Pile ${d.stack_len}   Snippets ${d.snippets}`,
      `Presse-pap. ${d.clipboard_backend}`,
      `Recherche  ${d.index_status}`,
    ].join("\n");
  } catch (err) {
    el("diagnostics-body").textContent = "Diagnostics indisponibles : " + err;
  }
}

let captureOn = false;

function setCaptureState(on) {
  captureOn = !!on;
  const btn = el("capture-toggle");
  if (!btn) return;
  btn.classList.toggle("on", captureOn);
  btn.title = captureOn
    ? "Capture automatique : ON — cliquer pour couper l'écoute"
    : "Capture automatique : OFF — cliquer pour activer";
}

async function initCapture() {
  try {
    const v = await invoke("capture_status");
    setCaptureState(!!v);
  } catch (_) {
    setCaptureState(false);
  }
  const toggleBtn = el("capture-toggle");
  if (!toggleBtn) return;
  toggleBtn.addEventListener("click", async () => {
    try {
      const next = await invoke("set_capture", { enabled: !captureOn });
      setCaptureState(!!next);
      toast(next ? "Capture automatique activée ✓" : "Capture automatique désactivée");
    } catch (err) {
      toast("Échec : " + err);
    }
  });
  if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
    window.__TAURI__.event.listen("clip_captured", () => refresh()).catch(() => {});
  }
}

/* ===== Thème (persisté via localStorage) ===== */
function applyTheme(theme) {
  const isLight = theme === "light";
  document.body.dataset.theme = isLight ? "light" : "dark";
  document.querySelectorAll(".seg-btn").forEach((b) => {
    b.classList.toggle("active", (b.dataset.theme === "light") === isLight);
  });
}

function initTheme() {
  const saved = (typeof localStorage !== "undefined" && localStorage.getItem("clipstack-theme")) || "dark";
  applyTheme(saved);
  document.querySelectorAll(".seg-btn").forEach((b) => {
    b.addEventListener("click", () => {
      const next = b.dataset.theme;
      localStorage.setItem("clipstack-theme", next);
      applyTheme(next);
    });
  });
}

/* ===== Barre de titre — fermer/réduire = cache la fenêtre (pas la fermeture) ===== */
function initTitlebar() {
  const win = window.__TAURI__ && window.__TAURI__.window && window.__TAURI__.window.getCurrentWindow
    ? window.__TAURI__.window.getCurrentWindow()
    : null;
  const min = el("win-minimize");
  const close = el("win-close");
  if (win) {
    if (min) min.addEventListener("click", () => { win.hide().catch(() => {}); });
    if (close) close.addEventListener("click", () => { win.hide().catch(() => {}); });
  }
}

/* ===== Démarrage automatique au démarrage du PC ===== */
async function initAutostart() {
  const sw = el("autostart-toggle");
  if (!sw) return;
  try {
    const on = await invoke("plugin:autostart|is_enabled");
    sw.checked = !!on;
  } catch (_) {
    // Plugin absent ou non disponible → laisse le switch sans changement
  }
  sw.addEventListener("change", async () => {
    const enable = sw.checked;
    try {
      await invoke(enable ? "plugin:autostart|enable" : "plugin:autostart|disable");
      toast(enable ? "Démarrage automatique activé ✓" : "Démarrage automatique désactivé");
    } catch (err) {
      sw.checked = !enable;
      toast("Échec : " + err);
    }
  });
}

/* ===== Vues (pile de collage / snippets) ===== */
function setStackViewOpen(open) {
  const view = el("stack-view");
  if (view) view.classList.toggle("open", open);
}
function setSnippetsViewOpen(open) {
  const view = el("snippets-view");
  if (view) view.classList.toggle("open", open);
}

function setSettingsOpen(open) {
  const gear = el("btn-settings");
  const panel = el("settings-panel");
  if (!gear || !panel) return;
  panel.classList.toggle("open", open);
  gear.classList.toggle("active", open);
}

function initSettings() {
  const gear = el("btn-settings");
  const panel = el("settings-panel");
  const closeBtn = el("settings-close");
  if (!gear || !panel) return;
  gear.addEventListener("click", (e) => {
    e.stopPropagation();
    setSettingsOpen(!panel.classList.contains("open"));
  });
  if (closeBtn) {
    closeBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      setSettingsOpen(false);
    });
  }
  panel.addEventListener("click", (e) => e.stopPropagation());
  document.addEventListener("click", () => setSettingsOpen(false));
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") setSettingsOpen(false);
  });
}

function initViews() {
  // Pile de collage
  const openStack = el("btn-open-stack");
  const closeStack = el("stack-close");
  const stackView = el("stack-view");
  if (openStack && stackView) {
    openStack.addEventListener("click", () => {
      setSettingsOpen(false);
      setStackViewOpen(true);
    });
  }
  if (closeStack) closeStack.addEventListener("click", () => setStackViewOpen(false));
  if (stackView) {
    stackView.addEventListener("click", (e) => { if (e.target === stackView) setStackViewOpen(false); });
  }

  // Snippets
  const openSnippets = el("btn-open-snippets");
  const closeSnippets = el("snippets-close");
  const snippetsView = el("snippets-view");
  const snippetForm = el("snippet-view-form");
  const snippetName = el("snippet-view-name");
  const snippetValue = el("snippet-view-value");
  if (openSnippets && snippetsView) {
    openSnippets.addEventListener("click", () => {
      setSettingsOpen(false);
      setSnippetsViewOpen(true);
    });
  }
  if (closeSnippets) closeSnippets.addEventListener("click", () => setSnippetsViewOpen(false));
  if (snippetsView) {
    snippetsView.addEventListener("click", (e) => { if (e.target === snippetsView) setSnippetsViewOpen(false); });
  }
  if (snippetForm) {
    snippetForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      await addSnippetFromForm(snippetName, snippetValue);
    });
  }

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      setStackViewOpen(false);
      setSnippetsViewOpen(false);
    }
  });
}

async function init() {
  if (!window.__TAURI__) {
    fatal("Interface Tauri introuvable (window.__TAURI__ absent). L'app ne peut pas charger.");
    return;
  }
  initTheme();
  initTitlebar();
  initAutostart();
  initSettings();
  initViews();
  bindEvents();
  loadDiagnostics();
  initCapture();
  refresh();
  renderSnippets();
  setInterval(refresh, 4000);
}

init().catch((err) => {
  fatal("Erreur fatale : " + (err && err.message ? err.message : err));
});

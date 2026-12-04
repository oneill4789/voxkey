// VoxKey settings + history window.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const FIELDS = {
  text: ["api_key", "model", "language", "vocabulary", "mode"],
  number: ["max_seconds", "history_limit"],
  check: ["auto_paste", "restore_clipboard", "trailing_space", "sounds", "show_overlay", "launch_at_login", "show_in_dock"],
};

let state = null;
let platform = "";
let saveTimer = null;

// ---------- helpers ----------
function status(msg, isError = false) {
  const el = $("save-status");
  el.textContent = msg;
  el.classList.toggle("error", isError);
  if (!isError && msg) setTimeout(() => { if (el.textContent === msg) el.textContent = ""; }, 2000);
}

function banner(msg, kind = "error") {
  const el = $("banner");
  if (!msg) { el.classList.add("hidden"); return; }
  el.className = `banner ${kind}`;
  el.textContent = msg;
}

// Hotkeys that are a single modifier key, stored by KeyboardEvent.code.
const SOLO_MODIFIERS = {
  MetaLeft: ["Left ⌘ Command", "Left Win"],
  MetaRight: ["Right ⌘ Command", "Right Win"],
  ShiftLeft: ["Left ⇧ Shift", "Left Shift"],
  ShiftRight: ["Right ⇧ Shift", "Right Shift"],
  AltLeft: ["Left ⌥ Option", "Left Alt"],
  AltRight: ["Right ⌥ Option", "Right Alt"],
  ControlLeft: ["Left ⌃ Control", "Left Ctrl"],
  ControlRight: ["Right ⌃ Control", "Right Ctrl"],
  Fn: ["fn / 🌐", "Fn"],
};

function fmtHotkey(hk) {
  if (!hk) return "";
  const mac = platform === "macos";
  if (SOLO_MODIFIERS[hk]) return SOLO_MODIFIERS[hk][mac ? 0 : 1];
  return hk.split("+").map((p) => {
    const k = p.toLowerCase();
    if (k === "cmdorctrl" || k === "commandorcontrol") return mac ? "⌘" : "Ctrl";
    if (k === "super" || k === "cmd" || k === "command") return mac ? "⌘" : "Win";
    if (k === "control" || k === "ctrl") return mac ? "⌃" : "Ctrl";
    if (k === "alt" || k === "option") return mac ? "⌥" : "Alt";
    if (k === "shift") return mac ? "⇧" : "Shift";
    return p.replace(/^Key/, "").replace(/^Digit/, "");
  }).join(mac ? " " : " + ");
}

// ---------- settings ----------
function fill(s) {
  for (const f of FIELDS.text) $(f).value = s[f] ?? "";
  for (const f of FIELDS.number) $(f).value = s[f] ?? "";
  for (const f of FIELDS.check) $(f).checked = !!s[f];
  $("hotkey").value = fmtHotkey(s.hotkey);
  $("hotkey").dataset.value = s.hotkey;
  hotkeyHint(s.hotkey);
}

function collect() {
  const s = { ...state.settings };
  for (const f of FIELDS.text) s[f] = $(f).value;
  for (const f of FIELDS.number) s[f] = parseInt($(f).value, 10) || state.settings[f];
  for (const f of FIELDS.check) s[f] = $(f).checked;
  s.hotkey = $("hotkey").dataset.value || state.settings.hotkey;
  return s;
}

function render(st) {
  state = st;
  platform = st.platform;
  fill(st.settings);
  $("settings-path").textContent = st.settings_path;
  $("local-only").classList.toggle("hidden", !st.sync_dir);
  $("version").textContent = `VoxKey ${st.version}`;
  $("mac-perms").classList.toggle("hidden", platform !== "macos");
  document.querySelectorAll(".mac-only").forEach((el) => el.classList.toggle("hidden", platform !== "macos"));
  const sel = $("input_device");
  sel.innerHTML = "";
  sel.append(new Option("System default", ""));
  for (const d of st.input_devices) sel.append(new Option(d, d));
  if (st.input_device && !st.input_devices.includes(st.input_device)) {
    sel.append(new Option(`${st.input_device} (not connected)`, st.input_device));
  }
  sel.value = st.input_device || "";
  banner(st.hotkey_error);
  setRecording(st.recording);
  if (models.length) renderModels();
}

function scheduleSave() {
  clearTimeout(saveTimer);
  status("Saving...");
  saveTimer = setTimeout(save, 500);
}

async function save() {
  try {
    const st = await invoke("save_settings", { settings: collect() });
    state = st;
    banner(st.hotkey_error);
    status("Saved");
  } catch (e) {
    status(String(e), true);
  }
}

async function reload() {
  render(await invoke("get_state"));
}

// ---------- model picker ----------
let models = [];

// Rough cost per minute of audio, from OpenRouter's pricing fields.
// Token-priced models (with an output price) are estimated at ~1500 audio
// tokens in and ~200 text tokens out per minute, which matches OpenAI's
// published per-minute estimates. Other models charge per second of audio
// (or per hour when the number is large).
function perMinute(m) {
  const p = m.prompt, c = m.completion;
  if (p == null) return null;
  if (p === 0 && !c) return 0;
  if (c > 0) return p * 1500 + c * 200;
  if (p >= 0.01) return p / 60;
  return p * 60;
}

function money(x) {
  if (x === 0) return "$0";
  if (x >= 0.1) return `$${x.toFixed(2)}`;
  if (x >= 0.01) return `$${x.toFixed(3)}`;
  return `$${x.toPrecision(2)}`;
}

function priceLabel(m) {
  const pm = perMinute(m);
  if (pm == null) return "price unknown";
  if (pm === 0) return "free";
  return `≈ ${money(pm * 60)}/hr`;
}

function actualCost(modelId) {
  const items = history.filter((h) => h.model === modelId && h.cost != null && h.seconds > 0);
  if (!items.length) return null;
  const cost = items.reduce((a, h) => a + h.cost, 0);
  const secs = items.reduce((a, h) => a + h.seconds, 0);
  return { perMin: (cost / secs) * 60, n: items.length };
}

function renderModels() {
  const sel = $("model-select");
  const current = $("model").value;
  sel.innerHTML = "";
  const sorted = [...models].sort((a, b) => (perMinute(a) ?? 1e9) - (perMinute(b) ?? 1e9) || a.name.localeCompare(b.name));
  if (current && !sorted.some((m) => m.id === current)) {
    sel.append(new Option(`${current} (custom)`, current));
  }
  for (const m of sorted) sel.append(new Option(`${m.name}  ·  ${priceLabel(m)}`, m.id));
  sel.value = current;
  renderModelInfo();
}

function renderModelInfo() {
  const id = $("model").value;
  const m = models.find((x) => x.id === id);
  const info = $("model-info");
  const parts = [];
  if (m) {
    const pm = perMinute(m);
    if (pm === 0) parts.push("<b>Free.</b>");
    else if (pm != null) parts.push(`<b>About ${money(pm)} per minute</b> of audio (${money(pm * 60)} per hour).`);
    if (m.completion > 0) parts.push(`Priced per token: ${money(m.prompt * 1e6)}/M audio in, ${money(m.completion * 1e6)}/M text out.`);
  }
  const actual = actualCost(id);
  if (actual) parts.push(`Your actual average: ${money(actual.perMin)}/min over ${actual.n} transcript${actual.n > 1 ? "s" : ""}.`);
  if (!m && models.length) parts.push("Not in OpenRouter's current list; check the ID.");
  info.innerHTML = parts.join(" ");
  info.title = m ? m.description : "";
}

async function loadModels() {
  try {
    const cached = localStorage.getItem("models");
    if (cached && !models.length) { models = JSON.parse(cached); renderModels(); }
  } catch {}
  const btn = $("refresh-models");
  btn.disabled = true;
  try {
    models = await invoke("list_models", { key: $("api_key").value });
    try { localStorage.setItem("models", JSON.stringify(models)); } catch {}
    renderModels();
  } catch (e) {
    if (!models.length) $("model-info").textContent = String(e);
  } finally {
    btn.disabled = false;
  }
}

// ---------- hotkey recorder ----------
const MODIFIER_CODES = new Set(["ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight", "OSLeft", "OSRight", "Fn"]);

function setupHotkeyInput() {
  const el = $("hotkey");
  // A modifier pressed on its own. If it is released before any other key,
  // it becomes the hotkey by itself (e.g. Right Command).
  let soloMod = null;
  const finish = (value) => {
    el.dataset.value = value;
    el.blur();
    scheduleSave();
    hotkeyHint(value);
  };
  el.addEventListener("focus", () => {
    soloMod = null;
    invoke("pause_hotkey", { paused: true });
    el.value = "Press keys...";
  });
  el.addEventListener("blur", () => {
    soloMod = null;
    invoke("pause_hotkey", { paused: false });
    el.value = fmtHotkey(el.dataset.value);
  });
  el.addEventListener("keyup", (e) => {
    e.preventDefault();
    if (soloMod && e.code === soloMod) {
      const code = soloMod.replace(/^OS/, "Meta");
      soloMod = null;
      if (platform !== "macos" && code === "Fn") return;
      finish(code);
    }
  });
  el.addEventListener("keydown", (e) => {
    e.preventDefault();
    if (e.code === "Escape" && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) { el.blur(); return; }
    if (MODIFIER_CODES.has(e.code)) {
      // Only the first modifier, pressed alone, can be a solo hotkey.
      const others = [e.metaKey, e.ctrlKey, e.altKey, e.shiftKey].filter(Boolean).length;
      soloMod = !soloMod && others <= 1 && !e.repeat ? e.code : null;
      if (soloMod) el.value = `${fmtHotkey(soloMod.replace(/^OS/, "Meta"))}... release to use it alone, or add a key`;
      return;
    }
    soloMod = null;
    const mac = platform === "macos";
    const parts = [];
    // CmdOrCtrl maps to Cmd on Mac and Ctrl on Windows, so one synced
    // hotkey feels the same on both.
    if (mac ? e.metaKey : e.ctrlKey) parts.push("CmdOrCtrl");
    if (mac ? e.ctrlKey : e.metaKey) parts.push(mac ? "Control" : "Super");
    if (e.altKey) parts.push("Alt");
    if (e.shiftKey) parts.push("Shift");
    const isFn = /^F\d+$/.test(e.code);
    if (!parts.length && !isFn) {
      el.value = "Add a modifier (Ctrl, Alt, Shift, Cmd) or use an F key";
      return;
    }
    parts.push(e.code);
    finish(parts.join("+"));
  });
}

// Common system shortcuts that would fire alongside (or instead of) VoxKey.
const SYSTEM_SHORTCUTS = {
  macos: {
    "CmdOrCtrl+Space": "Spotlight",
    "CmdOrCtrl+Alt+Space": "Finder search",
    "Control+Space": "switching input sources",
    "Control+Alt+Space": "switching input sources",
    "CmdOrCtrl+Tab": "the app switcher",
    "CmdOrCtrl+Shift+KeyQ": "logging out",
    "CmdOrCtrl+Shift+Digit3": "screenshots",
    "CmdOrCtrl+Shift+Digit4": "screenshots",
    "CmdOrCtrl+Shift+Digit5": "screenshots",
  },
  windows: {
    "Super+KeyH": "Windows voice typing",
    "Super+Space": "switching keyboard layouts",
    "Alt+Tab": "the app switcher",
    "Super+Shift+KeyS": "Snipping Tool",
    "CmdOrCtrl+Shift+Escape": "Task Manager",
  },
};

// Platform-specific advice for the chosen hotkey.
function hotkeyHint(hk) {
  const el = $("hotkey-warning");
  if (!el) return;
  let msg = "";
  const mac = platform === "macos";
  const taken = (SYSTEM_SHORTCUTS[platform] || {})[hk];
  if (taken) {
    msg = `This is also the system shortcut for ${taken}, so both may react, or the system may take it first. Pick another key, or turn that shortcut off in your system keyboard settings.`;
  } else if (mac && /(^|\+)F\d+$/.test(hk || "")) {
    msg = "On a Mac, top-row keys like F5 and F6 may run system features (such as Dictation) instead. If this hotkey does nothing, turn on \"Use F1, F2, etc. keys as standard function keys\" in System Settings > Keyboard > Keyboard Shortcuts > Function Keys, or pick another key.";
  } else if (mac && hk === "Fn") {
    msg = "Set System Settings > Keyboard > \"Press 🌐 key to\" to \"Do Nothing\", and make sure the Dictation shortcut isn't the fn key, so macOS doesn't also react to it.";
  } else if (!mac && (hk === "MetaLeft" || hk === "MetaRight")) {
    msg = "Tapping the Windows key on its own also opens the Start menu. Right Ctrl or Right Alt usually works better.";
  } else if (SOLO_MODIFIERS[hk]) {
    msg = $("mode").value === "hold"
      ? "Hold it to talk. Using it in a normal shortcut (like Cmd+C) cancels the recording."
      : "Tap it on its own to start and stop. Using it in a normal shortcut (like Cmd+C) does nothing.";
    if (!mac) msg = msg.replace("Cmd+C", "Ctrl+C");
  }
  el.textContent = msg;
  el.classList.toggle("hidden", !msg);
}

// ---------- history ----------
let history = [];

function renderHistory() {
  const q = $("history-search").value.trim().toLowerCase();
  const list = $("history-list");
  list.innerHTML = "";
  const items = history.filter((h) => !q || h.text.toLowerCase().includes(q));
  $("history-empty").classList.toggle("hidden", items.length > 0);
  for (const h of items) {
    const li = document.createElement("li");
    const text = document.createElement("p");
    text.textContent = h.text;
    const meta = document.createElement("div");
    meta.className = "meta";
    const when = new Date(h.created_at).toLocaleString();
    const cost = h.cost != null ? ` · $${h.cost.toFixed(5)}` : "";
    const info = document.createElement("span");
    info.textContent = `${when} · ${h.seconds.toFixed(1)}s · ${h.model}${cost}`;
    const copy = document.createElement("button");
    copy.className = "ghost small";
    copy.textContent = "Copy";
    copy.onclick = async () => { await invoke("copy_text", { text: h.text }); copy.textContent = "Copied"; setTimeout(() => (copy.textContent = "Copy"), 1200); };
    const del = document.createElement("button");
    del.className = "ghost small danger";
    del.textContent = "Delete";
    del.onclick = async () => { await invoke("delete_history_item", { id: h.id }); loadHistory(); };
    meta.append(info, copy, del);
    li.append(text, meta);
    list.append(li);
  }
}

async function loadHistory() {
  history = await invoke("get_history");
  renderHistory();
}

function showUpdate(u) {
  if (!u) return;
  $("update-text").textContent = `VoxKey ${u.version} is available.`;
  $("update-banner").classList.remove("hidden");
}

// ---------- tabs ----------
function showTab(name) {
  document.querySelectorAll(".tab").forEach((b) => b.classList.toggle("active", b.dataset.tab === name));
  $("tab-settings").classList.toggle("hidden", name !== "settings");
  $("tab-history").classList.toggle("hidden", name !== "history");
  if (name === "history") loadHistory();
}

function setRecording(on) {
  $("try-it").textContent = on ? "Stop dictation" : "Start dictation";
  $("try-it").classList.toggle("recording", on);
}

// ---------- wire up ----------
window.addEventListener("DOMContentLoaded", async () => {
  await reload();
  setupHotkeyInput();
  $("mode").addEventListener("change", () => hotkeyHint($("hotkey").dataset.value));

  for (const f of [...FIELDS.text, ...FIELDS.number, ...FIELDS.check]) {
    $(f).addEventListener(FIELDS.check.includes(f) || $(f).tagName === "SELECT" ? "change" : "input", scheduleSave);
  }

  document.querySelectorAll(".tab").forEach((b) => (b.onclick = () => showTab(b.dataset.tab)));
  document.querySelectorAll("a[data-href]").forEach((a) => (a.onclick = (e) => { e.preventDefault(); invoke("open_external", { url: a.dataset.href }); }));

  $("show-key").onclick = () => {
    const el = $("api_key");
    el.type = el.type === "password" ? "text" : "password";
    $("show-key").textContent = el.type === "password" ? "Show" : "Hide";
  };

  $("test-key").onclick = async () => {
    const info = $("key-info");
    info.textContent = "Checking...";
    try {
      const k = await invoke("test_key", { key: $("api_key").value });
      const used = k.usage != null ? `$${k.usage.toFixed(2)} used` : "";
      const left = k.limit_remaining != null ? `, $${k.limit_remaining.toFixed(2)} left on this key` : "";
      info.textContent = `Key works${k.label ? ` (${k.label})` : ""}. ${used}${left}`;
      info.className = "hint ok";
    } catch (e) {
      info.textContent = String(e);
      info.className = "hint error";
    }
  };

  $("refresh-models").onclick = loadModels;
  $("model-select").onchange = () => {
    $("model").value = $("model-select").value;
    renderModelInfo();
    scheduleSave();
  };
  $("model").addEventListener("change", renderModels);
  history = await invoke("get_history");
  loadModels();

  $("input_device").onchange = async () => {
    await invoke("set_input_device", { name: $("input_device").value || null });
    status("Saved");
  };

  $("pick-folder").onclick = async () => {
    try {
      const r = await invoke("pick_sync_folder");
      if (!r) return;
      render(r.state);
      banner(r.adopted
        ? "Found settings from another computer in that folder and loaded them."
        : "Settings saved to the synced folder. Choose the same folder on your other computers.", "info");
    } catch (e) { status(String(e), true); }
  };

  $("local-only").onclick = async () => {
    try { render(await invoke("use_local_settings")); status("Settings now stored on this computer only"); }
    catch (e) { status(String(e), true); }
  };

  $("try-it").onclick = () => { $("scratch").focus(); invoke("toggle_recording"); };
  $("history-search").oninput = renderHistory;
  $("clear-history").onclick = async () => { await invoke("delete_history_item", { id: null }); loadHistory(); };

  listen("show-tab", (e) => showTab(e.payload));
  listen("settings-changed", async () => {
    // Synced from another computer; don't clobber a field being edited.
    if (!document.activeElement || document.activeElement === document.body) await reload();
  });
  listen("history-updated", async () => {
    history = await invoke("get_history");
    renderHistory();
    renderModelInfo();
  });
  listen("recording", (e) => setRecording(e.payload));
  listen("app-error", (e) => banner(String(e.payload)));
  listen("update-available", (e) => showUpdate(e.payload));
  showUpdate(await invoke("get_update"));
  $("update-btn").onclick = async () => {
    $("update-btn").disabled = true;
    $("update-btn").textContent = "Updating...";
    try { await invoke("install_update"); }
    catch (e) { banner(String(e)); $("update-btn").disabled = false; $("update-btn").textContent = "Install and restart"; }
  };
  $("check-updates").onclick = async (ev) => {
    ev.preventDefault();
    const a = $("check-updates");
    a.textContent = "Checking...";
    try {
      const u = await invoke("check_update");
      a.textContent = u ? "Update available" : "Up to date";
      showUpdate(u);
    } catch (e) { a.textContent = "Check for updates"; status(String(e), true); }
  };
});

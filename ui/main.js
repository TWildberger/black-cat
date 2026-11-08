// Black Cat browser chrome. This page is the only webview allowed to call
// the Rust core; tab content never gets IPC.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const els = {
  tabs: $("tabs"),
  address: $("address"),
  form: $("address-form"),
  lock: $("lock"),
  back: $("back"),
  forward: $("forward"),
  reload: $("reload"),
  newTab: $("new-tab"),
  burn: $("burn"),
  shieldCount: $("shield-count"),
  shield: $("shield"),
  httpWarning: $("http-warning"),
  tryHttps: $("try-https"),
  allowHttp: $("allow-http"),
};

if (/Mac/.test(navigator.platform)) document.body.classList.add("mac");

let state = { tabs: [], active: null, blockedTrackers: 0, rules: 0 };
let editing = false; // don't clobber the address bar while the user types

const activeTab = () => state.tabs.find((t) => t.id === state.active);
const call = (cmd, args) => invoke(cmd, args).catch((e) => console.error(cmd, e));

function displayTitle(tab) {
  if (tab.title && tab.title !== "New Tab") return tab.title;
  if (!tab.url) return "New Tab";
  try {
    return new URL(tab.url).hostname || tab.url;
  } catch {
    return tab.url;
  }
}

function renderTabs() {
  els.tabs.replaceChildren(
    ...state.tabs.map((tab) => {
      const el = document.createElement("div");
      el.className = "tab" + (tab.id === state.active ? " active" : "");
      el.title = tab.url || "New Tab";
      if (tab.loading) {
        const s = document.createElement("span");
        s.className = "spinner";
        el.append(s);
      }
      const title = document.createElement("span");
      title.className = "title";
      title.textContent = displayTitle(tab);
      const close = document.createElement("button");
      close.className = "close";
      close.textContent = "×";
      close.setAttribute("aria-label", "Close tab");
      close.addEventListener("click", (e) => {
        e.stopPropagation();
        call("close_tab", { id: tab.id });
      });
      el.append(title, close);
      el.addEventListener("mousedown", (e) => {
        if (e.button === 1) return call("close_tab", { id: tab.id }); // middle-click
        if (tab.id !== state.active) call("switch_tab", { id: tab.id });
      });
      return el;
    })
  );
}

function renderToolbar() {
  const tab = activeTab();
  const url = tab?.url || "";
  if (!editing) els.address.value = url;

  els.lock.className = url.startsWith("https://") ? "secure" : url.startsWith("http://") ? "insecure" : "";
  els.lock.title = url.startsWith("https://") ? "Secure connection (HTTPS)" : url.startsWith("http://") ? "Not secure (HTTP)" : "";

  const blocked = tab?.blockedHttp;
  els.httpWarning.hidden = !blocked;
  if (blocked) els.httpWarning.title = `Black Cat stopped an insecure connection to ${blocked}`;

  els.shieldCount.textContent = state.blockedTrackers;
  els.shield.title = `Black Cat Shield: ${state.blockedTrackers} tracker navigations blocked · ${state.rules} rules · HTTPS-only · fingerprint hardening · ephemeral tabs`;
}

function render() {
  renderTabs();
  renderToolbar();
}

// ---- Events from Rust ----
listen("browser-state", (e) => {
  state = e.payload;
  render();
});
listen("focus-address", () => {
  els.address.focus();
  els.address.select();
});

// ---- User input ----
els.form.addEventListener("submit", (e) => {
  e.preventDefault();
  const query = els.address.value.trim();
  if (!query) return;
  editing = false;
  els.address.blur();
  if (state.active == null) call("new_tab", { query });
  else call("navigate", { id: state.active, query });
});
els.address.addEventListener("focus", () => {
  editing = true;
  requestAnimationFrame(() => els.address.select());
});
els.address.addEventListener("blur", () => {
  editing = false;
  renderToolbar();
});
els.address.addEventListener("keydown", (e) => {
  if (e.key === "Escape") els.address.blur();
});

els.back.addEventListener("click", () => state.active != null && call("go_back", { id: state.active }));
els.forward.addEventListener("click", () => state.active != null && call("go_forward", { id: state.active }));
els.reload.addEventListener("click", () => state.active != null && call("reload", { id: state.active }));
els.newTab.addEventListener("click", async () => {
  await call("new_tab", {});
  els.address.focus();
});
els.burn.addEventListener("click", () => call("burn_all"));

els.tryHttps.addEventListener("click", () => {
  const tab = activeTab();
  if (tab?.blockedHttp) call("allow_http", { id: tab.id, url: tab.blockedHttp, upgrade: true });
});
els.allowHttp.addEventListener("click", () => {
  const tab = activeTab();
  if (tab?.blockedHttp) call("allow_http", { id: tab.id, url: tab.blockedHttp, upgrade: false });
});

// Keyboard shortcuts while the chrome has focus (menu accelerators cover the rest).
window.addEventListener("keydown", (e) => {
  const mod = e.metaKey || e.ctrlKey;
  if (mod && e.key === "l") {
    e.preventDefault();
    els.address.focus();
  }
});

// Initial state (the first tab is created before this page loads).
invoke("get_state").then((s) => {
  state = s;
  render();
  els.address.focus();
});

//! Tabs, navigation policy and window layout.
//!
//! Every tab is its own native webview with:
//! - an ephemeral, *per-tab* data store (`incognito`) — cookies, storage and
//!   cache are isolated from other tabs and destroyed when the tab closes
//! - a uniform User-Agent
//! - the fingerprint + shield scripts injected into every frame
//! - no IPC access (only the `chrome` webview holds a capability)

use std::{collections::HashSet, sync::Mutex};

use serde::Serialize;
use tauri::{
    webview::PageLoadEvent, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, Url,
    WebviewBuilder, WebviewUrl, Window, Wry,
};

use crate::{input, shield::{is_local_host, Shield}};

pub const MAIN_WINDOW: &str = "main";
pub const CHROME: &str = "chrome";
pub const CHROME_HEIGHT: f64 = 84.0;

/// The most common desktop UA string, so Black Cat users blend in with Safari.
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: u32,
    pub title: String,
    pub url: String,
    pub loading: bool,
    /// Set when HTTPS-only mode stopped an insecure navigation in this tab.
    pub blocked_http: Option<String>,
}

#[derive(Default)]
pub struct Browser {
    tabs: Vec<Tab>,
    active: Option<u32>,
    next_id: u32,
    blocked_trackers: u64,
    http_allowed_hosts: HashSet<String>,
}

pub struct AppState {
    pub browser: Mutex<Browser>,
    pub shield: Shield,
    pub init_script: String,
}

impl AppState {
    pub fn new() -> Self {
        let shield = Shield::bundled();
        let init_script = format!(
            "(function (BLOCKED) {{\n\"use strict\";\n{}\n{}\n{}\n}})({});",
            include_str!("../inject/prelude.js"),
            include_str!("../inject/fingerprint.js"),
            include_str!("../inject/shield.js"),
            shield.domains_json(),
        );
        Self { browser: Mutex::new(Browser { next_id: 1, ..Default::default() }), shield, init_script }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    tabs: Vec<Tab>,
    active: Option<u32>,
    blocked_trackers: u64,
    rules: usize,
}

fn tab_label(id: u32) -> String {
    format!("tab-{id}")
}

pub fn snapshot(app: &AppHandle) -> Snapshot {
    let state = app.state::<AppState>();
    let b = state.browser.lock().unwrap();
    Snapshot {
        tabs: b.tabs.clone(),
        active: b.active,
        blocked_trackers: b.blocked_trackers,
        rules: state.shield.len(),
    }
}

pub fn emit_state(app: &AppHandle) {
    let snap = snapshot(app);
    let _ = app.emit_to(CHROME, "browser-state", snap);
}

fn with_tab(app: &AppHandle, id: u32, f: impl FnOnce(&mut Tab)) {
    let state = app.state::<AppState>();
    let mut b = state.browser.lock().unwrap();
    if let Some(tab) = b.tabs.iter_mut().find(|t| t.id == id) {
        f(tab);
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

fn window_logical_size(window: &Window) -> LogicalSize<f64> {
    let scale = window.scale_factor().unwrap_or(1.0);
    window
        .inner_size()
        .map(|s| s.to_logical::<f64>(scale))
        .unwrap_or(LogicalSize::new(1280.0, 820.0))
}

fn content_rect(window: &Window) -> Rect {
    let size = window_logical_size(window);
    Rect {
        position: LogicalPosition::new(0.0, CHROME_HEIGHT).into(),
        size: LogicalSize::new(size.width, (size.height - CHROME_HEIGHT).max(0.0)).into(),
    }
}

pub fn chrome_rect(window: &Window) -> Rect {
    let size = window_logical_size(window);
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(size.width, CHROME_HEIGHT).into(),
    }
}

pub fn relayout(window: &Window) {
    let app = window.app_handle();
    if let Some(chrome) = app.get_webview(CHROME) {
        let _ = chrome.set_bounds(chrome_rect(window));
    }
    let rect = content_rect(window);
    let ids: Vec<u32> = app.state::<AppState>().browser.lock().unwrap().tabs.iter().map(|t| t.id).collect();
    for id in ids {
        if let Some(wv) = app.get_webview(&tab_label(id)) {
            let _ = wv.set_bounds(rect);
        }
    }
}

// ---------------------------------------------------------------------------
// Navigation policy
// ---------------------------------------------------------------------------

/// Called for every navigation in a tab. Returning `false` cancels it.
fn allow_navigation(app: &AppHandle, id: u32, url: &Url) -> bool {
    let state = app.state::<AppState>();

    // 1. Tracker domains are dropped silently.
    if let Some(host) = url.host_str() {
        if state.shield.is_blocked(host) {
            state.browser.lock().unwrap().blocked_trackers += 1;
            emit_state(app);
            return false;
        }
    }

    match url.scheme() {
        "https" | "about" | "data" | "blob" | "tauri" => true,
        "http" => {
            let host = url.host_str().unwrap_or_default().to_string();
            let allowed = is_local_host(&host) || state.browser.lock().unwrap().http_allowed_hosts.contains(&host);
            if !allowed {
                // 2. HTTPS-only: stop and let the user choose (try HTTPS / allow once).
                with_tab(app, id, |t| {
                    t.blocked_http = Some(url.to_string());
                    t.loading = false;
                });
                emit_state(app);
            }
            allowed
        }
        // 3. file:, custom schemes, app-launch links, etc. are refused.
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Tab lifecycle
// ---------------------------------------------------------------------------

pub fn create_tab(app: &AppHandle, url: Option<Url>) -> tauri::Result<u32> {
    let state = app.state::<AppState>();
    let id = {
        let mut b = state.browser.lock().unwrap();
        let id = b.next_id;
        b.next_id += 1;
        b.tabs.push(Tab {
            id,
            title: "New Tab".into(),
            url: url.as_ref().map(Url::to_string).unwrap_or_default(),
            loading: url.is_some(),
            blocked_http: None,
        });
        id
    };

    let target = match url {
        Some(u) => WebviewUrl::External(u),
        None => WebviewUrl::App("newtab.html".into()),
    };

    let nav_app = app.clone();
    let builder = WebviewBuilder::<Wry>::new(tab_label(id), target)
        .incognito(true)
        .user_agent(USER_AGENT)
        .initialization_script_for_all_frames(state.init_script.clone())
        .on_navigation(move |url| allow_navigation(&nav_app, id, url))
        .on_page_load(move |wv, payload| {
            let app = wv.app_handle();
            let url = payload.url().to_string();
            let started = payload.event() == PageLoadEvent::Started;
            with_tab(app, id, |t| {
                t.url = if url.ends_with("/newtab.html") { String::new() } else { url };
                t.loading = started;
                if started {
                    t.blocked_http = None;
                }
            });
            emit_state(app);
        })
        .on_document_title_changed(move |wv, title| {
            let app = wv.app_handle().clone();
            with_tab(&app, id, |t| t.title = title);
            emit_state(&app);
        });

    let window = app.get_window(MAIN_WINDOW).ok_or(tauri::Error::WindowNotFound)?;
    let rect = content_rect(&window);
    window.add_child(builder, rect.position, rect.size)?;
    activate(app, id);
    Ok(id)
}

pub fn activate(app: &AppHandle, id: u32) {
    let ids: Vec<u32> = {
        let state = app.state::<AppState>();
        let mut b = state.browser.lock().unwrap();
        if !b.tabs.iter().any(|t| t.id == id) {
            return;
        }
        b.active = Some(id);
        b.tabs.iter().map(|t| t.id).collect()
    };
    for other in ids {
        if let Some(wv) = app.get_webview(&tab_label(other)) {
            let _ = if other == id { wv.show() } else { wv.hide() };
        }
    }
    emit_state(app);
}

pub fn close_tab(app: &AppHandle, id: u32) -> tauri::Result<()> {
    let next = {
        let state = app.state::<AppState>();
        let mut b = state.browser.lock().unwrap();
        let Some(idx) = b.tabs.iter().position(|t| t.id == id) else { return Ok(()) };
        b.tabs.remove(idx);
        if b.active == Some(id) {
            b.active = None;
            b.tabs.get(idx).or_else(|| b.tabs.last()).map(|t| t.id)
        } else {
            b.active
        }
    };
    // Closing the webview destroys its non-persistent data store.
    if let Some(wv) = app.get_webview(&tab_label(id)) {
        wv.close()?;
    }
    match next {
        Some(next) => activate(app, next),
        None => {
            create_tab(app, None)?;
        }
    }
    Ok(())
}

/// Close every tab (wiping all site data) and start fresh.
pub fn burn_all(app: &AppHandle) -> tauri::Result<()> {
    let ids: Vec<u32> = {
        let state = app.state::<AppState>();
        let mut b = state.browser.lock().unwrap();
        let ids = b.tabs.drain(..).map(|t| t.id).collect();
        b.active = None;
        b.blocked_trackers = 0;
        b.http_allowed_hosts.clear();
        ids
    };
    for id in ids {
        if let Some(wv) = app.get_webview(&tab_label(id)) {
            wv.close()?;
        }
    }
    create_tab(app, None)?;
    Ok(())
}

pub fn navigate(app: &AppHandle, id: u32, raw: &str) -> Result<(), String> {
    let url = Url::parse(raw).map_err(|e| format!("invalid URL: {e}"))?;
    let wv = app.get_webview(&tab_label(id)).ok_or("tab not found")?;
    with_tab(app, id, |t| {
        t.url = url.to_string();
        t.loading = true;
        t.blocked_http = None;
    });
    emit_state(app);
    wv.navigate(url).map_err(|e| e.to_string())
}

pub fn navigate_input(app: &AppHandle, id: u32, text: &str) -> Result<(), String> {
    navigate(app, id, &input::normalize(text))
}

pub fn allow_http_once(app: &AppHandle, id: u32, url: &str) -> Result<(), String> {
    let parsed = Url::parse(url).map_err(|e| e.to_string())?;
    if let Some(host) = parsed.host_str() {
        app.state::<AppState>().browser.lock().unwrap().http_allowed_hosts.insert(host.to_string());
    }
    navigate(app, id, url)
}

pub fn eval_in_tab(app: &AppHandle, id: u32, js: &str) -> Result<(), String> {
    let wv = app.get_webview(&tab_label(id)).ok_or("tab not found")?;
    wv.eval(js).map_err(|e| e.to_string())
}

pub fn reload(app: &AppHandle, id: u32) -> Result<(), String> {
    let wv = app.get_webview(&tab_label(id)).ok_or("tab not found")?;
    wv.reload().map_err(|e| e.to_string())
}

pub fn active_tab(app: &AppHandle) -> Option<u32> {
    app.state::<AppState>().browser.lock().unwrap().active
}

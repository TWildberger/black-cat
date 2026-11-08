mod browser;
mod input;
mod shield;

use browser::{AppState, Snapshot, CHROME, CHROME_HEIGHT, MAIN_WINDOW};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewBuilder, WebviewUrl, WindowEvent,
};

type CmdResult<T = ()> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

// ---------------------------------------------------------------------------
// Commands — callable only from the `chrome` webview (see capabilities/chrome.json)
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_state(app: AppHandle) -> Snapshot {
    browser::snapshot(&app)
}

#[tauri::command]
async fn new_tab(app: AppHandle, query: Option<String>) -> CmdResult<u32> {
    let url = match query.filter(|s| !s.trim().is_empty()) {
        Some(text) => Some(tauri::Url::parse(&input::normalize(&text)).map_err(err)?),
        None => None,
    };
    browser::create_tab(&app, url).map_err(err)
}

#[tauri::command]
async fn close_tab(app: AppHandle, id: u32) -> CmdResult {
    browser::close_tab(&app, id).map_err(err)
}

#[tauri::command]
fn switch_tab(app: AppHandle, id: u32) {
    browser::activate(&app, id);
}

#[tauri::command]
fn navigate(app: AppHandle, id: u32, query: String) -> CmdResult {
    browser::navigate_input(&app, id, &query)
}

#[tauri::command]
fn go_back(app: AppHandle, id: u32) -> CmdResult {
    browser::eval_in_tab(&app, id, "history.back()")
}

#[tauri::command]
fn go_forward(app: AppHandle, id: u32) -> CmdResult {
    browser::eval_in_tab(&app, id, "history.forward()")
}

#[tauri::command]
fn reload(app: AppHandle, id: u32) -> CmdResult {
    browser::reload(&app, id)
}

/// `upgrade = true` retries the blocked URL over HTTPS; `false` allows HTTP for that host.
#[tauri::command]
fn allow_http(app: AppHandle, id: u32, url: String, upgrade: bool) -> CmdResult {
    if upgrade {
        let https = input::https_upgrade(&url).ok_or("not an http:// URL")?;
        browser::navigate(&app, id, &https)
    } else {
        browser::allow_http_once(&app, id, &url)
    }
}

#[tauri::command]
async fn burn_all(app: AppHandle) -> CmdResult {
    browser::burn_all(&app).map_err(err)
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

fn focus_chrome(app: &AppHandle, event: &str) {
    if let Some(chrome) = app.get_webview(CHROME) {
        let _ = chrome.set_focus();
    }
    let _ = app.emit_to(CHROME, event, ());
}

fn build_menu(app: &AppHandle) -> tauri::Result<()> {
    let app_menu = SubmenuBuilder::new(app, "Black Cat")
        .about(None)
        .separator()
        .hide()
        .hide_others()
        .separator()
        .quit()
        .build()?;
    let file = SubmenuBuilder::new(app, "File")
        .item(&MenuItemBuilder::with_id("new_tab", "New Tab").accelerator("CmdOrCtrl+T").build(app)?)
        .item(&MenuItemBuilder::with_id("close_tab", "Close Tab").accelerator("CmdOrCtrl+W").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("focus_address", "Open Location…").accelerator("CmdOrCtrl+L").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("burn", "Burn Everything").accelerator("CmdOrCtrl+Shift+Backspace").build(app)?)
        .build()?;
    // Without an Edit menu, Cmd+C / Cmd+V don't work in macOS webviews.
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "View")
        .item(&MenuItemBuilder::with_id("reload", "Reload").accelerator("CmdOrCtrl+R").build(app)?)
        .item(&MenuItemBuilder::with_id("back", "Back").accelerator("CmdOrCtrl+[").build(app)?)
        .item(&MenuItemBuilder::with_id("forward", "Forward").accelerator("CmdOrCtrl+]").build(app)?)
        .build()?;
    let menu = MenuBuilder::new(app).items(&[&app_menu, &file, &edit, &view]).build()?;
    app.set_menu(menu)?;

    app.on_menu_event(|app, event| {
        let app = app.clone();
        let id = event.id().as_ref().to_string();
        let active = browser::active_tab(&app);
        // Tab creation/closing touches webviews; run off the event callback.
        tauri::async_runtime::spawn(async move {
            let _ = match (id.as_str(), active) {
                ("new_tab", _) => browser::create_tab(&app, None).map(|_| focus_chrome(&app, "focus-address")).map_err(err),
                ("close_tab", Some(tab)) => browser::close_tab(&app, tab).map_err(err),
                ("focus_address", _) => Ok(focus_chrome(&app, "focus-address")),
                ("burn", _) => browser::burn_all(&app).map_err(err),
                ("reload", Some(tab)) => browser::reload(&app, tab),
                ("back", Some(tab)) => browser::eval_in_tab(&app, tab, "history.back()"),
                ("forward", Some(tab)) => browser::eval_in_tab(&app, tab, "history.forward()"),
                _ => Ok(()),
            };
        });
    });
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::new())
        .setup(|app| {
            let handle = app.handle().clone();
            build_menu(&handle)?;

            #[allow(unused_mut)]
            let mut window = tauri::window::WindowBuilder::new(app, MAIN_WINDOW)
                .title("Black Cat")
                .inner_size(1280.0, 820.0)
                .min_inner_size(640.0, 400.0);
            #[cfg(target_os = "macos")]
            {
                // Tab strip sits beside the traffic lights, Safari-style.
                window = window.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
            }
            let window = window.build()?;

            let width = window.inner_size()?.to_logical::<f64>(window.scale_factor()?).width;
            window.add_child(
                WebviewBuilder::new(CHROME, WebviewUrl::App("index.html".into())).incognito(true),
                LogicalPosition::new(0.0, 0.0),
                LogicalSize::new(width, CHROME_HEIGHT),
            )?;

            browser::create_tab(&handle, None)?;

            let win = window.clone();
            window.on_window_event(move |event| {
                if matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
                    browser::relayout(&win);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state, new_tab, close_tab, switch_tab, navigate, go_back, go_forward, reload, allow_http, burn_all
        ])
        .run(tauri::generate_context!())
        .expect("error while running Black Cat");
}

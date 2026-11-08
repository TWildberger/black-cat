fn main() {
    // Declaring the app's commands in a manifest makes every command
    // deny-by-default: only webviews granted a capability (the browser chrome)
    // can call them. Web content in tabs gets no IPC at all.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "get_state",
            "new_tab",
            "close_tab",
            "switch_tab",
            "navigate",
            "go_back",
            "go_forward",
            "reload",
            "allow_http",
            "burn_all",
        ])),
    )
    .expect("failed to run tauri-build");
}

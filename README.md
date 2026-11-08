# Black Cat

A lightweight, privacy-first browser prototype built with [Tauri 2](https://tauri.app) and Rust.
It uses the operating system's own web engine (WebKit on macOS), so the app stays small (~10 MB)
while Rust owns the policy layer: what loads, what's blocked, and what's remembered.

## Features (v0.1 prototype)

| Feature | How it works |
| --- | --- |
| **Ephemeral, isolated tabs** | Each tab is its own native webview with a non-persistent data store. Cookies, storage and cache never touch disk, are never shared between tabs, and are destroyed when the tab closes. **Burn** (🔥 / ⌘⇧⌫) closes everything and starts clean. |
| **Tracker & ad blocking** | Navigations (pages and frames) to listed domains are cancelled in Rust. An injected shield also blocks script-initiated requests: `fetch`, XHR, `sendBeacon`, WebSocket/EventSource, and dynamically inserted `<script>`/`<img>`/`<iframe>`/`<link>`. |
| **HTTPS-only** | Typed addresses default to `https://`. Any plain-HTTP navigation is stopped, with **Try HTTPS** or **Allow** (per host, until Burn). `localhost` is exempt. Non-web schemes (`file:`, app links) are refused. |
| **Fingerprint hardening** | Uniform values (Safari UA, 8 cores, `en-US`, 24-bit colour, screen = window size in 100 px buckets); WebRTC removed (no IP leaks); media devices hidden; WebGL GPU masked; per-session noise on canvas and audio readback; `GPC` + `DNT` sent. Patched functions still report `[native code]`. |
| **Locked-down IPC** | Only the browser chrome webview can call Rust commands (deny-by-default app manifest + a capability scoped to the `chrome` webview). Web content in tabs gets no IPC at all. |

## Run it

Prerequisites (macOS): Xcode Command Line Tools (`xcode-select --install`), Rust (`curl https://sh.rustup.rs -sSf | sh`), Node 18+.

```sh
npm install
npm run dev        # debug build with hot reload of the UI
npm run build      # release .app + .dmg in src-tauri/target/release/bundle/
npm test           # Rust unit tests + script checks
npm run blocklist  # merge a ~3.5k-domain public list into the bundled one
```

## Layout

```
ui/                       browser chrome (tab strip + toolbar) and the new-tab page — plain HTML/CSS/JS
src-tauri/
  src/lib.rs              app setup, menu/shortcuts, IPC commands
  src/browser.rs          tabs, navigation policy (HTTPS-only, blocking), window layout
  src/shield.rs           blocklist parsing + domain matching
  src/input.rs            address-bar parsing (URL vs. search)
  inject/*.js             prelude + fingerprint hardening + shield, injected into every frame
  rules/blocklist.txt     bundled tracker domains
  capabilities/chrome.json  the only IPC grant
```

## Known limitations (it's a prototype)

- **Parser-inserted subresources.** Tracker `<script>`/`<img>` tags written directly in a page's HTML can be fetched by WebKit's preload scanner before the injected shield runs. Frame navigations are still caught in Rust. Fix: native `WKContentRuleList` (first roadmap item).
- **Subresource HTTP.** HTTPS-only covers page and frame navigations; WebKit already blocks most active mixed content on HTTPS pages.
- **Fingerprinting** is reduced, not eliminated. Font enumeration, timing and WebKit-version signals remain.
- **No downloads, history, bookmarks, or extensions** yet. That's intentional while the core is small.

## Roadmap

1. Native content blocking via `WKContentRuleList` (compile EasyList/EasyPrivacy to Safari JSON with `block` + `make-https` rules; applies to *all* subresources, zero JS overhead).
2. Per-site shield toggle and a "what was blocked" popover.
3. Container tabs: opt-in persistent, named data stores (`data_store_identifier`, macOS 14+).
4. DNS-over-HTTPS via a local resolver/proxy.
5. Downloads with quarantine flags; private-by-default history (in-memory, per session).

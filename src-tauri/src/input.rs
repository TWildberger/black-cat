//! Address-bar input handling. Dependency-free so it can be tested with `rustc --test`.

use crate::shield::is_local_host;

pub const SEARCH_URL: &str = "https://duckduckgo.com/?q=";

/// Turns whatever the user typed into a URL string.
/// - explicit schemes are kept (`http://` is still subject to HTTPS-only later)
/// - bare domains get `https://` (HTTPS-first)
/// - local hosts get `http://`
/// - anything else becomes a DuckDuckGo search
pub fn normalize(input: &str) -> String {
    let input = input.trim();
    if input.is_empty() {
        return "about:blank".into();
    }
    if input.contains("://") || input.starts_with("about:") {
        return input.into();
    }
    let host = input.split(['/', '?', '#']).next().unwrap_or("");
    let host_no_port = match host.rsplit_once(':') {
        Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    if !input.contains(char::is_whitespace) && !host_no_port.is_empty() {
        if is_local_host(host_no_port) {
            return format!("http://{input}");
        }
        let looks_like_domain = host_no_port.contains('.')
            && !host_no_port.starts_with('.')
            && !host_no_port.ends_with('.')
            && host_no_port.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.');
        if looks_like_domain {
            return format!("https://{input}");
        }
    }
    format!("{SEARCH_URL}{}", encode_query(input))
}

/// `http://` → `https://`; returns `None` for anything else.
pub fn https_upgrade(url: &str) -> Option<String> {
    url.strip_prefix("http://").map(|rest| format!("https://{rest}"))
}

fn encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_get_https() {
        assert_eq!(normalize("example.com"), "https://example.com");
        assert_eq!(normalize("  news.ycombinator.com/item?id=1 "), "https://news.ycombinator.com/item?id=1");
    }

    #[test]
    fn explicit_schemes_kept() {
        assert_eq!(normalize("http://example.com"), "http://example.com");
        assert_eq!(normalize("about:blank"), "about:blank");
    }

    #[test]
    fn local_hosts_get_http() {
        assert_eq!(normalize("localhost:3000"), "http://localhost:3000");
        assert_eq!(normalize("127.0.0.1:8080/x"), "http://127.0.0.1:8080/x");
    }

    #[test]
    fn everything_else_is_search() {
        assert_eq!(normalize("black cat"), "https://duckduckgo.com/?q=black+cat");
        assert_eq!(normalize("rust&tauri"), "https://duckduckgo.com/?q=rust%26tauri");
        assert_eq!(normalize("hello"), "https://duckduckgo.com/?q=hello");
    }

    #[test]
    fn upgrade() {
        assert_eq!(https_upgrade("http://a.com/x").as_deref(), Some("https://a.com/x"));
        assert_eq!(https_upgrade("https://a.com"), None);
    }
}

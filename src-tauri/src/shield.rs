//! Tracker/ad domain blocking and HTTPS-only policy.
//!
//! Dependency-free on purpose so it can be unit-tested with plain `rustc --test`.

use std::collections::HashSet;

const BUNDLED_LIST: &str = include_str!("../rules/blocklist.txt");

pub struct Shield {
    domains: HashSet<String>,
}

impl Shield {
    pub fn bundled() -> Self {
        Self::from_list(BUNDLED_LIST)
    }

    /// Accepts plain domain lists (`example.com`) and hosts-file lines
    /// (`0.0.0.0 example.com`). `#` starts a comment.
    pub fn from_list(text: &str) -> Self {
        let domains = text
            .lines()
            .filter_map(|line| {
                let line = line.split('#').next()?.trim();
                let domain = line.split_whitespace().last()?;
                let domain = domain.trim_end_matches('.').to_ascii_lowercase();
                let junk = matches!(domain.as_str(), "localhost" | "0.0.0.0" | "127.0.0.1" | "broadcasthost");
                (!domain.is_empty() && domain.contains('.') && !junk).then_some(domain)
            })
            .collect();
        Self { domains }
    }

    pub fn len(&self) -> usize {
        self.domains.len()
    }

    /// True if `host` or any parent domain is on the list
    /// (`a.b.doubleclick.net` matches `doubleclick.net`).
    pub fn is_blocked(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let mut candidate = host.as_str();
        loop {
            if self.domains.contains(candidate) {
                return true;
            }
            match candidate.find('.') {
                Some(i) => candidate = &candidate[i + 1..],
                None => return false,
            }
        }
    }

    /// Domains as a JSON array, consumed by the in-page shield script.
    pub fn domains_json(&self) -> String {
        let mut list: Vec<&str> = self.domains.iter().map(String::as_str).collect();
        list.sort_unstable();
        let quoted: Vec<String> = list.iter().map(|d| format!("\"{}\"", d.replace(['"', '\\'], ""))).collect();
        format!("[{}]", quoted.join(","))
    }
}

/// Hosts that are allowed over plain HTTP without prompting.
pub fn is_local_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost" || host.ends_with(".localhost") || host == "::1" || host.starts_with("127.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_hosts_formats() {
        let s = Shield::from_list("# c\ndoubleclick.net\n0.0.0.0 tracker.example # x\n127.0.0.1 localhost\n\nnodot\n");
        assert_eq!(s.len(), 2);
        assert!(s.is_blocked("doubleclick.net"));
        assert!(s.is_blocked("tracker.example"));
    }

    #[test]
    fn matches_subdomains_but_not_lookalikes() {
        let s = Shield::from_list("doubleclick.net");
        assert!(s.is_blocked("ad.g.DoubleClick.net."));
        assert!(!s.is_blocked("notdoubleclick.net"));
        assert!(!s.is_blocked("net"));
    }

    #[test]
    fn local_hosts() {
        assert!(is_local_host("localhost"));
        assert!(is_local_host("127.0.0.1"));
        assert!(is_local_host("[::1]"));
        assert!(is_local_host("app.localhost"));
        assert!(!is_local_host("example.com"));
    }

    #[test]
    fn bundled_list_loads() {
        let s = Shield::bundled();
        assert!(s.len() > 50);
        assert!(s.is_blocked("www.google-analytics.com"));
        assert!(s.domains_json().starts_with("[\""));
    }
}

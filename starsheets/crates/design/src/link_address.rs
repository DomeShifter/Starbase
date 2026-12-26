//! What counts as an address a person may link to: the one rule for notes, the file preview and the
//! Link window. No egui.

/// Links open only when they are web or mail links.
pub fn safe_link(url: &str) -> bool {
    let u = url.trim_start().to_ascii_lowercase();
    u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:")
}

/// An address a person typed, made safe: web and mail addresses stay, "example.org/x" gets https://,
/// "a@b.co" gets mailto:. Anything else (javascript:, spaces, no dot, "https://" alone) is refused.
pub fn clean_url(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return None;
    }
    if safe_link(s) {
        let rest = s.split_once(':')?.1;
        return rest.trim_start_matches('/').starts_with(|c: char| c.is_alphanumeric() || c == '[').then(|| s.to_string());
    }
    if !s.starts_with(char::is_alphanumeric) {
        return None;
    }
    // "example.org:8080/x" has a port; every other colon before the first slash is a scheme's.
    let host = s.split(['/', '?', '#']).next()?;
    let host_name = match host.split_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => name,
        Some(_) => return None,
        None => host,
    };
    if !host_name.contains('.') {
        return None;
    }
    // An @ further on is part of a web address ("example.org/@name").
    Some(if host.contains('@') { format!("mailto:{s}") } else { format!("https://{s}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_addresses() {
        for (typed, want) in [
            ("https://a.b/c", "https://a.b/c"),
            ("HTTP://nas/x", "HTTP://nas/x"),
            ("mailto:a@b.co", "mailto:a@b.co"),
            ("https://[::1]/", "https://[::1]/"),
            (" example.org/x ", "https://example.org/x"),
            ("example.org:8080/x", "https://example.org:8080/x"),
            ("example.org/a:b", "https://example.org/a:b"),
            ("example.org/@name", "https://example.org/@name"),
            ("a@b.co", "mailto:a@b.co"),
        ] {
            assert_eq!(clean_url(typed).as_deref(), Some(want), "{typed}");
        }
        for bad in [
            "",
            "  ",
            "https://",
            "https:///",
            "mailto:",
            "nodot",
            "two words.org",
            "https://a.b/two words",
            "javascript:alert(1)",
            "javascript:alert(1.2)",
            "data:text/html,a.b",
            "file:///etc/x.txt",
            "C:\\files\\a.txt",
            "\\\\server\\a.txt",
            "/home/a.txt",
            "#sec.1",
            ".",
        ] {
            assert_eq!(clean_url(bad), None, "{bad}");
        }
    }
}

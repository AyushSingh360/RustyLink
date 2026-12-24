//! Validation for desktop-to-phone `OpenUrl` requests.
//!
//! Only absolute `http://` and `https://` URLs are accepted. Shell-sensitive
//! characters are rejected even though callers must never invoke a shell.

use crate::error::SyncError;

/// Maximum accepted URL length.
pub const MAX_OPEN_URL_BYTES: usize = 2048;

/// Validate an `OpenUrl` target and return it unchanged.
pub fn validate_open_url(url: &str) -> Result<&str, SyncError> {
    if url.is_empty() || url.len() > MAX_OPEN_URL_BYTES {
        return Err(SyncError::Protocol(format!(
            "invalid open_url length: {} bytes",
            url.len()
        )));
    }
    if url.chars().any(|ch| {
        ch.is_control()
            || ch.is_whitespace()
            || matches!(
                ch,
                '"' | '\\' | '\'' | '`' | '<' | '>' | '|' | '^' | '{' | '}'
            )
    }) {
        return Err(SyncError::Protocol(
            "open_url contains forbidden characters".to_string(),
        ));
    }

    let rest = if url.len() >= 8 && url[..8].eq_ignore_ascii_case("https://") {
        &url[8..]
    } else if url.len() >= 7 && url[..7].eq_ignore_ascii_case("http://") {
        &url[7..]
    } else {
        return Err(SyncError::Protocol(
            "open_url must use http:// or https://".to_string(),
        ));
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || rest.starts_with('/') {
        return Err(SyncError::Protocol(
            "open_url is missing a host".to_string(),
        ));
    }
    if authority.contains('@') {
        return Err(SyncError::Protocol(
            "open_url must not contain userinfo".to_string(),
        ));
    }

    let (host, port, is_ipv6) = if let Some(stripped) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = stripped.split_once(']') else {
            return Err(SyncError::Protocol(
                "open_url has an unterminated IPv6 host".to_string(),
            ));
        };
        if ipv6.is_empty() {
            return Err(SyncError::Protocol(
                "open_url is missing a host".to_string(),
            ));
        }
        let port = if tail.is_empty() {
            None
        } else if let Some(port) = tail.strip_prefix(':') {
            Some(port)
        } else {
            return Err(SyncError::Protocol(
                "open_url has invalid authority syntax".to_string(),
            ));
        };
        (ipv6, port, true)
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host, Some(port), false),
            None => (authority, None, false),
        }
    };

    let valid_host = !host.is_empty()
        && host.chars().all(|ch| {
            ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') || (is_ipv6 && ch == ':')
        });
    if !valid_host {
        return Err(SyncError::Protocol(
            "open_url has an invalid host".to_string(),
        ));
    }
    if let Some(port) = port {
        if port.is_empty()
            || port.len() > 5
            || !port.chars().all(|ch| ch.is_ascii_digit())
            || port.parse::<u16>().is_err()
        {
            return Err(SyncError::Protocol(
                "open_url has an invalid port".to_string(),
            ));
        }
    }

    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https_urls() {
        for url in [
            "http://example.com",
            "https://example.com/path?q=rustylink#frag",
            "https://sub.example.com:8443/a",
            "https://[::1]:443/",
        ] {
            assert_eq!(validate_open_url(url).expect(url), url);
        }
    }

    #[test]
    fn rejects_non_http_schemes() {
        for url in [
            "ftp://example.com",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "data:text/html,hi",
            "//example.com",
            "example.com",
            "",
        ] {
            assert!(validate_open_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn rejects_quotes_backslash_and_shell_metacharacters() {
        for url in [
            "https://example.com/\"",
            "https://example.com/\\",
            "https://example.com/'",
            "https://example.com/`",
            "https://example.com/<",
            "https://example.com/>",
            "https://example.com/|",
            "https://example.com/^",
            "https://example.com/{",
            "https://example.com/}",
            "https://example.com/a b",
            "https://example.com/\n",
            "https://example.com\r\n",
        ] {
            assert!(validate_open_url(url).is_err(), "{url:?}");
        }
    }

    #[test]
    fn rejects_invalid_authorities_and_ports() {
        for url in [
            "https://",
            "https:///path",
            "https://user:pass@example.com",
            "https://example.com:",
            "https://example.com:99999",
            "https://example.com:abc",
            "https://[::1/path",
            "https://[::1]x/path",
            "https://exa mple.com",
            "https://-bad host/",
            "https://example.com:80:90/",
        ] {
            assert!(validate_open_url(url).is_err(), "{url:?}");
        }
        let too_long = format!("https://example.com/{}", "a".repeat(MAX_OPEN_URL_BYTES));
        assert!(validate_open_url(&too_long).is_err());
    }
}

//! The page's origin, and the Host the helper will answer.

use axum::http::HeaderMap;
use axum::http::header;

/// Whether `Origin` is a page this helper was started for.
///
/// A request with no `Origin` is not a page. The helper talks to a browser
/// page, so that request is refused.
pub fn origin_allowed(headers: &HeaderMap, allowed: &[String]) -> bool {
    match headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok())
    {
        None => false,
        Some(origin) => {
            let origin = origin.trim_end_matches('/').to_ascii_lowercase();
            allowed
                .iter()
                .any(|wanted| wanted.trim_end_matches('/').to_ascii_lowercase() == origin)
        }
    }
}

/// Whether `Host` is this machine's loopback. The helper binds 127.0.0.1;
/// a Host that names somewhere else is refused anyway.
pub fn host_is_local(headers: &HeaderMap) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
        .map(str::trim)
    else {
        return false;
    };
    let name = if let Some(inner) = host.strip_prefix('[') {
        let end = inner.find(']').unwrap_or(0);
        &inner[..end]
    } else {
        host.rsplit_once(':')
            .map(|(name, port)| {
                if port.chars().all(|c| c.is_ascii_digit()) {
                    name
                } else {
                    host
                }
            })
            .unwrap_or(host)
    };
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(
                name.parse::<axum::http::HeaderName>().expect("a header"),
                HeaderValue::from_str(value).expect("a value"),
            );
        }
        map
    }

    #[test]
    fn a_listed_origin_is_allowed() {
        let allowed = vec!["https://xl.example.test".into()];
        assert!(origin_allowed(
            &headers(&[("origin", "https://xl.example.test")]),
            &allowed
        ));
        assert!(origin_allowed(
            &headers(&[("origin", "https://xl.example.test/")]),
            &allowed
        ));
    }

    #[test]
    fn another_origin_is_refused() {
        let allowed = vec!["https://xl.example.test".into()];
        assert!(!origin_allowed(
            &headers(&[("origin", "https://evil.example")]),
            &allowed
        ));
    }

    #[test]
    fn no_origin_is_refused() {
        let allowed = vec!["https://xl.example.test".into()];
        assert!(!origin_allowed(&HeaderMap::new(), &allowed));
    }

    #[test]
    fn a_lookalike_origin_is_refused() {
        let allowed = vec!["https://xl.example.test".into()];
        assert!(!origin_allowed(
            &headers(&[("origin", "https://xl.example.test.evil.com")]),
            &allowed
        ));
    }

    #[test]
    fn loopback_hosts_are_local() {
        assert!(host_is_local(&headers(&[("host", "127.0.0.1")])));
        assert!(host_is_local(&headers(&[("host", "127.0.0.1:9375")])));
        assert!(host_is_local(&headers(&[("host", "localhost")])));
        assert!(host_is_local(&headers(&[("host", "localhost:9375")])));
        assert!(host_is_local(&headers(&[("host", "[::1]")])));
    }

    #[test]
    fn a_foreign_host_is_not_local() {
        assert!(!host_is_local(&headers(&[("host", "example.com")])));
        assert!(!host_is_local(&headers(&[("host", "0.0.0.0:9375")])));
        assert!(!host_is_local(&headers(&[("host", "127.0.0.1.evil.com")])));
        assert!(!host_is_local(&HeaderMap::new()));
    }
}

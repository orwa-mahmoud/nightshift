//! Who may talk to the server. Every request must name this computer as its host, so no other
//! name reaches the server through a DNS trick, and must not come from another site, except a tab
//! opening the app's page. `/api/` also needs the app's private key, from the cookie the first
//! visit sets or from the header; a chat session's MCP endpoint checks its own token instead.

use crate::contract::{error, value};

/// The names this computer answers to.
const LOCAL_NAMES: [&str; 2] = ["127.0.0.1", "localhost"];
const API_PREFIX: &str = "/api/";

/// The headers the guard reads, lower-cased names.
pub struct Request<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub host: Option<&'a str>,
    pub origin: Option<&'a str>,
    pub fetch_site: Option<&'a str>,
    pub fetch_mode: Option<&'a str>,
    pub fetch_dest: Option<&'a str>,
    pub key_header: Option<&'a str>,
    pub cookie: Option<&'a str>,
}

/// Why a request is refused: its status and the error code it gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    pub status: u16,
    pub code: &'static str,
}

fn allowed_hosts(port: u16) -> [String; 2] {
    LOCAL_NAMES.map(|name| format!("{name}:{port}"))
}

/// The app's own address, which a request's path is read against.
#[must_use]
pub fn app_origin(port: u16) -> String {
    format!("http://{}:{port}", LOCAL_NAMES[0])
}

/// Two keys compared in time that does not depend on where they differ.
#[must_use]
pub fn keys_match(given: Option<&str>, expected: &str) -> bool {
    let Some(given) = given else { return false };
    let (a, b) = (given.as_bytes(), expected.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0_u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A cookie's value from a `Cookie` header, percent-decoded.
#[must_use]
pub fn cookie_value(header: Option<&str>, name: &str) -> Option<String> {
    header?.split(';').find_map(|part| {
        let (key, rest) = part.trim().split_once('=')?;
        (key == name).then(|| percent_decode(rest))
    })
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(b) = text
                .get(i + 1..i + 3)
                .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A browser opening the app's page in its own tab, from a link in another app or a typed
/// address. It reads nothing and changes nothing; every call the page then makes is checked.
fn opens_page(r: &Request<'_>) -> bool {
    matches!(r.method, "GET" | "HEAD")
        && r.fetch_mode == Some("navigate")
        && r.fetch_dest == Some("document")
        && !r.url.starts_with(API_PREFIX)
}

/// The refusal a request gets, or `None` when it may go on.
#[must_use]
pub fn check(r: &Request<'_>, port: u16, key: &str) -> Option<Refusal> {
    let refused = |status: u16, code: &str| {
        Some(Refusal {
            status,
            code: error(code),
        })
    };
    let hosts = allowed_hosts(port);
    if !r.host.is_some_and(|h| hosts.iter().any(|a| a == h)) {
        return refused(crate::contract::status("forbidden"), "forbiddenHost");
    }
    let foreign_origin = r
        .origin
        .is_some_and(|o| !hosts.iter().any(|h| o == format!("http://{h}")));
    if foreign_origin || (r.fetch_site == Some("cross-site") && !opens_page(r)) {
        return refused(crate::contract::status("forbidden"), "forbiddenOrigin");
    }
    if !r.url.starts_with(API_PREFIX) || r.url.starts_with(value("CHAT_PATHS", "mcpPrefix")) {
        return None;
    }
    let cookie = cookie_value(r.cookie, value("AUTH", "cookieName"));
    let given = r.key_header.or(cookie.as_deref());
    if keys_match(given, key) {
        None
    } else {
        refused(crate::contract::status("unauthorized"), "unauthorized")
    }
}

/// The cookie the first visit gets: readable by no script, sent to this server only.
#[must_use]
pub fn key_cookie(key: &str) -> String {
    format!(
        "{}={key}; HttpOnly; SameSite=Strict; Path=/",
        value("AUTH", "cookieName")
    )
}

#[cfg(test)]
mod tests {
    use super::{check, keys_match, Request};

    const KEY: &str = "k3y";

    fn request<'a>() -> Request<'a> {
        Request {
            method: "GET",
            url: "/api/projects",
            host: Some("127.0.0.1:4100"),
            origin: None,
            fetch_site: None,
            fetch_mode: None,
            fetch_dest: None,
            key_header: Some(KEY),
            cookie: None,
        }
    }

    #[test]
    fn a_request_with_the_key_from_this_computer_passes() {
        assert_eq!(check(&request(), 4100, KEY), None);
        let cookie = Request {
            key_header: None,
            cookie: Some("a=b; nightshift_key=k3y"),
            ..request()
        };
        assert_eq!(check(&cookie, 4100, KEY), None);
    }

    #[test]
    fn another_host_another_origin_or_no_key_is_refused() {
        let code = |r: &Request<'_>| check(r, 4100, KEY).map(|x| (x.status, x.code));
        assert_eq!(
            code(&Request {
                host: Some("evil.test:4100"),
                ..request()
            }),
            Some((403, "forbidden-host"))
        );
        assert_eq!(
            code(&Request {
                origin: Some("http://evil.test"),
                ..request()
            }),
            Some((403, "forbidden-origin"))
        );
        assert_eq!(
            code(&Request {
                fetch_site: Some("cross-site"),
                ..request()
            }),
            Some((403, "forbidden-origin"))
        );
        assert_eq!(
            code(&Request {
                key_header: None,
                ..request()
            }),
            Some((401, "unauthorized"))
        );
        assert_eq!(
            code(&Request {
                key_header: Some("k3x"),
                ..request()
            }),
            Some((401, "unauthorized"))
        );
        assert!(!keys_match(Some("k3"), KEY));
    }

    #[test]
    fn a_tab_opening_the_page_from_elsewhere_passes() {
        let page = Request {
            url: "/",
            fetch_site: Some("cross-site"),
            fetch_mode: Some("navigate"),
            fetch_dest: Some("document"),
            key_header: None,
            ..request()
        };
        assert_eq!(check(&page, 4100, KEY), None);
    }
}

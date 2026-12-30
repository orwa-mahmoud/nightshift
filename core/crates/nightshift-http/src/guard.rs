//! Who may talk to the server. Every request must name the loopback address as its host, so no other
//! name reaches the server through a DNS trick, and must not come from another site, except a tab
//! opening the app's page. `/api/` also needs the app's private key or the session of a browser that
//! signed in; a chat session's MCP endpoint checks its own token instead.

use nightshift_application::app::contract::{error, value};
use nightshift_domain::url_text::query_value;

use crate::sign_in::{self, SignIns};

/// The loopback address the server listens on; nothing off the computer reaches it.
pub const LOOPBACK: &str = "127.0.0.1";
/// The name a person may type for that address; a page opened there goes to [`LOOPBACK`].
const LOCALHOST: &str = "localhost";
/// The host names a request may give: the loopback address and its name.
const LOCAL_NAMES: [&str; 2] = [LOOPBACK, LOCALHOST];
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
    pub session_header: Option<&'a str>,
}

/// What a caller proves itself with: the app's key, or what a browser signed in with.
pub struct Keys<'a> {
    pub key: &'a str,
    pub sign_ins: &'a SignIns,
}

impl Keys<'_> {
    /// Whether `r` carries the app's key, a browser's session, or the pass for what a browser loads
    /// by itself.
    fn open(&self, r: &Request<'_>) -> bool {
        keys_match(r.key_header, self.key)
            || r.session_header
                .is_some_and(|s| self.sign_ins.is_session(s))
            || r.method == "GET"
                && sign_in::is_loaded(crate::path_of(r.url))
                && query_value(r.url, value("AUTH", "passParam"))
                    .is_some_and(|pass| self.sign_ins.is_pass(&pass))
    }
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

/// A browser opening the app's page in its own tab, from a link in another app or a typed
/// address. It reads nothing and changes nothing; every call the page then makes is checked.
fn opens_page(r: &Request<'_>) -> bool {
    matches!(r.method, "GET" | "HEAD")
        && r.fetch_mode == Some("navigate")
        && r.fetch_dest == Some("document")
        && !r.url.starts_with(API_PREFIX)
}

/// Where a page opened at `localhost` goes: the same path and query at [`app_origin`]. `None`
/// when this request stays at the name it used. The host of the answer is the server's own
/// constant; a path that would leave this server or split a header is replaced by `/`.
#[must_use]
pub fn redirect_localhost_page(r: &Request<'_>, port: u16) -> Option<String> {
    if !opens_page(r) {
        return None;
    }
    let localhost = format!("{LOCALHOST}:{port}");
    if r.host != Some(localhost.as_str()) {
        return None;
    }
    Some(format!(
        "{}{}",
        app_origin(port),
        kept_on_this_server(r.url)
    ))
}

/// The request's path and query when they stay on this server; `/` otherwise.
fn kept_on_this_server(url: &str) -> &str {
    let path = crate::path_of(url);
    if path.starts_with('/') && !path.starts_with("//") && !url.chars().any(char::is_control) {
        url
    } else {
        "/"
    }
}

/// The refusal a request gets, or `None` when it may go on.
#[must_use]
pub fn check(r: &Request<'_>, port: u16, keys: &Keys<'_>) -> Option<Refusal> {
    let refused = |status: u16, code: &str| {
        Some(Refusal {
            status,
            code: error(code),
        })
    };
    let hosts = allowed_hosts(port);
    if !r.host.is_some_and(|h| hosts.iter().any(|a| a == h)) {
        return refused(
            nightshift_application::app::contract::status("forbidden"),
            "forbiddenHost",
        );
    }
    let foreign_origin = r
        .origin
        .is_some_and(|o| !hosts.iter().any(|h| o == format!("http://{h}")));
    if foreign_origin || (r.fetch_site == Some("cross-site") && !opens_page(r)) {
        return refused(
            nightshift_application::app::contract::status("forbidden"),
            "forbiddenOrigin",
        );
    }
    let path = crate::path_of(r.url);
    // A start asks the server to prove itself, a browser gives the code it signs in with, and a page
    // that is not signed in reads the command that signs it in.
    let proves = r.method == "GET" && path == value("API_PATHS", "instance");
    let signs_in = r.method == "POST" && path == value("API_PATHS", "signIn");
    let asks_how = r.method == "GET" && path == value("START_PATHS", "command");
    if !r.url.starts_with(API_PREFIX)
        || proves
        || signs_in
        || asks_how
        || r.url.starts_with(value("CHAT_PATHS", "mcpPrefix"))
    {
        return None;
    }
    if keys.open(r) {
        None
    } else {
        refused(
            nightshift_application::app::contract::status("unauthorized"),
            "unauthorized",
        )
    }
}

/// Whether a request is the person's own click on the app's screen: it carries the person's
/// header from the screen, and the browser says it came from the app's own page. A script or an
/// agent outside the browser can set the header but not the browser's fetch metadata, and an
/// agent's catalog or MCP call is never sent with either.
#[must_use]
pub fn by_person(person_header: Option<&str>, fetch_site: Option<&str>) -> bool {
    person_header == Some(PERSON_CLICKED) && fetch_site == Some(SAME_ORIGIN)
}

/// The value the person's header carries on a click.
const PERSON_CLICKED: &str = "1";
/// The fetch site a browser names for a request from the app's own page.
const SAME_ORIGIN: &str = "same-origin";

#[cfg(test)]
mod tests {
    use super::{check, keys_match, Keys, Refusal, Request};
    use crate::sign_in::{self, SignIns};

    const KEY: &str = "k3y";

    fn checked(r: &Request<'_>, sign_ins: &SignIns) -> Option<Refusal> {
        check(r, 4100, &Keys { key: KEY, sign_ins })
    }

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
            session_header: None,
        }
    }

    #[test]
    fn a_request_with_the_key_from_this_computer_passes() {
        assert_eq!(checked(&request(), &SignIns::default()), None);
    }

    #[test]
    fn a_browser_calls_with_its_session_and_loads_files_with_its_pass() {
        nightshift_application::connect(nightshift_infra::adapters());
        let sign_ins = SignIns::default();
        let code = sign_in::code(KEY, 4100).expect("a code");
        let browser = sign_ins
            .redeem(&code, KEY, 4100)
            .expect("random")
            .expect("signed in");
        let call = Request {
            key_header: None,
            session_header: Some(&browser.session),
            ..request()
        };
        assert_eq!(checked(&call, &sign_ins), None);
        assert!(checked(&call, &SignIns::default()).is_some());
        let load = |path: &str, method: &str| {
            let url = format!("{path}?v=1&pass={}", browser.pass);
            checked(
                &Request {
                    url: &url,
                    method,
                    key_header: None,
                    ..request()
                },
                &sign_ins,
            )
        };
        assert_eq!(load("/api/settings/background", "GET"), None);
        assert!(load("/api/settings/background", "PUT").is_some());
        assert!(load("/api/projects", "GET").is_some());
    }

    #[test]
    fn a_page_that_is_not_signed_in_reads_how_to_sign_in_and_another_site_does_not() {
        let nobody = SignIns::default();
        let ask = |method, origin| {
            checked(
                &Request {
                    url: "/api/start-command",
                    method,
                    origin,
                    key_header: None,
                    ..request()
                },
                &nobody,
            )
            .map(|x| x.status)
        };
        assert_eq!(ask("GET", None), None);
        assert_eq!(ask("GET", Some("http://evil.test")), Some(403));
        assert_eq!(ask("POST", None), Some(401));
    }

    #[test]
    fn another_host_another_origin_or_no_key_is_refused() {
        let nobody = SignIns::default();
        let code = |r: &Request<'_>| checked(r, &nobody).map(|x| (x.status, x.code));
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
    fn only_the_persons_click_from_the_apps_own_page_counts_as_theirs() {
        assert!(super::by_person(Some("1"), Some("same-origin")));
        assert!(!super::by_person(None, Some("same-origin")));
        assert!(!super::by_person(Some("1"), None));
        assert!(!super::by_person(Some("1"), Some("same-site")));
        assert!(!super::by_person(Some("true"), Some("same-origin")));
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
        assert_eq!(checked(&page, &SignIns::default()), None);
    }

    fn page_at<'a>(host: &'a str, url: &'a str) -> Request<'a> {
        Request {
            method: "GET",
            url,
            host: Some(host),
            origin: None,
            fetch_site: None,
            fetch_mode: Some("navigate"),
            fetch_dest: Some("document"),
            key_header: None,
            session_header: None,
        }
    }

    #[test]
    fn a_page_opened_at_localhost_goes_to_the_loopback_address_with_its_path_and_query() {
        assert_eq!(
            super::redirect_localhost_page(
                &page_at("localhost:5123", "/projects/p1?tab=shifts"),
                5123
            )
            .as_deref(),
            Some("http://127.0.0.1:5123/projects/p1?tab=shifts")
        );
        assert_eq!(
            super::redirect_localhost_page(
                &Request {
                    method: "HEAD",
                    ..page_at("localhost:4100", "/")
                },
                4100
            )
            .as_deref(),
            Some("http://127.0.0.1:4100/")
        );
    }

    #[test]
    fn only_a_browser_opening_a_page_at_localhost_is_sent_on() {
        let stays = |r: &Request<'_>| super::redirect_localhost_page(r, 4100);
        assert_eq!(stays(&page_at("127.0.0.1:4100", "/projects/p1")), None);
        assert_eq!(
            stays(&Request {
                url: "/api/projects",
                ..page_at("localhost:4100", "/api/projects")
            }),
            None
        );
        assert_eq!(
            stays(&Request {
                url: "/api/instance",
                ..page_at("localhost:4100", "/api/instance")
            }),
            None
        );
        assert_eq!(
            stays(&Request {
                url: "/api/mcp/sessions/s1",
                method: "POST",
                fetch_mode: None,
                fetch_dest: None,
                ..page_at("localhost:4100", "/api/mcp/sessions/s1")
            }),
            None
        );
        assert_eq!(
            stays(&Request {
                url: "/assets/app.js",
                fetch_mode: Some("no-cors"),
                fetch_dest: Some("script"),
                ..page_at("localhost:4100", "/assets/app.js")
            }),
            None
        );
        assert_eq!(
            stays(&Request {
                url: "/assets/app.css",
                fetch_mode: Some("no-cors"),
                fetch_dest: Some("style"),
                ..page_at("localhost:4100", "/assets/app.css")
            }),
            None
        );
        assert_eq!(
            stays(&Request {
                fetch_mode: None,
                fetch_dest: None,
                ..page_at("localhost:4100", "/")
            }),
            None
        );
        assert_eq!(
            stays(&Request {
                method: "POST",
                ..page_at("localhost:4100", "/")
            }),
            None
        );
    }

    #[test]
    fn a_foreign_host_is_still_refused() {
        let foreign = page_at("evil.test:4100", "/");
        assert_eq!(
            checked(&foreign, &SignIns::default()).map(|x| (x.status, x.code)),
            Some((403, "forbidden-host"))
        );
        assert_eq!(super::redirect_localhost_page(&foreign, 4100), None);
    }

    #[test]
    fn a_path_that_would_leave_this_server_or_split_a_header_goes_to_the_first_page() {
        let to = |url: &str| super::redirect_localhost_page(&page_at("localhost:4100", url), 4100);
        assert_eq!(
            to("//evil.example").as_deref(),
            Some("http://127.0.0.1:4100/")
        );
        assert_eq!(
            to("//evil.example/projects/p1?tab=shifts").as_deref(),
            Some("http://127.0.0.1:4100/")
        );
        assert_eq!(
            to("/projects/p1\r\nLocation: http://evil.example").as_deref(),
            Some("http://127.0.0.1:4100/")
        );
        for location in [
            to("//evil.example"),
            to("/projects/p1\r\nLocation: http://evil.example"),
        ] {
            let location = location.expect("a redirect");
            assert!(location.starts_with("http://127.0.0.1:4100/"));
            assert!(!location.contains("evil.example"));
            assert!(!location.contains(['\r', '\n']));
        }
    }
}

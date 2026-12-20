//! The app's HTTP server: `ns ui`. It listens on the loopback address only, refuses requests from
//! other sites, needs the app's private key on every `/api/` call, serves the UI's files, and turns
//! each request into an application operation. The server runs while the app is open; nothing
//! about it runs in the background otherwise.

mod answer;
mod events;
pub mod guard;
mod routes;
mod ui;

pub use routes::timeline::timeline_json;

use std::sync::{Arc, RwLock};

use nightshift_application::app::board::{Boards, NsStarts, Parts};
use nightshift_application::app::characters::Characters;
use nightshift_application::app::chat::{Chat, ChatPrompts};
use nightshift_application::app::council::{Councils, NsPlans, PlanFiles};
use nightshift_application::app::delegations::Delegations;
use nightshift_application::app::look_up::LookUp;
use nightshift_application::app::schedules::Scheduler;
use nightshift_application::app::skills::Skills;
use nightshift_application::app::{catalog, connectors, contract, settings};
use tiny_http::{Request, Server};

pub use answer::Answer;

/// How many ports past the first one the server tries when one is taken.
const PORT_TRIES: u16 = 50;
/// The port tried first when none is named.
const DEFAULT_PORT: u16 = 4100;

/// What the running server shares with every request.
pub struct Shared {
    pub port: u16,
    pub key: String,
    /// The screens served, which an update replaces while the app runs.
    pub screens: RwLock<ui::Found>,
    pub events: Arc<events::Hub>,
    pub chat: Arc<Chat>,
    pub councils: Arc<Councils>,
    pub boards: Arc<Boards>,
    pub characters: Arc<Characters>,
    pub skills: Arc<Skills>,
    pub delegations: Arc<Delegations>,
    /// What the conversations' agents answer from; they reach it for as long as it is kept.
    pub look_up: Arc<LookUp>,
    pub scheduler: Arc<Scheduler>,
}

/// The size of the app's private key.
const KEY_BYTES: usize = 32;

/// The app's private key: random bytes from the system's secure source, URL-safe.
fn new_key() -> Result<String, String> {
    nightshift_infra::ids::secret(KEY_BYTES).map(|b| nightshift_domain::base64::encode_url(&b))
}

/// The exit status of a command line `ns ui` cannot use.
const USAGE_EXIT: u8 = 2;

fn help() -> String {
    format!(
        "Usage: ns ui [--port <number>] [--no-open] [--screens <version>] [--list-screens]\n\nStarts the Nightshift app and opens it in your browser.\nAn agent on the same computer uses the catalog over MCP at {}, with the\nheader {} and the key from the link the command prints.\n\n  --port <number>  the first port to try (the next free one is used when it is taken)\n  --no-open        print the link without opening the browser\n  --screens <version>\n                   serve that installed version of the screens for this start, over the\n                   pinned one and the newest that fits this core\n  --list-screens   print the installed screens and the ones this core serves, then exit\n  --help           show this help\n",
        contract::text("CATALOG_MCP_PATH"),
        contract::value("AUTH", "headerName")
    )
}

fn usage() -> u8 {
    eprint!("{}", help());
    USAGE_EXIT
}

/// Listen on the first free port from `first`, on the loopback address.
fn listen(first: u16) -> Result<Server, String> {
    let mut last = String::new();
    for port in (0..PORT_TRIES).filter_map(|n| first.checked_add(n)) {
        match Server::http((guard::LOOPBACK, port)) {
            Ok(server) => return Ok(server),
            Err(e) => last = e.to_string(),
        }
        if first == 0 {
            break;
        }
    }
    Err(format!("no free port from {first}: {last}"))
}

/// What the command line of `ns ui` asks for.
struct Options<'a> {
    port: u16,
    open: bool,
    /// The installed screens to serve for this start, over the pinned and the newest.
    screens: Option<&'a str>,
    /// Only say which screens are installed and served.
    list_screens: bool,
}

/// The options `args` name, or the exit status when they ask for the help or cannot be used.
fn options(args: &[String]) -> Result<Options<'_>, u8> {
    let mut options = Options {
        port: DEFAULT_PORT,
        open: true,
        screens: None,
        list_screens: false,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                let Some(p) = args.get(i + 1).and_then(|v| v.parse::<u16>().ok()) else {
                    eprintln!("--port must be a number from 0 to 65535");
                    return Err(usage());
                };
                options.port = p;
                i += 2;
            }
            "--no-open" => {
                options.open = false;
                i += 1;
            }
            "--screens" => {
                let Some(version) = args.get(i + 1).filter(|v| !v.is_empty()) else {
                    eprintln!("--screens needs the version of installed screens");
                    return Err(usage());
                };
                options.screens = Some(version.as_str());
                i += 2;
            }
            "--list-screens" => {
                options.list_screens = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{}", help());
                return Err(0);
            }
            other => {
                eprintln!("ns ui: unknown argument: {other}");
                return Err(usage());
            }
        }
    }
    Ok(options)
}

/// Print every version of the screens `ns ui --screens` can serve, one a line.
fn print_screens(screens: Option<&str>) -> u8 {
    match ui::list(screens) {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            0
        }
        Err(e) => {
            eprintln!("ns ui: {e}");
            1
        }
    }
}

/// `ns ui [--port N] [--no-open] [--screens V] [--list-screens]`: start the app's server and print
/// its link, or only say which screens it would serve.
#[must_use]
pub fn run(args: &[String]) -> u8 {
    let Options {
        port,
        open,
        screens,
        list_screens,
    } = match options(args) {
        Ok(options) => options,
        Err(code) => return code,
    };
    if list_screens {
        return print_screens(screens);
    }
    let screens = match ui::prepare(screens) {
        Ok(found) => found,
        Err(e) => {
            eprintln!("ns ui: {e}");
            return 1;
        }
    };
    let server = match listen(port) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Nightshift could not start: {e}");
            return 1;
        }
    };
    let port = server.server_addr().to_ip().map_or(port, |a| a.port());
    let key = match new_key() {
        Ok(k) => k,
        Err(e) => {
            eprintln!("Nightshift could not start: {e}");
            return 1;
        }
    };
    let app_folder = match settings::folder() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Nightshift could not start: {e}");
            return 1;
        }
    };
    let hub = Arc::new(events::Hub::default());
    let kept = match conversations(&hub, app_folder, port) {
        Ok(all) => all,
        Err(e) => {
            eprintln!("Nightshift could not start: {e}");
            return 1;
        }
    };
    let start_lines = ui::start_lines(&screens.lines);
    let scheduler = Scheduler::new(Box::new(ChatPrompts(Arc::clone(&kept.chat))));
    scheduler.start();
    let shared = Arc::new(Shared {
        port,
        key,
        screens: RwLock::new(screens),
        events: hub,
        chat: kept.chat,
        councils: kept.councils,
        boards: kept.boards,
        characters: kept.characters,
        skills: kept.skills,
        delegations: kept.delegations,
        look_up: kept.look_up,
        scheduler,
    });
    events::watch_projects(Arc::clone(&shared));
    let url = guard::app_origin(port);
    let open_url = format!(
        "{url}/?{}={}",
        contract::value("AUTH", "queryParam"),
        shared.key
    );
    println!("Nightshift is running at {url}\nOpen it with this link (it signs this browser in):\n{open_url}");
    println!(
        "An agent on the same computer reaches the catalog at {url}{} with the header {} and the key from that link.",
        contract::text("CATALOG_MCP_PATH"),
        contract::value("AUTH", "headerName")
    );
    for line in start_lines {
        println!("{line}");
    }
    if open {
        ui::open_in_browser(&open_url);
    }
    for request in server.incoming_requests() {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || handle(&shared, request));
    }
    0
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

/// One request, start to finish.
fn handle(shared: &Shared, mut request: Request) {
    let method = request.method().as_str().to_owned();
    let url = request.url().to_owned();
    let refused = guard::check(
        &guard::Request {
            method: &method,
            url: &url,
            host: header(&request, "host"),
            origin: header(&request, "origin"),
            fetch_site: header(&request, "sec-fetch-site"),
            fetch_mode: header(&request, "sec-fetch-mode"),
            fetch_dest: header(&request, "sec-fetch-dest"),
            key_header: header(&request, contract::value("AUTH", "headerName")),
            cookie: header(&request, "cookie"),
        },
        shared.port,
        &shared.key,
    );
    if let Some(r) = refused {
        return answer::send(request, &Answer::error(r.status, r.code, None));
    }
    if method == "GET" && !url.starts_with("/api/") {
        if let Some(answer) = key_redirect(shared, &url) {
            return answer::send(request, &answer);
        }
    }
    if url.starts_with("/api/") {
        if method == "GET" && path_of(&url) == contract::value("API_PATHS", "events") {
            return events::stream(shared, request);
        }
        let content_type = header(&request, "content-type")
            .and_then(|t| t.split(';').next())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        // A file attached to a message is written as it arrives, whatever its size.
        if routes::is_upload(&method, &url, &content_type) {
            let length = header(&request, "content-length").and_then(|v| v.trim().parse().ok());
            let answer = routes::upload(shared, &url, &content_type, length, request.as_reader());
            return answer::send(request, &answer);
        }
        let image = nightshift_application::app::settings::is_image_type(&content_type);
        let body = match read_body(&mut request, image) {
            Ok(b) => b,
            Err(answer) => {
                eprintln!("ns ui: {method} {url}: the request body was refused");
                return answer::send(request, &answer);
            }
        };
        let authorization = header(&request, "authorization").map(str::to_owned);
        let by_person = guard::by_person(
            header(&request, contract::text("PERSON_CLICK_HEADER")),
            header(&request, "sec-fetch-site"),
        );
        let call = routes::Call {
            method: &method,
            url: &url,
            content_type: &content_type,
            authorization: authorization.as_deref(),
            by_person,
            body: &body,
        };
        let answer = routes::route(shared, &call);
        return answer::send(request, &answer);
    }
    answer::send(request, &ui::page(shared, &method, path_of(&url)));
}

/// The app's conversations, planning councils, proposal boards, characters and delegations.
struct Conversations {
    chat: Arc<Chat>,
    councils: Arc<Councils>,
    boards: Arc<Boards>,
    characters: Arc<Characters>,
    skills: Arc<Skills>,
    delegations: Arc<Delegations>,
    look_up: Arc<LookUp>,
}

/// The app's conversations, planning councils, proposal boards, characters and delegations, kept in
/// `app_folder`, each loaded from what earlier runs of the app kept.
fn conversations(
    hub: &Arc<events::Hub>,
    app_folder: std::path::PathBuf,
    port: u16,
) -> Result<Conversations, String> {
    let sink: Arc<dyn catalog::Sink> = hub.clone();
    let bridge = Arc::new(catalog::Bridge::new(Arc::clone(&sink)));
    nightshift_infra::agent_process::keep_in(&app_folder);
    std::thread::spawn(|| {
        for folder in nightshift_infra::old_versions::clear() {
            eprintln!("ns ui: cleared {}, which nothing uses", folder.display());
        }
    });
    let chat = Chat::new(
        Arc::clone(&sink),
        bridge,
        connectors::system_spawner(),
        app_folder.clone(),
        guard::app_origin(port),
    );
    chat.load().map_err(|e| format!("{e:?}"))?;
    let plans: Arc<dyn PlanFiles> = Arc::new(NsPlans);
    let councils = Councils::new(
        &chat,
        Arc::clone(&sink),
        app_folder.clone(),
        Arc::clone(&plans),
    );
    councils.load().map_err(|e| format!("{e:?}"))?;
    let skills = Skills::new(app_folder.clone());
    let characters = Characters::new(&chat, &councils, &skills, app_folder.clone());
    characters.load().map_err(|e| format!("{e:?}"))?;
    let delegations = Delegations::new(&chat, app_folder.clone());
    let look_up = LookUp::new(&chat, &councils);
    let boards = Boards::new(
        Parts {
            councils: Arc::clone(&councils),
            delegations: Arc::clone(&delegations),
            plans,
            starts: Arc::new(NsStarts),
            sink,
        },
        app_folder,
    );
    Ok(Conversations {
        chat,
        councils,
        boards,
        characters,
        skills,
        delegations,
        look_up,
    })
}

/// The largest JSON body the server reads.
const JSON_BODY_LIMIT: u64 = 1024 * 1024;

/// The request's body, up to the limit for its kind: an image up to the contract's background
/// limit, anything else up to `JSON_BODY_LIMIT`.
fn read_body(request: &mut Request, image: bool) -> Result<Vec<u8>, Answer> {
    let limit = if image {
        contract::number("BACKGROUND_MAX_BYTES")
    } else {
        JSON_BODY_LIMIT
    };
    let mut body = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(request.as_reader(), limit + 1),
        &mut body,
    )
    .map_err(|e| {
        Answer::error(
            contract::status("badRequest"),
            contract::error("invalidRequest"),
            Some(&format!("the request body could not be read: {e}")),
        )
    })?;
    if u64::try_from(body.len()).unwrap_or(u64::MAX) > limit {
        let code = if image {
            "imageTooLarge"
        } else {
            "invalidRequest"
        };
        return Err(Answer::error(
            contract::status("payloadTooLarge"),
            contract::error(code),
            Some(&format!("the body is larger than {limit} bytes")),
        ));
    }
    Ok(body)
}

/// The path of a request URL, without its query.
#[must_use]
pub fn path_of(url: &str) -> &str {
    url.split_once('?').map_or(url, |(p, _)| p)
}

/// A page address that carries the key: the key moves into a cookie and leaves the address bar.
fn key_redirect(shared: &Shared, url: &str) -> Option<Answer> {
    let (path, query) = url.split_once('?')?;
    let name = contract::value("AUTH", "queryParam");
    let mut given = None;
    let rest: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if k == name {
                given = Some(v.to_owned());
                false
            } else {
                true
            }
        })
        .collect();
    let given = given?;
    let location = if rest.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", rest.join("&"))
    };
    let mut answer = Answer::redirect(&location);
    if guard::keys_match(Some(&given), &shared.key) {
        answer = answer.with_header("set-cookie", &guard::key_cookie(&shared.key));
    }
    Some(answer)
}

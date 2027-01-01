//! The app's HTTP server: `ns ui`. It listens on the loopback address only, refuses requests from
//! other sites, needs the app's private key or a signed-in browser on every `/api/` call, serves the UI's files, and turns
//! each request into an application operation. The server runs while the app is open; nothing
//! about it runs in the background otherwise.

#![cfg_attr(
    test,
    allow(
        clippy::disallowed_methods,
        clippy::disallowed_types,
        reason = "a test prepares and reads the disk from outside the program"
    )
)]

mod answer;
mod events;
pub mod guard;
mod instance;
mod own_look;
mod routes;
mod sign_in;
mod start_command;
mod ui;

pub use routes::timeline::timeline_json;

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use nightshift_application::app::board::{Boards, NsStarts, Parts};
use nightshift_application::app::characters::Characters;
use nightshift_application::app::chat::{Chat, ChatPrompts};
use nightshift_application::app::control_room::ControlRoom;
use nightshift_application::app::council::{Councils, NsPlans, PlanFiles};
use nightshift_application::app::delegations::Delegations;
use nightshift_application::app::look_up::LookUp;
use nightshift_application::app::schedules::Scheduler;
use nightshift_application::app::skills::Skills;
use nightshift_application::app::told::Told;
use nightshift_application::app::{catalog, connectors, contract, find, plans, projects, settings};
use nightshift_application::project::site::Site;
use nightshift_application::project::state_dir;
use nightshift_application::project::workspace::{self, WorkspaceError};
use nightshift_application::record::migrate;
use nightshift_application::system::clock;
use nightshift_application::told_changes;
use nightshift_domain::fits::{titled, PLAN};
use nightshift_domain::state_kind::StateKind;
use tiny_http::{Request, Server};

pub use answer::Answer;
use instance::{Found, Instance, Launch};

/// How many ports past the first one the server tries when one is taken.
const PORT_TRIES: u16 = 50;
/// The port tried first when none is named.
const DEFAULT_PORT: u16 = 4100;

/// What the running server shares with every request.
pub struct Shared {
    pub port: u16,
    /// What a person types to start this app again.
    pub start_command: String,
    pub key: String,
    /// The browsers signed in to this server.
    pub sign_ins: sign_in::SignIns,
    /// The screens served, which an update replaces while the app runs.
    pub screens: RwLock<ui::Found>,
    pub events: Arc<events::Hub>,
    pub chat: Arc<Chat>,
    pub councils: Arc<Councils>,
    pub boards: Arc<Boards>,
    pub characters: Arc<Characters>,
    pub skills: Arc<Skills>,
    pub delegations: Arc<Delegations>,
    /// What each agent is told, and the files of it a person may change.
    pub told: Told,
    /// What the conversations' agents answer from; they reach it for as long as it is kept.
    pub look_up: Arc<LookUp>,
    pub scheduler: Arc<Scheduler>,
    pub control_room: Arc<ControlRoom>,
}

/// The file in the person's app folder that the one app holds which runs their schedules.
const SCHEDULES_TURN: &str = "schedules.lock";

/// The size of the app's private key.
const KEY_BYTES: usize = 32;

/// The app's private key: random bytes from the system's secure source, URL-safe.
fn new_key() -> Result<String, String> {
    nightshift_application::record::ids::secret(KEY_BYTES)
        .map(|b| nightshift_domain::base64::encode_url(&b))
}

/// The exit status of a command line `ns ui` cannot use.
const USAGE_EXIT: u8 = 2;

fn help() -> String {
    format!(
        "Usage: ns ui [--project <folder>] [--plan <name>] [--port <number>] [--no-open]\n             [--screens <version>] [--list-screens] [--isolated | --schedules]\n\nOpens the Nightshift app in your browser, at your projects, or at the one you name.\nOne app serves all your projects: when it is running already, this opens that one.\nOpening a page starts no work.\nAn agent on the same computer uses the catalog over MCP at {}, with the\nheader {} and the key the command prints.\n\n  --project <folder>\n                   open this project; a project not in the app yet is added to its list\n  --plan <name>    open this waiting plan of the project named, or of\n                   this folder's\n  --port <number>  the first port to try (the next free one is used when it is taken)\n  --no-open        print the link without opening the browser\n  --screens <version>\n                   serve that installed version of the screens for this start, over the\n                   pinned one and the newest that fits this core\n  --list-screens   print the installed screens and the ones this core serves, then exit\n  --isolated       start an app of its own beside the one that is running, which later starts\n                   do not find and which leaves your schedules alone; for tests\n  --schedules      an isolated app that runs your schedules while no other app does\n  --help           show this help\n",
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
    /// The folder of the project to open, when one is named.
    project: Option<&'a str>,
    /// The waiting plan to open.
    plan: Option<&'a str>,
    server: Own,
}

/// Which server a start is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Own {
    /// The person's one app.
    Shared,
    /// One of its own, whatever runs already and unknown to later starts. It leaves the person's
    /// schedules alone.
    Isolated,
    /// The same, and it runs the schedules while no other app does.
    IsolatedWithSchedules,
}

/// The options `args` name, or the exit status when they ask for the help or cannot be used.
fn options(args: &[String]) -> Result<Options<'_>, u8> {
    let mut options = Options {
        port: DEFAULT_PORT,
        open: true,
        screens: None,
        list_screens: false,
        project: None,
        plan: None,
        server: Own::Shared,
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
            flag @ ("--project" | "--plan") => {
                let Some(value) = args.get(i + 1).filter(|v| !v.is_empty()) else {
                    eprintln!("{flag} needs a value");
                    return Err(usage());
                };
                if flag == "--plan" {
                    options.plan = Some(value.as_str());
                } else {
                    options.project = Some(value.as_str());
                }
                i += 2;
            }
            "--isolated" => {
                if options.server == Own::Shared {
                    options.server = Own::Isolated;
                }
                i += 1;
            }
            "--schedules" => {
                options.server = Own::IsolatedWithSchedules;
                i += 1;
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

/// The page a start opens: the waiting plan asked for, of the project named or of the folder it was run
/// in, or the project named; else the app's first page, whatever folder it was run in. A project the app does not list yet is listed, so
/// its page is there.
fn page_to_open(options: &Options) -> Result<String, String> {
    let folder = match options.project {
        Some(named) => PathBuf::from(named),
        None if options.plan.is_none() => return Ok("/".to_owned()),
        None => nightshift_application::system::env::current_dir()
            .map_err(|e| format!("this folder cannot be read: {e}"))?,
    };
    let held = match workspace::folders(&folder) {
        Ok(found) => {
            (state_dir::kind_of(&found.records) != StateKind::Absent).then_some(found.workspace)
        }
        Err(WorkspaceError::Project(_)) => None,
        // Its page says why its records folder cannot be used, and puts it right.
        Err(_) => nightshift_application::system::fs::resolved(&folder).ok(),
    };
    let Some(root) = held else {
        return Err(format!("{} holds no Nightshift project", folder.display()));
    };
    let path = root.to_string_lossy();
    let project = if let Some(project) = projects::at(&path)? {
        project
    } else {
        let (_, added) = projects::add(&path, true)?;
        println!("Added {} to the app's projects.", added.name);
        added
    };
    let Some(wanted) = options.plan else {
        return Ok(find::project_path(&project.id));
    };
    let site = Site::open(&root, None)
        .map_err(|e| format!("the records of {} cannot be read: {e}", project.name))?;
    if let Some(why) = migrate::due(&site)? {
        return Err(why);
    }
    let waiting = plans::plans(&root)
        .map_err(|e| format!("the plans of {} cannot be read: {e:?}", project.name))?;
    let plan = waiting
        .iter()
        .find(|p| p.key == wanted)
        .or_else(|| waiting.iter().find(|p| p.name == wanted))
        .ok_or_else(|| {
            let there = waiting.iter().map(|p| titled(&p.key, &p.name));
            format!("in {}, {}", project.name, PLAN.refusal(wanted, there))
        })?;
    Ok(find::plan_path(&project.id, &plan.key))
}

/// Print where the app is and a link that signs a browser in at `page`, and open another, so the
/// one printed is still good for a second browser.
fn show(port: u16, key: &str, page: &str, already: bool, open: bool) -> Result<(), String> {
    let url = guard::app_origin(port);
    let link = || {
        sign_in::code(key, port).map(|code| {
            format!(
                "{url}{page}?{}={code}",
                contract::value("AUTH", "codeParam")
            )
        })
    };
    let already = if already { "already " } else { "" };
    println!("Nightshift is {already}running at {url}\nOpen it with this link (it signs one browser in, once; run ns ui again for another):\n{}", link()?);
    println!(
        "An agent on the same computer reaches the catalog at {url}{} with the header {}: {key}",
        contract::text("CATALOG_MCP_PATH"),
        contract::value("AUTH", "headerName")
    );
    if open {
        ui::open_in_browser(&link()?);
    }
    Ok(())
}

/// Open the person's running server, when there is one: the exit status then. Otherwise the launch
/// that holds other starts off until this one's server is on record.
fn join(folder: &Path, options: &Options, page: &str) -> Result<Launch, u8> {
    let stopped = |why: String| {
        eprintln!("ns ui: {why}");
        1
    };
    let launch = Launch::begin(folder).map_err(stopped)?;
    match launch.find().map_err(stopped)? {
        Found::None => Ok(launch),
        Found::Incompatible(why) | Found::Silent(why) => Err(stopped(why)),
        Found::Running(known) => {
            show(known.port, &known.key, page, true, options.open).map_err(stopped)?;
            if options.screens.is_some() {
                eprintln!(
                    "ns ui: --screens is for a start; the app that is running keeps its screens"
                );
            }
            Err(0)
        }
    }
}

/// `ns ui [--project DIR] [--plan NAME] [--port N] [--no-open] [--screens V] [--list-screens]
/// [--isolated | --schedules]`: open the person's app, starting its server when none runs, or only say which
/// screens it would serve.
#[must_use]
pub fn run(args: &[String]) -> u8 {
    let options = match options(args) {
        Ok(options) => options,
        Err(code) => return code,
    };
    if options.list_screens {
        return print_screens(options.screens);
    }
    match start(&options) {
        Ok(()) => 0,
        Err(code) => code,
    }
}

fn start(options: &Options) -> Result<(), u8> {
    let stopped = |why: String| {
        eprintln!("ns ui: {why}");
        1
    };
    let not_started = |why: String| {
        eprintln!("Nightshift could not start: {why}");
        1
    };
    let page = page_to_open(options).map_err(stopped)?;
    let app_folder = settings::folder().map_err(not_started)?;
    let launch = if options.server == Own::Shared {
        match join(&app_folder, options, &page) {
            Ok(launch) => Some(launch),
            Err(0) => return Ok(()),
            Err(code) => return Err(code),
        }
    } else {
        None
    };
    // The app is the person's own, whichever account of an agent it was opened from.
    nightshift_application::host::accounts::leave();
    nightshift_application::rules::catalog::share_or_say(
        nightshift_application::installed::plugin::root().as_deref(),
    );
    let screens = ui::prepare(options.screens).map_err(stopped)?;
    let server = listen(options.port).map_err(not_started)?;
    let port = server
        .server_addr()
        .to_ip()
        .map_or(options.port, |a| a.port());
    let key = new_key().map_err(not_started)?;
    let hub = Arc::new(events::Hub::default());
    let turn = app_folder.join(SCHEDULES_TURN);
    let kept = conversations(&hub, app_folder, port).map_err(not_started)?;
    let start_lines = ui::start_lines(&screens.lines);
    let scheduler = Scheduler::new(Box::new(ChatPrompts {
        chat: Arc::clone(&kept.chat),
        skills: Arc::clone(&kept.skills),
    }));
    if options.server == Own::Isolated {
        // Its screens list them and can run one by hand; the person's own app runs them on time.
        scheduler.list_only();
    } else {
        scheduler.start(&turn);
    }
    let shared = Arc::new(Shared {
        port,
        start_command: start_command::again(options.server, port),
        key,
        sign_ins: sign_in::SignIns::default(),
        screens: RwLock::new(screens),
        events: hub,
        told: Told::new(&kept.chat),
        chat: kept.chat,
        councils: kept.councils,
        boards: kept.boards,
        characters: kept.characters,
        skills: kept.skills,
        delegations: kept.delegations,
        look_up: kept.look_up,
        scheduler,
        control_room: Arc::default(),
    });
    if let Some(launch) = launch {
        launch
            .keep(&Instance::this(port, &shared.key))
            .map_err(not_started)?;
    }
    events::watch_projects(Arc::clone(&shared));
    let looks = Arc::clone(&shared);
    std::thread::spawn(move || look_while_heard(&looks));
    show(port, &shared.key, &page, false, options.open).map_err(not_started)?;
    for line in start_lines {
        println!("{line}");
    }
    for request in server.incoming_requests() {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || handle(&shared, request));
    }
    Ok(())
}

/// How often the computer is looked at while a screen is open that does not ask for it.
const CONTROL_LOOK: Duration = Duration::from_secs(60);

/// Keeps the control room's last hour while a screen is open. With none open nothing is read.
fn look_while_heard(shared: &Shared) {
    loop {
        if shared.events.is_heard() {
            shared.control_room.look();
        }
        clock::sleep(CONTROL_LOOK);
    }
}

fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

/// One request, start to finish.
fn handle(shared: &Shared, request: Request) {
    let method = request.method().as_str().to_owned();
    let url = request.url().to_owned();
    let asked = guard::Request {
        method: &method,
        url: &url,
        host: header(&request, "host"),
        origin: header(&request, "origin"),
        fetch_site: header(&request, "sec-fetch-site"),
        fetch_mode: header(&request, "sec-fetch-mode"),
        fetch_dest: header(&request, "sec-fetch-dest"),
        key_header: header(&request, contract::value("AUTH", "headerName")),
        session_header: header(&request, contract::value("AUTH", "sessionHeader")),
    };
    let refused = guard::check(
        &asked,
        shared.port,
        &guard::Keys {
            key: &shared.key,
            sign_ins: &shared.sign_ins,
        },
    );
    if let Some(r) = refused {
        return answer::send(request, &Answer::error(r.status, r.code, None));
    }
    if let Some(to) = guard::redirect_localhost_page(&asked, shared.port) {
        return answer::send(request, &Answer::redirect(&to));
    }
    if url.starts_with("/api/") {
        return answer_api(shared, request, &method, &url);
    }
    let page = ui::page(shared, &method, path_of(&url));
    answer::send(
        request,
        &page.with_header("content-security-policy", UNFRAMED),
    );
}

/// One request to the API, whose key and sender were checked.
fn answer_api(shared: &Shared, mut request: Request, method: &str, url: &str) {
    if method == "GET" && path_of(url) == contract::value("API_PATHS", "instance") {
        let word = nightshift_domain::url_text::query_value(url, "word").unwrap_or_default();
        let proved = instance::answer(&shared.key, &word, shared.port);
        return answer::send(
            request,
            &proved.map_or_else(Answer::not_found, |body| {
                Answer::json(contract::status("ok"), &body)
            }),
        );
    }
    if method == "GET" && path_of(url) == contract::value("API_PATHS", "events") {
        return events::stream(shared, request);
    }
    let content_type = header(&request, "content-type")
        .and_then(|t| t.split(';').next())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    // A file attached to a message is written as it arrives, whatever its size.
    if routes::is_upload(method, url, &content_type) {
        let length = header(&request, "content-length").and_then(|v| v.trim().parse().ok());
        let answer = routes::upload(shared, url, &content_type, length, request.as_reader());
        told_changes::all_changed();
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
    if method == "POST" && path_of(url) == contract::value("API_PATHS", "signIn") {
        return answer::send(request, &signed_in(shared, &body));
    }
    let authorization = header(&request, "authorization").map(str::to_owned);
    let range = header(&request, "range").map(str::to_owned);
    let by_person = guard::by_person(
        header(&request, contract::text("PERSON_CLICK_HEADER")),
        header(&request, "sec-fetch-site"),
    );
    let call = routes::Call {
        method,
        url,
        content_type: &content_type,
        authorization: authorization.as_deref(),
        range: range.as_deref(),
        by_person,
        body: &body,
    };
    let mut answer = routes::route(shared, &call);
    // It may have had another program change the records.
    if method != "GET" {
        told_changes::all_changed();
    }
    if method == "GET" && sign_in::is_loaded(path_of(url)) {
        answer = answer.with_header("content-security-policy", INERT);
    }
    answer::send(request, &answer);
}

/// A file of a record or a picture, opened in a tab of its own: no script in it runs, so nothing in
/// it can read what the page of the same address keeps.
const INERT: &str = "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:";
/// No other page, also one another port of this computer serves, holds the app's page in a frame.
const UNFRAMED: &str = "frame-ancestors 'none'";

/// What a browser gets for the code of its link.
fn signed_in(shared: &Shared, body: &[u8]) -> Answer {
    let code = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|b| b["code"].as_str().map(str::to_owned))
        .unwrap_or_default();
    match shared.sign_ins.redeem(&code, &shared.key, shared.port) {
        Ok(Some(s)) => Answer::json(
            contract::status("ok"),
            &serde_json::json!({ "session": s.session, "pass": s.pass }),
        ),
        Ok(None) => Answer::error(
            contract::status("unauthorized"),
            contract::error("unauthorized"),
            None,
        ),
        Err(e) => routes::internal("signing a browser in", &e),
    }
}

/// How often an app that stays open clears what is left behind.
const LEFTOVERS_EVERY: std::time::Duration = std::time::Duration::from_hours(24);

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
    nightshift_application::crew::agent_process::keep_in(&app_folder);
    std::thread::spawn(|| {
        for folder in nightshift_application::installed::old_versions::clear() {
            eprintln!("ns ui: cleared {}, which nothing uses", folder.display());
        }
        loop {
            for line in nightshift_application::leftovers::clear() {
                eprintln!("ns ui: {line}");
            }
            nightshift_application::system::clock::sleep(LEFTOVERS_EVERY);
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
    boards.load().map_err(|e| format!("{e:?}"))?;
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

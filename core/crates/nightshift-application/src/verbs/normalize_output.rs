//! `ns normalize-output`: one tool's raw output as one compact, comparable summary, in Markdown or
//! with `--json` as JSON. Reads the named file and nothing else. Exit 0 summary, 1 usage, 3
//! unavailable, with the one line that says why.

use crate::system::fs;
use crate::system::fs::OnDisk as _;

use nightshift_domain::fits::FORMAT;
use nightshift_domain::normalize::{digest_preimage, parse, render, safe, Format, Source};

const USAGE: &str = include_str!("../../usage/normalize-output.txt");
const SHORT: &str = "usage: ns normalize-output --format <fmt> --input <file> [--top N] [--json]";

fn fail(message: &str) -> u8 {
    eprintln!("normalize-output: {message}");
    1
}

/// `ns normalize-output --format <fmt> --input <file> [--top N] [--json]`.
pub fn run(args: &[String]) -> u8 {
    let (mut format, mut input, mut top, mut json) =
        (String::new(), String::new(), "10".to_owned(), false);
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--format" | "--input" | "--top") => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"));
                };
                match a {
                    "--format" => v.clone_into(&mut format),
                    "--input" => v.clone_into(&mut input),
                    _ => v.clone_into(&mut top),
                }
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}")),
        }
    }
    if format.is_empty() || input.is_empty() {
        eprintln!("{SHORT}");
        return 1;
    }
    if top.is_empty() || !top.bytes().all(|b| b.is_ascii_digit()) {
        return fail("--top takes a whole number");
    }
    let Some(fmt) = Format::named(&format) else {
        return fail(&FORMAT.refusal(&format, Format::ALL.map(Format::name)));
    };
    let unavailable = |why: &str| {
        println!("unavailable {}: {why}", fmt.name());
        3
    };
    let path = std::path::Path::new(&input);
    let Some(bytes) = path.holds_file().then(|| fs::read(path).ok()).flatten() else {
        return unavailable("the input is not a readable file");
    };
    let text = String::from_utf8_lossy(&bytes);
    let stream = match parse(fmt, &text) {
        Ok(s) => s,
        Err(why) => return unavailable(&why),
    };
    let digest = nightshift_domain::digest::sha256_hex(digest_preimage(fmt, &stream).as_bytes());
    let source = nightshift_domain::digest::sha256_hex(&bytes);
    let base = input.rsplit('/').next().unwrap_or(&input);
    let base = base.rsplit('\\').next().unwrap_or(base);
    let shown_input = safe(&input.replace(['\n', '\r'], " "));
    let shown_base = safe(&base.replace(['\n', '\r'], " "));
    let src = Source {
        format: fmt,
        digest: &digest,
        source: &source,
        input: &shown_input,
        basename: &shown_base,
    };
    let top: usize = top.parse().unwrap_or(usize::MAX);
    print!("{}", render(&stream, &src, top, json));
    0
}

//! What each model did on a shift, from what its workers and conversations leave behind.

use std::fmt::Write as _;
use std::process::Command;

use nightshift_application::app::shifts;
use nightshift_application::host::{host_adapter, usage};
use nightshift_application::project::site::Site;
use nightshift_application::shift::gate_usage;
use nightshift_application::system::clock;
use nightshift_domain::calendar::utc_text;
use nightshift_domain::model_work::{ModelWork, Ran};
use nightshift_domain::shift_records::Tokens;

use crate::support::{run, without_worker_marks, Fixture};

const LIST: &str = "# Punch List — Night\n\n## Items\n\n- [ ] **1. One.** <!-- id: aa11 -->\n";
const BUILDER: &str = "shifts/night/agents/builder-aa11/runtime";
const THREAD: &str = "01a2c448-1ab8-79f1-bcf0-0c595d6424bd";

fn shift(name: &str) -> Fixture {
    nightshift_application::connect(nightshift_infra::adapters());
    let f = Fixture::new(name);
    f.file("state-version", "5\n");
    f.file("shifts/night/punch-list.md", LIST);
    f.file("shifts/night/runtime/.shift-armed", "");
    f
}

/// A Builder of the shift whose worker of `host` printed `now` after `before`, which the worker of
/// another host had left in the same file, once that worker is over.
fn builder_over(name: &str, host: &str, before: &str, now: &str) -> Fixture {
    let f = shift(name);
    f.file(
        &format!("{BUILDER}/agent"),
        "parent=night\nrole=builder\nitem=aa11\n",
    );
    f.file(
        &format!("{BUILDER}/worker-output.log"),
        &format!("{before}{now}"),
    );
    let result = format!("{BUILDER}/worker-result");
    let from = before.len();
    f.file(&result, &format!("host={host}\noutput_from={from}\n"));
    f.file(
        &format!("home/.codex/sessions/2026/12/30/rollout-2026-12-30T04-09-49-{THREAD}.jsonl"),
        concat!(
            "{\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-6.3-astra\"}}\n",
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":",
            "{\"input_tokens\":1000,\"cached_input_tokens\":900,\"output_tokens\":30,\"reasoning_output_tokens\":6}}}}\n",
        ),
    );
    let mut done = Command::new(env!("CARGO_BIN_EXE_ns"));
    done.arg("worker-done")
        .arg(f.project.join(".nightshift").join(&result))
        .arg("1")
        .arg(&f.project)
        .arg("night-builder-aa11")
        .env("HOME", f.project.join(".nightshift/home"))
        .env_remove("CODEX_HOME");
    without_worker_marks(&mut done);
    let (_, err, code) = run(done, &f, None);
    assert_eq!(code, 0, "{err}");
    f
}

fn work_of(f: &Fixture, id: &str) -> Vec<ModelWork> {
    let (shift, _) = shifts::one(&f.project, id).expect("the shift reads");
    shift.work
}

fn told(work: &[ModelWork]) -> Vec<(&str, &str, Tokens)> {
    work.iter()
        .map(|w| (&*w.host, w.model.as_deref().unwrap_or("?"), w.tokens))
        .collect()
}

const CLAUDE_SAID: &str = "{\"type\":\"system\",\"subtype\":\"init\",\"model\":\"claude-opus-5-6\"}\n{\"type\":\"result\",\"usage\":{\"output_tokens\":9}}\n";

#[test]
fn a_worker_that_takes_over_on_another_host_is_counted_as_its_own_model() {
    let grok = "{\"type\":\"system\",\"subtype\":\"init\",\"model\":\"grok-4.7-xhigh\"}\n{\"type\":\"result\",\"usage\":{\"inputTokens\":50,\"outputTokens\":7,\"cacheReadTokens\":400}}\n";
    let f = builder_over("work-takes-over", "cursor", CLAUDE_SAID, grok);
    let used = Tokens {
        input: 50,
        cache_read: 400,
        output: 7,
        ..Tokens::default()
    };
    assert_eq!(
        told(&work_of(&f, "night-builder-aa11")),
        [("cursor", "grok-4.7-xhigh", used)]
    );
}

#[test]
fn a_codex_workers_tokens_are_read_from_the_conversation_it_began() {
    let printed = format!("model: gpt-6.3-astra\nsession id: {THREAD}\n--------\n");
    let f = builder_over("work-codex", "codex", CLAUDE_SAID, &printed);
    let used = Tokens {
        input: 100,
        cache_read: 900,
        output: 30,
        reasoning: 6,
        ..Tokens::default()
    };
    assert_eq!(
        told(&work_of(&f, "night-builder-aa11")),
        [("codex", "gpt-6.3-astra", used)]
    );
}

#[test]
fn what_a_conversation_spends_while_its_shift_is_paused_is_left_out() {
    let f = shift("work-pause");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let talk = f.project.join("talk.jsonl");
    let mut said = String::new();
    let mut says = |id: &str, output: u32| {
        let at = utc_text(clock::epoch_now());
        writeln!(said, "{{\"type\":\"assistant\",\"timestamp\":\"{at}\",\"requestId\":\"{id}\",\"message\":{{\"model\":\"claude-opus-5-6\",\"usage\":{{\"input_tokens\":1,\"output_tokens\":{output}}}}}}}").expect("a String takes any text");
        std::fs::write(&talk, &said).expect("the transcript is written");
    };
    let read = || {
        host_adapter::for_host("claude")
            .expect("the host")
            .read_usage(&site, "s1", &talk.display().to_string())
            .expect("the reading");
    };
    says("before", 1_000);
    gate_usage::sync(&site, &[&talk]).expect("the shift arms");
    gate_usage::start(&site, None).expect("the start");
    says("work", 20);
    read();
    says("paused", 500);
    gate_usage::start(&site, Some(clock::epoch_now())).expect("it goes on");
    says("again", 3);
    read();
    assert_eq!(
        usage::total(&site).as_deref(),
        Some("input=2,cache_write=0,cache_read=0,output=23,reasoning=0")
    );
}

#[test]
fn agents_a_script_ran_are_counted_with_their_time_and_tokens() {
    let f = shift("work-told");
    let record = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ns"));
        command
            .arg("record-agents")
            .args(args)
            .env("NIGHTSHIFT_SHIFT", "night");
        run(command, &f, None)
    };
    let read = [
        "--host",
        "claude",
        "--model",
        "claude-opus-5-6",
        "--from",
        "1798583640",
        "--to",
        "1798612440",
    ];
    let (_, err, code) = record(
        &[
            &read[..],
            &[
                "--agents",
                "7681",
                "--worked",
                "90000",
                "--usage",
                "input=500,output=40",
                "Read the pages",
            ],
        ]
        .concat(),
    );
    assert_eq!(code, 0, "{err}");
    let (_, err, code) = record(&[&read[..], &["--agents", "24", "Judged the readings"]].concat());
    assert_eq!(code, 0, "{err}");
    let (_, _, code) = record(&[&read[..], &["--usage", "tokens=5", "Judged"]].concat());
    assert_eq!(code, 2, "a figure it does not know is refused");
    let work = work_of(&f, "night");
    let [one] = &work[..] else {
        panic!("one model: {work:?}");
    };
    assert_eq!(
        (one.ran, one.agents, one.seconds, one.untold),
        (Ran::Helper, 7_705, 90_000, 24)
    );
    assert_eq!((one.tokens.input, one.tokens.output), (500, 40));
}

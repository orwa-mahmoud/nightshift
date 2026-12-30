//! A worker's model and effort are spelled for each host as the shell spells them, a passthrough
//! option wins, and every refusal reads the same.

use std::process::Command;

use nightshift_domain::worker_choice::launch_choice;

fn shell(host: &str, model: &str, effort: &str, extra: &[&str]) -> String {
    let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../plugins/nightshift/lib/lib.sh");
    let script = format!(
        r#". '{}'; if ns_worker_launch_choice "$@"; then printf 'ok|%s|%s|' "$NS_WORKER_CHOICE_MODEL" "$NS_WORKER_CHOICE_EFFORT"; for f in "${{NS_WORKER_FLAGS[@]}}"; do printf '%s ' "$f"; done; else printf 'err|%s' "$NS_WORKER_ERR"; fi"#,
        lib.display()
    );
    let out = {
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(script)
            .arg("bash")
            .arg(host)
            .arg(model)
            .arg(effort)
            .args(extra);
        crate::recorded::shell(&mut command)
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn launch_choices_match_the_shell() {
    let cases: Vec<(&str, &str, &str, Vec<&str>)> = vec![
        ("claude", "", "", vec![]),
        ("claude", "opus", "high", vec![]),
        ("claude", "opus", "", vec!["--model", "sonnet"]),
        ("claude", "opus", "high", vec!["--effort=low"]),
        ("claude", "-bad", "", vec![]),
        ("claude", "opus", "hi gh", vec![]),
        ("codex", "gpt-5.5", "xhigh", vec![]),
        ("codex", "gpt-5.5", "xhigh", vec!["-m", "o3"]),
        (
            "codex",
            "gpt-5.5",
            "xhigh",
            vec!["-c", "model_reasoning_effort=low"],
        ),
        ("codex", "", "low", vec!["--", "--model", "x"]),
        ("cursor", "grok-4.7", "xhigh", vec![]),
        ("cursor", "grok-4.7-xhigh", "xhigh", vec![]),
        ("cursor", "grok-4.7-xhigh", "low", vec![]),
        ("cursor", "grok-4.7[effort=high]", "low", vec![]),
        ("cursor", "", "high", vec![]),
        ("cursor", "grok", "high", vec!["--model", "other"]),
        ("cursor", "grok-4.7-xhigh-fast", "xhigh-fast", vec![]),
        ("antigravity", "gemini-3", "high", vec![]),
    ];
    for (host, model, effort, extra) in cases {
        let theirs = shell(host, model, effort, &extra);
        let extra_owned: Vec<String> = extra.iter().map(|s| (*s).to_owned()).collect();
        let ours = match launch_choice(
            &nightshift_application::host::hosts::spelling(host),
            model,
            effort,
            &extra_owned,
        ) {
            Ok(c) => format!(
                "ok|{}|{}|{}",
                c.model,
                c.effort,
                c.flags.iter().fold(String::new(), |o, f| o + f + " ")
            ),
            Err(e) => format!("err|{e}"),
        };
        assert_eq!(ours, theirs, "{host} {model:?} {effort:?} {extra:?}");
    }
}

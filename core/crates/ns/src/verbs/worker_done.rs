//! `ns worker-done`: record how a background worker ended, in the run's worker-result. The
//! launcher's trampoline calls it once the worker exits, with the worker's status.

use std::fs;
use std::io::Write as _;
use std::process::Command;

/// The signal name `kill -l` gives a number.
fn signal_name(n: i32) -> String {
    Command::new("sh")
        .arg("-c")
        .arg("kill -l \"$1\"")
        .arg("sh")
        .arg(n.to_string())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// `ns worker-done <result> <status>`.
pub fn run(args: &[String]) -> u8 {
    let (Some(result), Some(status)) = (args.first(), args.get(1)) else {
        eprintln!("worker-done: usage: ns worker-done <result> <status>");
        return 2;
    };
    let rc: i32 = status.parse().unwrap_or(1);
    let mut text = format!("exit={rc}\n");
    if rc > 128 {
        text.push_str("signal=");
        text.push_str(&signal_name(rc - 128));
        text.push('\n');
    }
    text.push_str("ended=");
    text.push_str(&nightshift_infra::clock::offset_stamp());
    text.push('\n');
    let written = fs::OpenOptions::new()
        .append(true)
        .open(result)
        .and_then(|mut f| f.write_all(text.as_bytes()));
    if let Err(e) = written {
        eprintln!("worker-done: {result} was not written: {e}");
        return 1;
    }
    0
}

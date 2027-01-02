//! What a session's own transcript says it used, and when.

use crate::system::fs;
use std::path::{Path, PathBuf};

use nightshift_domain::codex_rollout;
use nightshift_domain::usage as domain;
use nightshift_domain::{usage_read, usage_scan};

use crate::project::state_dir::is_plain_file;
use crate::record::growing_file;
use crate::system::agent_records;

/// One reading of the bytes a Claude Code transcript gained since `offset`, as
/// `usage_read::claude` prints it, up to its last finished line. A transcript that shrank is read
/// from its start, and the carried identity goes with it. `None` when the transcript is not a
/// plain file.
#[must_use]
pub fn read_claude(transcript: &Path, offset: &str, carry: &str) -> Option<String> {
    if !is_plain_file(transcript) {
        return None;
    }
    let size = fs::metadata(transcript).ok()?.len();
    let mut from: u64 = if nightshift_domain::words::is_digits(offset) {
        offset.parse().unwrap_or(0)
    } else {
        0
    };
    let mut carry = carry;
    if from > size {
        from = 0;
        carry = "";
    }
    let added = growing_file::added(transcript, from).ok()?;
    if added.is_empty() {
        return Some(format!("\t{from}\t\t0\t{carry}"));
    }
    let finished = &added[..added.len() - unfinished(&added)];
    Some(usage_read::claude(
        String::from_utf8_lossy(finished).split_terminator('\n'),
        &(from + finished.len() as u64).to_string(),
        carry,
    ))
}

/// How many bytes at the end of `appended` are a line its writer has not finished: the next read
/// takes it whole.
fn unfinished(appended: &[u8]) -> usize {
    let last = appended.rsplit(|b| *b == b'\n').next().unwrap_or_default();
    if last.ends_with(b"}") {
        0
    } else {
        last.len()
    }
}

/// The cumulative reading of a Codex rollout: its last token-count line, with the model the
/// rollout last named before it.
#[must_use]
pub fn read_codex(rollout: &Path) -> Option<String> {
    if !agent_records::is_kept(rollout) {
        return None;
    }
    growing_file::last_to_first(rollout, |lines| codex_reading(lines)).unwrap_or_else(|e| {
        unread(rollout, &e);
        None
    })
}

/// Says that what a session used is not counted from its record at `path`, and why.
fn unread(path: &Path, why: &std::io::Error) {
    eprintln!(
        "ns: what {} says was used cannot be read: {why}",
        path.display()
    );
}

const TOKEN_COUNT: &str = "\"token_count\"";
const NAMED_MODEL: &str = "\"model\":\"";

/// The Codex reading of a rollout's lines, the last one first.
fn codex_reading(mut newest_first: impl Iterator<Item = String>) -> Option<String> {
    let count = newest_first.find(|line| line.contains(TOKEN_COUNT))?;
    let named = if count.contains(NAMED_MODEL) {
        count.clone()
    } else {
        newest_first
            .find(|line| line.contains(NAMED_MODEL))
            .unwrap_or_default()
    };
    usage_read::codex(&format!("{named}\n{count}\n"))
}

/// The reading a Cursor stop payload carries.
#[must_use]
pub fn read_cursor(payload: &str) -> Option<String> {
    if payload.is_empty() {
        return None;
    }
    usage_read::cursor(payload)
}

/// Which reader a segment's source uses: `rollout` or `transcript`.
#[must_use]
pub fn read_kind(source: &str) -> Option<&'static str> {
    match source {
        "rollout" => Some("rollout"),
        "transcript" | "transcript-incremental" => Some("transcript"),
        _ => None,
    }
}

/// What `read` makes of the lines of the transcript at `path`, packed or not, one by one; `None` when
/// it is not a plain file or cannot be read.
pub(super) fn of_lines<T>(
    path: &Path,
    read: impl FnOnce(&mut dyn Iterator<Item = String>) -> T,
) -> Option<T> {
    if !agent_records::is_kept(path) {
        return None;
    }
    growing_file::first_to_last(path, read)
        .inspect_err(|e| unread(path, e))
        .ok()
}

/// The counter on the first `lines` lines of a transcript.
fn prefix_reading(path: &Path, kind: &str, lines: usize) -> Option<String> {
    if lines == 0 {
        return None;
    }
    let reading = match read_kind(kind)? {
        "rollout" => {
            let telling: Vec<String> = of_lines(path, |all| {
                all.take(lines)
                    .filter(|l| l.contains(TOKEN_COUNT) || l.contains(NAMED_MODEL))
                    .collect()
            })?;
            codex_reading(telling.into_iter().rev())?
        }
        _ => of_lines(path, |all| usage_read::claude(all.take(lines), "", ""))?,
    };
    let fields = reading.split('\t').next().unwrap_or("").to_owned();
    (!fields.is_empty()).then_some(fields)
}

/// What a transcript records as spent after `start` and up through `end`: the file is cut at each
/// moment and the earlier reading taken off the later one. `None` when the file cannot be read or
/// the later moment has no counter.
#[must_use]
pub fn transcript_spent(path: &Path, kind: &str, start: i64, end: i64) -> Option<String> {
    read_kind(kind)?;
    let later = spent_until(path, kind, end)?;
    let earlier = spent_until(path, kind, start).unwrap_or_default();
    Some(domain::sub(&later, &earlier))
}

/// What a transcript of `kind` records as spent up through `moment`; `None` when it records none.
#[must_use]
pub fn spent_until(path: &Path, kind: &str, moment: i64) -> Option<String> {
    let lines = of_lines(path, |lines| usage_scan::cut(lines, moment))?;
    prefix_reading(path, kind, lines)
}

/// The latest stamp a transcript carries.
#[must_use]
pub fn last_epoch(path: &Path) -> Option<i64> {
    of_lines(path, |lines| usage_scan::last(lines))?
}

/// The usage-limit pauses a transcript shows, one `failed\tnext` line each.
#[must_use]
pub fn limit_intervals(path: &Path, source: &str) -> String {
    read_kind(source)
        .and_then(|kind| of_lines(path, |lines| usage_scan::intervals(lines, kind)))
        .unwrap_or_default()
}

/// The name a run's table of readings keeps the transcript at `path` under: its path, spelled one way,
/// as Windows takes both `/` and `\\` between folders and a host may write either, and as the plain form
/// of one is named, so that a transcript its host packed later stays the same.
#[must_use]
pub fn transcript_id(path: &Path) -> String {
    codex_rollout::plain_form(path)
        .components()
        .collect::<PathBuf>()
        .display()
        .to_string()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ruzstd::encoding::{compress_to_vec, CompressionLevel};

    use super::{read_codex, transcript_id};

    #[test]
    fn a_rollout_that_codex_packed_later_counts_the_same_under_the_same_name() {
        let folder = std::env::temp_dir().join(format!("ns-packed-usage-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let plain = folder.join("rollout-2026-12-20T09-00-00-1111.jsonl");
        let packed = plain.with_extension("jsonl.zst");
        let lines = concat!(
            "{\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-6.3-astra\"}}\n",
            "{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"total_token_usage\":",
            "{\"input_tokens\":1000,\"cached_input_tokens\":900,\"output_tokens\":30,\"reasoning_output_tokens\":6}}}}\n",
        );
        fs::write(&plain, lines).expect("the rollout is written");
        let before = read_codex(&plain);
        assert!(before.is_some());
        fs::remove_file(&plain).expect("the plain one goes");
        fs::write(
            &packed,
            compress_to_vec(lines.as_bytes(), CompressionLevel::Fastest),
        )
        .expect("it is packed");
        assert_eq!(read_codex(&plain), before, "by the name that was kept");
        assert_eq!(read_codex(&packed), before);
        assert_eq!(transcript_id(&packed), transcript_id(&plain));
        fs::remove_dir_all(&folder).expect("the folder goes");
    }
}

//! How big the conversation an agent is in has grown, read from its host's own record: the tokens
//! its last call read, with the cache it read and the cache it wrote counted once each, and the
//! model and effort that call ran on. Each line of a record is read whole as JSON, since a call's
//! own fields sit beside fields of the same name in what the call said, such as a tool's input.

use serde_json::Value;

use crate::usage_read::STAND_IN_MODEL;

/// The conversation as its last call saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationSize {
    /// The tokens the last call read.
    pub tokens: u64,
    /// The model the last call ran on; empty when the record does not say.
    pub model: String,
    /// The effort the last call ran at; empty when the record does not say.
    pub effort: String,
}

/// The size a Claude Code transcript records in its `lines`, the last one first; none is read past
/// the one that answers. The host marks where it compacted the conversation: the calls before that
/// boundary describe the conversation before it, so it leaves no reading until a call follows.
/// `None` when no call of the conversation's own counted what it read, or none did since the last
/// boundary.
#[must_use]
pub fn claude(lines: impl Iterator<Item = String>) -> Option<ConversationSize> {
    lines
        .filter(|line| line.contains("\"usage\"") || line.contains(CLAUDE_BOUNDARY))
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
        .filter(|entry| entry.get("isSidechain").and_then(Value::as_bool) != Some(true))
        .take_while(|entry| !is_claude_boundary(entry))
        .find_map(|entry| claude_call(&entry))
}

/// The subtype of the entry the host writes where it compacted the conversation.
const CLAUDE_BOUNDARY: &str = "compact_boundary";

fn is_claude_boundary(entry: &Value) -> bool {
    let is = |key: &str, value: &str| entry.get(key).and_then(Value::as_str) == Some(value);
    is("type", "system") && is("subtype", CLAUDE_BOUNDARY)
}

/// One transcript entry off the side chain as a call of the conversation's own; `None` for any other
/// entry: the owner's, a reply the host wrote itself, or a call that counts nothing, such as one the
/// host kept from before a compaction.
fn claude_call(entry: &Value) -> Option<ConversationSize> {
    if entry.get("type").and_then(Value::as_str) != Some("assistant") {
        return None;
    }
    let message = entry.get("message")?;
    let model = message.get("model").and_then(Value::as_str).unwrap_or("");
    if model == STAND_IN_MODEL {
        return None;
    }
    let usage = message.get("usage")?;
    let count = |key: &str| usage.get(key).and_then(Value::as_u64);
    let tokens = count("input_tokens")?
        + count("cache_creation_input_tokens").unwrap_or(0)
        + count("cache_read_input_tokens").unwrap_or(0);
    (tokens > 0).then(|| ConversationSize {
        tokens,
        model: model.to_owned(),
        effort: text(entry, "effort"),
    })
}

/// The size a Codex rollout records in its `lines`, the first one first. A token count carries the
/// last call's own usage beside the running total, so the last call read its input, from the last
/// count; Codex counts the cache the call read and the cache it wrote inside that input. The host
/// also makes up a count, with no input and no output, when the window fills and after it compacts
/// the conversation: that count is no call, and the calls before it describe the conversation
/// before it, so it leaves no reading until a call follows. The model and effort are those of the
/// last turn's context, which the host writes once a turn. `None` when no count carries a call's
/// usage, or the last one is made up.
#[must_use]
pub fn codex(lines: impl Iterator<Item = String>) -> Option<ConversationSize> {
    let (mut model, mut effort) = (String::new(), String::new());
    let mut last = None;
    for line in lines {
        let Ok(entry) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(payload) = entry.get("payload") else {
            continue;
        };
        if entry.get("type").and_then(Value::as_str) == Some("turn_context") {
            model = text(payload, "model");
            effort = text(payload, "effort");
            continue;
        }
        let Some(call) = payload.pointer("/info/last_token_usage") else {
            continue;
        };
        let count = |key: &str| call.get(key).and_then(Value::as_u64);
        if let Some(input) = count("input_tokens") {
            let is_call = input > 0 || count("output_tokens").unwrap_or(0) > 0;
            last = is_call.then_some(input);
        }
    }
    Some(ConversationSize {
        tokens: last?,
        model,
        effort,
    })
}

/// The string `value` holds under `key`; empty when it holds none.
fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::ConversationSize;

    fn claude(transcript: &str) -> Option<ConversationSize> {
        super::claude(transcript.lines().rev().map(str::to_owned))
    }

    fn codex(rollout: &str) -> Option<ConversationSize> {
        super::codex(rollout.lines().map(str::to_owned))
    }

    fn size(tokens: u64, model: &str, effort: &str) -> ConversationSize {
        ConversationSize {
            tokens,
            model: model.to_owned(),
            effort: effort.to_owned(),
        }
    }

    const FIRST_CALL: &str = r#"{"isSidechain":false,"message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"A first cut."}],"usage":{"input_tokens":3,"cache_creation_input_tokens":1200,"cache_read_input_tokens":150000,"output_tokens":400}},"requestId":"req_01","type":"assistant","effort":"high"}"#;
    /// The last call, which the host wrote as two entries with the same usage, the second calling a
    /// tool whose input names a model and an effort of its own.
    const LAST_CALL: &str = r#"{"isSidechain":false,"message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"thinking","thinking":"Start it."}],"usage":{"input_tokens":2,"cache_creation_input_tokens":560,"cache_read_input_tokens":194916,"output_tokens":90}},"requestId":"req_02","type":"assistant","effort":"xhigh"}
{"isSidechain":false,"message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"tool_use","name":"Agent","input":{"prompt":"Run the tests.","model":"haiku","effort":"low"}}],"usage":{"input_tokens":2,"cache_creation_input_tokens":560,"cache_read_input_tokens":194916,"output_tokens":90}},"requestId":"req_02","type":"assistant","effort":"xhigh"}"#;
    const OWNER: &str = r#"{"isSidechain":false,"type":"user","message":{"role":"user","content":"Add the reconciliation step."}}"#;
    const SYNTHETIC: &str = r#"{"isSidechain":false,"message":{"model":"<synthetic>","role":"assistant","content":[{"type":"text","text":"API Error"}],"usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}},"type":"assistant","isApiErrorMessage":true}"#;
    const SIDECHAIN: &str = r#"{"isSidechain":true,"message":{"model":"claude-haiku-5","role":"assistant","content":[],"usage":{"input_tokens":9,"cache_creation_input_tokens":0,"cache_read_input_tokens":20000,"output_tokens":5}},"requestId":"req_s","type":"assistant","effort":"low"}"#;

    /// What the host writes when it has compacted the conversation: an entry of its own, with the
    /// messages it kept named in it.
    const COMPACTION: &str = r#"{"isSidechain":false,"type":"system","subtype":"compact_boundary","content":"Conversation compacted","level":"info","compactMetadata":{"trigger":"auto","preTokens":196000,"postTokens":30400,"preservedMessages":{"anchorUuid":"a1","uuids":["m7"],"allUuids":["m7"]}}}"#;
    /// A call whose every count is 0: one the compaction kept, as the host writes it after the
    /// boundary in a record that starts there, and now and then the last call of a turn.
    const UNCOUNTED_CALL: &str = r#"{"isSidechain":false,"uuid":"m7","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":"The plan is written."}],"usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}},"requestId":"req_02","type":"assistant","effort":"high"}"#;

    #[test]
    fn a_claude_conversation_is_as_big_as_what_its_last_call_read() {
        let transcript = [FIRST_CALL, OWNER, LAST_CALL, OWNER].join("\n");
        assert_eq!(
            claude(&transcript),
            Some(size(195_478, "claude-opus-5-5", "xhigh")),
            "input 2 + cache written 560 + cache read 194916, on the call's own model and effort"
        );
    }

    #[test]
    fn a_claude_transcript_is_read_no_further_back_than_its_last_call() {
        let mut lines = [FIRST_CALL, LAST_CALL, OWNER]
            .iter()
            .flat_map(|entries| entries.lines())
            .rev()
            .map(str::to_owned);
        let size = super::claude(&mut lines).map(|size| size.tokens);
        assert_eq!(
            (size, lines.count()),
            (Some(195_478), 2),
            "the other line of that call and the first call are left unread"
        );
    }

    #[test]
    fn a_reply_no_model_gave_and_a_subagent_line_are_not_the_conversations_last_call() {
        let counting = SYNTHETIC.replace(r#""input_tokens":0"#, r#""input_tokens":9"#);
        let transcript = [FIRST_CALL, SYNTHETIC, &counting, SIDECHAIN].join("\n");
        assert_eq!(
            claude(&transcript),
            Some(size(151_203, "claude-opus-5-5", "high")),
            "the stand-in error replies, one that counts input among them, and the sidechain line \
             are passed over"
        );
    }

    #[test]
    fn a_claude_record_with_no_usage_or_no_effort_says_so() {
        assert_eq!(claude(OWNER), None, "an owner's line alone records no call");
        assert_eq!(
            claude("not json\n"),
            None,
            "a line that is not JSON records no call"
        );
        let quoted = OWNER.replace(
            r#""content":"Add the reconciliation step."}"#,
            r#""model":"claude-opus-5-5","content":"Add the reconciliation step.","usage":{"input_tokens":7}}"#,
        );
        assert_eq!(
            claude(&[FIRST_CALL, &quoted].join("\n")),
            Some(size(151_203, "claude-opus-5-5", "high")),
            "a line that is no call of the conversation's is passed over, whatever its message holds"
        );
        let unsaid = FIRST_CALL.replace(r#","effort":"high""#, "");
        assert_eq!(
            claude(&unsaid),
            Some(size(151_203, "claude-opus-5-5", "")),
            "a call that records no effort leaves it empty"
        );
    }

    #[test]
    fn a_claude_conversation_that_was_just_compacted_gives_no_reading() {
        assert_eq!(
            [
                claude(&[LAST_CALL, COMPACTION, OWNER].join("\n")),
                claude(&[LAST_CALL, COMPACTION, UNCOUNTED_CALL, UNCOUNTED_CALL, OWNER].join("\n")),
            ],
            [None, None],
            "the calls before the boundary describe the conversation before it, and a call the \
             compaction kept is not one that followed it"
        );
    }

    #[test]
    fn a_claude_call_after_a_compaction_is_read_again() {
        assert_eq!(
            claude(&[LAST_CALL, COMPACTION, UNCOUNTED_CALL, FIRST_CALL].join("\n")),
            Some(size(151_203, "claude-opus-5-5", "high")),
            "the first call after the boundary is the conversation as it is now"
        );
    }

    #[test]
    fn a_claude_call_that_counts_nothing_is_passed_over() {
        assert_eq!(
            claude(&[FIRST_CALL, UNCOUNTED_CALL].join("\n")),
            Some(size(151_203, "claude-opus-5-5", "high")),
            "the last call that counted what it read"
        );
    }

    #[test]
    fn a_claude_line_that_only_names_a_compaction_ends_nothing() {
        let quoted = OWNER.replace(
            "Add the reconciliation step.",
            r#"The record says \"type\":\"system\",\"subtype\":\"compact_boundary\"."#,
        );
        let subagents = COMPACTION.replace(r#""isSidechain":false"#, r#""isSidechain":true"#);
        for passed_over in [&quoted, &subagents] {
            assert_eq!(
                claude(&[LAST_CALL, passed_over].join("\n")),
                Some(size(195_478, "claude-opus-5-5", "xhigh")),
                "{passed_over}"
            );
        }
    }

    // The lines below are hand-written to the shape of upstream Codex's `TokenUsageInfo`, which
    // records a call's own usage as `last_token_usage` beside the running total; the counts the
    // host makes up are below them. A call's `last_usage_includes_reasoning` is its model's
    // `use_responses_lite` unless the server says otherwise
    // (`codex-rs/core/src/session/turn.rs:3320` at `ad29dc19`): false for `gpt-5.4` and `gpt-5.5`,
    // true for `gpt-5.6-sol`.
    //
    // The lines simplify some of what the reader does not read. Upstream names the usable window,
    // 95% of the model's (`codex-rs/protocol/src/openai_models.rs:621-625`): 258400 where these
    // lines have 272000. It writes `rate_limits` beside every count, null when it has none, and
    // `reasoning_output_tokens` in every usage; some lines here leave them out. Some tests open with
    // a later call of a conversation, so nothing before it explains its running total.
    const TURN_ONE: &str = r#"{"type":"turn_context","payload":{"cwd":"/w","model":"gpt-5.4","effort":"high"}}
{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":12000,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":300,"total_tokens":12300},"last_token_usage":{"input_tokens":12000,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":300,"total_tokens":12300},"last_usage_includes_reasoning":false,"model_context_window":272000}}}"#;
    const TURN_TWO: &str = r#"{"type":"turn_context","payload":{"cwd":"/w","model":"gpt-5.5","effort":"medium"}}
{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":24500,"cached_input_tokens":11800,"cache_write_input_tokens":40,"output_tokens":500,"total_tokens":25000},"last_token_usage":{"input_tokens":12500,"cached_input_tokens":11800,"cache_write_input_tokens":40,"output_tokens":200,"total_tokens":12700},"last_usage_includes_reasoning":false,"model_context_window":272000}}}"#;
    /// The count the host writes again when only its rate limits changed.
    const REPEATED: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":24500,"cached_input_tokens":11800,"cache_write_input_tokens":40,"output_tokens":500,"total_tokens":25000},"last_token_usage":{"input_tokens":12500,"cached_input_tokens":11800,"cache_write_input_tokens":40,"output_tokens":200,"total_tokens":12700},"last_usage_includes_reasoning":false,"model_context_window":272000},"rate_limits":{"primary":{"used_percent":12.0}}}}"#;
    /// The count the host makes up when the context window fills, hand-written to upstream Codex's
    /// `fill_to_context_window` (`codex-rs/protocol/src/protocol.rs:2737-2751` at `ad29dc19`): the
    /// running total becomes the window, and the last call's usage is a total alone, the window less
    /// the running total before the fill and never below 0. That total is above 0, as here, only
    /// when the window fills before the calls have summed to it; the usual fill is
    /// `ALL_ZERO_WINDOW_FILL`.
    const WINDOW_FILL: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":272000},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":247000},"model_context_window":272000}}}"#;
    /// The usual fill, written once the calls of a long conversation, or an earlier fill, have taken
    /// the running total to the window: every figure of the last call's usage is 0, its total
    /// included.
    const ALL_ZERO_WINDOW_FILL: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":272000},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":0},"model_context_window":272000}}}"#;
    /// The call after `TURN_ONE` in a long conversation, which takes the running total past the
    /// window.
    const PAST_THE_WINDOW: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":271000,"cached_input_tokens":11800,"cache_write_input_tokens":0,"output_tokens":1300,"total_tokens":272300},"last_token_usage":{"input_tokens":259000,"cached_input_tokens":11800,"cache_write_input_tokens":0,"output_tokens":1000,"total_tokens":260000},"last_usage_includes_reasoning":false,"model_context_window":272000}}}"#;
    /// The first call after `ALL_ZERO_WINDOW_FILL`, added to the running total that fill left: a total
    /// alone, the window.
    const AFTER_THE_FILL: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":12500,"cached_input_tokens":11800,"cache_write_input_tokens":40,"output_tokens":200,"reasoning_output_tokens":60,"total_tokens":284700},"last_token_usage":{"input_tokens":12500,"cached_input_tokens":11800,"cache_write_input_tokens":40,"output_tokens":200,"reasoning_output_tokens":60,"total_tokens":12700},"last_usage_includes_reasoning":false,"model_context_window":272000}}}"#;
    /// The first call of a conversation on a model whose calls have `last_usage_includes_reasoning`
    /// true, as most models upstream lists do (`codex-rs/models-manager/models.json` at `ad29dc19`).
    const INCLUDES_REASONING: &str = r#"{"type":"turn_context","payload":{"cwd":"/w","model":"gpt-5.6-sol","effort":"high"}}
{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":12000,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":300,"reasoning_output_tokens":120,"total_tokens":12300},"last_token_usage":{"input_tokens":12000,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":300,"reasoning_output_tokens":120,"total_tokens":12300},"last_usage_includes_reasoning":true,"model_context_window":272000}}}"#;
    /// The count the host makes up after it compacts the conversation, hand-written to upstream
    /// Codex's `recompute_token_usage` (`codex-rs/core/src/session/mod.rs:6707-6722` at
    /// `ad29dc19`): the last call's usage is the host's estimate of what is left, with every other
    /// field 0, beside the running total as `TURN_ONE` left it.
    const COMPACTED: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":12000,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":300,"total_tokens":12300},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"cache_write_input_tokens":0,"output_tokens":0,"reasoning_output_tokens":0,"total_tokens":4100},"last_usage_includes_reasoning":true,"model_context_window":272000}}}"#;
    /// A count with a running total alone, the shape of the repository's shared Codex usage fixtures.
    const TOTAL_ONLY: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":5000,"cached_input_tokens":4000,"output_tokens":200,"total_tokens":5200}}}}"#;

    #[test]
    fn a_codex_conversation_is_as_big_as_what_its_last_call_read() {
        let rollout = [TURN_ONE, TURN_TWO, REPEATED].join("\n");
        assert_eq!(
            codex(&rollout),
            Some(size(12_500, "gpt-5.5", "medium")),
            "the last call's input 12500, which holds the cache it read and the cache it wrote"
        );
        assert_eq!(codex(TURN_ONE), Some(size(12_000, "gpt-5.4", "high")));
    }

    /// Hand-written to the numbers of upstream Codex's parse test `parses_cache_write_token_usage`
    /// (`codex-rs/codex-api/src/sse/responses.rs` at `ad29dc19`): an input of 100 of which 40 were
    /// read from the cache and 60 written to it, and a total of input plus output.
    const CACHE_WRITTEN: &str = r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":40,"cache_write_input_tokens":60,"output_tokens":10,"reasoning_output_tokens":5,"total_tokens":110},"last_token_usage":{"input_tokens":100,"cached_input_tokens":40,"cache_write_input_tokens":60,"output_tokens":10,"reasoning_output_tokens":5,"total_tokens":110},"last_usage_includes_reasoning":false,"model_context_window":272000}}}"#;

    #[test]
    fn a_codex_calls_cache_read_and_cache_written_are_inside_its_input() {
        assert_eq!(
            codex(CACHE_WRITTEN),
            Some(size(100, "", "")),
            "input 100 holds the 40 read from the cache and the 60 written to it"
        );
    }

    #[test]
    fn a_codex_conversations_model_and_effort_are_its_last_turns() {
        let named_elsewhere =
            r#"{"type":"session_meta","payload":{"id":"019b2c3d","model":"gpt-x","effort":"low"}}"#;
        let rollout = [TURN_TWO, named_elsewhere, REPEATED].join("\n");
        assert_eq!(
            codex(&rollout),
            Some(size(12_500, "gpt-5.5", "medium")),
            "a line that is not a turn's context names no model or effort of the conversation"
        );
        let unturned = [named_elsewhere, REPEATED].join("\n");
        assert_eq!(
            codex(&unturned),
            Some(size(12_500, "", "")),
            "a rollout with no turn's context leaves the model and effort empty"
        );
    }

    /// Upstream Codex leaves `effort` out of a turn's context when the turn names none
    /// (`codex-rs/protocol/src/protocol.rs:3866-3867` at `ad29dc19`).
    #[test]
    fn a_codex_turn_that_names_no_effort_keeps_none_from_an_earlier_turn() {
        let unsaid = r#"{"type":"turn_context","payload":{"cwd":"/w","model":"gpt-5.5"}}"#;
        assert_eq!(
            codex(&[TURN_TWO, unsaid, REPEATED].join("\n")),
            Some(size(12_500, "gpt-5.5", "")),
            "the earlier turn's medium is not the last turn's effort"
        );
    }

    #[test]
    fn a_count_the_host_made_up_after_a_fill_or_a_compaction_gives_no_reading() {
        assert_eq!(
            [
                codex(&[TURN_ONE, TURN_TWO, WINDOW_FILL].join("\n")),
                codex(&[TURN_ONE, PAST_THE_WINDOW, ALL_ZERO_WINDOW_FILL].join("\n")),
                codex(&[TURN_ONE, COMPACTED].join("\n")),
            ],
            [None, None, None],
            "the count after the window filled, or after a compaction, is no call, and the calls \
             before it describe the conversation before it"
        );
    }

    /// The running total counts every call's input, so in a long conversation it is past the window
    /// while each call still fits.
    #[test]
    fn a_call_is_read_once_the_running_total_has_passed_the_window() {
        assert_eq!(
            codex(&[TURN_ONE, PAST_THE_WINDOW].join("\n")),
            Some(size(259_000, "gpt-5.4", "high")),
            "the last call's input, whatever the running total is"
        );
    }

    #[test]
    fn a_call_after_a_window_fill_is_read_again() {
        let rollout = [
            TURN_ONE,
            PAST_THE_WINDOW,
            ALL_ZERO_WINDOW_FILL,
            AFTER_THE_FILL,
        ];
        assert_eq!(
            codex(&rollout.join("\n")),
            Some(size(12_500, "gpt-5.4", "high")),
            "the first call after the fill is the conversation as it is now"
        );
    }

    #[test]
    fn a_call_whose_usage_includes_reasoning_is_read() {
        assert_eq!(
            codex(INCLUDES_REASONING),
            Some(size(12_000, "gpt-5.6-sol", "high")),
            "a compaction's count has the same flag, so the flag does not tell the two apart"
        );
    }

    #[test]
    fn a_call_after_a_compaction_is_read_again() {
        assert_eq!(
            codex(&[TURN_ONE, COMPACTED, TURN_TWO].join("\n")),
            Some(size(12_500, "gpt-5.5", "medium")),
            "the first call after the compaction is the conversation as it is now"
        );
    }

    #[test]
    fn a_codex_rollout_that_records_no_last_call_gives_no_reading() {
        assert_eq!(
            codex(TOTAL_ONLY),
            None,
            "a running total alone is no reading"
        );
        assert_eq!(
            codex(r#"{"type":"turn_context","payload":{"model":"gpt-5.5"}}"#),
            None,
            "no count at all is no reading"
        );
    }
}

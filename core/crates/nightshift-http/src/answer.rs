//! What the server sends back: a status, headers and a body, built from an operation's result.

use std::fmt::Write as _;
use std::io::Write as _;

use nightshift_application::app::contract;
use nightshift_application::record::said::Said;
use nightshift_domain::put;
use serde_json::{json, Value};
use tiny_http::{Method, Request, StatusCode};

/// One response.
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    /// A JSON body.
    #[must_use]
    pub fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            headers: vec![(
                "content-type".into(),
                "application/json; charset=utf-8".into(),
            )],
            body: value.to_string().into_bytes(),
        }
    }

    /// The contract's error answer: a code the UI turns into a sentence, and for a refused request
    /// what was wrong with it, in English for logs and agents.
    #[must_use]
    pub fn error(status: u16, code: &str, detail: Option<&str>) -> Self {
        let mut body = json!({ "error": code });
        if let Some(d) = detail {
            body["detail"] = Value::String(d.to_owned());
        }
        Self::json(status, &body)
    }

    /// The contract's error answer for a refusal a page words in the reader's language: its
    /// English, and what the page words it from.
    #[must_use]
    pub fn refusal(status: u16, code: &str, why: &Said) -> Self {
        Self::explained(status, code, &why.text, &why.words.json())
    }

    /// [`Answer::refusal`] for a command's own answer, which holds the words as it printed them.
    #[must_use]
    pub fn explained(status: u16, code: &str, why: &str, words: &Value) -> Self {
        Self::json(
            status,
            &json!({ "error": code, "detail": why, "words": words }),
        )
    }

    /// The contract's answer for a route or a record that is not there.
    #[must_use]
    pub fn not_found() -> Self {
        Self::error(
            contract::status("notFound"),
            contract::error("notFound"),
            None,
        )
    }

    /// Nothing to say.
    #[must_use]
    pub fn no_content() -> Self {
        Self {
            status: contract::status("noContent"),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Bytes of a given type.
    #[must_use]
    pub fn bytes(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: vec![("content-type".into(), content_type.to_owned())],
            body,
        }
    }

    /// The same answer with one more header.
    #[must_use]
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// A temporary redirect to `to`, which a browser does not keep.
    #[must_use]
    pub fn redirect(to: &str) -> Self {
        Self {
            status: contract::status("seeOther"),
            headers: vec![
                ("location".into(), to.to_owned()),
                ("cache-control".into(), "no-store".into()),
            ],
            body: Vec::new(),
        }
    }
}

/// Send `answer` for `request`; a client gone before the answer is only logged.
///
/// Each connection carries one request. The HTTP library hands a new connection to a worker it
/// takes for idle, and two that arrive together can go to the same one; the second then waits for
/// as long as the browser keeps the first open. Closed after its answer, the first frees the worker
/// at once.
pub fn send(request: Request, answer: &Answer) {
    let bodiless = *request.method() == Method::Head;
    let mut out = request.into_writer();
    let sent = out
        .write_all(head_of(answer).as_bytes())
        .and_then(|()| {
            if bodiless {
                Ok(())
            } else {
                out.write_all(&answer.body)
            }
        })
        .and_then(|()| out.flush());
    if let Err(e) = sent {
        eprintln!("ns ui: the answer was not sent: {e}");
    }
}

/// The status line and the headers of `answer`, ended by the blank line.
fn head_of(answer: &Answer) -> String {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nConnection: close\r\n",
        answer.status,
        StatusCode(answer.status).default_reason_phrase()
    );
    if answer.status != contract::status("noContent") {
        put!(head, "Content-Length: {}\r\n", answer.body.len());
    }
    for (name, value) in &answer.headers {
        // A line break would end the header, and could add one of its own.
        if name.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
            eprintln!("ns ui: the header {name:?} holds a line break and was left out");
            continue;
        }
        put!(head, "{name}: {value}\r\n");
    }
    head.push_str("\r\n");
    head
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_carries_its_length_and_no_header_that_could_end_it() {
        let answer = Answer::bytes(200, "text/plain", b"four".to_vec())
            .with_header("x-a", "b")
            .with_header("x-bad", "b\r\nset-cookie: no");
        assert_eq!(
            head_of(&answer),
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 4\r\ncontent-type: text/plain\r\nx-a: b\r\n\r\n"
        );
        assert!(!head_of(&Answer::no_content()).contains("Content-Length"));
    }

    #[test]
    fn a_redirect_names_where_to_go_and_is_not_kept() {
        let answer = Answer::redirect("http://127.0.0.1:4100/projects/p1?tab=shifts");
        let head = head_of(&answer);
        assert_eq!(answer.status, contract::status("seeOther"));
        assert!(head.contains("location: http://127.0.0.1:4100/projects/p1?tab=shifts\r\n"));
        assert!(head.contains("cache-control: no-store\r\n"));
    }
}

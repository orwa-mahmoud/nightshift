//! Text placed in XML, as the SVG drawings write it.

/// `s` with the characters XML reserves escaped, safe inside an element or a quoted attribute.
#[must_use]
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

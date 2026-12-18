//! The text of URLs: `%XX` escapes and query strings.

/// `raw` with its `%XX` escapes decoded; `None` when an escape is broken or the result is not text.
#[must_use]
pub fn percent_decoded(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = raw
                .get(i + 1..i + 3)
                .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `raw` with every byte outside the unreserved set as a `%XX` escape, as one URL segment.
#[must_use]
pub fn percent_encoded(raw: &str) -> String {
    raw.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// The value of `name` in a URL's query, `+` read as a space; `None` when the query does not name
/// it or the value's escapes are broken.
#[must_use]
pub fn query_value(url: &str, name: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (k == name).then(|| percent_decoded(&v.replace('+', " ")))?
    })
}

#[cfg(test)]
mod tests {
    use super::{percent_decoded, query_value};

    #[test]
    fn escapes_decode_and_broken_ones_are_refused() {
        assert_eq!(percent_decoded("a%20b%2F").as_deref(), Some("a b/"));
        assert_eq!(percent_decoded("%+1"), None);
        assert_eq!(percent_decoded("%e"), None);
        assert_eq!(percent_decoded("%ff"), None);
    }

    #[test]
    fn a_query_value_reads_by_name() {
        assert_eq!(
            query_value("/f?path=%7E%2Fwork+x&b=1", "path").as_deref(),
            Some("~/work x")
        );
        assert_eq!(query_value("/f?b=1", "path"), None);
        assert_eq!(query_value("/f", "path"), None);
    }
}

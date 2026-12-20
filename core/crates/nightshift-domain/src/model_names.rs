//! A model as a person names it, in the receipts index and its timeline: its family and version,
//! so the spellings one model goes by read as one. `claude-opus-5-5` is Opus 5.5,
//! `Grok-4.7-256K-Low` is Grok 4.7, `gpt-6.2-sol` is GPT 6.2 and `gemini-4-hydrogen-low` is
//! Gemini 4. The app's screens name models by the same rule.

/// A family name this short is an acronym, written in capitals.
const ACRONYM_LENGTH: usize = 3;

/// The vendor's prefix the family follows.
const VENDOR_PREFIX: &str = "claude-";

/// `model` as a person names it. What follows a `;`, the next host of a record that names several,
/// stays as it is.
#[must_use]
pub fn shown(model: &str) -> String {
    if let Some((first, rest)) = model.split_once(';') {
        return format!("{};{rest}", shown(first));
    }
    let lower = model.trim().to_lowercase();
    let raw = lower.strip_prefix(VENDOR_PREFIX).unwrap_or(&lower);
    // A dated snapshot, `claude-sonnet-4-5-20250929`, is the model it is a snapshot of.
    let raw = match raw.rsplit_once('-') {
        Some((head, tail)) if tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => raw,
    };
    let mut parts = raw.split(['-', '_', ' ']).filter(|p| !p.is_empty());
    let Some(family) = parts.next() else {
        return model.to_owned();
    };
    let version: Vec<&str> = parts
        .take_while(|p| {
            p.split('.')
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .collect();
    let mut out = if family.chars().count() <= ACRONYM_LENGTH {
        family.to_uppercase()
    } else {
        let mut chars = family.chars();
        chars
            .next()
            .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
    };
    if !version.is_empty() {
        out.push(' ');
        out.push_str(&version.join("."));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::shown;

    #[test]
    fn each_spelling_of_a_model_reads_as_its_family_and_version() {
        for (model, name) in [
            ("claude-opus-5-5", "Opus 5.5"),
            ("claude-sonnet-4-5-20250929", "Sonnet 4.5"),
            ("claude-fable-5-2", "Fable 5.2"),
            ("Grok-4.7-256K-Low", "Grok 4.7"),
            ("grok-4.7-low", "Grok 4.7"),
            ("gpt-6.2-sol", "GPT 6.2"),
            ("gemini-4-hydrogen-low", "Gemini 4"),
            ("composer", "Composer"),
        ] {
            assert_eq!(shown(model), name, "{model}");
        }
    }
}

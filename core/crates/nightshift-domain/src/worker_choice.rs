//! The model and effort a headless worker runs with: each host's own spelling of them, a
//! passthrough option winning over the common one, and Cursor's model ids that carry an effort.

/// A model or effort name that can be one argv word: not empty, no leading dash, at most 120
/// characters, and only the host CLIs' token alphabet.
#[must_use]
pub fn name_ok(v: &str) -> bool {
    if v.is_empty() || v.len() > 120 || v.starts_with('-') {
        return false;
    }
    v.chars()
        .filter(|c| !"[]=,".contains(*c))
        .all(|c| c.is_ascii_alphanumeric() || "._:+-".contains(c))
}

/// Which option to look for in passthrough arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Model,
    Effort,
}

/// The value the passthrough arguments give `kind`, before a `--`. Codex spells them `-m` and
/// `-c model_reasoning_effort=`.
#[must_use]
pub fn extra_value(kind: Kind, host: &str, args: &[String]) -> Option<String> {
    #[derive(PartialEq)]
    enum Want {
        Nothing,
        Value(Kind),
        Config,
    }
    let mut want = Want::Nothing;
    for tok in args {
        match want {
            Want::Value(k) => {
                if k == kind {
                    return Some(tok.clone());
                }
                want = Want::Nothing;
                continue;
            }
            Want::Config => {
                want = Want::Nothing;
                if let Some(v) = tok.strip_prefix("model_reasoning_effort=") {
                    if kind == Kind::Effort {
                        return Some(v.to_owned());
                    }
                }
            }
            Want::Nothing => {}
        }
        match tok.as_str() {
            "--" => return None,
            "--model" => want = Want::Value(Kind::Model),
            "--effort" => want = Want::Value(Kind::Effort),
            "-m" if host == "codex" && kind == Kind::Model => want = Want::Value(Kind::Model),
            "-c" if host == "codex" && kind == Kind::Effort => want = Want::Config,
            t => {
                if let Some(v) = t.strip_prefix("--model=") {
                    if kind == Kind::Model {
                        return Some(v.to_owned());
                    }
                } else if let Some(v) = t.strip_prefix("--effort=") {
                    if kind == Kind::Effort {
                        return Some(v.to_owned());
                    }
                }
            }
        }
    }
    None
}

/// The effort a Cursor model id already names: a bracket override, else the longest known suffix.
#[must_use]
pub fn carried_effort(name: &str) -> String {
    if let Some(rest) = name.split_once("[effort=").map(|(_, r)| r) {
        let rest = rest.split(']').next().unwrap_or("");
        return rest.split(',').next().unwrap_or("").to_owned();
    }
    for suffix in [
        "xhigh-fast",
        "high-fast",
        "medium-fast",
        "low-fast",
        "max-fast",
        "xhigh",
        "high",
        "medium",
        "low",
        "max",
    ] {
        if name.ends_with(&format!("-{suffix}")) {
            return suffix.to_owned();
        }
    }
    String::new()
}

/// The flags a host's CLI takes for a model and effort, and the values to record.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Choice {
    pub flags: Vec<String>,
    pub model: String,
    pub effort: String,
}

/// The host's own spelling of `--model` and `--effort`. A passthrough option wins, so that flag
/// is left out. Cursor joins a base name and an effort into the id its CLI lists.
///
/// # Errors
/// A name that is not one argv word, or a Cursor model that already carries another effort.
pub fn launch_choice(
    host: &str,
    model: &str,
    effort: &str,
    passthrough: &[String],
) -> Result<Choice, String> {
    let (mut model, mut effort) = (model.to_owned(), effort.to_owned());
    if !passthrough.is_empty() {
        if extra_value(Kind::Model, host, passthrough).is_some() {
            model.clear();
            if host == "cursor" {
                effort.clear();
            }
        }
        if extra_value(Kind::Effort, host, passthrough).is_some() {
            effort.clear();
        }
    }
    if model.is_empty() && effort.is_empty() {
        return Ok(Choice::default());
    }
    if !model.is_empty() && !name_ok(&model) {
        return Err(format!("{host} model {model} is not a model name"));
    }
    if !effort.is_empty() && !name_ok(&effort) {
        return Err(format!("{host} effort {effort} is not an effort name"));
    }
    let mut c = Choice {
        flags: Vec::new(),
        model: model.clone(),
        effort: effort.clone(),
    };
    match host {
        "cursor" => {
            if model.is_empty() {
                return Err(format!("cursor needs a model to carry --effort {effort}"));
            }
            if !effort.is_empty() {
                let carried = carried_effort(&model);
                if !carried.is_empty() && carried != effort {
                    return Err(format!(
                        "cursor model {model} already carries {carried}, and --effort is {effort}"
                    ));
                }
                if carried.is_empty() {
                    let joined = format!("{model}-{effort}");
                    if !name_ok(&joined) {
                        return Err(format!("cursor model {joined} is not a model name"));
                    }
                    c.model = joined;
                }
            }
            c.flags = vec!["--model".into(), c.model.clone()];
        }
        "codex" => {
            if !model.is_empty() {
                c.flags.extend(["-m".into(), model]);
            }
            if !effort.is_empty() {
                c.flags
                    .extend(["-c".into(), format!("model_reasoning_effort={effort}")]);
            }
        }
        _ => {
            if !model.is_empty() {
                c.flags.extend(["--model".into(), model]);
            }
            if !effort.is_empty() {
                c.flags.extend(["--effort".into(), effort]);
            }
        }
    }
    Ok(c)
}

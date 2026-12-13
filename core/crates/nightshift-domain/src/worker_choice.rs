//! The model and effort a headless worker runs with: each host's own spelling of them, a
//! passthrough option winning over the common one, and model ids that carry an effort.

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

/// How a host's CLI takes an effort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffortSpelling {
    /// A flag followed by the level.
    Flag(String),
    /// A configuration flag followed by `prefix` and the level in one word.
    Config { flag: String, prefix: String },
    /// No flag: the level is part of the model id the CLI lists.
    InModel,
}

/// How a host's CLI spells a model and an effort, as its descriptor says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spelling {
    pub host: String,
    pub model_flag: String,
    pub effort: EffortSpelling,
}

impl Spelling {
    /// The spelling most CLIs share: `--model` and `--effort`.
    #[must_use]
    pub fn common(host: &str) -> Self {
        Self {
            host: host.to_owned(),
            model_flag: "--model".to_owned(),
            effort: EffortSpelling::Flag("--effort".to_owned()),
        }
    }

    /// Whether the effort rides inside the model id.
    #[must_use]
    pub fn effort_in_model(&self) -> bool {
        self.effort == EffortSpelling::InModel
    }
}

/// Which option to look for in passthrough arguments.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Model,
    Effort,
}

/// The value the passthrough arguments give `kind`, before a `--`: under `--model` and
/// `--effort`, and under the host's own spelling of them.
#[must_use]
pub fn extra_value(kind: Kind, spelling: &Spelling, args: &[String]) -> Option<String> {
    #[derive(PartialEq)]
    enum Want {
        Nothing,
        Value(Kind),
        Config,
    }
    let (config_flag, config_prefix) = match &spelling.effort {
        EffortSpelling::Config { flag, prefix } => (flag.as_str(), prefix.as_str()),
        _ => ("", ""),
    };
    let effort_flag = match &spelling.effort {
        EffortSpelling::Flag(flag) => flag.as_str(),
        _ => "",
    };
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
                if let Some(v) = tok.strip_prefix(config_prefix) {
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
            t if t == spelling.model_flag && kind == Kind::Model => want = Want::Value(Kind::Model),
            t if !effort_flag.is_empty() && t == effort_flag && kind == Kind::Effort => {
                want = Want::Value(Kind::Effort);
            }
            t if !config_flag.is_empty() && t == config_flag && kind == Kind::Effort => {
                want = Want::Config;
            }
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

/// The effort a model id already names: a bracket override, else the longest known suffix.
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

/// The host's own spelling of a model and an effort. A passthrough option wins, so that flag is
/// left out. A host whose model ids carry the effort gets a base name and an effort joined into the
/// id its CLI lists.
///
/// # Errors
/// A name that is not one argv word, or a model that already carries another effort.
pub fn launch_choice(
    spelling: &Spelling,
    model: &str,
    effort: &str,
    passthrough: &[String],
) -> Result<Choice, String> {
    let host = spelling.host.as_str();
    let (mut model, mut effort) = (model.to_owned(), effort.to_owned());
    if !passthrough.is_empty() {
        if extra_value(Kind::Model, spelling, passthrough).is_some() {
            model.clear();
            if spelling.effort_in_model() {
                effort.clear();
            }
        }
        if extra_value(Kind::Effort, spelling, passthrough).is_some() {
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
    match &spelling.effort {
        EffortSpelling::InModel => {
            if model.is_empty() {
                return Err(format!("{host} needs a model to carry --effort {effort}"));
            }
            if !effort.is_empty() {
                let carried = carried_effort(&model);
                if !carried.is_empty() && carried != effort {
                    return Err(format!(
                        "{host} model {model} already carries {carried}, and --effort is {effort}"
                    ));
                }
                if carried.is_empty() {
                    let joined = format!("{model}-{effort}");
                    if !name_ok(&joined) {
                        return Err(format!("{host} model {joined} is not a model name"));
                    }
                    c.model = joined;
                }
            }
            c.flags = vec![spelling.model_flag.clone(), c.model.clone()];
        }
        EffortSpelling::Config { flag, prefix } => {
            if !model.is_empty() {
                c.flags.extend([spelling.model_flag.clone(), model]);
            }
            if !effort.is_empty() {
                c.flags.extend([flag.clone(), format!("{prefix}{effort}")]);
            }
        }
        EffortSpelling::Flag(flag) => {
            if !model.is_empty() {
                c.flags.extend([spelling.model_flag.clone(), model]);
            }
            if !effort.is_empty() {
                c.flags.extend([flag.clone(), effort]);
            }
        }
    }
    Ok(c)
}

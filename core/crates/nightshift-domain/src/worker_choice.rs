//! The model and effort a headless worker runs with: each host's own spelling of them, a
//! passthrough option winning over the common one, and model ids that carry an effort.

/// How many seconds a worker is watched after its launch before it counts as started.
pub const SETTLES_IN: u32 = 5;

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
    let flags = Flags::of(kind, spelling);
    let mut want = Want::Nothing;
    for tok in args {
        match std::mem::replace(&mut want, Want::Nothing) {
            Want::Value(k) => {
                if k == kind {
                    return Some(tok.clone());
                }
                continue;
            }
            Want::Config => {
                if let Some(v) = tok.strip_prefix(flags.config_prefix) {
                    if kind == Kind::Effort {
                        return Some(v.to_owned());
                    }
                }
            }
            Want::Nothing => {}
        }
        match flags.read(tok) {
            Read::End => return None,
            Read::Want(w) => want = w,
            Read::Found(v) => return Some(v),
            Read::Nothing => {}
        }
    }
    None
}

/// What the word after an option holds.
#[derive(PartialEq)]
enum Want {
    Nothing,
    Value(Kind),
    Config,
}

/// What one passthrough word says.
enum Read {
    /// `--`: the passthrough options end.
    End,
    /// An option whose value is the next word.
    Want(Want),
    /// An option with its value in the same word.
    Found(String),
    /// Any other word.
    Nothing,
}

/// The options a host spells for `kind`.
struct Flags<'a> {
    kind: Kind,
    model_flag: &'a str,
    effort_flag: &'a str,
    config_flag: &'a str,
    config_prefix: &'a str,
}

impl<'a> Flags<'a> {
    fn of(kind: Kind, spelling: &'a Spelling) -> Self {
        let (config_flag, config_prefix) = match &spelling.effort {
            EffortSpelling::Config { flag, prefix } => (flag.as_str(), prefix.as_str()),
            _ => ("", ""),
        };
        let effort_flag = match &spelling.effort {
            EffortSpelling::Flag(flag) => flag.as_str(),
            _ => "",
        };
        Self {
            kind,
            model_flag: &spelling.model_flag,
            effort_flag,
            config_flag,
            config_prefix,
        }
    }

    fn read(&self, tok: &str) -> Read {
        let effort = self.kind == Kind::Effort;
        match tok {
            "--" => Read::End,
            "--model" => Read::Want(Want::Value(Kind::Model)),
            "--effort" => Read::Want(Want::Value(Kind::Effort)),
            t if t == self.model_flag && self.kind == Kind::Model => {
                Read::Want(Want::Value(Kind::Model))
            }
            t if effort && !self.effort_flag.is_empty() && t == self.effort_flag => {
                Read::Want(Want::Value(Kind::Effort))
            }
            t if effort && !self.config_flag.is_empty() && t == self.config_flag => {
                Read::Want(Want::Config)
            }
            t => {
                let prefix = match self.kind {
                    Kind::Model => "--model=",
                    Kind::Effort => "--effort=",
                };
                t.strip_prefix(prefix)
                    .map_or(Read::Nothing, |v| Read::Found(v.to_owned()))
            }
        }
    }
}

/// The effort a model id already names: a bracket override, else the longest known suffix; `fast`
/// alone is the model at its own effort, run fast.
#[must_use]
pub fn carried_effort(name: &str) -> String {
    if let Some(rest) = name.split_once("[effort=").map(|(_, r)| r) {
        let rest = rest.split(']').next().unwrap_or("");
        return rest.split(',').next().unwrap_or("").to_owned();
    }
    // Longest first, so `extra-high-fast` is never read as `high-fast` on a model named `…-extra`.
    for suffix in [
        "extra-high-fast",
        "xhigh-fast",
        "high-fast",
        "medium-fast",
        "low-fast",
        "max-fast",
        "none-fast",
        "extra-high",
        "xhigh",
        "high",
        "medium",
        "low",
        "max",
        "none",
        "fast",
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
    let (model, effort) = not_passed(spelling, model, effort, passthrough);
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
            c.model = effort_in_model(host, &model, &effort)?;
            c.flags = vec![spelling.model_flag.clone(), c.model.clone()];
        }
        EffortSpelling::Config { flag, prefix } => {
            let effort = (!effort.is_empty()).then(|| format!("{prefix}{effort}"));
            c.flags = separate_flags(&spelling.model_flag, model, flag, effort);
        }
        EffortSpelling::Flag(flag) => {
            let effort = (!effort.is_empty()).then_some(effort);
            c.flags = separate_flags(&spelling.model_flag, model, flag, effort);
        }
    }
    Ok(c)
}

/// The model and effort left once the passthrough options that name them are taken out; a
/// passed model also takes an effort that rides inside it.
fn not_passed(
    spelling: &Spelling,
    model: &str,
    effort: &str,
    passthrough: &[String],
) -> (String, String) {
    let (mut model, mut effort) = (model.to_owned(), effort.to_owned());
    if passthrough.is_empty() {
        return (model, effort);
    }
    if extra_value(Kind::Model, spelling, passthrough).is_some() {
        model.clear();
        if spelling.effort_in_model() {
            effort.clear();
        }
    }
    if extra_value(Kind::Effort, spelling, passthrough).is_some() {
        effort.clear();
    }
    (model, effort)
}

/// The model id that carries `effort`, for a host whose ids carry it.
fn effort_in_model(host: &str, model: &str, effort: &str) -> Result<String, String> {
    if model.is_empty() {
        return Err(format!("{host} needs a model to carry --effort {effort}"));
    }
    if effort.is_empty() {
        return Ok(model.to_owned());
    }
    let carried = carried_effort(model);
    if !carried.is_empty() && carried != effort {
        return Err(format!(
            "{host} model {model} already carries {carried}, and --effort is {effort}"
        ));
    }
    if !carried.is_empty() {
        return Ok(model.to_owned());
    }
    let joined = format!("{model}-{effort}");
    if !name_ok(&joined) {
        return Err(format!("{host} model {joined} is not a model name"));
    }
    Ok(joined)
}

/// The model flag and the effort flag, each with its value, for those that are set.
fn separate_flags(
    model_flag: &str,
    model: String,
    effort_flag: &str,
    effort: Option<String>,
) -> Vec<String> {
    let mut flags = Vec::new();
    if !model.is_empty() {
        flags.extend([model_flag.to_owned(), model]);
    }
    if let Some(effort) = effort {
        flags.extend([effort_flag.to_owned(), effort]);
    }
    flags
}

//! The `grep -E` pattern each elevation category matches commands with: the owner's pattern from
//! the rules when it carries one, the shipped pattern otherwise. A pattern this plugin shipped in an
//! earlier release reads as the current shipped one, since the owner never edited it.

use crate::resolve::CATEGORIES;

/// Patterns shipped in earlier releases, one `category<TAB>pattern` line each, the pattern
/// escaped as a JSON string body.
const PREVIOUS: &str =
    include_str!("../../../../plugins/nightshift/lib/shipped-elevation-previous.tsv");

/// Control characters read as spaces, as the rules reader hands a pattern on.
#[must_use]
pub fn scrub(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_control() { ' ' } else { c })
        .collect()
}

/// The pattern this release ships for `category`; `None` for an unknown category.
#[must_use]
pub fn shipped(category: &str) -> Option<&'static str> {
    Some(match category {
        "sudo" => {
            r#"(^|[;&|(`]|[[:space:]]|'|")(/[A-Za-z0-9._-]+)*/*(sudo|d[o]as)([[:space:]]|[;&|)'"`]|$)"#
        }
        "containers" => {
            r#"(/var/run/docker\.sock|unix://[^ \t]*docker\.sock|DOCKER_HOST=)|(^|[;&|(`]|[[:space:]]|'|")(docker-compose)([[:space:]]+-[^;&|[:space:]]+([[:space:]]+[^-;&|[:space:]][^;&|[:space:]]*)?)*[[:space:]]+(up|run|exec|start|build|down|create)|(^|[;&|(`]|[[:space:]]|'|")(docker|podman|nerdctl|colima)[[:space:]]+(run|exec|create|start|build|compose([[:space:]]+-[^;&|[:space:]]+([[:space:]]+[^-;&|[:space:]][^;&|[:space:]]*)?)*[[:space:]]+(up|run|exec|start|build|down|create))"#
        }
        "global-packages" => {
            r#"(^|[;&|(`]|[[:space:]]|'|")(brew|apt|apt-get|dnf|yum|pacman|choco|winget|scoop)[[:space:]]+(install|upgrade|uninstall|remove|reinstall)|p?npm[[:space:]]+(i|install|add)([[:space:]]+[^;&|[:space:]]+)*[[:space:]]+(-g|--global)([[:space:]]|[;&|)]|$)|p?npm[[:space:]]+(-g|--global)[[:space:]]+(i|install|add)([[:space:]]|$)|yarn[[:space:]]+global|(^|[;&|(`]|[[:space:]]|'|")([A-Za-z0-9._/-]+/)?(pip3?|cargo|go)[[:space:]]+install|(^|[;&|(`]|[[:space:]]|'|")([A-Za-z0-9._/-]+/)?python[0-9.]*[[:space:]]+-m[[:space:]]+pip3?[[:space:]]+install"#
        }
        "daemons" => {
            r#"(^|[;&|(`]|[[:space:]]|'|")(systemctl([[:space:]]+-[^;&|[:space:]]+)*[[:space:]]+(start|stop|restart|reload|enable|disable)|service[[:space:]]+[^;&|[:space:]]+[[:space:]]+(start|stop|restart|reload)|launchctl[[:space:]]+(load|bootstrap|bootout|unload)|brew[[:space:]]+services[[:space:]]+(start|stop|restart)|pg_ctl[[:space:]]+(start|stop|restart)|redis-server|mongod|mysqld)([[:space:]]|$)"#
        }
        "external-services" => {
            r#"(^|[;&|(`]|[[:space:]]|'|")(gh[[:space:]]+auth[[:space:]]+login|npm[[:space:]]+login|docker[[:space:]]+login|az[[:space:]]+login|gcloud[[:space:]]+auth[[:space:]]+login)([[:space:]]|$)|(^|[;&|(`]|[[:space:]]|'|")aws[[:space:]]+configure([[:space:]]*([;&|)]|$)|[[:space:]]+(set|get|add)([^A-Za-z0-9]|$))"#
        }
        _ => return None,
    })
}

/// Whether `pattern` is, byte for byte, one an earlier release shipped for `category`.
#[must_use]
pub fn previous_shipped(category: &str, pattern: &str) -> bool {
    let encoded = pattern.replace('\\', "\\\\").replace('"', "\\\"");
    PREVIOUS.lines().any(|line| {
        line.split_once('\t')
            .is_some_and(|(c, old)| c == category && old == encoded)
    })
}

/// The pattern a category matches with, given the owner's pattern from readable rules.
/// `None` for an unknown category.
#[must_use]
pub fn choose(category: &str, owner: Option<&str>) -> Option<String> {
    let fallback = shipped(category)?;
    Some(match owner {
        Some(p) if !p.is_empty() && !previous_shipped(category, p) => p.to_owned(),
        _ => fallback.to_owned(),
    })
}

/// Every category's pattern, in the fixed category order.
#[must_use]
pub fn all(owner: impl Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    CATEGORIES
        .iter()
        .filter_map(|c| choose(c, owner(c).as_deref()).map(|p| (*c, p)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_owner_pattern_answers_unless_it_is_an_old_shipped_one() {
        assert_eq!(choose("sudo", Some("doas")).as_deref(), Some("doas"));
        assert_eq!(choose("sudo", None).as_deref(), shipped("sudo"));
        assert_eq!(choose("sudo", Some("")).as_deref(), shipped("sudo"));
        assert_eq!(choose("nope", Some("x")), None);
        let (category, old) = PREVIOUS
            .lines()
            .next()
            .and_then(|l| l.split_once('\t'))
            .expect("a previous pattern");
        let decoded = old.replace("\\\"", "\"").replace("\\\\", "\\");
        assert_eq!(
            choose(category, Some(&decoded)).as_deref(),
            shipped(category)
        );
    }
}

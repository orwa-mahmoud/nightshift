//! The labels a record can carry: a priority, and any number of tags. Both are catalogs, so their
//! names, colours and order are the owner's; a record holds only the key.

use nightshift_domain::catalog as cat;
use nightshift_domain::decision::{tags_of, Bullet};
use nightshift_domain::fits;

use crate::project::site::Site;
use crate::rules::catalog;

/// The catalog whose labels are priorities, most urgent first.
pub const PRIORITIES: &str = "priorities";
/// The catalog whose labels are tags.
pub const TAGS: &str = "tags";

/// One label as its catalog gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub key: String,
    pub name: String,
    /// When to use it.
    pub when: String,
    /// A colour name or `#rrggbb`; empty when it names none.
    pub color: String,
    /// Whether it is kept out of what a person or an agent picks from.
    pub hidden: bool,
}

/// A catalog's labels in their order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Labels(pub Vec<Label>);

impl Labels {
    /// The labels of `name` for `site`, with the shipped ones of the plugin this core belongs to.
    /// A catalog that cannot be read holds none, so records show their keys as written.
    #[must_use]
    pub fn of(site: Option<&Site>, name: &str) -> Self {
        let Some(root) = crate::installed::plugin::root() else {
            return Self::default();
        };
        let found = catalog::survey(&root, site, name);
        let hidden = |key: &str| {
            catalog::hides(&found.hidden_team, key) || catalog::hides(&found.hidden_person, key)
        };
        Self(
            found
                .tree
                .entries
                .iter()
                .map(|e| {
                    let text = crate::system::fs::read_to_string(&e.file).unwrap_or_default();
                    Label {
                        hidden: hidden(&e.key),
                        key: e.key.clone(),
                        name: e.title.clone(),
                        when: cat::opening(&text),
                        color: cat::facts(&text, "label")
                            .into_iter()
                            .find(|(n, _)| *n == "color")
                            .map_or_default(|(_, v)| v),
                    }
                })
                .collect(),
        )
    }

    fn at(&self, key: &str) -> Option<usize> {
        self.0.iter().position(|l| l.key == key)
    }

    /// Where `key` comes in the order, from 0: a key the catalog does not hold after every one it
    /// does, and a record that carries none last.
    #[must_use]
    pub fn rank(&self, key: &str) -> usize {
        if key.is_empty() {
            return self.0.len() + 1;
        }
        self.at(key).unwrap_or(self.0.len())
    }

    /// The name people read for `key`: the key itself when the catalog does not hold it.
    #[must_use]
    pub fn name<'a>(&'a self, key: &'a str) -> &'a str {
        self.at(key).map_or(key, |i| self.0[i].name.as_str())
    }

    /// The key `said` names: a label's key, or its name in any case.
    #[must_use]
    pub fn key_of(&self, said: &str) -> Option<&str> {
        let said = said.trim();
        self.0
            .iter()
            .find(|l| l.key == said)
            .or_else(|| {
                self.0
                    .iter()
                    .find(|l| l.name.to_lowercase() == said.to_lowercase())
            })
            .map(|l| l.key.as_str())
    }

    /// The keys a person or an agent picks from, in order.
    #[must_use]
    pub fn offered(&self) -> Vec<&str> {
        self.0
            .iter()
            .filter(|l| !l.hidden)
            .map(|l| l.key.as_str())
            .collect()
    }
}

/// Put the keys of the catalogs where the bullet wrote a label's name. A label the catalogs do not
/// hold stays as written.
pub fn set_keys(site: &Site, bullet: &mut Bullet) {
    let keyed = |catalog: &str, said: &str| {
        Labels::of(Some(site), catalog)
            .key_of(said)
            .unwrap_or(said)
            .to_owned()
    };
    if !bullet.priority.is_empty() {
        bullet.priority = keyed(PRIORITIES, &bullet.priority);
    }
    if !bullet.tags.is_empty() {
        let tags: Vec<String> = tags_of(&bullet.tags)
            .iter()
            .map(|t| keyed(TAGS, t))
            .collect();
        bullet.tags = tags.join(", ");
    }
}

/// That the catalog `name` has no label `said`, and those of `offered`.
#[must_use]
pub fn none_named<'a>(
    name: &str,
    said: &str,
    offered: impl IntoIterator<Item = &'a str>,
) -> String {
    let kind = if name == PRIORITIES {
        fits::PRIORITY
    } else {
        fits::TAG
    };
    kind.refusal(said, offered)
}

/// The keys `said` names in the catalog `name`, parted by commas. One of `carried`, which the record
/// holds already, stays whatever the catalog holds now.
///
/// # Errors
/// What names no label, and the way on.
pub fn named(
    site: &Site,
    name: &str,
    said: &str,
    carried: &[String],
) -> Result<Vec<String>, (String, String)> {
    let labels = Labels::of(Some(site), name);
    tags_of(said)
        .into_iter()
        .map(|one| match labels.key_of(&one) {
            Some(key) => Ok(key.to_owned()),
            None if carried.contains(&one) => Ok(one),
            None => Err((
                none_named(name, &one, labels.offered()),
                format!("take one of them, or add it to the {name} catalog first"),
            )),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> Labels {
        Labels(
            [("high", "Urgent"), ("low", "Low")]
                .map(|(key, name)| Label {
                    key: key.into(),
                    name: name.into(),
                    when: String::new(),
                    color: String::new(),
                    hidden: false,
                })
                .into(),
        )
    }

    #[test]
    fn an_unknown_key_ranks_after_the_known_and_none_ranks_last() {
        let labels = labels();
        let mut keys = ["", "someday", "low", "high"];
        keys.sort_by_key(|k| labels.rank(k));
        assert_eq!(keys, ["high", "low", "someday", ""]);
        assert_eq!(labels.name("someday"), "someday");
    }

    #[test]
    fn a_label_answers_to_its_key_and_to_the_name_people_gave_it() {
        let labels = labels();
        assert_eq!(labels.key_of("high"), Some("high"));
        assert_eq!(labels.key_of("urgent"), Some("high"));
        assert_eq!(labels.key_of("medium"), None);
    }
}

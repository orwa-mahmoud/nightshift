//! What projects keep of the catalogs for themselves that one set for every project makes unneeded.
//! Works on what each project holds at a place, an entry's key or a setting, by what it says.

/// What one project holds at one place of the catalogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held<P> {
    pub place: P,
    /// What it says, as two of them compare.
    pub says: String,
    /// Another project could use it as it stands.
    pub travels: bool,
}

/// What every project reads at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Common {
    pub says: String,
    /// The person wrote it, so nothing is written over it.
    pub persons: bool,
}

/// What becomes of something a project holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// Every project reads the same already, so the project's own is not needed.
    Shared,
    /// It is written once for every project, and then the project's own is not needed.
    Gathered,
    /// It says something else, and stays the project's own.
    Own,
}

/// How many of `held` at the place of `one` say each thing, for those that do not say what every
/// project reads.
fn others<'a, P: PartialEq>(
    held: &'a [Held<P>],
    one: &Held<P>,
    common: Option<&Common>,
) -> Vec<(&'a str, usize)> {
    let mut out: Vec<(&str, usize)> = Vec::new();
    for other in held.iter().filter(|h| h.place == one.place) {
        if common.is_some_and(|c| c.says == other.says) {
            continue;
        }
        match out.iter_mut().find(|(says, _)| *says == other.says) {
            Some((_, count)) => *count += 1,
            None => out.push((&other.says, 1)),
        }
    }
    out
}

/// What becomes of each of `held`, entries at their keys: one that says what every project reads is
/// not needed, and words several projects share become the one entry when the person has none of
/// their own there and no other words are shared too. `None` for an entry at a key nothing else has:
/// it is no copy.
#[must_use]
pub fn of_entries<P: PartialEq>(
    held: &[Held<P>],
    common: impl Fn(&P) -> Option<Common>,
) -> Vec<Option<Fate>> {
    held.iter()
        .map(|one| {
            let everywhere = common(&one.place);
            if everywhere.as_ref().is_some_and(|c| c.says == one.says) {
                return Some(Fate::Shared);
            }
            let others = others(held, one, everywhere.as_ref());
            let shared: Vec<&(&str, usize)> = others.iter().filter(|(_, n)| *n > 1).collect();
            let is_free = !everywhere.as_ref().is_some_and(|c| c.persons);
            match shared.as_slice() {
                [(says, _)] if is_free && *says == one.says => Some(Fate::Gathered),
                _ if everywhere.is_some() || others.len() > 1 || !shared.is_empty() => {
                    Some(Fate::Own)
                }
                _ => None,
            }
        })
        .collect()
}

/// What becomes of each of `held`, settings by their names: they become the setting of every project
/// when all the projects that set one agree, and the person set nothing else for every project.
#[must_use]
pub fn of_settings<P: PartialEq>(
    held: &[Held<P>],
    common: impl Fn(&P) -> Option<Common>,
) -> Vec<Fate> {
    held.iter()
        .map(|one| {
            let everywhere = common(&one.place);
            if everywhere.as_ref().is_some_and(|c| c.says == one.says) {
                Fate::Shared
            } else if everywhere.is_none() && one.travels && others(held, one, None).len() == 1 {
                Fate::Gathered
            } else {
                Fate::Own
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(place: &str, says: &str) -> Held<String> {
        Held {
            place: place.to_owned(),
            says: says.to_owned(),
            travels: true,
        }
    }

    fn common(says: &str, persons: bool) -> Common {
        Common {
            says: says.to_owned(),
            persons,
        }
    }

    #[test]
    fn equal_entries_go_shared_words_are_gathered_and_other_words_stay() {
        let all = [
            held("php", "a"),
            held("php", "b"),
            held("go", "x"),
            held("go", "x"),
            held("go", "y"),
            held("mine", "m"),
        ];
        let fates = of_entries(&all, |p| (p == "php").then(|| common("a", false)));
        assert_eq!(
            fates,
            [
                Some(Fate::Shared),
                Some(Fate::Own),
                Some(Fate::Gathered),
                Some(Fate::Gathered),
                Some(Fate::Own),
                None
            ]
        );
    }

    #[test]
    fn words_shared_by_projects_never_take_the_place_of_the_persons_own_or_of_each_other() {
        let two = [held("go", "x"), held("go", "x")];
        assert_eq!(
            of_entries(&two, |_| Some(common("mine", true))),
            [Some(Fate::Own), Some(Fate::Own)]
        );
        assert_eq!(
            of_entries(&two, |_| Some(common("ready-made", false))),
            [Some(Fate::Gathered), Some(Fate::Gathered)]
        );
        let four = [
            held("go", "x"),
            held("go", "x"),
            held("go", "y"),
            held("go", "y"),
        ];
        assert_eq!(of_entries(&four, |_| None), [Some(Fate::Own); 4]);
    }

    #[test]
    fn settings_move_only_when_every_project_that_sets_one_agrees() {
        let agree = [
            held("gates", "/a"),
            held("gates", "/a"),
            held("shifts", "/s"),
        ];
        assert_eq!(of_settings(&agree, |_| None), [Fate::Gathered; 3]);
        let differ = [held("gates", "/a"), held("gates", "/b")];
        assert_eq!(of_settings(&differ, |_| None), [Fate::Own; 2]);
        // Once the first one moved, the second is the same as the shared one, and another is not.
        assert_eq!(
            of_settings(&differ, |_| Some(common("/a", true))),
            [Fate::Shared, Fate::Own]
        );
        let inside = [Held {
            travels: false,
            ..held("gates", "/p/entries")
        }];
        assert_eq!(of_settings(&inside, |_| None), [Fate::Own]);
    }
}

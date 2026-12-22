//! Who acts, as every record names them: the person, and the computer they work on when they gave
//! it a name. A record keeps the two in separate fields, so a person counts once wherever they
//! work, and a page shows them together, `Ada (laptop)`.

use std::fmt;

use crate::decision::SEPARATOR;

/// The field that names the computer, beside the one a record names the person in.
pub const COMPUTER: &str = "computer";

/// The person who acts, and their computer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Actor {
    pub person: String,
    /// Empty when the computer has no name.
    pub computer: String,
}

impl Actor {
    #[must_use]
    pub fn new(person: impl Into<String>, computer: impl Into<String>) -> Self {
        Self {
            person: person.into(),
            computer: computer.into(),
        }
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.person.is_empty() || self.computer.is_empty() {
            f.write_str(&self.person)
        } else {
            write!(f, "{} ({})", self.person, self.computer)
        }
    }
}

/// A person's or a computer's name as a record holds it: on one line, without the space around it.
///
/// # Errors
/// The name itself, when it holds what separates the parts of a record's line.
pub fn name(text: &str) -> Result<String, String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // A mark at either end becomes a separator once the name stands in a line.
    if format!(" {name} ").contains(SEPARATOR) {
        Err(name)
    } else {
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::{name, Actor};

    #[test]
    fn a_person_is_shown_with_their_computer_only_when_it_has_a_name() {
        assert_eq!(Actor::new("Ada", "laptop").to_string(), "Ada (laptop)");
        assert_eq!(Actor::new("Ada", "").to_string(), "Ada");
        assert_eq!(Actor::new("", "laptop").to_string(), "");
    }

    #[test]
    fn a_name_that_would_split_a_record_line_is_refused() {
        assert_eq!(name("  Ada\n Lovelace "), Ok("Ada Lovelace".to_owned()));
        for held in ["Ada · laptop", "Ada ·", "· Ada"] {
            assert_eq!(name(held), Err(held.to_owned()));
        }
        assert_eq!(name("Ada·Lovelace"), Ok("Ada·Lovelace".to_owned()));
    }
}

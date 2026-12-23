//! The person's projects as an answer that names several of them calls them: each by its name, with
//! the folder it is in when another one has the same name.

use nightshift_domain::project::names;

use super::projects::{self, State, Summary};

/// Every project on the list, in its order.
///
/// # Errors
/// The list cannot be read.
pub fn listed() -> Result<Vec<Summary>, String> {
    let mut all = projects::list()?.1;
    let paths: Vec<&str> = all.iter().map(|p| p.path.as_str()).collect();
    let names = names(&paths);
    for (project, name) in all.iter_mut().zip(names) {
        project.name = name;
    }
    Ok(all)
}

/// The ones that hold Nightshift's records and can be worked in.
///
/// # Errors
/// The list cannot be read.
pub fn ready() -> Result<Vec<Summary>, String> {
    let mut all = listed()?;
    all.retain(|p| p.state == State::Ready);
    Ok(all)
}

//! Time zones for schedules.

use nightshift_domain::fits::{alike, ZONE};
use nightshift_domain::scheduled::Zone;

use super::ports;

/// The zone `name` names, or the computer's own zone without one.
///
/// # Errors
/// No zone has that name.
pub fn zone(name: Option<&str>) -> Result<Box<dyn Zone>, String> {
    ports().clock.zone(name)
}

/// Checks that `name` is a zone.
///
/// # Errors
/// It is not, with the zones like it.
pub fn check(name: &str) -> Result<(), String> {
    let zones = ports().clock.zones();
    if zones.contains(&name) {
        Ok(())
    } else {
        Err(ZONE.refusal(name, alike(name, &zones, '/')))
    }
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn an_unknown_zone_is_refused_with_the_ones_like_it() {
        assert_eq!(check("Asia/Dubai"), Ok(()));
        for (said, like) in [
            ("asia/dubai", "Asia/Dubai"),
            ("Europe/Dubai", "Asia/Dubai"),
            ("Europe/Munich", "Europe/Berlin"),
        ] {
            let why = check(said).expect_err("no zone has that name");
            assert!(why.contains(like), "{said}: {why}");
        }
        let why = check("Mars/Olympus").expect_err("no zone has that name");
        assert!(why.contains("region/city"), "{why}");
    }
}

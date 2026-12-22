//! A shift has one folder in the archive, however often it ends and whatever day that is.

use std::fs;

use nightshift_infra::archive::{archive_dir, folder_of};
use nightshift_infra::site::Site;

use crate::support::Fixture;

const ID: &str = "aa11bb22cc33dd44";

#[test]
fn a_shift_that_ends_again_on_another_day_comes_back_to_its_folder() {
    let f = Fixture::new("af-again");
    f.file("state-version", "4\n");
    let site = Site::open(&f.project, None).expect("the site opens");
    let first = archive_dir(&site, "2026-12-01", ID, "Night").expect("a folder");
    let again = archive_dir(&site, "2026-12-03", ID, "Night, with more").expect("a folder");
    assert_eq!(again, first);
    let other = archive_dir(&site, "2026-12-03", "ff00", "Night").expect("a folder");
    assert_ne!(other, first);
    let archive = f.project.join(".nightshift/archive");
    assert_eq!(fs::read_dir(archive).expect("it lists").count(), 2);
}

#[test]
fn of_two_folders_with_one_claim_the_shift_is_the_one_with_its_list() {
    let f = Fixture::new("af-two");
    f.file("state-version", "4\n");
    f.file("archive/2026-12-01-night/.shift-id", &format!("{ID}\n"));
    f.file("archive/2026-12-01-night/runtime/shift-policy.json", "{}\n");
    f.file("archive/2026-12-02-night/.shift-id", &format!("{ID}\n"));
    f.file("archive/2026-12-02-night/punch-list.md", "# Night\n");
    let site = Site::open(&f.project, None).expect("the site opens");
    let found = folder_of(&site, ID).expect("it is found");
    assert!(found.ends_with("2026-12-02-night"), "{}", found.display());
}

//! A shift has one folder in the archive, however often it ends and whatever day that is.

use std::fs;

use nightshift_application::filing::archive::{archive_dir, folder_of};
use nightshift_application::filing::filed_copies::Copies;
use nightshift_application::project::site::Site;

use crate::support::Fixture;

const ID: &str = "aa11bb22cc33dd44";

#[test]
fn a_shift_that_ends_again_on_another_day_comes_back_to_its_folder() {
    let f = Fixture::new("af-again");
    f.file("state-version", "5\n");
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
    f.file("state-version", "5\n");
    f.file("archive/2026-12-01-night/.shift-id", &format!("{ID}\n"));
    f.file("archive/2026-12-01-night/runtime/shift-policy.json", "{}\n");
    f.file("archive/2026-12-02-night/.shift-id", &format!("{ID}\n"));
    f.file("archive/2026-12-02-night/punch-list.md", "# Night\n");
    let site = Site::open(&f.project, None).expect("the site opens");
    let found = folder_of(&site, ID).expect("it is found");
    assert!(found.ends_with("2026-12-02-night"), "{}", found.display());
}

#[test]
fn a_filing_begun_again_for_a_shift_without_an_id_goes_on_in_the_folder_it_took() {
    let f = Fixture::new("af-no-id");
    f.file("state-version", "5\n");
    let filing = |shift: &str| {
        let site = Site::open(&f.project, Some(shift.to_owned())).expect("the site opens");
        archive_dir(&site, "2026-12-01", "unknown", "Night").expect("a folder")
    };
    let first = filing("night");
    assert_eq!(filing("night"), first, "it stopped before a record moved");
    // Another shift of that title has a folder of its own, and so has a later one of that name.
    let other = filing("night-2");
    assert_ne!(other, first);
    crate::support::write_record(first.join("punch-list.md"), "# Night\n").expect("a record");
    let later = filing("night");
    assert!(later != first && later != other, "{}", later.display());
    assert_eq!(
        fs::read_dir(first.parent().expect("the archive"))
            .expect("it lists")
            .count(),
        3
    );
}

#[test]
fn a_shift_without_an_id_that_is_filed_while_it_works_keeps_one_folder() {
    let f = Fixture::new("af-copies");
    f.file("state-version", "5\n");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let filing = |id: &str| archive_dir(&site, "2026-12-01", id, "Night").expect("a folder");
    let first = filing("unknown");
    let copy = first.join("receipts/01-one-aa11.md");
    Copies::read(site.path("filed-copies"), site.state().root())
        .and_then(|mut copies| copies.note(&copy, b"done"))
        .expect("the copy is noted");
    fs::create_dir_all(first.join("receipts")).expect("the folder");
    crate::support::write_record(&copy, "done").expect("the copy");
    assert_eq!(filing("unknown"), first, "it is filed again");
    assert_eq!(filing(ID), first, "it was started since");
    assert_eq!(folder_of(&site, ID), Some(first));
}

#[test]
fn an_empty_archive_folder_is_taken_by_a_shift_without_an_id() {
    let f = Fixture::new("af-empty");
    f.file("state-version", "5\n");
    let free = f.project.join(".nightshift/archive/night");
    fs::create_dir_all(&free).expect("the folder");
    let site = Site::open(&f.project, Some("night".to_owned())).expect("the site opens");
    let taken = archive_dir(&site, "2026-12-01", "unknown", "Night").expect("a folder");
    assert_eq!(taken.file_name(), free.file_name());
}

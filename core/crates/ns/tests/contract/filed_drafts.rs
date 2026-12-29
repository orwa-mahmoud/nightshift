//! A draft made of an archived shift's unfinished item and closed on that shift: it leaves the
//! project's drafts for the shift's folder, and the shift's item says how it was closed.

use nightshift_application::app::shifts;
use nightshift_application::planning::drafts::{self, Kept};
use nightshift_application::project::site::Site;
use nightshift_domain::draft::State;
use nightshift_domain::item_closing::Closing;

use crate::archive_whole::{archive, git, links_open, night, ns, read, there};
use crate::support::{plugin_root, Fixture};

/// The project's draft of the archived item number `item`.
fn draft_of(f: &Fixture, item: u8) -> Kept {
    let site = Site::open(&f.project, None).expect("the site opens");
    drafts::all(&site)
        .into_iter()
        .find(|k| k.draft.from.contains(&format!("item {item}]")))
        .unwrap_or_else(|| panic!("no draft of item {item}"))
}

fn name_of(kept: &Kept) -> String {
    let name = kept.file.file_name().expect("a name");
    name.to_string_lossy().into_owned()
}

fn done(f: &Fixture, args: &[&str]) -> String {
    let (out, code) = ns(f, args);
    assert_eq!(code, 0, "{args:?}: {out}");
    out
}

#[test]
fn a_draft_closed_on_its_archived_shift_goes_there_and_its_item_says_how() {
    let f = night("filed-draft");
    git(&f.project, &["init", "-q", "-b", "main"]);
    let rules = plugin_root().join("skills/nightshift/references/templates/gitignore.txt");
    f.file(
        ".gitignore",
        &crate::support::read_record(rules).expect("the rules"),
    );
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    let (second, third) = (draft_of(&f, 2), draft_of(&f, 3));
    let group = {
        let site = Site::open(&f.project, None).expect("the site opens");
        let origin = nightshift_application::planning::filed_drafts::origin(&site, &second);
        let shift = origin.expect("the list reads").expect("a shift").shift;
        shift
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned()
    };

    let (painted, dropped) = (&second.draft.id, &third.draft.id);
    done(
        &f,
        &[
            "draft",
            "already-done",
            painted,
            "--reason",
            "Painted by hand",
        ],
    );
    // One that was dropped before can still be closed.
    done(&f, &["draft", "drop", dropped]);
    done(&f, &["draft", "not-needed", dropped]);

    for (kept, closing) in [
        (&second, Closing::AlreadyDone),
        (&third, Closing::NotNeeded),
    ] {
        let name = name_of(kept);
        assert!(!there(&f, &format!("staging/drafts/{name}")));
        let filed = format!("archive/{group}/drafts/{name}");
        assert!(read(&f, &filed).contains(&format!("status: {}\n", closing.key())));
        links_open(&f, &filed, &[]);
        // Git ignored the draft in the project, and does not see it in the shared archive.
        let path = format!(".nightshift/{filed}");
        let seen = git(
            &f.project,
            &["ls-files", "--others", "--exclude-standard", "--", &path],
        );
        assert_eq!(seen, "");
    }
    assert!(
        read(&f, &format!("archive/{group}/drafts/{}", name_of(&second)))
            .contains("Painted by hand")
    );
    links_open(&f, &format!("archive/{group}/items/02-paint-bb22.md"), &[]);

    let filed = shifts::all(&f.project).expect("the shifts read");
    let shift = filed.iter().find(|s| s.archive.is_some()).expect("filed");
    let closings: Vec<_> = shift.items.iter().map(|i| i.closing).collect();
    assert_eq!(
        closings,
        [None, Some(Closing::AlreadyDone), Some(Closing::NotNeeded)]
    );
    // Neither is said to wait in the project any more.
    let carried = shifts::carried(&f.project, shift).expect("the references read");
    assert!(
        carried.iter().all(|c| !c.path.contains("drafts")),
        "{carried:?}"
    );
    let page = read(&f, &format!("archive/{group}/README.md"));
    let done = page
        .lines()
        .find(|line| line.contains("bb22") || line.contains("2. Paint"))
        .unwrap_or_else(|| panic!("item 2 is on the page:\n{page}"));
    assert!(done.contains("already done"), "{page}");
    assert!(
        !done.contains("| open |") && !done.contains("moved to drafts"),
        "{page}"
    );
    let unused = page
        .lines()
        .find(|line| line.contains("cc33") || line.contains("3. Paint"))
        .unwrap_or_else(|| panic!("item 3 is on the page:\n{page}"));
    assert!(unused.contains("not needed"), "{page}");
}

#[test]
fn a_draft_from_no_archived_shift_is_not_closed_on_one() {
    let f = night("filed-draft-none");
    let before = read(&f, "staging/drafts/other-dd44.md");
    let (out, code) = ns(&f, &["draft", "not-needed", "dd44"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("dd44 came from no archived shift"), "{out}");
    assert!(read(&f, "staging/drafts/other-dd44.md")
        .ends_with(&before[before.find("Unrelated").expect("its words")..]));
    let site = Site::open(&f.project, None).expect("the site opens");
    let kept = drafts::named(&site, "dd44").expect("it is still a draft");
    assert_eq!(kept.draft.state, State::Open);
}

#[test]
fn a_draft_that_is_an_open_item_of_a_plan_stays_there() {
    let f = night("filed-draft-planned");
    let (out, code) = archive(&f);
    assert_eq!(code, 0, "{out}");
    let id = draft_of(&f, 2).draft.id;
    done(&f, &["draft", "plan", &id, "--plan", "Paint"]);
    let (out, code) = ns(&f, &["draft", "already-done", &id]);
    assert_eq!(code, 1, "{out}");
    assert_eq!(draft_of(&f, 2).draft.state, State::Planned);
}

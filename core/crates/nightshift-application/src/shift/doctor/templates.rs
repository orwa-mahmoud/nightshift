//! The person's own templates as Doctor reads them: how each one a setting names stands against the
//! built-in file it was made from, and what the two say differently. Doctor changes none of them.

use std::path::Path;

use nightshift_domain::template_copy::Standing;

use super::{command, Act, Report, Said};
use crate::project::site::Site;
use crate::record::said::said;
use crate::rules::history_rules;
use crate::rules::templates::{in_use, Template};

/// What a template is for, as a sentence opens with it.
fn what(own: &Template) -> Said {
    if own.setting == history_rules::SETTING {
        said!("historyRules", "history clean-up rules")
    } else {
        said!("templateOf", "{setting}", setting = own.setting)
    }
}

/// Each template the project's settings name.
pub(super) fn templates(r: &mut Report, site: &Site, plugin: &Path) {
    // Settings that cannot be read are a finding of their own, and name no template.
    for own in in_use(plugin, site).unwrap_or_default() {
        match own.standing {
            Standing::Current => r.fact(said!(
                "templateCurrent",
                "{what}: your file {path} is up to date with the built-in version",
                what = what(&own),
                path = own.named
            )),
            // Of the settings only this one has a single built-in file its copies come from; any
            // other template may be written from nothing.
            Standing::Unmarked if own.setting != history_rules::SETTING => r.fact(unmarked(&own)),
            Standing::Unmarked => {
                r.warn(unmarked(&own));
                compare(r, &own);
            }
            Standing::Changed => {
                r.warn(said!(
                    "templateChanged",
                    "{what}: the built-in version has changed since your copy {path} was made from version {version}; your copy is used as it is",
                    what = what(&own),
                    path = own.named,
                    version = own.marker.as_ref().map_or("", |m| m.version.as_str())
                ));
                compare(r, &own);
            }
            Standing::Gone => {
                r.warn(said!(
                    "templateGone",
                    "{what}: Nightshift no longer has the built-in file your copy {path} was made from; your copy is used as it is",
                    what = what(&own),
                    path = own.named
                ));
                compare(r, &own);
            }
            Standing::Missing => missing(r, &own),
        }
    }
}

fn unmarked(own: &Template) -> Said {
    said!(
        "templateUnmarked",
        "{what}: your file {path} does not say which built-in version it was made from, so the two cannot be compared by version",
        what = what(own),
        path = own.named
    )
}

/// What the last warning's two files say differently, and how the person says they have read it.
fn compare(r: &mut Report, own: &Template) {
    r.differs(&own.difference);
    if own.built_in.is_none() {
        r.act(
            Act::Confirm,
            said!(
                "templateGone",
                "keep {path} as it is, or start a new copy from a built-in file; without its first line it is no longer compared",
                path = own.named
            ),
        );
        return;
    }
    let seen = ["templates", "--seen", "--setting", own.setting.as_str()];
    r.act(
        Act::Confirm,
        said!(
            "templateCompare",
            "put what you want from the built-in version into {path}, then say you have compared them with {command}",
            path = own.named,
            command = command(&seen.join(" "))
        ),
    );
    r.fix(&seen);
}

fn missing(r: &mut Report, own: &Template) {
    r.warn(said!(
        "templateMissing",
        "{what}: {setting} names {path}, which cannot be read in this project",
        what = what(own),
        setting = own.setting,
        path = own.named
    ));
    r.act(
        Act::Confirm,
        said!(
            "templateMissing",
            "put the file back, or use the built-in version again with {command}",
            command = command(&format!("set-rule {} --unset --scope project", own.setting))
        ),
    );
}

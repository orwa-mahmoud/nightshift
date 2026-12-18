//! What a shift arms over: an interrupted install and the shift policy, set aside when it is stale.

use super::{archive, exists_or_link, fs, state_dir, Main, PathBuf, ShiftPolicy, Verdicts};

impl Main<'_> {
    /// An interrupted install must be proven recoverable before a shift arms over it.
    pub(super) fn provisioning(&self, v: &mut Verdicts) {
        let tx = self.site.path("provision-transaction").unwrap_or_default();
        if !exists_or_link(&tx) {
            v.ok("provision none pending");
            return;
        }
        let line = nightshift_infra::provision::diagnose(&self.site).unwrap_or_default();
        if line.split('\t').next() == Some("provable") {
            v.ok("provision an interrupted install is proven recovered");
        } else {
            v.refuse("provision an interrupted install cannot be proven recovered");
            v.repair(&format!(
                "{} and {}/, restore by hand or run ns provision rollback after fixing the target, then Start again",
                self.site.name("provision-transaction"),
                self.site.name("provision-baseline")
            ));
        }
    }
}

impl Main<'_> {
    /// Move the live snapshot beside itself under a dated name; a link stays where it is.
    pub(super) fn aside_policy(&self) -> Option<PathBuf> {
        let policy = self.site.path("shift-policy")?;
        if !state_dir::is_plain_file(&policy) {
            return None;
        }
        let stamp = nightshift_infra::clock::file_stamp();
        let dir = policy.parent()?;
        let mut dest = dir.join(format!("shift-policy.{stamp}.json"));
        let mut n = 2;
        while exists_or_link(&dest) {
            dest = dir.join(format!("shift-policy.{stamp}-{n}.json"));
            n += 1;
            if n > 1000 {
                return None;
            }
        }
        fs::rename(&policy, &dest).ok()?;
        Some(dest)
    }

    /// Set a snapshot aside and arm from the rules. `what` is the warning before the clause that
    /// says where it went, `logged` the shift log's wording of it.
    pub(super) fn shelve(
        &self,
        v: &mut Verdicts,
        what: &str,
        logged: &str,
        next: &str,
        repair: &str,
    ) {
        if self.o.dry_run {
            self.shelved.set(true);
            v.warn(&format!("{what} - would set aside and arm from rules.json"));
            v.ok("policy none - arming from rules.json");
        } else if let Some(aside) = self.aside_policy() {
            self.shelved.set(true);
            let tail = format!(" - set aside as {}; {next}", aside.display());
            v.warn(&format!("{what}{tail}"));
            self.log(&format!("{logged}{tail}"));
            v.ok("policy none - arming from rules.json");
        } else {
            v.refuse(what);
            v.repair(repair);
        }
    }

    /// Tonight's snapshot: a malformed one, or one whose shift the archive has already filed, is
    /// set aside, and the shift arms from the rules.
    pub(super) fn policy(&self, v: &mut Verdicts) {
        let policy = self.site.path("shift-policy").unwrap_or_default();
        match nightshift_infra::policy_view::shift_policy(&self.site) {
            ShiftPolicy::Malformed(reason) => self.shelve(
                v,
                &format!("policy shift-policy.json is malformed: {reason}"),
                &format!("policy: shift-policy.json is malformed ({reason})"),
                "arming from rules.json",
                &format!(
                    "repair the named field in {}, or delete the file so the next Start writes safe defaults",
                    policy.display()
                ),
            ),
            ShiftPolicy::Ok(snapshot) if policy.is_file() => {
                match archive::archived_policy(&self.site, &snapshot.shift_id) {
                    Some(filed) => {
                        let id = &snapshot.shift_id;
                        let what = format!(
                            "replay shift-policy.json is shift {id}, which has already run and is filed as {}",
                            filed.display()
                        );
                        self.shelve(
                            v,
                            &what,
                            &what.replacen("replay ", "replay: ", 1),
                            "the next snapshot draws a fresh id",
                            &format!(
                                "remove {} so the next Start writes a fresh snapshot, or compose the shift again with Hunt or Quality",
                                policy.display()
                            ),
                        );
                    }
                    None => v.ok("policy resolved"),
                }
            }
            _ => v.ok("policy none - arming from rules.json"),
        }
    }
}

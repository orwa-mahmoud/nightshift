//! One worker at a time in a shift's conversation: when a person writes in the conversation that a
//! background process is working, the shift is theirs first, and then that process ends.

use std::time::Duration;

use crate::host::ownership::Caller;
use crate::project::site::Site;
use crate::shift::fence::lease_pid_live;
use crate::shift::lease::{self, Lease};
use crate::shift::shift_log;
use crate::shift::shift_records::{owners_chat, session_line};
use crate::system::process::{self, Alive, Signal};

/// How long the process may take to end by itself, and then once it is made to.
const ENDS_WITHIN: Duration = Duration::from_secs(5);
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// A process that worked the shift in the background until a person wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandedOver {
    /// It was started to bring a stopped conversation back, not to begin the shift.
    pub revived: bool,
    /// It is gone. One that is not can still use no tool of the shift.
    pub ended: bool,
}

/// The lease of the process that works the shift in the background now, when there is one.
#[must_use]
pub fn in_background(site: &Site) -> Option<Lease> {
    lease::load(site).filter(|l| !l.nonce.is_empty() && lease_pid_live(l))
}

/// Whether `lease` is one the watchman took to bring the shift back: a shift's first worker holds
/// the first generation.
#[must_use]
pub fn is_revival(lease: &Lease) -> bool {
    lease.generation > 1
}

fn gone_within(lease: &Lease, patience: Duration) -> bool {
    let began = crate::system::clock::instant();
    loop {
        if process::recorded(&lease.pid, &lease.start) != Alive::Yes {
            return true;
        }
        if crate::system::clock::since(began) >= patience {
            return false;
        }
        crate::system::clock::sleep(LOOK_EVERY);
    }
}

/// Whether the process that holds `lease` is gone after it was asked to end by `how`.
fn ends_by(lease: &Lease, how: Signal) -> bool {
    let asked = lease
        .pid
        .parse()
        .is_ok_and(|pid| process::end_group(pid, how));
    gone_within(lease, if asked { ENDS_WITHIN } else { Duration::ZERO })
}

/// The session that has the shift now, when `session` is the owner's chat it had to leave.
#[must_use]
pub fn left_for(site: &Site, session: &str) -> Option<String> {
    let now = session_line(site, 1);
    (!session.is_empty() && !now.is_empty() && now != session && owners_chat(site) == session)
        .then_some(now)
}

/// Hand the shift to the person who wrote in its conversation as `who`, when a background process
/// works it there. The shift changes hands before that process is ended, so whatever it still
/// tries is refused. `None` when nobody else works it, or when it is worked in another conversation,
/// which keeps it.
#[must_use]
pub fn to_person(site: &Site, who: &Caller) -> Option<HandedOver> {
    if who.revival || !who.nonce.is_empty() || who.session.is_empty() {
        return None;
    }
    if left_for(site, &who.session).is_some() {
        return None;
    }
    let held = in_background(site)?;
    let theirs = who.session == held.session || who.session == session_line(site, 1);
    if !theirs || held.pid == who.pid {
        return None;
    }
    let process = (!who.pid.is_empty()).then_some((who.pid.as_str(), who.start.as_str()));
    let taken = lease::restore_to(site, &who.session, process, |now| {
        now.nonce == held.nonce && now.generation == held.generation
    });
    if let Err(e) = taken {
        eprintln!("nightshift: the shift was not handed to the person who wrote: {e:?}");
        return None;
    }
    let ended = [Signal::Term, Signal::Kill]
        .into_iter()
        .any(|how| ends_by(&held, how));
    shift_log::note(
        site,
        if ended {
            "the person wrote in the conversation: the background session that worked it ended, and the shift is theirs"
        } else {
            "the person wrote in the conversation: the shift is theirs, and the background session that worked it could not be ended; its tools are refused"
        },
    );
    Some(HandedOver {
        revived: is_revival(&held),
        ended,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_person_who_writes_takes_the_shift_and_ends_the_background_process() {
        let dir = std::env::temp_dir().join(format!("ns-handover-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(nightshift_domain::layout::STATE_FOLDER))
            .expect("the fixture is made");
        let site = Site::open(&dir, None).expect("the site opens");
        let mut worker = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("a worker");
        let pid = worker.id().to_string();
        // Reaped as the watchman reaps its own, so its end shows.
        let reaped = std::thread::spawn(move || worker.wait());
        lease::takeover(&site, "s1", "claude").expect("the first worker");
        let (generation, nonce) = lease::takeover(&site, "s1", "claude").expect("the revival");
        let start = process::start_time(&pid);
        lease::attach_process(&site, "claude", &nonce, generation, &pid, &start).expect("attached");
        let person = |session: &str| Caller {
            host: "claude".into(),
            session: session.into(),
            ..Caller::default()
        };
        let revival = Caller {
            nonce: nonce.clone(),
            revival: true,
            ..person("s1")
        };
        assert_eq!(to_person(&site, &revival), None, "it is not a person");
        assert_eq!(
            to_person(&site, &person("other")),
            None,
            "another conversation"
        );
        assert_eq!(
            to_person(&site, &person("s1")),
            Some(HandedOver {
                revived: true,
                ended: true
            })
        );
        let now = lease::load(&site).expect("the lease stays");
        assert_eq!((now.session.as_str(), now.nonce.as_str()), ("s1", ""));
        assert!(now.generation > generation);
        assert!(reaped.join().expect("waited for").is_ok());
        assert_eq!(
            to_person(&site, &person("s1")),
            None,
            "nobody else works it"
        );
        std::fs::remove_dir_all(dir).expect("the fixture is removed");
    }
}

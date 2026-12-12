//! `ns time-states`: where a run's time went, per item and worker, with the run's totals.

use std::collections::BTreeMap;

use crate::ports::Events as _;
use nightshift_domain::time_states::{self, Claim, State, Stretch};
use nightshift_infra::clock::{local_time, Precision};
use nightshift_infra::receipts_index::run_intervals;
use nightshift_infra::site::Site;
use nightshift_infra::workspace::workspace_root;

const USAGE: &str = include_str!("../../usage/time-states.txt");

fn fail(message: &str) -> u8 {
    eprintln!("time-states: {message}");
    1
}

/// One item's worker and its stretches.
struct Lane {
    item: String,
    worker: String,
    stretches: Vec<Stretch>,
}

/// Each item's sessions, grouped by the worker that held them, laid over the run's claims.
fn lanes(site: &Site, claims: &[Claim]) -> Vec<Lane> {
    let mut grouped: BTreeMap<(String, String), Vec<(i64, i64)>> = BTreeMap::new();
    for r in run_intervals(site) {
        let (Ok(from), Ok(to)) = (r.start.parse::<i64>(), r.end.parse::<i64>()) else {
            continue;
        };
        grouped
            .entry((r.label.clone(), r.host.clone()))
            .or_default()
            .push((from, to.max(from)));
    }
    grouped
        .into_iter()
        .map(|((item, worker), spans)| {
            let start = spans.iter().map(|s| s.0).min().unwrap_or(0);
            let end = spans.iter().map(|s| s.1).max().unwrap_or(0);
            let mut all = claims.to_vec();
            all.extend(spans.iter().map(|&(from, to)| Claim {
                from,
                to,
                state: State::Working,
                worker: String::new(),
                reason: "a session worked the item".to_owned(),
            }));
            Lane {
                stretches: time_states::lane(&all, &worker, start, end),
                item,
                worker,
            }
        })
        .collect()
}

fn local(at: i64) -> String {
    local_time(at, Precision::Second).unwrap_or_else(|| at.to_string())
}

/// `ns time-states [--project DIR] [--run NAME]`.
pub fn run(args: &[String]) -> u8 {
    let (mut project, mut named) = (super::default_project(), super::named_run());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            a @ ("--project" | "--run") => {
                let Some(v) = args.get(i + 1) else {
                    return fail(&format!("{a} needs a value"));
                };
                if a == "--project" {
                    project = v.into();
                } else {
                    named = Some(v.clone());
                }
                i += 2;
            }
            "-h" | "--help" => {
                print!("{USAGE}");
                return 1;
            }
            other => return fail(&format!("unknown argument: {other}")),
        }
    }
    let Ok(host) = std::fs::canonicalize(&project) else {
        return fail(&format!("cannot cd to {}", project.display()));
    };
    let workspace = workspace_root(&host).unwrap_or(host);
    let site = match Site::open(&workspace, named) {
        Ok(site) => site,
        Err(e) => return fail(&format!("the layout table cannot be read: {e}")),
    };
    let events = crate::ports::EventFiles(&site).read();
    let (claims, conflicts) = nightshift_infra::time_states::claims_from(&site, events);
    let lanes = lanes(&site, &claims);
    let sessions: Vec<(String, i64, i64)> = run_intervals(&site)
        .into_iter()
        .filter_map(|r| {
            let (from, to) = (r.start.parse::<i64>().ok()?, r.end.parse::<i64>().ok()?);
            Some((r.host, from, to.max(from)))
        })
        .collect();
    let workers = time_states::worker_lanes(&claims, &sessions);
    for (word, totals) in [
        ("elapsed", time_states::elapsed(&workers)),
        ("worker", time_states::accumulated(&workers)),
    ] {
        for state in State::ALL {
            println!(
                "{word}\t{}\t{}",
                state.label(),
                totals.get(&state).copied().unwrap_or(0)
            );
        }
    }
    for lane in &lanes {
        for s in &lane.stretches {
            println!(
                "stretch\t{}\t{}\t{}\t{}\t{}\t{}",
                lane.item,
                lane.worker,
                local(s.from),
                local(s.to),
                s.state.label(),
                s.reason
            );
        }
    }
    for id in conflicts {
        println!("conflict\t{id}");
    }
    0
}

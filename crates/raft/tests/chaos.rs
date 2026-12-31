mod common;

use common::{chaos, run};
use model::{Bug, FaultKind};

fn first_failure(
    bug: Option<Bug>,
    seeds: u64,
    allow: impl Fn(&FaultKind) -> bool,
) -> Option<(u64, String)> {
    (0..seeds).find_map(|seed| {
        let broken = run(&chaos(seed, bug, &allow)).broken;
        broken.into_iter().next().map(|reason| (seed, reason))
    })
}

#[test]
fn correct_raft_survives_everything() {
    assert_eq!(first_failure(None, 30_000, |_| true), None);
}

/// The lease itself has to be sound, or the bug would be something other than
/// trusting the clock.
#[test]
fn leases_are_safe_while_clocks_agree() {
    let clocks_agree = |kind: &FaultKind| !matches!(kind, FaultKind::Clock { .. });
    assert_eq!(
        first_failure(Some(Bug::TrustedLease), 20_000, clocks_agree),
        None
    );
}

#[test]
fn every_bug_shows_up() {
    let missed: Vec<Bug> = std::thread::scope(|scope| {
        let hunts = Bug::ALL.map(|bug| {
            (
                bug,
                scope.spawn(move || first_failure(Some(bug), 100_000, |_| true)),
            )
        });
        hunts
            .into_iter()
            .filter_map(|(bug, hunt)| {
                let found = hunt.join().unwrap();
                println!("{bug:?}: {found:?}");
                found.is_none().then_some(bug)
            })
            .collect()
    });
    assert_eq!(missed, []);
}

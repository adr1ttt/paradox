//! The parts working together: generated scenarios on the real cluster.

use std::collections::BTreeSet;

use explore::{generate, hunt, Shrinker};
use model::{Bug, Fault, FaultKind, Rule, MS};

#[test]
fn correct_raft_breaks_no_rule() {
    let result = hunt(None, 0, 4_000);
    assert_eq!(result.found.map(|(scenario, _)| scenario.seed), None);
}

#[test]
fn recording_a_scenario_twice_gives_the_same_recording() {
    for seed in 0..50 {
        let scenario = generate(seed, None);
        let json = |s| serde_json::to_string(&cluster::record(s)).unwrap();
        assert_eq!(json(&scenario), json(&scenario));
    }
}

#[test]
fn watching_a_run_does_not_change_it() {
    for seed in 0..200 {
        let scenario = generate(seed, Some(Bug::DoubleApply));
        assert_eq!(
            cluster::run(&scenario).violation,
            cluster::record(&scenario).violation
        );
    }
}

/// The page relies on this: acting at one moment never rewrites the past.
#[test]
fn a_new_fault_changes_nothing_before_it() {
    for seed in 0..50 {
        let before = generate(seed, None);
        let at = before.duration / 2;
        let mut after = before.clone();
        after.faults.push(Fault {
            at,
            until: at + 700 * MS,
            kind: FaultKind::Crash { node: 0 },
        });

        let past = |scenario| {
            let recording = cluster::record(scenario);
            let frames: Vec<_> = recording.frames.into_iter().filter(|f| f.at < at).collect();
            let flights: Vec<_> = recording
                .flights
                .into_iter()
                .filter(|f| f.arrives < at)
                .collect();
            (frames, flights)
        };
        assert!(past(&before) == past(&after), "seed {seed}");
    }
}

#[test]
fn a_hunted_bug_shrinks_to_a_smaller_scenario_that_breaks_the_same_rule() {
    let mut rules = BTreeSet::new();
    for bug in [
        Bug::ShortQuorum,
        Bug::LocalRead,
        Bug::BlindCommit,
        Bug::StaleLogVote,
    ] {
        let (scenario, violation) = hunt(Some(bug), 0, 5_000).found.expect("an easy bug");
        let mut shrinker = Shrinker::new(scenario.clone(), violation.rule);
        while !shrinker.done() {
            shrinker.advance(1_000);
        }
        let small = shrinker.best();
        assert_eq!(
            cluster::run(small).violation.map(|v| v.rule),
            Some(violation.rule)
        );
        assert!(small.faults.len() + small.ops.len() < scenario.faults.len() + scenario.ops.len());

        let mut fixed = small.clone();
        fixed.bug = None;
        assert_eq!(cluster::run(&fixed).violation, None, "{bug:?} is to blame");
        rules.insert(format!("{:?}", violation.rule));
    }
    assert!(rules.contains(&format!("{:?}", Rule::Linearizability)));
}

mod common;

use common::{calm, chaos, fault, run};
use model::{Action, Bug, FaultKind, Op, MS};

#[test]
fn healthy_cluster_elects_one_leader_and_answers_everything() {
    for nodes in [1, 3, 5] {
        for seed in 0..50 {
            let run = run(&calm(seed, nodes, 30));
            assert_eq!(run.broken, Vec::<String>::new());
            assert_eq!(run.leaders.len(), 1);
            assert_eq!(run.completed(), 30);
            assert!(run.stores.iter().all(|store| store == &run.stores[0]));
        }
    }
}

#[test]
fn replaces_a_crashed_leader() {
    for seed in 0..50 {
        let mut scenario = calm(seed, 3, 30);
        let (_, first) = run(&scenario).elections().last().unwrap();
        scenario.faults = vec![fault(1_000, 9_000, FaultKind::Crash { node: first })];

        let run = run(&scenario);
        let (at, second) = run.elections().last().unwrap();
        assert!(at > 1_000 * MS && second != first);
        assert_eq!(run.completed(), 30);
        assert!(run.broken.is_empty());
    }
}

#[test]
fn isolated_leader_steps_down_when_the_partition_heals() {
    for seed in 0..50 {
        let mut scenario = calm(seed, 5, 30);
        let (_, first) = run(&scenario).elections().last().unwrap();
        scenario.faults = vec![fault(
            1_000,
            3_000,
            FaultKind::Partition { side: vec![first] },
        )];

        let run = run(&scenario);
        assert_eq!(run.leaders.len(), 1);
        assert_eq!(run.completed(), 30);
        assert!(run.broken.is_empty());
        assert!(run.stores.iter().all(|store| store == &run.stores[0]));
    }
}

#[test]
fn late_follower_catches_up_through_a_snapshot() {
    let mut scenario = calm(7, 3, 40);
    let (_, leader) = run(&scenario).elections().last().unwrap();
    let node = (leader + 1) % 3;
    scenario.faults = vec![fault(300, 3_500, FaultKind::Crash { node })];

    let run = run(&scenario);
    assert!(run.snapshots_sent > 0);
    assert!(run.applied.iter().all(|&applied| applied == run.applied[0]));
    assert!(run.stores.iter().all(|store| store == &run.stores[0]));
}

#[test]
fn same_scenario_gives_the_same_run() {
    for seed in 0..100 {
        let scenario = chaos(seed, None, |_| true);
        assert_eq!(run(&scenario).notes, run(&scenario).notes);
    }
}

/// The leader is cut off right after its clock slows down. One client moves on
/// to the new leader and writes, and the other still reads from the old one.
#[test]
fn slow_clock_makes_a_lease_outlive_its_leader() {
    let append = |at: u64, client, value| Op {
        at: at * MS,
        client,
        key: 0,
        action: Action::Append { value },
    };
    let get = |at: u64| Op {
        at: at * MS,
        client: 1,
        key: 0,
        action: Action::Get,
    };
    let stale_reads = |bug: Option<Bug>| {
        let is_stale = |&seed: &u64| {
            let mut scenario = calm(seed, 3, 0);
            scenario.bug = bug;
            scenario.ops = vec![append(700, 0, 1), get(800), append(1_010, 0, 2), get(1_400)];
            let (_, node) = run(&scenario).elections().last().unwrap();
            scenario.faults = vec![
                fault(
                    1_000,
                    2_500,
                    FaultKind::Clock {
                        node,
                        permille: 300,
                    },
                ),
                fault(1_005, 2_500, FaultKind::Partition { side: vec![node] }),
            ];
            !run(&scenario).broken.is_empty()
        };
        (0..200).filter(is_stale).count()
    };
    assert!(stale_reads(Some(Bug::TrustedLease)) > 0);
    assert_eq!(stale_reads(None), 0);
}

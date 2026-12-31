use explore::{generate, Shrinker};
use model::{Action, FaultKind, Scenario};

const PLENTY: u64 = 100_000;

type Property = fn(&Scenario) -> bool;

fn shrink(scenario: Scenario, property: Property) -> Shrinker {
    let mut shrinker = Shrinker::with_oracle(scenario, Box::new(property));
    while !shrinker.done() {
        shrinker.advance(PLENTY);
        assert!(shrinker.runs() < PLENTY, "shrinking does not end");
    }
    shrinker
}

/// Up to 20 generated scenarios for which `property` holds.
fn failing(property: Property) -> Vec<Scenario> {
    let found: Vec<_> = (0..20_000)
        .map(|seed| generate(seed, None))
        .filter(property)
        .take(20)
        .collect();
    assert!(!found.is_empty());
    found
}

fn crash_during_partition(scenario: &Scenario) -> bool {
    scenario.faults.iter().any(|crash| {
        matches!(crash.kind, FaultKind::Crash { node: 1 })
            && scenario.faults.iter().any(|other| {
                matches!(other.kind, FaultKind::Partition { .. }) && other.active(crash.at)
            })
    }) && scenario
        .ops
        .iter()
        .any(|op| matches!(op.action, Action::Append { .. }))
}

fn two_clients_read_during_loss(scenario: &Scenario) -> bool {
    scenario.faults.iter().any(|fault| {
        let readers = scenario
            .ops
            .iter()
            .filter(|op| op.action == Action::Get && fault.active(op.at));
        let clients: Vec<u8> = readers.map(|op| op.client).collect();
        matches!(fault.kind, FaultKind::Flaky { drop: 10.., .. })
            && clients.iter().any(|&c| c != clients[0])
    })
}

#[test]
fn only_the_necessary_events_are_left() {
    for scenario in failing(crash_during_partition) {
        let shrinker = shrink(scenario, crash_during_partition);
        let best = shrinker.best();
        assert!(crash_during_partition(best));
        assert_eq!((best.faults.len(), best.ops.len()), (2, 1));
        assert_eq!((best.nodes, best.clients), (3, 1));
    }
}

#[test]
fn faults_are_weakened_as_far_as_possible() {
    for scenario in failing(two_clients_read_during_loss) {
        let shrinker = shrink(scenario, two_clients_read_during_loss);
        let best = shrinker.best();
        assert_eq!((best.faults.len(), best.ops.len(), best.clients), (1, 2, 2));
        assert!(matches!(
            best.faults[0].kind,
            FaultKind::Flaky {
                drop: 10..=19,
                duplicate: 0
            }
        ));
    }
}

#[test]
fn no_single_event_can_be_removed_from_the_result() {
    // Not monotonic: removing one event can turn the failure off and removing
    // another can turn it back on, as in a real run.
    fn erratic(scenario: &Scenario) -> bool {
        let sum: u64 = scenario.faults.iter().map(|fault| fault.at).sum::<u64>()
            + scenario.ops.iter().map(|op| op.at).sum::<u64>();
        scenario.ops.len() >= 2 && scenario.faults.len() >= 2 && sum % 7 < 3
    }
    for scenario in failing(erratic) {
        let shrinker = shrink(scenario, erratic);
        let best = shrinker.best();
        for index in 0..best.faults.len() {
            let mut smaller = best.clone();
            smaller.faults.remove(index);
            assert!(!erratic(&smaller));
        }
        for index in 0..best.ops.len() {
            let mut smaller = best.clone();
            smaller.ops.remove(index);
            assert!(!erratic(&smaller));
        }
    }
}

#[test]
fn small_steps_give_the_same_result_as_large_ones() {
    let scenario = failing(crash_during_partition).remove(0);
    let at_once = shrink(scenario.clone(), crash_during_partition);
    let mut stepwise = Shrinker::with_oracle(scenario, Box::new(crash_during_partition));
    while !stepwise.done() {
        let before = stepwise.runs();
        stepwise.advance(1);
        assert!(stepwise.runs() <= before + 1);
    }
    assert_eq!(stepwise.best(), at_once.best());
    assert_eq!(stepwise.runs(), at_once.runs());
}

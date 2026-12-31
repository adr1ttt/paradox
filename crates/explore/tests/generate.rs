use std::collections::BTreeSet;

use explore::generate;
use model::{Action, Bug, FaultKind, Scenario};

fn scenarios() -> impl Iterator<Item = Scenario> {
    (0..2_000).map(|seed| generate(seed, None))
}

#[test]
fn a_seed_always_gives_the_same_scenario() {
    for seed in 0..200 {
        assert_eq!(generate(seed, None), generate(seed, None));
    }
}

#[test]
fn the_bug_does_not_influence_the_scenario() {
    for seed in 0..200 {
        for bug in Bug::ALL {
            let scenario = Scenario {
                bug: None,
                ..generate(seed, Some(bug))
            };
            assert_eq!(scenario, generate(seed, None));
        }
    }
}

#[test]
fn scenarios_are_well_formed() {
    for scenario in scenarios() {
        assert!(matches!(scenario.nodes, 3 | 5));
        assert!(scenario.ops.windows(2).all(|pair| pair[0].at <= pair[1].at));
        assert!(scenario
            .faults
            .windows(2)
            .all(|pair| pair[0].at <= pair[1].at));
        assert!(scenario.ops.iter().all(|op| op.client < scenario.clients));
        for fault in &scenario.faults {
            assert!(fault.at < fault.until && fault.until + model::SECOND <= scenario.duration);
            if let FaultKind::Cut { from, to } | FaultKind::Slow { from, to, .. } = fault.kind {
                assert!(from != to && from < scenario.nodes && to < scenario.nodes);
            }
        }
    }
}

#[test]
fn written_values_are_unique() {
    for scenario in scenarios() {
        let values: Vec<u32> = scenario
            .ops
            .iter()
            .filter_map(|op| match op.action {
                Action::Put { value } | Action::Append { value } => Some(value),
                Action::Get => None,
            })
            .collect();
        assert_eq!(values.iter().collect::<BTreeSet<_>>().len(), values.len());
    }
}

//! Runs a scenario on a simulated Raft cluster and checks every rule.

mod record;
mod watch;

pub use record::record;

use model::{Scenario, Time, Violation};
use sim::{Observer, Sim};

use watch::Watch;

pub struct Outcome {
    pub violation: Option<Violation>,
    /// Messages, timers and faults handled.
    pub events: u64,
    pub ended: Time,
}

/// Runs until the first violation or the end of the scenario.
pub fn run(scenario: &Scenario) -> Outcome {
    let mut sim = boot(scenario, Watch::new(scenario));
    let mut events = 0;
    while !sim.observer.tripped() && sim.step(scenario.duration) {
        events += 1;
    }
    let ended = sim.now();
    let (violation, _) = sim.observer.finish();
    Outcome {
        violation,
        events,
        ended,
    }
}

fn boot<O: Observer<raft::Machine>>(
    scenario: &Scenario,
    observer: O,
) -> Sim<raft::Machine, impl Fn(model::NodeId) -> raft::Machine + '_, O> {
    Sim::new(
        scenario.seed,
        scenario.nodes,
        scenario.nodes + scenario.clients,
        &scenario.faults,
        |id| raft::build(scenario, id),
        observer,
    )
}

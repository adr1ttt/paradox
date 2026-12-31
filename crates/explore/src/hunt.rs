use model::{Bug, Scenario, Violation};

use crate::generate;

pub struct Hunt {
    /// Runs made, including the one that hit.
    pub runs: u64,
    pub found: Option<(Scenario, Violation)>,
}

/// Tries the seeds from `first_seed` in order and stops at the first scenario
/// that breaks a rule.
pub fn hunt(bug: Option<Bug>, first_seed: u64, runs: u64) -> Hunt {
    for tried in 0..runs {
        let scenario = generate(first_seed + tried, bug);
        if let Some(violation) = cluster::run(&scenario).violation {
            return Hunt {
                runs: tried + 1,
                found: Some((scenario, violation)),
            };
        }
    }
    Hunt { runs, found: None }
}

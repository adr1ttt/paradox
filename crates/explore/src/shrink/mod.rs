//! Cuts a failing scenario down to the few events that matter.
//!
//! The shrinker is a series of passes. Each pass proposes smaller scenarios and
//! the oracle says whether a proposal still fails in the same way. The passes
//! repeat until a whole round changes nothing, which also proves that no single
//! fault or request can be removed from the result.

mod edit;
mod pass;

use model::{Rule, Scenario};
use serde::Serialize;

use pass::{Cursor, Pass};

/// One accepted change.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShrinkStep {
    pub change: String,
    /// Runs made so far.
    pub runs: u64,
    pub scenario: Scenario,
}

type Oracle = Box<dyn FnMut(&Scenario) -> bool>;

/// Works in small steps so that a page can stay responsive while it runs.
pub struct Shrinker {
    best: Scenario,
    oracle: Oracle,
    runs: u64,
    pass: usize,
    cursor: Cursor,
    /// Whether the current round of passes has changed anything.
    improved: bool,
    done: bool,
}

impl Shrinker {
    /// `scenario` must break `rule`.
    pub fn new(scenario: Scenario, rule: Rule) -> Self {
        let breaks_rule = move |candidate: &Scenario| {
            cluster::run(candidate)
                .violation
                .is_some_and(|violation| violation.rule == rule)
        };
        Self::with_oracle(scenario, Box::new(breaks_rule))
    }

    /// `oracle` returns true if a scenario still fails in the same way.
    pub fn with_oracle(scenario: Scenario, oracle: Oracle) -> Self {
        let cursor = Pass::ALL[0].start(&scenario);
        Shrinker {
            best: scenario,
            oracle,
            runs: 0,
            pass: 0,
            cursor,
            improved: false,
            done: false,
        }
    }

    /// Makes at most `runs` runs. Returns early with the first change that
    /// worked, or `None` if there was none within the budget.
    pub fn advance(&mut self, runs: u64) -> Option<ShrinkStep> {
        let limit = self.runs + runs;
        while !self.done && self.runs < limit {
            let pass = Pass::ALL[self.pass];
            let Some(candidate) = pass.propose(&self.best, &mut self.cursor) else {
                self.next_pass();
                continue;
            };
            self.runs += 1;
            if (self.oracle)(&candidate.scenario) {
                self.best = candidate.scenario;
                self.improved = true;
                return Some(ShrinkStep {
                    change: candidate.change,
                    runs: self.runs,
                    scenario: self.best.clone(),
                });
            }
            pass.reject(&mut self.cursor);
        }
        None
    }

    fn next_pass(&mut self) {
        self.pass += 1;
        if self.pass == Pass::ALL.len() {
            self.done = !self.improved;
            self.improved = false;
            self.pass = 0;
        }
        self.cursor = Pass::ALL[self.pass].start(&self.best);
    }

    pub fn done(&self) -> bool {
        self.done
    }

    pub fn best(&self) -> &Scenario {
        &self.best
    }

    pub fn runs(&self) -> u64 {
        self.runs
    }
}

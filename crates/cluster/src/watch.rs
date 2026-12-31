use check::Safety;
use model::{NodeId, OpRecord, Scenario, Time, Violation};
use raft::{Machine, Note};
use sim::Observer;

/// Checks the server rules as the run goes and keeps the clients' history for
/// the linearizability check, which needs all of it.
pub(crate) struct Watch<'a> {
    scenario: &'a Scenario,
    safety: Safety,
    history: Vec<OpRecord>,
    violation: Option<Violation>,
}

impl<'a> Watch<'a> {
    pub fn new(scenario: &'a Scenario) -> Self {
        Watch {
            scenario,
            safety: Safety::new(),
            history: Vec::new(),
            violation: None,
        }
    }

    /// Whether a server rule is already broken.
    pub fn tripped(&self) -> bool {
        self.violation.is_some()
    }

    /// The earliest violation, and what the clients saw.
    pub fn finish(self) -> (Option<Violation>, Vec<OpRecord>) {
        let seen_by_clients = check::linearizable(&self.history);
        let first = self
            .violation
            .into_iter()
            .chain(seen_by_clients)
            .min_by_key(|v| v.at);
        (first, self.history)
    }

    fn invoked(&mut self, at: Time, op: usize) {
        let request = &self.scenario.ops[op];
        self.history.push(OpRecord {
            op,
            client: request.client,
            key: request.key,
            action: request.action,
            invoked: at,
            returned: None,
            value: Vec::new(),
        });
    }

    fn returned(&mut self, at: Time, op: usize, value: Vec<u32>) {
        if let Some(record) = self.history.iter_mut().rev().find(|record| record.op == op) {
            record.returned = Some(at);
            record.value = value;
        }
    }
}

impl Observer<Machine> for Watch<'_> {
    fn note(&mut self, at: Time, node: NodeId, note: Note, machine: &Machine) {
        let found = match (note, machine.server()) {
            (Note::Elected { term }, Some(server)) => self.safety.elected(
                at,
                node,
                term,
                server.last_index(),
                server.snapshot_index(),
                |index| server.term_at(index),
            ),
            (
                Note::Applied {
                    index,
                    term,
                    command,
                },
                Some(server),
            ) => self
                .safety
                .applied(at, node, server.term(), index, term, command),
            (Note::Invoked { op }, _) => {
                self.invoked(at, op);
                None
            }
            (Note::Returned { op, value }, _) => {
                self.returned(at, op, value);
                None
            }
            (Note::Elected { .. } | Note::Applied { .. }, None) => None,
        };
        if self.violation.is_none() {
            self.violation = found;
        }
    }
}

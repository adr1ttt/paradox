use std::collections::BTreeMap;

use model::{Command, NodeId, Rule, Time, Violation};

use crate::names::server;

/// Checks the promises that Raft makes about its servers, one event at a time.
#[derive(Default)]
pub struct Safety {
    leaders: BTreeMap<u64, NodeId>,
    committed: BTreeMap<u64, Committed>,
}

/// An entry that some server has applied, which means it was committed.
struct Committed {
    /// The first server that applied it.
    node: NodeId,
    term: u64,
    command: Command,
    /// The entry was already committed in this term. Always at least the term
    /// that it was really committed in.
    known_in: u64,
}

impl Safety {
    pub fn new() -> Self {
        Self::default()
    }

    /// A server won the election for `term`. `term_at` reads its log.
    pub fn elected(
        &mut self,
        at: Time,
        node: NodeId,
        term: u64,
        last_index: u64,
        snapshot_index: u64,
        term_at: impl Fn(u64) -> Option<u64>,
    ) -> Option<Violation> {
        let first = *self.leaders.entry(term).or_insert(node);
        if first != node {
            return Some(Violation {
                at,
                rule: Rule::ElectionSafety,
                nodes: vec![first, node],
                term: Some(term),
                index: None,
                ops: Vec::new(),
                message: format!(
                    "{} and {} both won term {term}.",
                    server(first),
                    server(node)
                ),
            });
        }
        self.missing_entry(at, node, term, last_index, snapshot_index, term_at)
    }

    /// Looks for a committed entry that the new leader doesn't have.
    ///
    /// Only entries known to be committed before `term` count. A server learns
    /// that an entry is committed from a leader of the same or a later term, so
    /// its own term when it applies the entry can't be below the term of the
    /// commit. If that is below `term`, the commit was too, and Raft promises
    /// that the winner has the entry. Without this condition, a slow election
    /// that ends after a newer leader has committed would look like a mistake.
    fn missing_entry(
        &self,
        at: Time,
        node: NodeId,
        term: u64,
        last_index: u64,
        snapshot_index: u64,
        term_at: impl Fn(u64) -> Option<u64>,
    ) -> Option<Violation> {
        let (&index, entry) = self
            .committed
            .range(snapshot_index + 1..)
            .find(|&(&index, entry)| entry.known_in < term && term_at(index) != Some(entry.term))?;
        let problem = if index > last_index {
            "without"
        } else {
            "with a different entry in place of"
        };
        Some(Violation {
            at,
            rule: Rule::LeaderCompleteness,
            nodes: vec![node, entry.node],
            term: Some(term),
            index: Some(index),
            ops: Vec::new(),
            message: format!(
                "{} won term {term} {problem} entry {index}, which {} had already applied.",
                server(node),
                server(entry.node),
            ),
        })
    }

    /// A server whose own term is `node_term` applied the entry at `index`.
    pub fn applied(
        &mut self,
        at: Time,
        node: NodeId,
        node_term: u64,
        index: u64,
        term: u64,
        command: Command,
    ) -> Option<Violation> {
        let first = self.committed.entry(index).or_insert(Committed {
            node,
            term,
            command,
            known_in: node_term,
        });
        if (first.term, first.command) == (term, command) {
            first.known_in = first.known_in.min(node_term);
            return None;
        }
        let message = if first.node == node {
            format!(
                "{} applied two different entries at position {index}.",
                server(node)
            )
        } else {
            format!(
                "{} and {} applied different entries at position {index}.",
                server(first.node),
                server(node)
            )
        };
        Some(Violation {
            at,
            rule: Rule::StateMachineSafety,
            nodes: if first.node == node {
                vec![node]
            } else {
                vec![first.node, node]
            },
            term: Some(term),
            index: Some(index),
            ops: Vec::new(),
            message,
        })
    }
}

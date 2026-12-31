use serde::{Deserialize, Serialize};

use crate::{Bug, NodeId, Time};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    /// Kept below 2^53 so that it survives a trip through JavaScript.
    pub seed: u64,
    pub nodes: u8,
    pub clients: u8,
    pub duration: Time,
    pub bug: Option<Bug>,
    /// Sorted by `at`.
    pub ops: Vec<Op>,
    /// Sorted by `at`.
    pub faults: Vec<Fault>,
}

/// One request that a client is told to make. If the client is still busy with
/// an earlier request, it starts this one as soon as it is free.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Op {
    pub at: Time,
    /// 0-based client number, not a node id.
    pub client: u8,
    pub key: u8,
    pub action: Action,
}

/// The store maps a key to a list of numbers. `Put` replaces the list with one
/// number and `Append` adds to it, which makes a request that ran twice visible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Action {
    Get,
    Put { value: u32 },
    Append { value: u32 },
}

/// What a log entry asks the state machine to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Appended by a new leader so that it can commit in its own term.
    Noop,
    Op {
        client: u8,
        /// Grows with every request of one client. Retries reuse it.
        seq: u32,
        key: u8,
        action: Action,
    },
}

/// Something that goes wrong from `at` (inclusive) to `until` (exclusive).
///
/// A fault carries its own end, so removing it while shrinking never leaves a
/// server down or a link cut by accident.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fault {
    pub at: Time,
    pub until: Time,
    pub kind: FaultKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum FaultKind {
    /// The server loses its memory and any disk writes it had not synced.
    /// It restarts at `until`.
    Crash { node: NodeId },
    /// The process freezes, as in a long GC pause, and then carries on
    /// without knowing that it was away. Its clock keeps running.
    Pause { node: NodeId },
    /// Servers in `side` can't exchange messages with the other servers.
    /// Clients still reach everyone.
    Partition { side: Vec<NodeId> },
    /// One direction of one link is cut.
    Cut { from: NodeId, to: NodeId },
    /// Messages in one direction take up to `extra` longer, so they overtake
    /// each other.
    Slow {
        from: NodeId,
        to: NodeId,
        extra: Time,
    },
    /// Every link loses and duplicates messages, in percent.
    Flaky { drop: u8, duplicate: u8 },
    /// The server's clock runs at `permille` / 1000 of real speed.
    Clock { node: NodeId, permille: u32 },
}

impl Fault {
    pub fn active(&self, at: Time) -> bool {
        self.at <= at && at < self.until
    }
}

use serde::{Deserialize, Serialize};

use crate::{Action, NodeId, Scenario, Time};

/// Everything that happened in a run, in a form that the page can draw at any
/// moment without running the simulator again.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub scenario: Scenario,
    /// Sorted by `at`. Holds one frame per server at time 0, then a new frame
    /// each time something visible about a server changes.
    pub frames: Vec<NodeFrame>,
    /// Sorted by `sent`.
    pub flights: Vec<Flight>,
    /// Sorted by `invoked`.
    pub history: Vec<OpRecord>,
    /// The first broken rule. The run continues after it.
    pub violation: Option<Violation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Up,
    Down,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Follower,
    Candidate,
    Leader,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeFrame {
    pub at: Time,
    pub node: NodeId,
    pub status: Status,
    pub role: Role,
    pub term: u64,
    pub voted_for: Option<NodeId>,
    /// Log positions start at 1. 0 means nothing yet.
    pub commit: u64,
    pub applied: u64,
    /// Last log position covered by the snapshot.
    pub snapshot: u64,
    /// Entries after the snapshot.
    pub log: Vec<LogCell>,
    pub store: Vec<StoreCell>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogCell {
    pub index: u64,
    pub term: u64,
    /// `None` for the empty entry of a new leader.
    pub key: Option<u8>,
    pub action: Option<Action>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreCell {
    pub key: u8,
    pub value: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MsgKind {
    VoteRequest,
    VoteReply,
    /// AppendEntries with entries.
    Append,
    /// AppendEntries without entries.
    Heartbeat,
    AppendReply,
    Snapshot,
    SnapshotReply,
    ClientRequest,
    ClientReply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fate {
    Delivered,
    /// Lost by a flaky network.
    Lost,
    /// Stopped by a partition or a cut link.
    Blocked,
    /// The receiver was down.
    Dead,
    /// Still on its way when the run ended.
    InFlight,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Flight {
    pub from: NodeId,
    pub to: NodeId,
    pub sent: Time,
    /// When it arrived, or would have.
    pub arrives: Time,
    pub fate: Fate,
    pub kind: MsgKind,
    /// 0 for client messages.
    pub term: u64,
    /// For replies: whether the answer was yes. `true` for everything else.
    pub ok: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpRecord {
    /// Position in `Scenario::ops`.
    pub op: usize,
    pub client: u8,
    pub key: u8,
    pub action: Action,
    pub invoked: Time,
    /// `None` if the client never got an answer. The request may still have
    /// taken effect at any point after `invoked`.
    pub returned: Option<Time>,
    /// The list that a `Get` saw. Empty for writes.
    pub value: Vec<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rule {
    /// At most one leader per term.
    ElectionSafety,
    /// A new leader has every entry committed in earlier terms.
    LeaderCompleteness,
    /// No two servers apply different entries at the same position.
    StateMachineSafety,
    /// Clients see one up-to-date copy of the data.
    Linearizability,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Violation {
    pub at: Time,
    pub rule: Rule,
    /// Servers involved. Empty for `Linearizability`.
    pub nodes: Vec<NodeId>,
    pub term: Option<u64>,
    pub index: Option<u64>,
    /// Positions in `Scenario::ops`. Only for `Linearizability`.
    pub ops: Vec<usize>,
    /// One plain sentence for people.
    pub message: String,
}

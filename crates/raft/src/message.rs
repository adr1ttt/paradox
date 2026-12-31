use std::rc::Rc;

use model::{Action, MsgKind, NodeId};

use crate::log::Entry;
use crate::state::State;

#[derive(Clone, Debug)]
pub enum Msg {
    VoteRequest {
        term: u64,
        last_index: u64,
        last_term: u64,
    },
    VoteReply {
        term: u64,
        granted: bool,
    },
    Append {
        term: u64,
        /// The entry right before `entries`. The follower must already have it.
        prev_index: u64,
        prev_term: u64,
        entries: Vec<Entry>,
        commit: u64,
        /// The leader's latest heartbeat round, sent back in the reply.
        round: u64,
    },
    AppendReply {
        term: u64,
        round: u64,
        result: AppendResult,
    },
    Snapshot {
        term: u64,
        last_index: u64,
        last_term: u64,
        state: Rc<State>,
        round: u64,
    },
    SnapshotReply {
        term: u64,
        round: u64,
        last_index: u64,
        installed: bool,
    },
    ClientRequest {
        seq: u32,
        key: u8,
        action: Action,
    },
    ClientReply {
        seq: u32,
        result: ClientResult,
    },
}

#[derive(Clone, Copy, Debug)]
pub enum AppendResult {
    /// The follower's log equals the leader's up to `verified`.
    Matched { verified: u64 },
    /// The logs differ. The leader should continue from `retry_from`.
    Mismatch { retry_from: u64 },
    /// The sender is not the leader of the current term.
    Stale,
}

#[derive(Clone, Debug)]
pub enum ClientResult {
    /// Holds the list for a `Get` and nothing for a write.
    Done(Vec<u32>),
    NotLeader {
        hint: Option<NodeId>,
    },
}

impl Msg {
    pub fn kind(&self) -> MsgKind {
        match self {
            Msg::VoteRequest { .. } => MsgKind::VoteRequest,
            Msg::VoteReply { .. } => MsgKind::VoteReply,
            Msg::Append { entries, .. } if entries.is_empty() => MsgKind::Heartbeat,
            Msg::Append { .. } => MsgKind::Append,
            Msg::AppendReply { .. } => MsgKind::AppendReply,
            Msg::Snapshot { .. } => MsgKind::Snapshot,
            Msg::SnapshotReply { .. } => MsgKind::SnapshotReply,
            Msg::ClientRequest { .. } => MsgKind::ClientRequest,
            Msg::ClientReply { .. } => MsgKind::ClientReply,
        }
    }

    /// 0 for client messages, which carry no term.
    pub fn term(&self) -> u64 {
        match self {
            Msg::VoteRequest { term, .. }
            | Msg::VoteReply { term, .. }
            | Msg::Append { term, .. }
            | Msg::AppendReply { term, .. }
            | Msg::Snapshot { term, .. }
            | Msg::SnapshotReply { term, .. } => *term,
            Msg::ClientRequest { .. } | Msg::ClientReply { .. } => 0,
        }
    }

    /// Whether a reply says yes. `true` for everything that isn't a reply.
    pub fn ok(&self) -> bool {
        match self {
            Msg::VoteReply { granted, .. } => *granted,
            Msg::AppendReply { result, .. } => matches!(result, AppendResult::Matched { .. }),
            Msg::SnapshotReply { installed, .. } => *installed,
            Msg::ClientReply { result, .. } => matches!(result, ClientResult::Done(_)),
            _ => true,
        }
    }
}

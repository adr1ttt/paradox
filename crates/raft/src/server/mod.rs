mod durable;
mod election;
mod follower;
mod leader;
mod lease;
mod requests;

use std::collections::BTreeMap;
use std::rc::Rc;

use model::{Action, Bug, Command, NodeId, Role, Time, MS};
use sim::Ctx;

use crate::log::{Entry, Log};
use crate::message::{AppendResult, ClientResult, Msg};
use crate::state::State;
use crate::storage::{recover, Record};
use crate::{Machine, Note};

const ELECTION: usize = 0;
/// Also paces a candidate that repeats its vote requests.
const HEARTBEAT: usize = 1;
/// Only used by the bugs that put off a sync.
const FLUSH: usize = 2;

const HEARTBEAT_EVERY: Time = 50 * MS;
const MIN_ELECTION_TIMEOUT: Time = 150 * MS;
const MAX_ELECTION_TIMEOUT: Time = 300 * MS;
const FLUSH_DELAY: Time = 150 * MS;

/// One entry per message. Real systems send more, but the steps in between are
/// where the interesting failures are.
const MAX_BATCH: usize = 1;
const SNAPSHOT_EVERY: u64 = 8;

pub struct Server {
    id: NodeId,
    nodes: u8,
    bug: Option<Bug>,

    // Mirrors what is on disk.
    term: u64,
    voted_for: Option<NodeId>,
    log: Log,

    // Lost in a crash and rebuilt.
    role: Role,
    leader: Option<NodeId>,
    commit: u64,
    applied: u64,
    state: State,
    /// Bit `n` is set once server `n` voted for this candidate.
    votes: u32,
    leadership: Leadership,
    /// When this server last heard from a leader. Only used with leases.
    heard_from_leader: Time,
    flush_pending: bool,
}

/// What a leader keeps track of. Starts over with every term.
#[derive(Default)]
struct Leadership {
    peers: Vec<Peer>,
    /// The leader's own clock at the start of each heartbeat round. The first
    /// one is round 1.
    rounds: Vec<Time>,
    /// The empty entry that opened the term. The leader can't be sure what is
    /// committed before this one is.
    first_index: u64,
    reads: Vec<Read>,
}

#[derive(Clone, Copy)]
struct Peer {
    /// Next entry to send. A guess that the peer corrects.
    next: u64,
    /// The peer's log is known to equal ours up to here.
    matched: u64,
    /// Latest heartbeat round that the peer answered.
    round: u64,
}

/// A read that waits for proof that this server was still the leader after the
/// read arrived.
struct Read {
    client: NodeId,
    seq: u32,
    key: u8,
    /// The store must have reached this position.
    index: u64,
    /// A majority must have answered this round.
    round: u64,
}

impl Leadership {
    fn round(&self) -> u64 {
        self.rounds.len() as u64
    }
}

impl Server {
    pub(crate) fn new(id: NodeId, nodes: u8, bug: Option<Bug>) -> Self {
        Server {
            id,
            nodes,
            bug,
            term: 0,
            voted_for: None,
            log: Log::default(),
            role: Role::Follower,
            leader: None,
            commit: 0,
            applied: 0,
            state: State::default(),
            votes: 0,
            leadership: Leadership::default(),
            heard_from_leader: 0,
            flush_pending: false,
        }
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn term(&self) -> u64 {
        self.term
    }

    pub fn voted_for(&self) -> Option<NodeId> {
        self.voted_for
    }

    pub fn commit(&self) -> u64 {
        self.commit
    }

    pub fn applied(&self) -> u64 {
        self.applied
    }

    /// Last position covered by the snapshot.
    pub fn snapshot_index(&self) -> u64 {
        self.log.snapshot_index()
    }

    pub fn last_index(&self) -> u64 {
        self.log.last_index()
    }

    /// `None` if the entry was compacted away or doesn't exist. The last entry
    /// in the snapshot still has a known term.
    pub fn term_at(&self, index: u64) -> Option<u64> {
        self.log.term_at(index)
    }

    /// The entries after the snapshot.
    pub fn entries(&self) -> &[Entry] {
        self.log.entries()
    }

    pub fn store(&self) -> &BTreeMap<u8, Vec<u32>> {
        &self.state.store
    }

    pub(crate) fn start(&mut self, ctx: &mut Ctx<'_, Machine>) {
        let found = recover(ctx.disk.records());
        self.term = found.term;
        self.voted_for = found.voted_for;
        self.log = found.log;
        self.state = Rc::unwrap_or_clone(found.state);
        self.commit = self.log.snapshot_index();
        self.applied = self.commit;
        // It may have acknowledged a lease right before the crash.
        self.heard_from_leader = ctx.clock();
        self.restart_election_timer(ctx);
    }

    pub(crate) fn timer(&mut self, timer: usize, ctx: &mut Ctx<'_, Machine>) {
        match timer {
            ELECTION => self.campaign(ctx),
            HEARTBEAT if self.role == Role::Candidate => self.request_votes(ctx),
            HEARTBEAT => self.start_round(ctx),
            _ => {
                self.flush_pending = false;
                ctx.disk.sync();
            }
        }
    }

    pub(crate) fn message(&mut self, from: NodeId, msg: Msg, ctx: &mut Ctx<'_, Machine>) {
        if self.lease_forbids(&msg, ctx) {
            return;
        }
        if msg.term() > self.term {
            self.enter_term(msg.term(), ctx);
        }
        match msg {
            Msg::VoteRequest {
                term,
                last_index,
                last_term,
            } => {
                let granted = term == self.term && self.vote(from, last_index, last_term, ctx);
                ctx.send(
                    from,
                    Msg::VoteReply {
                        term: self.term,
                        granted,
                    },
                );
            }
            Msg::Append {
                term,
                prev_index,
                prev_term,
                entries,
                commit,
                round,
            } => {
                let result = if term == self.term {
                    self.follow(from, ctx);
                    self.accept_entries(prev_index, prev_term, &entries, commit, ctx)
                } else {
                    AppendResult::Stale
                };
                ctx.send(
                    from,
                    Msg::AppendReply {
                        term: self.term,
                        round,
                        result,
                    },
                );
            }
            Msg::Snapshot {
                term,
                last_index,
                last_term,
                state,
                round,
            } => {
                let installed = term == self.term;
                if installed {
                    self.follow(from, ctx);
                    self.install_snapshot(last_index, last_term, state, ctx);
                }
                ctx.send(
                    from,
                    Msg::SnapshotReply {
                        term: self.term,
                        round,
                        last_index,
                        installed,
                    },
                );
            }
            Msg::VoteReply { term, granted } => {
                if term == self.term && self.role == Role::Candidate && granted {
                    self.votes |= 1 << from;
                    self.count_votes(ctx);
                }
            }
            Msg::AppendReply {
                term,
                round,
                result,
            } => {
                if term == self.term && self.role == Role::Leader {
                    self.peer_replied(from, round, result, ctx);
                }
            }
            Msg::SnapshotReply {
                term,
                round,
                last_index,
                installed,
            } => {
                if term == self.term && self.role == Role::Leader && installed {
                    self.peer_replied(
                        from,
                        round,
                        AppendResult::Matched {
                            verified: last_index,
                        },
                        ctx,
                    );
                }
            }
            Msg::ClientRequest { seq, key, action } => {
                self.client_request(from, seq, key, action, ctx)
            }
            Msg::ClientReply { .. } => {}
        }
    }

    fn has(&self, bug: Bug) -> bool {
        self.bug == Some(bug)
    }

    fn majority(&self) -> usize {
        usize::from(self.nodes) / 2 + 1
    }

    fn peers(&self) -> impl Iterator<Item = NodeId> {
        let me = self.id;
        (0..self.nodes).filter(move |&id| id != me)
    }
}

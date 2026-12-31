use model::{NodeId, Op, Scenario, Time, MS};
use sim::Ctx;

use crate::message::{ClientResult, Msg};
use crate::{Machine, Note};

const START: usize = 0;
const RETRY: usize = 1;
const GIVE_UP: usize = 2;

const REPLY_TIMEOUT: Time = 150 * MS;
/// How long to wait when a server doesn't know who the leader is.
const NO_LEADER_DELAY: Time = 50 * MS;
const PATIENCE: Time = 2_500 * MS;

/// Sends its share of the scenario's requests, one at a time.
pub struct Client {
    servers: u8,
    /// This client's requests with their positions in the scenario.
    ops: Vec<(usize, Op)>,
    next: usize,
    waiting: bool,
    target: NodeId,
}

impl Client {
    pub(crate) fn new(scenario: &Scenario, number: u8) -> Self {
        let ops = scenario
            .ops
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, op)| op.client == number)
            .collect();
        Client {
            servers: scenario.nodes,
            ops,
            next: 0,
            waiting: false,
            target: number % scenario.nodes,
        }
    }

    pub(crate) fn start(&mut self, ctx: &mut Ctx<'_, Machine>) {
        self.schedule_next(ctx);
    }

    pub(crate) fn timer(&mut self, timer: usize, ctx: &mut Ctx<'_, Machine>) {
        match timer {
            START => self.invoke(ctx),
            RETRY => {
                self.try_next_server();
                self.send(ctx);
            }
            _ => {
                self.try_next_server();
                self.finish(ctx);
            }
        }
    }

    pub(crate) fn message(&mut self, from: NodeId, msg: Msg, ctx: &mut Ctx<'_, Machine>) {
        let Msg::ClientReply { seq, result } = msg else {
            return;
        };
        if !self.waiting || seq != self.seq() {
            return;
        }
        match result {
            ClientResult::Done(value) => {
                self.target = from;
                ctx.note(Note::Returned {
                    op: self.ops[self.next].0,
                    value,
                });
                self.finish(ctx);
            }
            // Only the server asked last may redirect. Otherwise duplicated
            // replies would multiply the requests.
            ClientResult::NotLeader { hint } if from == self.target => match hint {
                Some(leader) if leader != from => {
                    self.target = leader;
                    self.send(ctx);
                }
                _ => ctx.set_timer(RETRY, NO_LEADER_DELAY),
            },
            ClientResult::NotLeader { .. } => {}
        }
    }

    fn schedule_next(&mut self, ctx: &mut Ctx<'_, Machine>) {
        if let Some((_, op)) = self.ops.get(self.next) {
            ctx.set_timer(START, op.at.saturating_sub(ctx.clock()));
        }
    }

    fn invoke(&mut self, ctx: &mut Ctx<'_, Machine>) {
        self.waiting = true;
        ctx.note(Note::Invoked {
            op: self.ops[self.next].0,
        });
        ctx.set_timer(GIVE_UP, PATIENCE);
        self.send(ctx);
    }

    fn finish(&mut self, ctx: &mut Ctx<'_, Machine>) {
        self.waiting = false;
        self.next += 1;
        ctx.cancel_timer(RETRY);
        ctx.cancel_timer(GIVE_UP);
        self.schedule_next(ctx);
    }

    /// Sends the current request to the believed leader. If no answer comes in
    /// time, the next attempt goes to another server with the same number.
    fn send(&mut self, ctx: &mut Ctx<'_, Machine>) {
        let op = &self.ops[self.next].1;
        ctx.send(
            self.target,
            Msg::ClientRequest {
                seq: self.seq(),
                key: op.key,
                action: op.action,
            },
        );
        ctx.set_timer(RETRY, REPLY_TIMEOUT);
    }

    fn try_next_server(&mut self) {
        self.target = (self.target + 1) % self.servers;
    }

    /// The position in the scenario grows with every request of this client,
    /// so it doubles as the sequence number.
    fn seq(&self) -> u32 {
        self.ops[self.next].0 as u32
    }
}

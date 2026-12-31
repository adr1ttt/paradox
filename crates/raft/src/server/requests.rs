//! Client requests.

use super::*;

impl Server {
    pub(super) fn client_request(
        &mut self,
        client: NodeId,
        seq: u32,
        key: u8,
        action: Action,
        ctx: &mut Ctx<'_, Machine>,
    ) {
        if self.role != Role::Leader {
            self.redirect(client, seq, ctx);
        } else if action == Action::Get {
            self.read(client, seq, key, ctx);
        } else {
            self.write(client, seq, key, action, ctx);
        }
    }

    pub(super) fn redirect(&self, client: NodeId, seq: u32, ctx: &mut Ctx<'_, Machine>) {
        ctx.send(
            client,
            Msg::ClientReply {
                seq,
                result: ClientResult::NotLeader { hint: self.leader },
            },
        );
    }

    pub(super) fn write(
        &mut self,
        client: NodeId,
        seq: u32,
        key: u8,
        action: Action,
        ctx: &mut Ctx<'_, Machine>,
    ) {
        let number = client - self.nodes;
        if self.state.already_ran(number, seq) && !self.has(Bug::DoubleApply) {
            ctx.send(
                client,
                Msg::ClientReply {
                    seq,
                    result: ClientResult::Done(Vec::new()),
                },
            );
            return;
        }
        let command = Command::Op {
            client: number,
            seq,
            key,
            action,
        };
        self.append(
            Entry {
                term: self.term,
                command,
            },
            ctx,
        );
        ctx.disk.sync();
        self.replicate(ctx);
        self.advance_commit(ctx);
    }

    pub(super) fn read(&mut self, client: NodeId, seq: u32, key: u8, ctx: &mut Ctx<'_, Machine>) {
        if self.has(Bug::LocalRead) {
            self.answer(client, seq, key, ctx);
            return;
        }
        let round = if self.has(Bug::TrustedLease) && self.holds_lease(ctx) {
            0
        } else {
            self.start_round(ctx);
            self.leadership.round()
        };
        let index = self.commit.max(self.leadership.first_index);
        self.leadership.reads.push(Read {
            client,
            seq,
            key,
            index,
            round,
        });
        self.answer_reads(ctx);
    }

    pub(super) fn answer_reads(&mut self, ctx: &mut Ctx<'_, Machine>) {
        if self.leadership.reads.is_empty() {
            return;
        }
        let confirmed = self.confirmed_round();
        let applied = self.applied;
        let (ready, waiting) = std::mem::take(&mut self.leadership.reads)
            .into_iter()
            .partition(|read| read.round <= confirmed && read.index <= applied);
        self.leadership.reads = waiting;
        let ready: Vec<Read> = ready;
        for read in ready {
            self.answer(read.client, read.seq, read.key, ctx);
        }
    }

    pub(super) fn answer(&self, client: NodeId, seq: u32, key: u8, ctx: &mut Ctx<'_, Machine>) {
        ctx.send(
            client,
            Msg::ClientReply {
                seq,
                result: ClientResult::Done(self.state.read(key)),
            },
        );
    }

    /// The latest heartbeat round that a majority answered.
    pub(super) fn confirmed_round(&self) -> u64 {
        self.reached_by(self.majority(), self.leadership.round(), |peer| peer.round)
    }
}

//! Elections.

use super::*;

impl Server {
    pub(super) fn restart_election_timer(&self, ctx: &mut Ctx<'_, Machine>) {
        let after = ctx.random(MIN_ELECTION_TIMEOUT, MAX_ELECTION_TIMEOUT);
        ctx.set_timer(ELECTION, after);
    }

    pub(super) fn enter_term(&mut self, term: u64, ctx: &mut Ctx<'_, Machine>) {
        self.term = term;
        self.voted_for = None;
        self.leader = None;
        self.save_hard_state(ctx);
        ctx.disk.sync();
        self.become_follower(ctx);
    }

    pub(super) fn become_follower(&mut self, ctx: &mut Ctx<'_, Machine>) {
        if self.role == Role::Leader {
            for read in std::mem::take(&mut self.leadership).reads {
                self.redirect(read.client, read.seq, ctx);
            }
            self.restart_election_timer(ctx);
        }
        ctx.cancel_timer(HEARTBEAT);
        self.role = Role::Follower;
    }

    /// Accepts `leader` as the leader of the current term.
    pub(super) fn follow(&mut self, leader: NodeId, ctx: &mut Ctx<'_, Machine>) {
        self.become_follower(ctx);
        self.leader = Some(leader);
        self.heard_from_leader = ctx.clock();
        self.restart_election_timer(ctx);
    }

    pub(super) fn campaign(&mut self, ctx: &mut Ctx<'_, Machine>) {
        self.role = Role::Candidate;
        self.term += 1;
        self.voted_for = Some(self.id);
        self.leader = None;
        self.votes = 1 << self.id;
        self.save_hard_state(ctx);
        ctx.disk.sync();
        self.restart_election_timer(ctx);
        self.request_votes(ctx);
        self.count_votes(ctx);
    }

    /// Asks everyone who hasn't agreed yet, again and again, because requests
    /// and replies can get lost.
    pub(super) fn request_votes(&mut self, ctx: &mut Ctx<'_, Machine>) {
        let request = Msg::VoteRequest {
            term: self.term,
            last_index: self.log.last_index(),
            last_term: self.log.last_term(),
        };
        for peer in self.peers().filter(|&peer| self.votes & (1 << peer) == 0) {
            ctx.send(peer, request.clone());
        }
        ctx.set_timer(HEARTBEAT, HEARTBEAT_EVERY);
    }

    pub(super) fn vote(
        &mut self,
        candidate: NodeId,
        last_index: u64,
        last_term: u64,
        ctx: &mut Ctx<'_, Machine>,
    ) -> bool {
        let free = self.voted_for.is_none_or(|voted| voted == candidate);
        let up_to_date = (last_term, last_index) >= (self.log.last_term(), self.log.last_index());
        if !free || !(up_to_date || self.has(Bug::StaleLogVote)) {
            return false;
        }
        if self.voted_for.is_none() {
            self.voted_for = Some(candidate);
            self.save_hard_state(ctx);
            if self.has(Bug::UnsyncedVote) {
                self.sync_later(ctx);
            } else {
                ctx.disk.sync();
            }
        }
        self.restart_election_timer(ctx);
        true
    }

    pub(super) fn count_votes(&mut self, ctx: &mut Ctx<'_, Machine>) {
        if self.votes.count_ones() as usize >= self.majority() {
            self.lead(ctx);
        }
    }

    pub(super) fn lead(&mut self, ctx: &mut Ctx<'_, Machine>) {
        self.role = Role::Leader;
        self.leader = Some(self.id);
        ctx.cancel_timer(ELECTION);
        ctx.note(Note::Elected { term: self.term });

        let next = self.log.last_index() + 1;
        self.leadership = Leadership {
            peers: vec![
                Peer {
                    next,
                    matched: 0,
                    round: 0
                };
                usize::from(self.nodes)
            ],
            first_index: next,
            ..Leadership::default()
        };
        // Entries from earlier terms can't be committed by counting copies.
        // An entry of this term commits them along with itself.
        self.append(
            Entry {
                term: self.term,
                command: Command::Noop,
            },
            ctx,
        );
        ctx.disk.sync();
        self.start_round(ctx);
        self.advance_commit(ctx);
    }
}

//! The leader's side of replication.

use super::durable::saved_snapshot;
use super::*;

impl Server {
    /// Tells every peer that this server still leads, and sends whatever they
    /// are missing.
    pub(super) fn start_round(&mut self, ctx: &mut Ctx<'_, Machine>) {
        self.leadership.rounds.push(ctx.clock());
        ctx.set_timer(HEARTBEAT, HEARTBEAT_EVERY);
        self.replicate(ctx);
    }

    pub(super) fn replicate(&mut self, ctx: &mut Ctx<'_, Machine>) {
        for peer in self.peers() {
            self.send_entries(peer, ctx);
        }
    }

    pub(super) fn send_entries(&mut self, to: NodeId, ctx: &mut Ctx<'_, Machine>) {
        let round = self.leadership.round();
        let peer = &mut self.leadership.peers[usize::from(to)];
        let Some(prev_term) = self.log.term_at(peer.next - 1) else {
            let last_index = self.log.snapshot_index();
            peer.next = last_index + 1;
            let msg = Msg::Snapshot {
                term: self.term,
                last_index,
                last_term: self.log.snapshot_term(),
                state: saved_snapshot(ctx),
                round,
            };
            ctx.send(to, msg);
            return;
        };
        let prev_index = peer.next - 1;
        let entries = self.log.slice(peer.next, MAX_BATCH).to_vec();
        // Assume it arrives. If not, the next message won't fit and the peer
        // says where to continue.
        peer.next += entries.len() as u64;
        ctx.send(
            to,
            Msg::Append {
                term: self.term,
                prev_index,
                prev_term,
                entries,
                commit: self.commit,
                round,
            },
        );
    }

    pub(super) fn peer_replied(
        &mut self,
        from: NodeId,
        round: u64,
        result: AppendResult,
        ctx: &mut Ctx<'_, Machine>,
    ) {
        let last_index = self.log.last_index();
        let peer = &mut self.leadership.peers[usize::from(from)];
        let behind = match result {
            AppendResult::Matched { verified } => {
                peer.matched = peer.matched.max(verified);
                peer.next = peer.next.max(verified + 1);
                peer.next <= last_index
            }
            AppendResult::Mismatch { retry_from } => {
                peer.next = retry_from.clamp(1, last_index + 1);
                true
            }
            // It answers a leader of an earlier term, so its round number says
            // nothing about ours.
            AppendResult::Stale => return,
        };
        peer.round = peer.round.max(round);
        self.advance_commit(ctx);
        self.answer_reads(ctx);
        if behind {
            self.send_entries(from, ctx);
        }
    }

    pub(super) fn advance_commit(&mut self, ctx: &mut Ctx<'_, Machine>) {
        let copies = if self.has(Bug::ShortQuorum) {
            usize::from(self.nodes) / 2
        } else {
            self.majority()
        };
        let index = self.reached_by(copies.max(1), self.log.last_index(), |peer| peer.matched);
        // An older entry can still be replaced, even with a copy on most
        // servers (Figure 8 of the Raft paper).
        if self.log.term_at(index) == Some(self.term) || self.has(Bug::CommitOldTerm) {
            self.commit_to(index, ctx);
        }
    }

    /// The highest value that at least `count` servers have reached, where
    /// `own` is this server's.
    pub(super) fn reached_by(&self, count: usize, own: u64, value: impl Fn(&Peer) -> u64) -> u64 {
        let me = usize::from(self.id);
        let values = || {
            let peers = self.leadership.peers.iter().enumerate();
            peers.map(|(id, peer)| if id == me { own } else { value(peer) })
        };
        values()
            .filter(|&v| values().filter(|&other| other >= v).count() >= count)
            .max()
            .unwrap_or(0)
    }
}

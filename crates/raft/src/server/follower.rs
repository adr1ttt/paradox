//! The follower's side of replication.

use super::*;

impl Server {
    pub(super) fn accept_entries(
        &mut self,
        prev_index: u64,
        prev_term: u64,
        entries: &[Entry],
        leader_commit: u64,
        ctx: &mut Ctx<'_, Machine>,
    ) -> AppendResult {
        if self.has(Bug::BlindCommit) {
            self.commit_to(leader_commit.min(self.log.last_index()), ctx);
        }
        // Everything in the snapshot was committed, so it can't disagree.
        if prev_index > self.log.snapshot_index() && self.log.term_at(prev_index) != Some(prev_term)
        {
            return AppendResult::Mismatch {
                retry_from: self.conflict_start(prev_index),
            };
        }

        self.merge(prev_index, entries, ctx);
        if self.has(Bug::AckBeforeSync) {
            self.sync_later(ctx);
        } else {
            ctx.disk.sync();
        }

        // Entries after the verified ones may be leftovers of an old leader.
        let verified = prev_index + entries.len() as u64;
        self.commit_to(leader_commit.min(verified), ctx);
        AppendResult::Matched { verified }
    }

    /// Skips a whole term at once, so that the leader doesn't have to step back
    /// entry by entry.
    pub(super) fn conflict_start(&self, prev_index: u64) -> u64 {
        if prev_index > self.log.last_index() {
            self.log.last_index() + 1
        } else {
            self.log.start_of_term(prev_index)
        }
    }

    pub(super) fn merge(&mut self, prev_index: u64, entries: &[Entry], ctx: &mut Ctx<'_, Machine>) {
        if self.has(Bug::EagerTruncate) && prev_index < self.log.last_index() {
            self.truncate(prev_index, ctx);
        }
        for (index, &entry) in (prev_index + 1..).zip(entries) {
            if index <= self.log.snapshot_index() {
                continue;
            }
            match self.log.term_at(index) {
                Some(term) if term == entry.term => continue,
                Some(_) if self.has(Bug::KeepConflict) => continue,
                Some(_) => self.truncate(index - 1, ctx),
                None => {}
            }
            self.append(entry, ctx);
        }
    }

    pub(super) fn install_snapshot(
        &mut self,
        last_index: u64,
        last_term: u64,
        state: Rc<State>,
        ctx: &mut Ctx<'_, Machine>,
    ) {
        let covered = last_index <= self.log.snapshot_index()
            || (last_index <= self.applied && self.log.term_at(last_index) == Some(last_term));
        if covered {
            return;
        }
        self.log.compact(last_index, last_term);
        self.state = State::clone(&state);
        self.commit = last_index;
        self.applied = last_index;
        self.rewrite_disk(state, ctx);
    }
}

//! The state machine and the disk.

use super::*;

impl Server {
    pub(super) fn commit_to(&mut self, index: u64, ctx: &mut Ctx<'_, Machine>) {
        self.commit = self.commit.max(index);
        while self.applied < self.commit {
            // Some bugs commit entries that are no longer there.
            let Some(&entry) = self.log.get(self.applied + 1) else {
                break;
            };
            self.applied += 1;
            self.apply(entry, ctx);
        }
        if self.applied >= self.log.snapshot_index() + SNAPSHOT_EVERY {
            self.take_snapshot(ctx);
        }
    }

    pub(super) fn apply(&mut self, entry: Entry, ctx: &mut Ctx<'_, Machine>) {
        ctx.note(Note::Applied {
            index: self.applied,
            term: entry.term,
            command: entry.command,
        });
        let Command::Op { client, seq, .. } = entry.command else {
            return;
        };
        // A retry can put the same request in the log twice.
        if !self.state.already_ran(client, seq) || self.has(Bug::DoubleApply) {
            self.state.apply(entry.command);
        }
        if self.role == Role::Leader {
            let reply = Msg::ClientReply {
                seq,
                result: ClientResult::Done(Vec::new()),
            };
            ctx.send(self.nodes + client, reply);
        }
    }

    pub(super) fn take_snapshot(&mut self, ctx: &mut Ctx<'_, Machine>) {
        let Some(term) = self.log.term_at(self.applied) else {
            return;
        };
        self.log.compact(self.applied, term);
        let mut state = self.state.clone();
        if self.has(Bug::ForgetfulSnapshot) {
            state.sessions.clear();
        }
        self.rewrite_disk(Rc::new(state), ctx);
    }

    pub(super) fn append(&mut self, entry: Entry, ctx: &mut Ctx<'_, Machine>) {
        self.log.push(entry);
        ctx.disk.append(Record::Append(entry));
    }

    pub(super) fn truncate(&mut self, last: u64, ctx: &mut Ctx<'_, Machine>) {
        self.log.truncate(last);
        ctx.disk.append(Record::Truncate { last });
    }

    pub(super) fn hard_state(&self) -> Record {
        Record::HardState {
            term: self.term,
            voted_for: self.voted_for,
        }
    }

    pub(super) fn save_hard_state(&self, ctx: &mut Ctx<'_, Machine>) {
        ctx.disk.append(self.hard_state());
    }

    /// Replaces the history on disk with a snapshot and what comes after it.
    pub(super) fn rewrite_disk(&self, state: Rc<State>, ctx: &mut Ctx<'_, Machine>) {
        let snapshot = Record::Snapshot {
            last_index: self.log.snapshot_index(),
            last_term: self.log.snapshot_term(),
            state,
        };
        let mut records = vec![snapshot, self.hard_state()];
        records.extend(self.log.entries().iter().copied().map(Record::Append));
        ctx.disk.replace(records);
    }

    /// Leaves new records in the write cache for a while, where a crash can
    /// lose them.
    pub(super) fn sync_later(&mut self, ctx: &mut Ctx<'_, Machine>) {
        if ctx.disk.unsynced() > 0 && !self.flush_pending {
            self.flush_pending = true;
            ctx.set_timer(FLUSH, FLUSH_DELAY);
        }
    }
}

/// A snapshot is always the first record on disk, see `rewrite_disk`.
pub(super) fn saved_snapshot(ctx: &Ctx<'_, Machine>) -> Rc<State> {
    match ctx.disk.records().first() {
        Some(Record::Snapshot { state, .. }) => Rc::clone(state),
        _ => Rc::default(),
    }
}

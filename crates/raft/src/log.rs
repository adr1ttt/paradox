use model::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub term: u64,
    pub command: Command,
}

/// The entries that follow a snapshot. Positions start at 1, and the snapshot
/// covers everything up to and including `snapshot_index`.
#[derive(Clone, Debug, Default)]
pub(crate) struct Log {
    snapshot_index: u64,
    snapshot_term: u64,
    entries: Vec<Entry>,
}

impl Log {
    pub fn snapshot_index(&self) -> u64 {
        self.snapshot_index
    }

    pub fn snapshot_term(&self) -> u64 {
        self.snapshot_term
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn last_index(&self) -> u64 {
        self.snapshot_index + self.entries.len() as u64
    }

    pub fn last_term(&self) -> u64 {
        self.entries
            .last()
            .map_or(self.snapshot_term, |entry| entry.term)
    }

    pub fn get(&self, index: u64) -> Option<&Entry> {
        let offset = index.checked_sub(self.snapshot_index + 1)?;
        self.entries.get(offset as usize)
    }

    pub fn term_at(&self, index: u64) -> Option<u64> {
        if index == self.snapshot_index {
            return Some(self.snapshot_term);
        }
        self.get(index).map(|entry| entry.term)
    }

    /// At most `limit` entries, starting with the one at `index`.
    pub fn slice(&self, index: u64, limit: usize) -> &[Entry] {
        let start =
            (index.saturating_sub(self.snapshot_index + 1) as usize).min(self.entries.len());
        let end = (start + limit).min(self.entries.len());
        &self.entries[start..end]
    }

    /// The oldest entry after the snapshot that belongs to the same run of one
    /// term as the entry at `index`.
    pub fn start_of_term(&self, index: u64) -> u64 {
        let term = self.term_at(index);
        let mut start = index;
        while start > self.snapshot_index + 1 && self.term_at(start - 1) == term {
            start -= 1;
        }
        start
    }

    pub fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
    }

    /// Drops everything after `last`. The snapshot always stays.
    pub fn truncate(&mut self, last: u64) {
        self.entries
            .truncate(last.saturating_sub(self.snapshot_index) as usize);
    }

    /// Moves the snapshot to `index`. Later entries stay only if they are known
    /// to follow the entry that the snapshot ends with.
    pub fn compact(&mut self, index: u64, term: u64) {
        if self.term_at(index) == Some(term) {
            self.entries.drain(..(index - self.snapshot_index) as usize);
        } else {
            self.entries.clear();
        }
        self.snapshot_index = index;
        self.snapshot_term = term;
    }
}

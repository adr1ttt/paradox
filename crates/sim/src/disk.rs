/// An append-only file of records with a write cache in front of it.
///
/// Records become durable at the next [`Disk::sync`]. A crash keeps only a
/// prefix of the records that were not synced.
#[derive(Clone, Debug)]
pub struct Disk<R> {
    records: Vec<R>,
    synced: usize,
}

impl<R> Default for Disk<R> {
    fn default() -> Self {
        Disk {
            records: Vec::new(),
            synced: 0,
        }
    }
}

impl<R> Disk<R> {
    /// All records, synced or not, oldest first.
    pub fn records(&self) -> &[R] {
        &self.records
    }

    pub fn append(&mut self, record: R) {
        self.records.push(record);
    }

    pub fn sync(&mut self) {
        self.synced = self.records.len();
    }

    /// Records that a crash could still lose.
    pub fn unsynced(&self) -> usize {
        self.records.len() - self.synced
    }

    /// Replaces the whole file at once and syncs it, like writing a new file
    /// and renaming it over the old one.
    pub fn replace(&mut self, records: Vec<R>) {
        self.records = records;
        self.sync();
    }

    /// Loses the write cache except for its first `survivors` records.
    pub(crate) fn crash(&mut self, survivors: usize) {
        self.records.truncate(self.synced + survivors);
        self.sync();
    }
}

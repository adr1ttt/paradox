use model::{Scenario, MS};

use super::edit::{self, Candidate};

/// Shorter cuts than this are not worth a run.
const FINEST_CUT: u64 = 5 * MS;

/// A way to make a scenario smaller. Every proposal is strictly smaller by some
/// measure that no other pass increases, so shrinking always ends.
#[derive(Clone, Copy, Debug)]
pub enum Pass {
    TrimEnd,
    RemoveFaults,
    RemoveOps,
    RemoveMachines,
    ShortenFaults,
    WeakenFaults,
    SimplifyOps,
    RoundTimes,
}

/// Where a pass is. `item` is what it looks at and `size` is how much it tries
/// to take away, starting large.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cursor {
    item: usize,
    size: u64,
}

impl Pass {
    pub const ALL: [Pass; 8] = [
        Pass::TrimEnd,
        Pass::RemoveFaults,
        Pass::RemoveOps,
        Pass::RemoveMachines,
        Pass::ShortenFaults,
        Pass::WeakenFaults,
        Pass::SimplifyOps,
        Pass::RoundTimes,
    ];

    pub fn start(self, scenario: &Scenario) -> Cursor {
        let size = match self {
            Pass::TrimEnd => scenario.duration / 2,
            Pass::RemoveFaults => scenario.faults.len() as u64,
            Pass::RemoveOps => scenario.ops.len() as u64,
            Pass::ShortenFaults => u64::MAX,
            _ => 0,
        };
        Cursor { item: 0, size }
    }

    /// The next proposal, or `None` when the pass is over. Called again with
    /// the same cursor after a success, since what worked once may work again.
    pub fn propose(self, best: &Scenario, cursor: &mut Cursor) -> Option<Candidate> {
        match self {
            Pass::TrimEnd => {
                cursor.size = cursor.size.min(best.duration / 2);
                (cursor.size >= FINEST_CUT).then(|| edit::trim_end(best, cursor.size))
            }
            Pass::RemoveFaults => {
                let range = next_chunk(cursor, best.faults.len())?;
                Some(edit::remove_faults(best, range))
            }
            Pass::RemoveOps => {
                let range = next_chunk(cursor, best.ops.len())?;
                Some(edit::remove_ops(best, range))
            }
            Pass::ShortenFaults => shorten_next(best, cursor),
            Pass::RemoveMachines => edit::fewer_machines(best).into_iter().nth(cursor.item),
            Pass::WeakenFaults => edit::weaker_faults(best).into_iter().nth(cursor.item),
            Pass::SimplifyOps => edit::simpler_ops(best).into_iter().nth(cursor.item),
            Pass::RoundTimes => edit::rounder_times(best).into_iter().nth(cursor.item),
        }
    }

    pub fn reject(self, cursor: &mut Cursor) {
        match self {
            Pass::TrimEnd | Pass::ShortenFaults => cursor.size /= 2,
            Pass::RemoveFaults | Pass::RemoveOps => cursor.item += cursor.size as usize,
            _ => cursor.item += 1,
        }
    }
}

/// Delta debugging: try to drop everything, then halves, then quarters, down to
/// single items.
fn next_chunk(cursor: &mut Cursor, len: usize) -> Option<std::ops::Range<usize>> {
    if cursor.item >= len {
        cursor.item = 0;
        cursor.size = (cursor.size / 2).min(len as u64);
    }
    if cursor.size == 0 || len == 0 {
        return None;
    }
    Some(cursor.item..len.min(cursor.item + cursor.size as usize))
}

/// Cuts each fault from its end and then from its start, by half its length at
/// first and by less after each failure.
fn shorten_next(best: &Scenario, cursor: &mut Cursor) -> Option<Candidate> {
    loop {
        let fault = best.faults.get(cursor.item / 2)?;
        cursor.size = cursor.size.min((fault.until - fault.at) / 2);
        if cursor.size >= FINEST_CUT {
            let from_end = cursor.item.is_multiple_of(2);
            return Some(edit::shorten_fault(
                best,
                cursor.item / 2,
                cursor.size,
                from_end,
            ));
        }
        *cursor = Cursor {
            item: cursor.item + 1,
            size: u64::MAX,
        };
    }
}

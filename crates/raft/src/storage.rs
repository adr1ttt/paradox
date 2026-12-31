use std::rc::Rc;

use model::NodeId;

use crate::log::{Entry, Log};
use crate::state::State;

/// One record in a server's write-ahead log. The records describe changes, so
/// replaying them from the start gives back the state before a crash.
#[derive(Clone, Debug)]
pub enum Record {
    HardState {
        term: u64,
        voted_for: Option<NodeId>,
    },
    Append(Entry),
    Truncate {
        last: u64,
    },
    Snapshot {
        last_index: u64,
        last_term: u64,
        state: Rc<State>,
    },
}

/// What a server knows after it restarts.
#[derive(Default)]
pub(crate) struct Recovered {
    pub term: u64,
    pub voted_for: Option<NodeId>,
    pub log: Log,
    pub state: Rc<State>,
}

pub(crate) fn recover(records: &[Record]) -> Recovered {
    let mut found = Recovered::default();
    for record in records {
        match record {
            Record::HardState { term, voted_for } => {
                found.term = *term;
                found.voted_for = *voted_for;
            }
            Record::Append(entry) => found.log.push(*entry),
            Record::Truncate { last } => found.log.truncate(*last),
            Record::Snapshot {
                last_index,
                last_term,
                state,
            } => {
                found.log.compact(*last_index, *last_term);
                found.state = Rc::clone(state);
            }
        }
    }
    found
}

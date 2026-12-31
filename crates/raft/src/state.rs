use std::collections::BTreeMap;

use model::{Action, Command};

/// The replicated state machine: the data, and the last request that ran for
/// each client. Both are part of a snapshot, because a retry can arrive after
/// the entry of the first attempt has been compacted away.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub(crate) store: BTreeMap<u8, Vec<u32>>,
    pub(crate) sessions: BTreeMap<u8, u32>,
}

impl State {
    pub fn already_ran(&self, client: u8, seq: u32) -> bool {
        self.sessions.get(&client).is_some_and(|&last| seq <= last)
    }

    pub fn apply(&mut self, command: Command) {
        let Command::Op {
            client,
            seq,
            key,
            action,
        } = command
        else {
            return;
        };
        match action {
            Action::Get => {}
            Action::Put { value } => {
                self.store.insert(key, vec![value]);
            }
            Action::Append { value } => self.store.entry(key).or_default().push(value),
        }
        self.sessions.insert(client, seq);
    }

    pub fn read(&self, key: u8) -> Vec<u32> {
        self.store.get(&key).cloned().unwrap_or_default()
    }
}

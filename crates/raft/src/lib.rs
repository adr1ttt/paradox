//! A Raft cluster and its clients, written as [`sim::Process`]es.
//!
//! The implementation is correct unless the scenario asks for a [`model::Bug`].
//! Each bug is one small deviation at the place where the mistake would be
//! made, guarded by `has(Bug::...)`.

mod client;
mod log;
mod message;
mod server;
mod state;
mod storage;

pub use client::Client;
pub use log::Entry;
pub use message::Msg;
pub use server::Server;
pub use storage::Record;

use model::{Command, NodeId, Scenario};
use sim::{Ctx, Process};

/// Every machine in the simulated world is either a server or a client.
pub enum Machine {
    Server(Server),
    Client(Client),
}

/// Facts that the processes report to whoever is watching the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Elected {
        term: u64,
    },
    /// Emitted for each entry applied, but not for entries that arrive inside a
    /// snapshot. A server that restarts applies the entries on its disk again.
    Applied {
        index: u64,
        term: u64,
        command: Command,
    },
    /// `op` is a position in `Scenario::ops`.
    Invoked {
        op: usize,
    },
    Returned {
        op: usize,
        value: Vec<u32>,
    },
}

/// Ids below `scenario.nodes` are servers. Clients follow.
pub fn build(scenario: &Scenario, id: NodeId) -> Machine {
    if id < scenario.nodes {
        Machine::Server(Server::new(id, scenario.nodes, scenario.bug))
    } else {
        Machine::Client(Client::new(scenario, id - scenario.nodes))
    }
}

impl Machine {
    pub fn server(&self) -> Option<&Server> {
        match self {
            Machine::Server(server) => Some(server),
            Machine::Client(_) => None,
        }
    }
}

impl Process for Machine {
    type Msg = Msg;
    type Record = Record;
    type Note = Note;

    fn start(&mut self, ctx: &mut Ctx<'_, Self>) {
        match self {
            Machine::Server(server) => server.start(ctx),
            Machine::Client(client) => client.start(ctx),
        }
    }

    fn message(&mut self, from: NodeId, msg: Msg, ctx: &mut Ctx<'_, Self>) {
        match self {
            Machine::Server(server) => server.message(from, msg, ctx),
            Machine::Client(client) => client.message(from, msg, ctx),
        }
    }

    fn timer(&mut self, timer: usize, ctx: &mut Ctx<'_, Self>) {
        match self {
            Machine::Server(server) => server.timer(timer, ctx),
            Machine::Client(client) => client.timer(timer, ctx),
        }
    }
}

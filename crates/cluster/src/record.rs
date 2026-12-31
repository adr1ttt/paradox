use model::{
    Command, Fate, Flight, LogCell, NodeFrame, NodeId, Recording, Scenario, Status, StoreCell, Time,
};
use raft::{Entry, Machine, Msg, Note, Server};
use sim::Observer;

use crate::{boot, watch::Watch};

/// Runs the whole scenario and keeps everything there is to see.
pub fn record(scenario: &Scenario) -> Recording {
    let recorder = Recorder {
        watch: Watch::new(scenario),
        frames: Vec::new(),
        latest: vec![None; usize::from(scenario.nodes)],
        flights: Vec::new(),
    };
    let mut sim = boot(scenario, recorder);
    while sim.step(scenario.duration) {}
    let Recorder {
        watch,
        frames,
        flights,
        ..
    } = sim.observer;
    let (violation, history) = watch.finish();
    Recording {
        scenario: scenario.clone(),
        frames,
        flights,
        history,
        violation,
    }
}

struct Recorder<'a> {
    watch: Watch<'a>,
    frames: Vec<NodeFrame>,
    /// Position of each server's newest frame in `frames`.
    latest: Vec<Option<usize>>,
    flights: Vec<Flight>,
}

impl Observer<Machine> for Recorder<'_> {
    fn sent(&mut self, _: u64, from: NodeId, to: NodeId, sent: Time, arrives: Time, msg: &Msg) {
        self.flights.push(Flight {
            from,
            to,
            sent,
            arrives,
            fate: Fate::InFlight,
            kind: msg.kind(),
            term: msg.term(),
            ok: msg.ok(),
        });
    }

    fn landed(&mut self, flight: u64, fate: Fate) {
        // The kernel numbers messages from 1 in the order it sends them.
        self.flights[flight as usize - 1].fate = fate;
    }

    fn note(&mut self, at: Time, node: NodeId, note: Note, machine: &Machine) {
        self.watch.note(at, node, note, machine);
    }

    fn stepped(&mut self, at: Time, node: NodeId, status: Status, machine: &Machine) {
        let Some(server) = machine.server() else {
            return;
        };
        let latest = &mut self.latest[usize::from(node)];
        // Comparing with the old time leaves only the differences one can see.
        let unchanged = latest.is_some_and(|last| {
            let last = &self.frames[last];
            *last == frame(last.at, node, status, server)
        });
        if !unchanged {
            *latest = Some(self.frames.len());
            self.frames.push(frame(at, node, status, server));
        }
    }
}

fn frame(at: Time, node: NodeId, status: Status, server: &Server) -> NodeFrame {
    let snapshot = server.snapshot_index();
    NodeFrame {
        at,
        node,
        status,
        role: server.role(),
        term: server.term(),
        voted_for: server.voted_for(),
        commit: server.commit(),
        applied: server.applied(),
        snapshot,
        log: (snapshot + 1..)
            .zip(server.entries())
            .map(|(index, entry)| cell(index, entry))
            .collect(),
        store: server
            .store()
            .iter()
            .map(|(&key, value)| StoreCell {
                key,
                value: value.clone(),
            })
            .collect(),
    }
}

fn cell(index: u64, entry: &Entry) -> LogCell {
    let (key, action) = match entry.command {
        Command::Noop => (None, None),
        Command::Op { key, action, .. } => (Some(key), Some(action)),
    };
    LogCell {
        index,
        term: entry.term,
        key,
        action,
    }
}

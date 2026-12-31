use model::{Action, Bug, Fault, FaultKind, NodeId, Op, Scenario, Time, MS, SECOND};

use crate::rng::Rng;

/// The cluster gets this long at the end of a run to recover, so that late
/// requests can still complete and be checked.
const CALM_END: Time = SECOND;

/// Troubles that happen in real clusters. One incident can be several faults.
#[derive(Clone, Copy)]
enum Incident {
    Crash,
    RollingCrash,
    PowerCut,
    Partition,
    MovingPartition,
    OneWayCut,
    SlowLink,
    Pause,
    ClockDrift,
    FlakyNetwork,
    FailingMachine,
}

const INCIDENTS: [Incident; 11] = [
    Incident::Crash,
    Incident::RollingCrash,
    Incident::PowerCut,
    Incident::Partition,
    Incident::MovingPartition,
    Incident::OneWayCut,
    Incident::SlowLink,
    Incident::Pause,
    Incident::ClockDrift,
    Incident::FlakyNetwork,
    Incident::FailingMachine,
];

/// Builds a random scenario that depends only on `seed`. `bug` is copied into
/// it and has no influence on the rest.
///
/// Each scenario first picks a few kinds of incident and then uses only those.
/// Runs that mix everything look alike, because the faults mask each other.
/// This is known as swarm testing.
pub fn generate(seed: u64, bug: Option<Bug>) -> Scenario {
    let mut rng = Rng::new(seed);
    let nodes = rng.pick(&[3, 3, 5]);
    let clients = rng.range(2, 3) as u8;
    let duration = rng.range(40, 80) * 100 * MS;
    let end = duration - CALM_END;
    let faults = FaultWriter::new(&mut rng, nodes, end).write();
    let ops = generate_ops(&mut rng, clients, &faults, end);
    Scenario {
        seed,
        nodes,
        clients,
        duration,
        bug,
        ops,
        faults,
    }
}

fn generate_ops(rng: &mut Rng, clients: u8, faults: &[Fault], end: Time) -> Vec<Op> {
    let keys = rng.range(1, 3) as u8;
    let reads = rng.pick(&[20, 40, 60]);
    let puts = rng.pick(&[10, 30, 60]);
    let count = rng.range(20, 70);
    // A request during a quiet stretch rarely shows anything, so many scenarios
    // send most of theirs in bursts that start when something breaks.
    let burst_share = rng.pick(&[0, 50, 90]);
    let bursts: Vec<Time> = (0..rng.range(1, 3))
        .map(|_| rng.choose(faults).at)
        .collect();
    let mut times: Vec<Time> = (0..count)
        .map(|_| {
            if rng.percent(burst_share) {
                (rng.pick(&bursts) + rng.range(0, 800 * MS)).min(end)
            } else {
                rng.range(200 * MS, end)
            }
        })
        .collect();
    times.sort_unstable();
    (1..)
        .zip(times)
        .map(|(value, at)| {
            let action = if rng.percent(reads) {
                Action::Get
            } else if rng.percent(puts) {
                Action::Put { value }
            } else {
                Action::Append { value }
            };
            Op {
                at,
                client: rng.below(clients),
                key: rng.below(keys),
                action,
            }
        })
        .collect()
}

struct FaultWriter<'a> {
    rng: &'a mut Rng,
    nodes: u8,
    end: Time,
    /// Incidents start in this period.
    trouble: (Time, Time),
    faults: Vec<Fault>,
}

impl<'a> FaultWriter<'a> {
    fn new(rng: &'a mut Rng, nodes: u8, end: Time) -> Self {
        let last_start = end - 100 * MS;
        // In half of the scenarios trouble comes all at once.
        let trouble = if rng.percent(50) {
            let length = rng.range(500, 2000) * MS;
            let start = rng.range(300 * MS, last_start - length);
            (start, start + length)
        } else {
            (100 * MS, last_start)
        };
        FaultWriter {
            rng,
            nodes,
            end,
            trouble,
            faults: Vec::new(),
        }
    }

    fn write(mut self) -> Vec<Fault> {
        let mut kinds = INCIDENTS;
        self.rng.shuffle(&mut kinds);
        let variety = self.rng.range(1, 5) as usize;
        for _ in 0..self.rng.range(3, 14) {
            let incident = self.rng.pick(&kinds[..variety]);
            self.strike(incident);
        }
        self.faults.sort_by_key(|fault| (fault.at, fault.until));
        self.faults
    }

    fn strike(&mut self, incident: Incident) {
        let at = self.rng.range(self.trouble.0, self.trouble.1);
        match incident {
            Incident::Crash => {
                let node = self.node();
                self.crash(at, node);
            }
            Incident::RollingCrash => self.rolling_crash(at),
            Incident::PowerCut => self.power_cut(at),
            Incident::Partition => {
                let length = self.rng.range(100, 2000) * MS;
                self.partition(at, length);
            }
            Incident::MovingPartition => self.moving_partition(at),
            Incident::OneWayCut => {
                let (from, to) = self.link();
                self.add(at, 100, 1500, FaultKind::Cut { from, to });
            }
            Incident::SlowLink => {
                let (from, to) = self.link();
                let extra = self.rng.range(20, 400) * MS;
                self.add(at, 200, 2000, FaultKind::Slow { from, to, extra });
            }
            Incident::Pause => {
                let node = self.node();
                self.add(at, 200, 1500, FaultKind::Pause { node });
            }
            Incident::FailingMachine => self.failing_machine(at),
            Incident::ClockDrift => {
                let node = self.node();
                self.clock_drift(at, node);
            }
            Incident::FlakyNetwork => {
                let drop = self.rng.range(0, 40) as u8;
                let duplicate = self.rng.range(0, 40) as u8;
                self.add(at, 200, 2000, FaultKind::Flaky { drop, duplicate });
            }
        }
    }

    /// Half of all crashes are quick process restarts. The rest take as long as
    /// a machine reboot, at this small time scale.
    fn crash(&mut self, at: Time, node: NodeId) {
        let (shortest, longest) = if self.rng.percent(50) {
            (5, 100)
        } else {
            (100, 1500)
        };
        self.add(at, shortest, longest, FaultKind::Crash { node });
    }

    fn rolling_crash(&mut self, mut at: Time) {
        for node in self.shuffled_nodes() {
            self.crash(at, node);
            at += self.rng.range(20, 400) * MS;
        }
    }

    fn power_cut(&mut self, at: Time) {
        let victims = self.rng.range(2, self.nodes.into()) as usize;
        for node in self.shuffled_nodes().into_iter().take(victims) {
            self.crash(at, node);
        }
    }

    /// Several things go wrong with one server in quick succession.
    fn failing_machine(&mut self, at: Time) {
        let node = self.node();
        for _ in 0..self.rng.range(2, 4) {
            let at = at + self.rng.range(0, 500) * MS;
            match self.rng.below(4) {
                0 => self.crash(at, node),
                1 => self.add(at, 200, 1500, FaultKind::Pause { node }),
                2 => self.clock_drift(at, node),
                _ => self.add(at, 200, 1500, FaultKind::Partition { side: vec![node] }),
            }
        }
    }

    fn clock_drift(&mut self, at: Time, node: NodeId) {
        let permille = self
            .rng
            .pick(&[200, 300, 400, 600, 800, 1200, 1500, 2000, 3000]);
        self.add(at, 500, 4000, FaultKind::Clock { node, permille });
    }

    fn moving_partition(&mut self, mut at: Time) {
        for _ in 0..self.rng.range(3, 12) {
            let length = self.rng.range(100, 500) * MS;
            self.partition(at, length);
            at += length + self.rng.range(0, 100) * MS;
        }
    }

    fn partition(&mut self, at: Time, length: Time) {
        let size = self.rng.range(1, u64::from(self.nodes) / 2) as usize;
        let mut side = self.shuffled_nodes();
        side.truncate(size);
        side.sort_unstable();
        self.push(at, length, FaultKind::Partition { side });
    }

    fn add(&mut self, at: Time, shortest_ms: u64, longest_ms: u64, kind: FaultKind) {
        let length = self.rng.range(shortest_ms * MS, longest_ms * MS);
        self.push(at, length, kind);
    }

    fn push(&mut self, at: Time, length: Time, kind: FaultKind) {
        let until = (at + length).min(self.end);
        if at < until {
            self.faults.push(Fault { at, until, kind });
        }
    }

    fn node(&mut self) -> NodeId {
        self.rng.below(self.nodes)
    }

    fn link(&mut self) -> (NodeId, NodeId) {
        let from = self.node();
        let to = (from + 1 + self.rng.below(self.nodes - 1)) % self.nodes;
        (from, to)
    }

    fn shuffled_nodes(&mut self) -> Vec<NodeId> {
        let mut nodes: Vec<NodeId> = (0..self.nodes).collect();
        self.rng.shuffle(&mut nodes);
        nodes
    }
}

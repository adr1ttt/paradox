#![allow(dead_code)]

use std::collections::BTreeMap;

use model::{
    Action, Bug, Command, Fault, FaultKind, MsgKind, NodeId, Op, Role, Scenario, Status, Time, MS,
    SECOND,
};
use raft::{Machine, Msg, Note};
use sim::{Dice, Observer, Sim};

/// Collects what happened and which of the simple safety rules broke.
#[derive(Default)]
pub struct Watcher {
    pub notes: Vec<(Time, NodeId, Note)>,
    pub broken: Vec<String>,
    pub snapshots_sent: usize,
    leaders: BTreeMap<u64, NodeId>,
    applied: BTreeMap<u64, (u64, Command)>,
}

impl Observer<Machine> for Watcher {
    fn sent(&mut self, _: u64, _: NodeId, _: NodeId, _: Time, _: Time, msg: &Msg) {
        self.snapshots_sent += usize::from(msg.kind() == MsgKind::Snapshot);
    }

    fn note(&mut self, at: Time, node: NodeId, note: Note, _: &Machine) {
        match note {
            Note::Elected { term } => {
                let first = *self.leaders.entry(term).or_insert(node);
                if first != node {
                    self.broken
                        .push(format!("servers {first} and {node} both lead term {term}"));
                }
            }
            Note::Applied {
                index,
                term,
                command,
            } => {
                let first = *self.applied.entry(index).or_insert((term, command));
                if first != (term, command) {
                    self.broken
                        .push(format!("two different entries at {index}"));
                }
            }
            _ => {}
        }
        self.notes.push((at, node, note));
    }

    fn stepped(&mut self, _: Time, _: NodeId, _: Status, _: &Machine) {}
}

pub struct Run {
    pub notes: Vec<(Time, NodeId, Note)>,
    pub broken: Vec<String>,
    pub snapshots_sent: usize,
    pub leaders: Vec<NodeId>,
    pub stores: Vec<BTreeMap<u8, Vec<u32>>>,
    pub applied: Vec<u64>,
}

pub fn run(scenario: &Scenario) -> Run {
    let total = scenario.nodes + scenario.clients;
    let build = |id| raft::build(scenario, id);
    let mut sim = Sim::new(
        scenario.seed,
        scenario.nodes,
        total,
        &scenario.faults,
        build,
        Watcher::default(),
    );
    while sim.step(scenario.duration) {}

    let servers: Vec<_> = (0..scenario.nodes)
        .filter_map(|id| sim.process(id).server())
        .collect();
    let leads = |id: &NodeId| servers[usize::from(*id)].role() == Role::Leader;
    let mut run = Run {
        leaders: (0..scenario.nodes).filter(leads).collect(),
        stores: servers
            .iter()
            .map(|server| server.store().clone())
            .collect(),
        applied: servers.iter().map(|server| server.applied()).collect(),
        notes: Vec::new(),
        broken: Vec::new(),
        snapshots_sent: 0,
    };
    run.notes = std::mem::take(&mut sim.observer.notes);
    run.broken = std::mem::take(&mut sim.observer.broken);
    run.snapshots_sent = sim.observer.snapshots_sent;
    run.broken.extend(wrong_reads(scenario, &run.notes));
    run
}

impl Run {
    pub fn completed(&self) -> usize {
        self.notes
            .iter()
            .filter(|(_, _, note)| matches!(note, Note::Returned { .. }))
            .count()
    }

    pub fn elections(&self) -> impl Iterator<Item = (Time, NodeId)> + '_ {
        self.notes
            .iter()
            .filter(|(_, _, note)| matches!(note, Note::Elected { .. }))
            .map(|&(at, node, _)| (at, node))
    }
}

/// A partial check of what clients see, for scenarios whose only writes are
/// appends of distinct values: no value shows up twice, and a read contains
/// every value that was confirmed before the read began.
fn wrong_reads(scenario: &Scenario, notes: &[(Time, NodeId, Note)]) -> Vec<String> {
    let mut confirmed: BTreeMap<u8, Vec<u32>> = BTreeMap::new();
    let mut expected: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    let mut broken = Vec::new();
    for (_, _, note) in notes {
        match note {
            Note::Invoked { op } => {
                let key = scenario.ops[*op].key;
                expected.insert(*op, confirmed.get(&key).cloned().unwrap_or_default());
            }
            Note::Returned { op, value } => match scenario.ops[*op].action {
                Action::Append { value } => confirmed
                    .entry(scenario.ops[*op].key)
                    .or_default()
                    .push(value),
                Action::Get => {
                    if let Some(missing) = expected[op].iter().find(|v| !value.contains(v)) {
                        broken.push(format!("read {op} misses {missing}"));
                    }
                    if (1..value.len()).any(|i| value[..i].contains(&value[i])) {
                        broken.push(format!("read {op} has a duplicate"));
                    }
                }
                Action::Put { .. } => {}
            },
            _ => {}
        }
    }
    broken
}

/// A quiet scenario with alternating appends and reads by two clients.
pub fn calm(seed: u64, nodes: u8, ops: u32) -> Scenario {
    let ops = (0..ops).map(|n| Op {
        at: 400 * MS + u64::from(n) * 60 * MS,
        client: (n % 2) as u8,
        key: (n % 3) as u8,
        action: if n % 4 == 3 {
            Action::Get
        } else {
            Action::Append { value: n }
        },
    });
    Scenario {
        seed,
        nodes,
        clients: 2,
        duration: 6 * SECOND,
        bug: None,
        ops: ops.collect(),
        faults: vec![],
    }
}

pub fn fault(at: Time, until: Time, kind: FaultKind) -> Fault {
    Fault {
        at: at * MS,
        until: until * MS,
        kind,
    }
}

/// A random scenario. Each one draws on its own few kinds of fault, because a
/// mix of everything rarely gets far enough for the subtle bugs. `allow` can
/// rule kinds out.
pub fn chaos(seed: u64, bug: Option<Bug>, allow: impl Fn(&FaultKind) -> bool) -> Scenario {
    let dice = Dice::new(seed);
    let mut draws = 0;
    let mut pick = |low: u64, high: u64| {
        draws += 1;
        dice.range(&[99, draws], low, high)
    };
    let nodes = if pick(0, 1) == 0 { 3 } else { 5 };
    let mut ops: Vec<Op> = (0..pick(10, 40) as u32)
        .map(|value| Op {
            at: pick(200 * MS, 5 * SECOND),
            client: pick(0, 2) as u8,
            key: pick(0, 1) as u8,
            action: if pick(0, 2) == 0 {
                Action::Get
            } else {
                Action::Append { value }
            },
        })
        .collect();
    ops.sort_by_key(|op| op.at);
    let menu: Vec<u64> = (0..pick(1, 4)).map(|_| pick(0, 6)).collect();
    let mut faults: Vec<Fault> = (0..pick(1, 16))
        .filter_map(|_| {
            let at = pick(100, 5_000);
            let node = pick(0, u64::from(nodes) - 1) as u8;
            let other = (node + pick(1, u64::from(nodes) - 1) as u8) % nodes;
            let kind = match menu[pick(0, menu.len() as u64 - 1) as usize] {
                0 => FaultKind::Crash { node },
                1 => FaultKind::Pause { node },
                2 => FaultKind::Partition {
                    side: if pick(0, 1) == 0 {
                        vec![node]
                    } else {
                        vec![node, other]
                    },
                },
                3 => FaultKind::Cut {
                    from: node,
                    to: other,
                },
                4 => FaultKind::Slow {
                    from: node,
                    to: other,
                    extra: pick(20, 400) * MS,
                },
                5 => FaultKind::Flaky {
                    drop: pick(5, 40) as u8,
                    duplicate: pick(0, 40) as u8,
                },
                _ => FaultKind::Clock {
                    node,
                    permille: pick(300, 3000) as u32,
                },
            };
            allow(&kind).then(|| fault(at, at + pick(20, 1_500), kind))
        })
        .collect();
    faults.sort_by_key(|fault| fault.at);
    Scenario {
        seed,
        nodes,
        clients: 3,
        duration: 6 * SECOND,
        bug,
        ops,
        faults,
    }
}

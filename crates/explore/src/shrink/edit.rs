use std::ops::Range;

use model::{Action, Fault, FaultKind, NodeId, Op, Scenario, Time, MS};

pub struct Candidate {
    pub scenario: Scenario,
    pub change: String,
}

impl Candidate {
    fn new(scenario: Scenario, change: impl Into<String>) -> Self {
        Candidate {
            scenario,
            change: change.into(),
        }
    }
}

pub fn trim_end(best: &Scenario, cut: Time) -> Candidate {
    let mut scenario = best.clone();
    scenario.duration -= cut;
    let end = scenario.duration;
    scenario.ops.retain(|op| op.at < end);
    scenario.faults.retain(|fault| fault.at < end);
    for fault in &mut scenario.faults {
        fault.until = fault.until.min(end);
    }
    Candidate::new(scenario, format!("Ended the run {} earlier", duration(cut)))
}

pub fn remove_faults(best: &Scenario, range: Range<usize>) -> Candidate {
    let change = match &best.faults[range.clone()] {
        [fault] => format!("Removed {}", describe(&fault.kind)),
        faults => format!("Removed {} faults", faults.len()),
    };
    let mut scenario = best.clone();
    scenario.faults.drain(range);
    Candidate::new(scenario, change)
}

pub fn remove_ops(best: &Scenario, range: Range<usize>) -> Candidate {
    let change = match range.len() {
        1 => format!(
            "Removed a request from C{}",
            best.ops[range.start].client + 1
        ),
        count => format!("Removed {count} requests"),
    };
    let mut scenario = best.clone();
    scenario.ops.drain(range);
    Candidate::new(scenario, change)
}

pub fn shorten_fault(best: &Scenario, index: usize, cut: Time, from_end: bool) -> Candidate {
    let mut scenario = best.clone();
    let fault = &mut scenario.faults[index];
    let what = describe(&fault.kind);
    let change = if from_end {
        fault.until -= cut;
        format!("Ended {what} {} earlier", duration(cut))
    } else {
        fault.at += cut;
        format!("Started {what} {} later", duration(cut))
    };
    sort(&mut scenario);
    Candidate::new(scenario, change)
}

/// Ways to use fewer servers and clients.
pub fn fewer_machines(best: &Scenario) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    if best.nodes == 5 {
        // Servers leave in pairs to keep the number odd.
        for second in (1..5).rev() {
            for first in (0..second).rev() {
                let scenario = without_server(&without_server(best, second), first);
                candidates.push(Candidate::new(
                    scenario,
                    format!("Dropped S{} and S{}", first + 1, second + 1),
                ));
            }
        }
    }
    for client in (0..best.clients).rev().filter(|_| best.clients > 1) {
        let idle = best.ops.iter().all(|op| op.client != client);
        let heir = if client == 0 { 1 } else { 0 };
        let change = if idle {
            format!("Dropped C{}", client + 1)
        } else {
            format!("Gave the requests of C{} to C{}", client + 1, heir + 1)
        };
        candidates.push(Candidate::new(without_client(best, client, heir), change));
    }
    candidates
}

/// Removes a server and the faults that only concern it, and closes the gap in
/// the numbering.
fn without_server(best: &Scenario, gone: NodeId) -> Scenario {
    let renumber = |node: NodeId| (node != gone).then(|| node - u8::from(node > gone));
    let mut scenario = best.clone();
    scenario.nodes -= 1;
    scenario.faults = best
        .faults
        .iter()
        .filter_map(|fault| {
            Some(Fault {
                kind: map_nodes(&fault.kind, renumber)?,
                ..fault.clone()
            })
        })
        .collect();
    scenario
}

/// Rewrites the servers in a fault. `None` if nothing is left of it.
fn map_nodes(kind: &FaultKind, map: impl Fn(NodeId) -> Option<NodeId>) -> Option<FaultKind> {
    Some(match *kind {
        FaultKind::Crash { node } => FaultKind::Crash { node: map(node)? },
        FaultKind::Pause { node } => FaultKind::Pause { node: map(node)? },
        FaultKind::Clock { node, permille } => FaultKind::Clock {
            node: map(node)?,
            permille,
        },
        FaultKind::Cut { from, to } => FaultKind::Cut {
            from: map(from)?,
            to: map(to)?,
        },
        FaultKind::Slow { from, to, extra } => FaultKind::Slow {
            from: map(from)?,
            to: map(to)?,
            extra,
        },
        FaultKind::Flaky { drop, duplicate } => FaultKind::Flaky { drop, duplicate },
        FaultKind::Partition { ref side } => {
            let side: Vec<NodeId> = side.iter().filter_map(|&node| map(node)).collect();
            if side.is_empty() {
                return None;
            }
            FaultKind::Partition { side }
        }
    })
}

fn without_client(best: &Scenario, gone: u8, heir: u8) -> Scenario {
    let mut scenario = best.clone();
    scenario.clients -= 1;
    for op in &mut scenario.ops {
        let client = if op.client == gone { heir } else { op.client };
        op.client = client - u8::from(client > gone);
    }
    scenario
}

/// Milder versions of each fault.
pub fn weaker_faults(best: &Scenario) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for (index, fault) in best.faults.iter().enumerate() {
        for (kind, change) in weaker(&fault.kind, best.nodes) {
            let mut scenario = best.clone();
            scenario.faults[index].kind = kind;
            candidates.push(Candidate::new(scenario, change));
        }
    }
    candidates
}

fn weaker(kind: &FaultKind, nodes: u8) -> Vec<(FaultKind, String)> {
    match *kind {
        FaultKind::Crash { .. } | FaultKind::Pause { .. } | FaultKind::Cut { .. } => Vec::new(),
        FaultKind::Partition { ref side } => smaller_partitions(side, nodes),
        FaultKind::Slow { from, to, extra } if extra >= 20 * MS => {
            let extra = extra / 2 / MS * MS;
            let change = format!(
                "Reduced the delay from S{} to S{} to {}",
                from + 1,
                to + 1,
                duration(extra)
            );
            vec![(FaultKind::Slow { from, to, extra }, change)]
        }
        FaultKind::Slow { .. } => Vec::new(),
        FaultKind::Flaky { drop, duplicate } => milder_flaky(drop, duplicate),
        FaultKind::Clock { node, permille } => {
            let steadier = (permille + 1000) / 2 / 10 * 10;
            if permille.abs_diff(1000) < 50 || steadier.abs_diff(1000) >= permille.abs_diff(1000) {
                return Vec::new();
            }
            let change = format!("Brought the clock of S{} closer to normal", node + 1);
            vec![(
                FaultKind::Clock {
                    node,
                    permille: steadier,
                },
                change,
            )]
        }
    }
}

fn smaller_partitions(side: &[NodeId], nodes: u8) -> Vec<(FaultKind, String)> {
    let rest: Vec<NodeId> = (0..nodes).filter(|node| !side.contains(node)).collect();
    if rest.len() < side.len() {
        // The same partition, named after its smaller side.
        return vec![(
            FaultKind::Partition { side: rest },
            "Described a partition by its smaller side".into(),
        )];
    }
    if side.len() < 2 {
        return Vec::new();
    }
    side.iter()
        .map(|&back| {
            let side = side.iter().copied().filter(|&node| node != back).collect();
            (
                FaultKind::Partition { side },
                format!("Moved S{} back to the larger side of a partition", back + 1),
            )
        })
        .collect()
}

fn milder_flaky(drop: u8, duplicate: u8) -> Vec<(FaultKind, String)> {
    let mut milder = Vec::new();
    let mut offer = |drop, duplicate, change: String| {
        milder.push((FaultKind::Flaky { drop, duplicate }, change))
    };
    if drop > 0 {
        offer(0, duplicate, "Stopped losing messages".into());
        offer(
            drop / 2,
            duplicate,
            format!("Reduced message loss to {}%", drop / 2),
        );
    }
    if duplicate > 0 {
        offer(drop, 0, "Stopped duplicating messages".into());
        offer(
            drop,
            duplicate / 2,
            format!("Reduced duplicates to {}%", duplicate / 2),
        );
    }
    milder
}

/// Fewer keys, and plain writes in place of appends.
pub fn simpler_ops(best: &Scenario) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    if best.ops.iter().any(|op| op.key != 0) {
        let mut scenario = best.clone();
        scenario.ops.iter_mut().for_each(|op| op.key = 0);
        candidates.push(Candidate::new(scenario, "Used one key for every request"));
    }
    for (index, op) in best.ops.iter().enumerate() {
        if let Action::Append { value } = op.action {
            let mut scenario = best.clone();
            scenario.ops[index].action = Action::Put { value };
            candidates.push(Candidate::new(
                scenario,
                "Turned an append into a plain write",
            ));
        }
    }
    candidates
}

/// Times that are easier to read. Faults only get shorter, so this never undoes
/// the work of another pass.
pub fn rounder_times(best: &Scenario) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for grid in [100 * MS, 10 * MS] {
        let mut all = best.clone();
        all.ops.iter_mut().for_each(|op| *op = round_op(op, grid));
        all.faults
            .iter_mut()
            .for_each(|fault| *fault = round_fault(fault, grid));
        candidates.push(all);
        for index in 0..best.ops.len() {
            let mut scenario = best.clone();
            scenario.ops[index] = round_op(&best.ops[index], grid);
            candidates.push(scenario);
        }
        for index in 0..best.faults.len() {
            let mut scenario = best.clone();
            scenario.faults[index] = round_fault(&best.faults[index], grid);
            candidates.push(scenario);
        }
    }
    candidates.iter_mut().for_each(sort);
    candidates
        .into_iter()
        .filter(|scenario| scenario != best)
        .map(|scenario| Candidate::new(scenario, "Rounded the times"))
        .collect()
}

fn round_op(op: &Op, grid: Time) -> Op {
    Op {
        at: (op.at / grid * grid).max(grid),
        ..op.clone()
    }
}

fn round_fault(fault: &Fault, grid: Time) -> Fault {
    let at = fault.at.next_multiple_of(grid);
    let until = fault.until / grid * grid;
    if at < until {
        Fault {
            at,
            until,
            kind: fault.kind.clone(),
        }
    } else {
        fault.clone()
    }
}

fn sort(scenario: &mut Scenario) {
    scenario.ops.sort_by_key(|op| op.at);
    scenario.faults.sort_by_key(|fault| fault.at);
}

fn describe(kind: &FaultKind) -> String {
    match kind {
        FaultKind::Crash { node } => format!("the crash of S{}", node + 1),
        FaultKind::Pause { node } => format!("the pause of S{}", node + 1),
        FaultKind::Partition { .. } => "a partition".into(),
        FaultKind::Cut { from, to } => format!("the cut from S{} to S{}", from + 1, to + 1),
        FaultKind::Slow { from, to, .. } => {
            format!("the slow link from S{} to S{}", from + 1, to + 1)
        }
        FaultKind::Flaky { .. } => "the flaky network".into(),
        FaultKind::Clock { node, .. } => format!("the clock drift of S{}", node + 1),
    }
}

fn duration(time: Time) -> String {
    format!("{} ms", (time + MS / 2) / MS)
}

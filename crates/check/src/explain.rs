use model::{Action, OpRecord, Rule, Violation};

use crate::linearizable::{first_impossible, written};
use crate::names;

/// Turns the impossible `Get` at position `read` into a violation that names
/// only the requests needed to see the problem.
pub(crate) fn explain(ops: &[&OpRecord], read: usize) -> Violation {
    let read = ops[read];
    let at = read.returned.unwrap_or(read.invoked);
    let known = known_at(ops, at);
    let mut culprits = smallest(known.clone(), read.op);
    culprits.sort_unstable();
    let involved: Vec<&OpRecord> = known
        .iter()
        .filter(|op| culprits.contains(&op.op))
        .collect();
    Violation {
        at,
        rule: Rule::Linearizability,
        nodes: Vec::new(),
        term: None,
        index: None,
        message: describe(&known, &involved, read),
        ops: culprits,
    }
}

/// The history as it looked at time `at`: later requests don't exist and later
/// answers haven't arrived.
fn known_at(ops: &[&OpRecord], at: u64) -> Vec<OpRecord> {
    ops.iter()
        .filter(|op| op.invoked <= at)
        .map(|&op| {
            let mut op = op.clone();
            if op.returned.is_some_and(|returned| returned > at) {
                op.returned = None;
                op.value.clear();
            }
            op
        })
        .collect()
}

/// Drops requests one by one as long as the read stays impossible.
///
/// Reads go first: a write can only be dropped once no remaining read depends
/// on it.
fn smallest(mut history: Vec<OpRecord>, read: usize) -> Vec<usize> {
    let (reads, writes): (Vec<_>, Vec<_>) = history.iter().partition(|op| op.action == Action::Get);
    let candidates: Vec<usize> = reads
        .into_iter()
        .chain(writes)
        .map(|op| op.op)
        .filter(|&op| op != read)
        .collect();
    for candidate in candidates {
        let Some(smaller) = without(&history, candidate) else {
            continue;
        };
        let refs: Vec<&OpRecord> = smaller.iter().collect();
        if first_impossible(&refs).is_some_and(|position| smaller[position].op == read) {
            history = smaller;
        }
    }
    history.iter().map(|op| op.op).collect()
}

/// The history without one request, or `None` if removing it could create a
/// contradiction that wasn't there before.
///
/// An append can go if its number is erased from every read as well. A put that
/// some read saw has to stay, because it also explains what the read did not
/// see.
fn without(history: &[OpRecord], op: usize) -> Option<Vec<OpRecord>> {
    let removed = history.iter().find(|other| other.op == op)?;
    let mut rest: Vec<OpRecord> = history
        .iter()
        .filter(|other| other.op != op)
        .cloned()
        .collect();
    let Some(value) = written(removed) else {
        return Some(rest);
    };
    if !rest.iter().any(|other| other.value.contains(&value)) {
        return Some(rest);
    }
    let unique = !rest.iter().any(|other| written(other) == Some(value));
    if !unique || !matches!(removed.action, Action::Append { .. }) {
        return None;
    }
    for other in &mut rest {
        other.value.retain(|&seen| seen != value);
    }
    Some(rest)
}

fn describe(known: &[OpRecord], involved: &[&OpRecord], read: &OpRecord) -> String {
    let key = names::key(read.key);
    let saw = format!(
        "{} read {key} = {:?}",
        names::client(read.client),
        read.value
    );

    for &value in &read.value {
        let writes = known.iter().filter(|op| written(op) == Some(value)).count();
        let times = read.value.iter().filter(|&&seen| seen == value).count();
        if writes == 0 {
            return format!("{saw}, but nobody had written {value}.");
        }
        if writes == 1 && times > 1 {
            return format!("{saw}, but {value} was only written once.");
        }
    }

    let earlier = || {
        involved.iter().rev().filter(|op| {
            op.op != read.op && op.returned.is_some_and(|returned| returned <= read.invoked)
        })
    };
    let missed = earlier().find(|op| written(op).is_some_and(|value| !read.value.contains(&value)));
    if let Some(write) = missed {
        let writer = names::client(write.client);
        return match write.action {
            Action::Append { value } => {
                format!("{saw} after {writer}'s append of {value} to {key} had finished.")
            }
            Action::Put { value } => {
                format!("{saw} after {writer}'s write of {key} = {value} had finished.")
            }
            Action::Get => unreachable!("only writes leave a number behind"),
        };
    }
    if let Some(other) = earlier().find(|op| op.action == Action::Get && op.value != read.value) {
        return format!(
            "{saw} after {} had already read {key} = {:?}.",
            names::client(other.client),
            other.value
        );
    }
    format!("{saw}, which no order of the requests can explain.")
}

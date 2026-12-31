//! Compares the checker with a slow one that is too simple to be wrong.

use check::linearizable;
use model::{Action, OpRecord, Time};

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % limit
    }
}

fn apply(state: &mut Vec<u32>, action: Action) {
    match action {
        Action::Get => {}
        Action::Put { value } => *state = vec![value],
        Action::Append { value } => state.push(value),
    }
}

/// Tries every order. `left` holds the requests that have not taken effect.
fn some_order_works(left: &[&OpRecord], state: &[u32]) -> bool {
    if left.iter().all(|op| op.returned.is_none()) {
        return true;
    }
    left.iter().enumerate().any(|(position, op)| {
        let must_wait = left.iter().any(|other| {
            other.returned.is_some_and(|returned| {
                returned < op.invoked
                    || (returned == op.invoked && other.client == op.client && other.op < op.op)
            })
        });
        let wrong_answer = op.action == Action::Get && op.returned.is_some() && op.value != state;
        if must_wait || wrong_answer {
            return false;
        }
        let mut rest = left.to_vec();
        rest.remove(position);
        let mut state = state.to_vec();
        apply(&mut state, op.action);
        some_order_works(&rest, &state)
    })
}

/// Every part of a history up to some answer, as it looked at that time.
fn cut(history: &[OpRecord], at: Time) -> Vec<OpRecord> {
    let mut known: Vec<OpRecord> = history
        .iter()
        .filter(|op| op.invoked <= at)
        .cloned()
        .collect();
    for op in &mut known {
        op.returned = op.returned.filter(|&returned| returned <= at);
    }
    known
}

fn naive(history: &[OpRecord]) -> Option<Time> {
    let mut answers: Vec<Time> = history.iter().filter_map(|op| op.returned).collect();
    answers.sort_unstable();
    answers.into_iter().find(|&at| {
        let known = cut(history, at);
        !some_order_works(&known.iter().collect::<Vec<_>>(), &[])
    })
}

/// Clients that work one request at a time against a real register. Each
/// request takes effect at a random moment between its start and its answer.
/// Values are unique unless `repeat` is set.
fn simulate(random: &mut Random, ops: usize, clients: u8, repeat: bool) -> Vec<OpRecord> {
    let mut free_at = vec![0; usize::from(clients)];
    let mut effects = Vec::new();
    let mut history = Vec::new();
    for op in 0..ops {
        let client = random.below(clients.into()) as u8;
        let invoked = free_at[usize::from(client)] + random.below(4);
        let effect = invoked + random.below(6);
        let returned = effect + random.below(6);
        free_at[usize::from(client)] = returned;
        let value = if repeat {
            random.below(2) as u32
        } else {
            op as u32
        };
        let action = match random.below(5) {
            0 | 1 => Action::Get,
            2 => Action::Put { value },
            _ => Action::Append { value },
        };
        let lost = random.below(6) == 0;
        effects.push((effect, op, lost && random.below(2) == 0));
        history.push(OpRecord {
            op,
            client,
            key: 0,
            action,
            invoked,
            returned: (!lost).then_some(returned),
            value: Vec::new(),
        });
    }
    effects.sort_unstable();
    let mut state = Vec::new();
    for (_, op, never) in effects {
        if history[op].action == Action::Get {
            history[op].value = state.clone();
        } else if !never {
            apply(&mut state, history[op].action);
        }
    }
    history.sort_by_key(|op| (op.invoked, op.op));
    history
}

/// Gives one read an answer that another read got, or changes it slightly.
fn tamper(random: &mut Random, history: &mut [OpRecord]) {
    let reads: Vec<usize> = (0..history.len())
        .filter(|&i| history[i].action == Action::Get)
        .collect();
    if reads.is_empty() {
        return;
    }
    let target = reads[random.below(reads.len() as u64) as usize];
    let source = reads[random.below(reads.len() as u64) as usize];
    let mut value = history[source].value.clone();
    match random.below(4) {
        0 => drop(value.pop()),
        1 => value.extend(value.last().copied()),
        2 => value.reverse(),
        _ => {}
    }
    history[target].value = value;
}

#[test]
fn agrees_with_brute_force() {
    let mut random = Random(0x5eed);
    let mut broken = 0;
    for round in 0..20_000 {
        let ops = 2 + random.below(6) as usize;
        let mut history = simulate(&mut random, ops, 3, round % 4 == 0);
        tamper(&mut random, &mut history);
        let expected = naive(&history);
        let found = linearizable(&history);
        assert_eq!(
            found.as_ref().map(|violation| violation.at),
            expected,
            "{history:#?}"
        );
        broken += u32::from(expected.is_some());
    }
    assert!(
        (2_000..18_000).contains(&broken),
        "unbalanced test: {broken} broken histories"
    );
}

#[test]
fn named_requests_are_enough_to_see_the_problem() {
    let mut random = Random(0xacc);
    for _ in 0..5_000 {
        let mut history = simulate(&mut random, 12, 3, false);
        tamper(&mut random, &mut history);
        let Some(violation) = linearizable(&history) else {
            continue;
        };
        let named: Vec<&OpRecord> = history
            .iter()
            .filter(|op| violation.ops.contains(&op.op))
            .collect();
        let last = named.iter().filter_map(|op| op.returned).max();
        assert!(last >= Some(violation.at));
        // Numbers of requests that were left out are erased from the answers.
        let written: Vec<u32> = history
            .iter()
            .filter(|op| op.invoked <= violation.at && !violation.ops.contains(&op.op))
            .filter_map(|op| match op.action {
                Action::Append { value } => Some(value),
                _ => None,
            })
            .collect();
        let mut alone: Vec<OpRecord> = named.into_iter().cloned().collect();
        for op in &mut alone {
            op.value.retain(|value| !written.contains(value));
        }
        assert!(
            linearizable(&alone).is_some(),
            "{violation:#?}\n{history:#?}"
        );
    }
}

#[test]
fn a_real_register_always_passes() {
    let mut random = Random(0xf00d);
    for _ in 0..20_000 {
        let history = simulate(&mut random, 40, 4, false);
        assert_eq!(linearizable(&history), None, "{history:#?}");
    }
}

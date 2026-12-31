use std::collections::BTreeSet;

use model::{Action, OpRecord, Time, Violation};

use crate::explain::explain;

/// Beyond this many explanations for one moment, the search stops and the
/// history counts as fine. Missing a bug is better than inventing one.
const MAX_CONFIGS: usize = 50_000;

/// Looks for an order of the requests in which each takes effect between its
/// start and its answer, and in which every `Get` sees the latest data.
///
/// Returns `None` if there is one. Otherwise the violation is placed at the
/// first answer that no order can explain.
pub fn linearizable(history: &[OpRecord]) -> Option<Violation> {
    let keys: BTreeSet<u8> = history.iter().map(|op| op.key).collect();
    keys.into_iter()
        .filter_map(|key| {
            // Keys are independent of each other, so a history is fine exactly
            // when each key is.
            let ops: Vec<&OpRecord> = history.iter().filter(|op| op.key == key).collect();
            first_impossible(&ops).map(|read| explain(&ops, read))
        })
        .min_by_key(|violation| violation.at)
}

/// One way to explain the answers given so far.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Config {
    /// Open requests that have taken effect, as a set of slots.
    done: u128,
    /// `None` once no later read can see it. All that matters then is which
    /// put comes next, so this merges many configurations into one.
    value: Option<Vec<u32>>,
}

/// A request that has started and not yet been answered.
struct Open<'a> {
    op: &'a OpRecord,
    /// Slots of requests that must take effect first.
    after: u128,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Edge {
    // At equal times a start comes first, so the two requests overlap and
    // either order is allowed.
    Start,
    Answer,
}

/// Position of the first `Get` in `ops` whose answer can't be explained. All
/// `ops` use the same key. A write is always possible at the moment of its
/// answer, so the first impossible answer belongs to a `Get`.
///
/// Walks through time while keeping every configuration that fits the answers
/// so far, and gives a write its effect only when some answer needs it. This is
/// Lowe's "just-in-time" variant of the Wing & Gong search, except that it also
/// looks ahead to the next read and drops configurations that can't lead there.
pub(crate) fn first_impossible(ops: &[&OpRecord]) -> Option<usize> {
    let timeline = timeline(ops);
    let reads = timeline
        .iter()
        .filter(|&&(_, edge, position)| edge == Edge::Answer && ops[position].action == Action::Get)
        .map(|&(_, _, position)| position)
        .rev()
        .collect();
    let mut search = Search {
        ops,
        reads,
        open: Vec::new(),
        configs: vec![Config {
            done: 0,
            value: Some(Vec::new()),
        }],
    };
    for &(_, edge, position) in &timeline {
        // Only reads can fail, so nothing after the last one matters.
        let next_read = *search.reads.last()?;
        match edge {
            Edge::Start => search.start(ops[position])?,
            Edge::Answer => {
                search.answer(ops[position])?;
                if search.configs.is_empty() {
                    return Some(next_read);
                }
                if position == next_read {
                    search.reads.pop();
                }
            }
        }
    }
    None
}

fn timeline(ops: &[&OpRecord]) -> Vec<(Time, Edge, usize)> {
    let mut edges = Vec::with_capacity(ops.len() * 2);
    for (position, op) in ops.iter().enumerate() {
        if op.returned.is_none() && !seen_by_a_read(ops, op) {
            continue;
        }
        edges.push((op.invoked, Edge::Start, position));
        if let Some(returned) = op.returned {
            edges.push((returned, Edge::Answer, position));
        }
    }
    edges.sort_unstable();
    edges
}

/// An unanswered write that no `Get` saw may as well never have happened, and
/// neither did an unanswered `Get`. Skipping them keeps the search small, since
/// each would stay open until the end.
fn seen_by_a_read(ops: &[&OpRecord], op: &OpRecord) -> bool {
    written(op).is_some_and(|value| {
        ops.iter()
            .any(|read| read.returned.is_some() && read.value.contains(&value))
    })
}

/// The number that a write leaves behind.
pub(crate) fn written(op: &OpRecord) -> Option<u32> {
    match op.action {
        Action::Get => None,
        Action::Put { value } | Action::Append { value } => Some(value),
    }
}

struct Search<'a> {
    ops: &'a [&'a OpRecord],
    /// Positions of the reads that are still to be answered, next one last.
    reads: Vec<usize>,
    /// Indexed by slot. Slots are reused once a request is answered.
    open: Vec<Option<Open<'a>>>,
    configs: Vec<Config>,
}

impl<'a> Search<'a> {
    /// Returns `None` if too many requests are open at once.
    fn start(&mut self, op: &'a OpRecord) -> Option<()> {
        let slot = match self.open.iter().position(Option::is_none) {
            Some(slot) => slot,
            None if self.open.len() < 128 => {
                self.open.push(None);
                self.open.len() - 1
            }
            None => return None,
        };
        self.open[slot] = Some(Open {
            op,
            after: self.just_answered(op),
        });
        for config in &mut self.configs {
            settle_reads(&self.open, config);
        }
        Some(())
    }

    /// A client often starts a request at the very moment the last one is
    /// answered. Their times are equal, but the order is still known.
    fn just_answered(&self, op: &OpRecord) -> u128 {
        self.open
            .iter()
            .enumerate()
            .filter_map(|(slot, open)| Some((slot, open.as_ref()?)))
            .filter(|(_, open)| open.op.client == op.client && open.op.returned == Some(op.invoked))
            .fold(0, |slots, (slot, _)| slots | 1 << slot)
    }

    fn slot_of(&self, op: &OpRecord) -> Option<usize> {
        self.open
            .iter()
            .position(|open| open.as_ref().is_some_and(|open| std::ptr::eq(open.op, op)))
    }

    /// Keeps the configurations in which `op` has taken effect and the next
    /// read is still possible. Returns `None` if that is too much work.
    fn answer(&mut self, op: &OpRecord) -> Option<()> {
        let slot = self.slot_of(op)?;
        let bit = 1 << slot;
        let mut configs = self.expand_until(bit)?;
        for config in &mut configs {
            config.done &= !bit;
        }
        configs.sort_unstable();
        configs.dedup();
        self.configs = configs;
        self.open[slot] = None;
        for open in self.open.iter_mut().flatten() {
            open.after &= !bit;
        }
        Some(())
    }

    /// Lets open writes take effect, in every possible order, until the request
    /// in slot `goal` has taken effect too.
    fn expand_until(&mut self, goal: u128) -> Option<Vec<Config>> {
        let next_read = self.ops[*self.reads.last()?];
        let read_slot = self.slot_of(next_read);
        let mut todo = std::mem::take(&mut self.configs);
        let mut seen: BTreeSet<Config> = todo.iter().cloned().collect();
        let mut reached = Vec::new();
        while let Some(config) = todo.pop() {
            let read_is_done = read_slot.is_some_and(|slot| config.done & 1 << slot != 0);
            if !read_is_done && !self.can_become(&config, next_read) {
                continue;
            }
            if config.done & goal != 0 {
                reached.push(config);
                continue;
            }
            for (slot, open) in self.open.iter().enumerate() {
                let Some(open) = open else { continue };
                let read = open.op.action == Action::Get;
                if read || config.done & 1 << slot != 0 || open.after & !config.done != 0 {
                    continue;
                }
                let value = self.still_visible(write(config.value.as_deref(), open.op.action));
                let mut next = Config {
                    done: config.done | 1 << slot,
                    value,
                };
                settle_reads(&self.open, &mut next);
                if seen.insert(next.clone()) {
                    todo.push(next);
                }
            }
            if seen.len() > MAX_CONFIGS {
                return None;
            }
        }
        Some(reached)
    }

    /// Forgets a value that no later read can see. Appends only make it longer
    /// and a put replaces it, so a read can see it only if it begins with it.
    fn still_visible(&self, value: Option<Vec<u32>>) -> Option<Vec<u32>> {
        value.filter(|value| {
            self.reads
                .iter()
                .any(|&read| self.ops[read].value.starts_with(value))
        })
    }

    /// Whether later writes could still turn the value into what `read` saw:
    /// either by adding to it or by starting over with a put.
    fn can_become(&self, config: &Config, read: &OpRecord) -> bool {
        if config
            .value
            .as_ref()
            .is_some_and(|value| read.value.starts_with(value))
        {
            return true;
        }
        let Some(&value) = read.value.first() else {
            return false;
        };
        self.ops
            .iter()
            .filter(|op| op.action == Action::Put { value })
            .any(|put| match self.slot_of(put) {
                Some(slot) => config.done & 1 << slot == 0,
                // Either already answered or not started yet. Letting the first
                // case through costs time but can't change the result.
                None => true,
            })
    }
}

/// Lets every open `Get` that wants exactly this value take effect. A read
/// changes nothing, so there is no reason to wait.
fn settle_reads(open: &[Option<Open>], config: &mut Config) {
    // One read can allow the next, so go on until nothing changes.
    loop {
        let before = config.done;
        for (slot, open) in open.iter().enumerate() {
            let Some(open) = open else { continue };
            let allowed = open.after & !config.done == 0;
            if allowed
                && open.op.action == Action::Get
                && Some(&open.op.value) == config.value.as_ref()
            {
                config.done |= 1 << slot;
            }
        }
        if config.done == before {
            return;
        }
    }
}

fn write(current: Option<&[u32]>, action: Action) -> Option<Vec<u32>> {
    match action {
        Action::Get => current.map(<[u32]>::to_vec),
        Action::Put { value } => Some(vec![value]),
        Action::Append { value } => Some([current?, &[value]].concat()),
    }
}

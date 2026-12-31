use model::{Fate, Fault, FaultKind, NodeId, Status, Time, MS, SECOND};
use sim::{Ctx, Observer, Process, Sim};

const TICK: usize = 0;

/// Node 0 sends a numbered message to node 1 every 10 ms of its own clock and
/// writes each number to disk, but syncs only every tenth.
struct Ticker {
    next: u32,
}

impl Process for Ticker {
    type Msg = u32;
    type Record = u32;
    type Note = (Time, u32);

    fn start(&mut self, ctx: &mut Ctx<'_, Self>) {
        self.next = ctx.disk.records().last().map_or(0, |last| last + 1);
        if ctx.me() == 0 {
            ctx.set_timer(TICK, 10 * MS);
        }
    }

    fn message(&mut self, _: NodeId, msg: u32, ctx: &mut Ctx<'_, Self>) {
        ctx.note((ctx.clock(), msg));
    }

    fn timer(&mut self, _: usize, ctx: &mut Ctx<'_, Self>) {
        ctx.disk.append(self.next);
        if self.next % 10 == 9 {
            ctx.disk.sync();
        }
        ctx.send(1, self.next);
        self.next += 1;
        ctx.set_timer(TICK, 10 * MS);
    }
}

#[derive(Default)]
struct Tape {
    got: Vec<(Time, u32)>,
    sent: Vec<(Time, u32)>,
    fates: Vec<Fate>,
    statuses: Vec<(Time, NodeId, Status)>,
}

impl Observer<Ticker> for Tape {
    fn sent(&mut self, _: u64, _: NodeId, _: NodeId, at: Time, _: Time, msg: &u32) {
        self.sent.push((at, *msg));
    }
    fn landed(&mut self, _: u64, fate: Fate) {
        self.fates.push(fate);
    }
    fn note(&mut self, at: Time, _: NodeId, (_, msg): (Time, u32), _: &Ticker) {
        self.got.push((at, msg));
    }
    fn stepped(&mut self, at: Time, node: NodeId, status: Status, _: &Ticker) {
        self.statuses.push((at, node, status));
    }
}

fn play(kinds: &[(Time, Time, FaultKind)]) -> Tape {
    let faults: Vec<Fault> = kinds
        .iter()
        .map(|(at, until, kind)| Fault {
            at: *at,
            until: *until,
            kind: kind.clone(),
        })
        .collect();
    let mut sim = Sim::new(7, 2, 2, &faults, |_| Ticker { next: 0 }, Tape::default());
    while sim.step(SECOND) {}
    sim.observer
}

#[test]
fn messages_arrive_in_order_of_their_latency_not_of_sending() {
    let slow = FaultKind::Slow {
        from: 0,
        to: 1,
        extra: 200 * MS,
    };
    let tape = play(&[(0, SECOND, slow)]);
    assert!(tape.got.windows(2).any(|pair| pair[0].1 > pair[1].1));
    assert!(tape.got.windows(2).all(|pair| pair[0].0 <= pair[1].0));
}

#[test]
fn a_crash_loses_memory_and_unsynced_writes_only() {
    let tape = play(&[(155 * MS, 200 * MS, FaultKind::Crash { node: 0 })]);
    let restarted_with = tape.sent.iter().find(|(at, _)| *at > 200 * MS).unwrap().1;
    assert!((10..=15).contains(&restarted_with), "{restarted_with}");
    assert!(tape
        .sent
        .iter()
        .all(|(at, _)| !(155 * MS..200 * MS).contains(at)));
}

#[test]
fn messages_to_a_crashed_machine_are_lost() {
    let tape = play(&[(300 * MS, 500 * MS, FaultKind::Crash { node: 1 })]);
    assert!(tape.fates.contains(&Fate::Dead));
    assert!(tape
        .got
        .iter()
        .all(|(at, _)| !(300 * MS..500 * MS).contains(at)));
}

#[test]
fn a_paused_process_catches_up_when_it_resumes() {
    let tape = play(&[(300 * MS, 500 * MS, FaultKind::Pause { node: 1 })]);
    assert!(tape.got.iter().filter(|(at, _)| *at == 500 * MS).count() > 15);
    let mut numbers: Vec<_> = tape.got.iter().map(|(_, msg)| *msg).collect();
    numbers.sort_unstable();
    assert!(
        numbers.windows(2).all(|pair| pair[0] + 1 == pair[1]),
        "nothing is lost"
    );
}

#[test]
fn a_cut_link_blocks_one_direction_and_a_partition_both() {
    let blocked = |kind| play(&[(0, SECOND, kind)]).got.is_empty();
    assert!(blocked(FaultKind::Cut { from: 0, to: 1 }));
    assert!(!blocked(FaultKind::Cut { from: 1, to: 0 }));
    assert!(blocked(FaultKind::Partition { side: vec![1] }));
}

#[test]
fn a_slow_clock_stretches_timers_that_are_already_running() {
    let tape = play(&[(
        105 * MS,
        505 * MS,
        FaultKind::Clock {
            node: 0,
            permille: 500,
        },
    )]);
    let during = tape
        .sent
        .iter()
        .filter(|(at, _)| (105 * MS..505 * MS).contains(at))
        .count();
    assert_eq!(during, 20);
    assert_eq!(
        tape.sent[10].0,
        115 * MS,
        "half of the wait happened at half speed"
    );
}

#[test]
fn overlapping_crashes_keep_the_machine_down_until_the_last_one_ends() {
    let crash = |at, until| (at * MS, until * MS, FaultKind::Crash { node: 0 });
    let tape = play(&[crash(100, 300), crash(200, 400)]);
    let back = tape
        .statuses
        .iter()
        .find(|(at, node, status)| *node == 0 && *at > 100 * MS && *status == Status::Up);
    assert_eq!(back.unwrap().0, 400 * MS);
}

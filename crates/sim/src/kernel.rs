use std::cmp::Reverse;
use std::collections::BinaryHeap;

use model::{Fate, Fault, FaultKind, NodeId, Status, Time, MS};

use crate::{Dice, Disk};

const MIN_LATENCY: Time = 4 * MS;
const MAX_LATENCY: Time = 16 * MS;
const TIMERS: usize = 4;

// First coordinate of every kernel draw, so that two kinds of draw at the same
// moment are independent.
const LATENCY: u64 = 1;
const DROP: u64 = 2;
const DUPLICATE: u64 = 3;
const EXTRA: u64 = 4;
const SURVIVORS: u64 = 5;
const PROCESS: u64 = 6;

/// A program running on one machine. It reacts to events and acts only through
/// [`Ctx`]. It must not keep time, randomness or state anywhere else.
///
/// After a crash the kernel throws the process away and builds a new one, so
/// everything it wants to remember has to be on disk.
pub trait Process {
    type Msg: Clone;
    /// One record on disk.
    type Record;
    /// Facts reported to the observer, invisible to other processes.
    type Note;

    /// Called at time 0 and after each restart, with a fresh `self`.
    fn start(&mut self, ctx: &mut Ctx<'_, Self>);
    fn message(&mut self, from: NodeId, msg: Self::Msg, ctx: &mut Ctx<'_, Self>);
    fn timer(&mut self, timer: usize, ctx: &mut Ctx<'_, Self>);
}

/// Everything a process can see and do while it handles one event.
pub struct Ctx<'a, P: Process + ?Sized> {
    me: NodeId,
    clock: Time,
    dice: Dice,
    draws: u64,
    pub disk: &'a mut Disk<P::Record>,
    actions: &'a mut Vec<Effect<P::Msg, P::Note>>,
}

enum Effect<M, N> {
    Send(NodeId, M),
    Arm(usize, Time),
    Disarm(usize),
    Note(N),
}

impl<P: Process + ?Sized> Ctx<'_, P> {
    pub fn me(&self) -> NodeId {
        self.me
    }

    /// This machine's clock in microseconds. Clocks of different machines
    /// drift apart, and nobody can read the true time.
    pub fn clock(&self) -> Time {
        self.clock
    }

    /// Uniform in `low..=high`.
    pub fn random(&mut self, low: u64, high: u64) -> u64 {
        self.draws += 1;
        self.dice.range(
            &[PROCESS, self.me.into(), self.clock, self.draws],
            low,
            high,
        )
    }

    pub fn send(&mut self, to: NodeId, msg: P::Msg) {
        self.actions.push(Effect::Send(to, msg));
    }

    /// Calls `timer(id)` once this machine's clock has moved by `after`.
    /// Setting a timer again replaces it. `id` is below 4.
    pub fn set_timer(&mut self, id: usize, after: Time) {
        self.actions.push(Effect::Arm(id, after));
    }

    pub fn cancel_timer(&mut self, id: usize) {
        self.actions.push(Effect::Disarm(id));
    }

    pub fn note(&mut self, note: P::Note) {
        self.actions.push(Effect::Note(note));
    }
}

/// Watches a run from outside. No process can tell whether it is there.
pub trait Observer<P: Process> {
    /// `flight` identifies the message in the matching call to `landed`.
    fn sent(
        &mut self,
        _flight: u64,
        _from: NodeId,
        _to: NodeId,
        _at: Time,
        _arrives: Time,
        _msg: &P::Msg,
    ) {
    }
    fn landed(&mut self, _flight: u64, _fate: Fate) {}
    /// Notes of one event arrive in order, before `stepped` for that event.
    fn note(&mut self, _at: Time, _node: NodeId, _note: P::Note, _process: &P) {}
    /// The process handled an event, or its machine changed status.
    fn stepped(&mut self, _at: Time, _node: NodeId, _status: Status, _process: &P) {}
}

struct Machine<P: Process> {
    process: P,
    disk: Disk<P::Record>,
    down: u32,
    paused: u32,
    /// The clock read `clock_base` at `real_base` and has run at `rate` since.
    clock_base: Time,
    real_base: Time,
    rate: u64,
    timers: [Option<Alarm>; TIMERS],
    /// What arrived while the process was frozen.
    backlog: Vec<Input<P::Msg>>,
}

#[derive(Clone, Copy)]
struct Alarm {
    deadline: Time,
    id: u64,
}

impl<P: Process> Machine<P> {
    fn clock(&self, now: Time) -> Time {
        self.clock_base + (now - self.real_base) * self.rate / 1000
    }

    fn real_time_of(&self, deadline: Time, now: Time) -> Time {
        let left = deadline.saturating_sub(self.clock(now));
        now + (left * 1000).div_ceil(self.rate)
    }

    fn status(&self) -> Status {
        match (self.down, self.paused) {
            (0, 0) => Status::Up,
            (0, _) => Status::Paused,
            _ => Status::Down,
        }
    }
}

enum Event<M> {
    Deliver {
        flight: u64,
        from: NodeId,
        to: NodeId,
        msg: M,
    },
    Timer {
        node: NodeId,
        timer: usize,
        id: u64,
    },
    FaultStart(usize),
    FaultEnd(usize),
}

enum Input<M> {
    Message(NodeId, M),
    /// A timer and the alarm that set it off. A newer alarm voids an older one.
    Timer(usize, u64),
}

struct Queued<M> {
    at: Time,
    order: u64,
    event: Event<M>,
}

impl<M> PartialEq for Queued<M> {
    fn eq(&self, other: &Self) -> bool {
        (self.at, self.order) == (other.at, other.order)
    }
}
impl<M> Eq for Queued<M> {}
impl<M> PartialOrd for Queued<M> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<M> Ord for Queued<M> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.at, self.order).cmp(&(other.at, other.order))
    }
}

pub struct Sim<P: Process, F, O> {
    now: Time,
    dice: Dice,
    servers: u8,
    machines: Vec<Machine<P>>,
    build: F,
    faults: Vec<Fault>,
    queue: BinaryHeap<Reverse<Queued<P::Msg>>>,
    order: u64,
    flights: u64,
    alarms: u64,
    /// Messages sent at the current instant, to tell their draws apart.
    burst: (Time, u64),
    actions: Vec<Effect<P::Msg, P::Note>>,
    pub observer: O,
}

impl<P, F, O> Sim<P, F, O>
where
    P: Process,
    F: Fn(NodeId) -> P,
    O: Observer<P>,
{
    /// Machines `0..servers` can be hit by faults. The rest, up to `total`, are
    /// clients.
    pub fn new(seed: u64, servers: u8, total: u8, faults: &[Fault], build: F, observer: O) -> Self {
        let machines = (0..total)
            .map(|id| Machine {
                process: build(id),
                disk: Disk::default(),
                down: 0,
                paused: 0,
                clock_base: 0,
                real_base: 0,
                rate: 1000,
                timers: [None; TIMERS],
                backlog: Vec::new(),
            })
            .collect();
        let mut sim = Sim {
            now: 0,
            dice: Dice::new(seed),
            servers,
            machines,
            build,
            faults: faults.to_vec(),
            queue: BinaryHeap::new(),
            order: 0,
            flights: 0,
            alarms: 0,
            burst: (0, 0),
            actions: Vec::new(),
            observer,
        };
        for index in 0..sim.faults.len() {
            let (at, until) = (sim.faults[index].at, sim.faults[index].until);
            if at < until {
                sim.push(at, Event::FaultStart(index));
                sim.push(until, Event::FaultEnd(index));
            }
        }
        for id in 0..total {
            sim.run_process(id, |process, ctx| process.start(ctx));
        }
        sim
    }

    pub fn now(&self) -> Time {
        self.now
    }

    pub fn process(&self, id: NodeId) -> &P {
        &self.machines[usize::from(id)].process
    }

    /// Handles the next event, if there is one at or before `limit`.
    pub fn step(&mut self, limit: Time) -> bool {
        match self.queue.peek() {
            Some(Reverse(next)) if next.at <= limit => {}
            _ => return false,
        }
        let Some(Reverse(next)) = self.queue.pop() else {
            return false;
        };
        self.now = next.at;
        self.handle(next.event);
        true
    }

    fn push(&mut self, at: Time, event: Event<P::Msg>) {
        self.order += 1;
        self.queue.push(Reverse(Queued {
            at,
            order: self.order,
            event,
        }));
    }

    fn handle(&mut self, event: Event<P::Msg>) {
        match event {
            Event::Deliver {
                flight,
                from,
                to,
                msg,
            } => {
                let down = self.machines[usize::from(to)].down > 0;
                let fate = match (down, self.blocked(from, to)) {
                    (true, _) => Fate::Dead,
                    (false, true) => Fate::Blocked,
                    (false, false) => Fate::Delivered,
                };
                self.observer.landed(flight, fate);
                if fate == Fate::Delivered {
                    self.wake(to, Input::Message(from, msg));
                }
            }
            Event::Timer { node, timer, id } => self.wake(node, Input::Timer(timer, id)),
            Event::FaultStart(index) => match self.faults[index].kind {
                FaultKind::Crash { node } => self.crash(node),
                FaultKind::Pause { node } => {
                    self.machines[usize::from(node)].paused += 1;
                    self.report(node);
                }
                FaultKind::Clock { node, .. } => self.retune(node),
                _ => {}
            },
            Event::FaultEnd(index) => match self.faults[index].kind {
                FaultKind::Crash { node } => self.restart(node),
                FaultKind::Pause { node } => self.resume(node),
                FaultKind::Clock { node, .. } => self.retune(node),
                _ => {}
            },
        }
    }

    /// Hands an input to a process, or keeps it for later if it is frozen.
    fn wake(&mut self, node: NodeId, input: Input<P::Msg>) {
        let machine = &mut self.machines[usize::from(node)];
        if machine.paused > 0 {
            machine.backlog.push(input);
            return;
        }
        match input {
            Input::Message(from, msg) => {
                self.run_process(node, |process, ctx| process.message(from, msg, ctx));
            }
            Input::Timer(timer, id) => {
                let rings = machine.timers[timer].is_some_and(|alarm| alarm.id == id);
                if rings {
                    machine.timers[timer] = None;
                    self.run_process(node, |process, ctx| process.timer(timer, ctx));
                }
            }
        }
    }

    fn crash(&mut self, node: NodeId) {
        let machine = &mut self.machines[usize::from(node)];
        machine.down += 1;
        if machine.down > 1 {
            return;
        }
        let unsynced = machine.disk.unsynced() as u64;
        let survivors = self
            .dice
            .range(&[SURVIVORS, node.into(), self.now], 0, unsynced);
        machine.disk.crash(survivors as usize);
        machine.timers = [None; TIMERS];
        machine.backlog.clear();
        machine.process = (self.build)(node);
        self.report(node);
    }

    fn restart(&mut self, node: NodeId) {
        let machine = &mut self.machines[usize::from(node)];
        machine.down -= 1;
        if machine.down > 0 {
            return;
        }
        self.run_process(node, |process, ctx| process.start(ctx));
    }

    fn resume(&mut self, node: NodeId) {
        let machine = &mut self.machines[usize::from(node)];
        machine.paused -= 1;
        if machine.paused > 0 {
            return;
        }
        let backlog = std::mem::take(&mut machine.backlog);
        self.report(node);
        for input in backlog {
            self.wake(node, input);
        }
    }

    /// Applies a change of clock speed. Alarms are set on the machine's own
    /// clock, so the real moments at which they ring move too.
    fn retune(&mut self, node: NodeId) {
        let now = self.now;
        let rate = self
            .faults
            .iter()
            .filter(|fault| fault.active(now))
            .filter_map(|fault| match fault.kind {
                FaultKind::Clock { node: n, permille } if n == node => {
                    Some(u64::from(permille.max(1)))
                }
                _ => None,
            })
            .next_back()
            .unwrap_or(1000);
        let machine = &mut self.machines[usize::from(node)];
        machine.clock_base = machine.clock(now);
        machine.real_base = now;
        machine.rate = rate;
        for timer in 0..TIMERS {
            if let Some(alarm) = self.machines[usize::from(node)].timers[timer] {
                self.arm(node, timer, alarm.deadline);
            }
        }
    }

    fn arm(&mut self, node: NodeId, timer: usize, deadline: Time) {
        self.alarms += 1;
        let id = self.alarms;
        let machine = &mut self.machines[usize::from(node)];
        machine.timers[timer] = Some(Alarm { deadline, id });
        let at = machine.real_time_of(deadline, self.now);
        self.push(at, Event::Timer { node, timer, id });
    }

    fn report(&mut self, node: NodeId) {
        let machine = &self.machines[usize::from(node)];
        self.observer
            .stepped(self.now, node, machine.status(), &machine.process);
    }

    fn run_process(&mut self, node: NodeId, f: impl FnOnce(&mut P, &mut Ctx<'_, P>)) {
        let mut actions = std::mem::take(&mut self.actions);
        let machine = &mut self.machines[usize::from(node)];
        let clock = machine.clock(self.now);
        let mut ctx = Ctx {
            me: node,
            clock,
            dice: self.dice,
            draws: 0,
            disk: &mut machine.disk,
            actions: &mut actions,
        };
        f(&mut machine.process, &mut ctx);
        for action in actions.drain(..) {
            match action {
                Effect::Send(to, msg) => self.transmit(node, to, msg),
                Effect::Arm(timer, after) => self.arm(node, timer, clock + after),
                Effect::Disarm(timer) => self.machines[usize::from(node)].timers[timer] = None,
                Effect::Note(note) => {
                    self.observer.note(
                        self.now,
                        node,
                        note,
                        &self.machines[usize::from(node)].process,
                    );
                }
            }
        }
        self.actions = actions;
        self.report(node);
    }

    fn transmit(&mut self, from: NodeId, to: NodeId, msg: P::Msg) {
        if self.burst.0 != self.now {
            self.burst = (self.now, 0);
        }
        let place = |kind: u64, nth: u64| [kind, from.into(), to.into(), self.now, nth];
        let nth = self.burst.1;

        let (mut drop, mut duplicate, mut extra) = (0, 0, 0);
        for fault in self.faults.iter().filter(|fault| fault.active(self.now)) {
            match fault.kind {
                FaultKind::Flaky {
                    drop: d,
                    duplicate: c,
                } => {
                    drop = drop.max(d);
                    duplicate = duplicate.max(c);
                }
                FaultKind::Slow {
                    from: f,
                    to: t,
                    extra: e,
                } if (f, t) == (from, to) => extra = extra.max(e),
                _ => {}
            }
        }
        let copies = if self.dice.percent(&place(DUPLICATE, nth), duplicate) {
            2
        } else {
            1
        };
        let lost = self.dice.percent(&place(DROP, nth), drop);
        let blocked = self.blocked(from, to);
        let arrivals: [Time; 2] = std::array::from_fn(|copy| {
            let nth = nth * 2 + copy as u64;
            self.now
                + self
                    .dice
                    .range(&place(LATENCY, nth), MIN_LATENCY, MAX_LATENCY)
                + self.dice.range(&place(EXTRA, nth), 0, extra)
        });
        self.burst.1 += 1;

        for &arrives in &arrivals[..copies] {
            self.flights += 1;
            let flight = self.flights;
            self.observer
                .sent(flight, from, to, self.now, arrives, &msg);
            if blocked {
                self.observer.landed(flight, Fate::Blocked);
            } else if lost {
                self.observer.landed(flight, Fate::Lost);
            } else {
                self.push(
                    arrives,
                    Event::Deliver {
                        flight,
                        from,
                        to,
                        msg: msg.clone(),
                    },
                );
            }
        }
    }

    fn blocked(&self, from: NodeId, to: NodeId) -> bool {
        self.faults
            .iter()
            .filter(|fault| fault.active(self.now))
            .any(|fault| match &fault.kind {
                FaultKind::Partition { side } => {
                    from < self.servers
                        && to < self.servers
                        && side.contains(&from) != side.contains(&to)
                }
                FaultKind::Cut { from: f, to: t } => (*f, *t) == (from, to),
                _ => false,
            })
    }
}

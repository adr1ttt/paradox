//! Prints a run as a timeline that a person can follow.

use model::{Action, FaultKind, NodeId, Recording, Role, Rule, Time, MS};

pub fn print(recording: &Recording) {
    let mut events = timeline(recording);
    if let Some(violation) = &recording.violation {
        println!("Broken rule: {}", rule_name(violation.rule));
        println!("{}\n", violation.message);
        events.retain(|(at, _)| *at <= violation.at);
        events.push((violation.at, "RULE BROKEN".into()));
    } else {
        println!("No rule broken\n");
    }
    for (at, text) in events {
        println!("{:>8.1} ms  {text}", at as f64 / MS as f64);
    }
}

fn timeline(recording: &Recording) -> Vec<(Time, String)> {
    let mut events = Vec::new();
    for fault in &recording.scenario.faults {
        let (start, end) = fault_text(&fault.kind);
        events.push((fault.at, start));
        events.push((fault.until, end));
    }
    let mut roles = vec![Role::Follower; recording.scenario.nodes.into()];
    for frame in &recording.frames {
        let before = std::mem::replace(&mut roles[usize::from(frame.node)], frame.role);
        if before != Role::Leader && frame.role == Role::Leader {
            events.push((
                frame.at,
                format!(
                    "{} becomes leader of term {}",
                    server(frame.node),
                    frame.term
                ),
            ));
        }
    }
    for op in &recording.history {
        let client = format!("C{}", op.client + 1);
        let key = key_name(op.key);
        events.push((
            op.invoked,
            format!("{client} asks: {}", request(&key, op.action)),
        ));
        if let Some(returned) = op.returned {
            let answer = match op.action {
                Action::Get => format!("{client} is told: {key} = {:?}", op.value),
                _ => format!("{client} is told: done, {}", request(&key, op.action)),
            };
            events.push((returned, answer));
        }
    }
    events.sort_by_key(|(at, _)| *at);
    events
}

fn fault_text(kind: &FaultKind) -> (String, String) {
    match kind {
        FaultKind::Crash { node } => (
            format!("{} crashes", server(*node)),
            format!("{} restarts", server(*node)),
        ),
        FaultKind::Pause { node } => (
            format!("{} freezes", server(*node)),
            format!("{} wakes up", server(*node)),
        ),
        FaultKind::Partition { side } => {
            let side: Vec<String> = side.iter().map(|&node| server(node)).collect();
            (
                format!("network splits: {} | the rest", side.join(" ")),
                "network heals".into(),
            )
        }
        FaultKind::Cut { from, to } => {
            let link = format!("{} to {}", server(*from), server(*to));
            (
                format!("link from {link} is cut"),
                format!("link from {link} is back"),
            )
        }
        FaultKind::Slow { from, to, extra } => {
            let link = format!("{} to {}", server(*from), server(*to));
            (
                format!("link from {link} slows down by up to {} ms", extra / MS),
                format!("link from {link} is fast again"),
            )
        }
        FaultKind::Flaky { drop, duplicate } => (
            format!("network loses {drop}% and duplicates {duplicate}% of messages"),
            "network is reliable again".into(),
        ),
        FaultKind::Clock { node, permille } => (
            format!(
                "clock of {} runs at {:.2}x speed",
                server(*node),
                f64::from(*permille) / 1000.0
            ),
            format!("clock of {} is normal again", server(*node)),
        ),
    }
}

fn request(key: &str, action: Action) -> String {
    match action {
        Action::Get => format!("read {key}"),
        Action::Put { value } => format!("set {key} to {value}"),
        Action::Append { value } => format!("append {value} to {key}"),
    }
}

fn server(node: NodeId) -> String {
    format!("S{}", node + 1)
}

fn key_name(key: u8) -> String {
    match key {
        0 => "x".into(),
        1 => "y".into(),
        2 => "z".into(),
        3 => "w".into(),
        _ => format!("k{key}"),
    }
}

pub fn rule_name(rule: Rule) -> &'static str {
    match rule {
        Rule::ElectionSafety => "election safety",
        Rule::LeaderCompleteness => "leader completeness",
        Rule::StateMachineSafety => "state machine safety",
        Rule::Linearizability => "linearizability",
    }
}

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Instant;

use explore::Shrinker;
use model::{Bug, Scenario, Violation};

use crate::{bug_id, report, save, Result};

/// Seeds that a thread takes at a time.
const BLOCK: u64 = 64;

pub fn command(bug: Option<Bug>, seed: u64, runs: u64, out: Option<&Path>) -> Result<()> {
    match bug {
        Some(bug) => println!("Hunting {}: {}\n", bug_id(bug), bug.info().mistake),
        None => println!("Testing the correct implementation\n"),
    }

    let start = Instant::now();
    let Some((scenario, violation)) = first_failure(bug, seed, runs) else {
        println!("No rule broken in {runs} runs ({:.1?})", start.elapsed());
        return Ok(());
    };
    let tried = scenario.seed - seed + 1;
    println!(
        "Found at seed {} after {tried} runs ({:.1?})",
        scenario.seed,
        start.elapsed()
    );

    let start = Instant::now();
    let mut shrinker = Shrinker::new(scenario.clone(), violation.rule);
    while !shrinker.done() {
        shrinker.advance(u64::MAX / 2);
    }
    let small = shrinker.best();
    println!(
        "Shrunk with {} more runs ({:.1?})\n",
        shrinker.runs(),
        start.elapsed()
    );

    println!("{:<12}{:>8}{:>8}", "", "before", "after");
    let row = |label: &str, before: u64, after: u64| println!("{label:<12}{before:>8}{after:>8}");
    row(
        "faults",
        scenario.faults.len() as u64,
        small.faults.len() as u64,
    );
    row(
        "requests",
        scenario.ops.len() as u64,
        small.ops.len() as u64,
    );
    row("servers", scenario.nodes.into(), small.nodes.into());
    row(
        "length, ms",
        scenario.duration / 1000,
        small.duration / 1000,
    );
    println!();
    report::print(&cluster::record(small));

    if let Some(path) = out {
        save(path, &serde_json::to_string_pretty(small)?)?;
        println!("\nReplay it with: paradox replay {}", path.display());
    } else {
        println!("\nAdd --out bug.json to save this scenario and replay it later.");
    }
    Ok(())
}

/// Splits the seeds over all cores and still returns the failure with the
/// lowest seed, so the answer doesn't depend on thread timing.
fn first_failure(bug: Option<Bug>, seed: u64, runs: u64) -> Option<(Scenario, Violation)> {
    let next = AtomicU64::new(0);
    let lowest = AtomicU64::new(u64::MAX);
    let search = || {
        let mut found = None;
        loop {
            let first = next.fetch_add(BLOCK, Ordering::Relaxed);
            if found.is_some() || first >= runs || first > lowest.load(Ordering::Relaxed) {
                return found;
            }
            let hunt = explore::hunt(bug, seed + first, BLOCK.min(runs - first));
            if hunt.found.is_some() {
                lowest.fetch_min(first, Ordering::Relaxed);
                found = hunt.found;
            }
        }
    };
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(search)).collect();
        workers
            .into_iter()
            .filter_map(|worker| worker.join().expect("search thread panicked"))
            .min_by_key(|(scenario, _)| scenario.seed)
    })
}

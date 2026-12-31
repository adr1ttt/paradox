use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use explore::Shrinker;
use model::{Bug, Scenario, Violation};
use serde::Serialize;

use crate::report::rule_name;
use crate::{bug_id, parse_bug, save, Result};

/// Distance between the first seeds of two hunts. Also the most runs that a
/// hunt can make without reusing the seeds of the next one.
const SEEDS_PER_HUNT: u64 = 1_000_000;
/// Seeds that a thread takes at a time in the clean runs.
const BLOCK: u64 = 256;

#[derive(clap::Args)]
pub struct Options {
    /// Measure only this bug. Can be repeated
    #[arg(long = "bug", value_parser = parse_bug)]
    bugs: Vec<Bug>,
    /// Independent hunts for each bug
    #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u64).range(1..))]
    hunts: u64,
    /// Give up on a hunt after this many runs
    #[arg(long, default_value_t = 200_000, value_parser = clap::value_parser!(u64).range(1..=SEEDS_PER_HUNT))]
    max_runs: u64,
    /// Runs of the correct implementation
    #[arg(long, default_value_t = 100_000, value_parser = clap::value_parser!(u64).range(1..=SEEDS_PER_HUNT))]
    clean_runs: u64,
    /// Where the seeds start. Pick a range that the generator wasn't tuned on
    #[arg(long, default_value_t = 5_000_000_000)]
    seed: u64,
    /// Results as JSON. A Markdown table goes next to it
    #[arg(long, default_value = "docs/results.json")]
    out: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Results {
    first_seed: u64,
    threads: usize,
    max_runs_per_hunt: u64,
    bugs: Vec<BugResult>,
    clean: CleanResult,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BugResult {
    bug: Bug,
    hunts: usize,
    found: usize,
    /// Rules that broke, most frequent first.
    rules: Vec<(&'static str, usize)>,
    median_runs: u64,
    p90_runs: u64,
    max_runs: u64,
    median_find_ms: f64,
    /// Faults plus requests.
    median_events_before: u64,
    median_events_after: u64,
    median_shrink_runs: u64,
    median_shrink_ms: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CleanResult {
    runs: u64,
    violations: u64,
    first_failing_seed: Option<u64>,
    seconds: f64,
    runs_per_second: f64,
    events_per_second: f64,
    simulated_hours: f64,
    /// Simulated time divided by real time.
    speedup: f64,
}

struct Catch {
    runs: u64,
    find: Duration,
    rule: &'static str,
    before: u64,
    after: u64,
    shrink_runs: u64,
    shrink: Duration,
}

pub fn command(options: &Options) -> Result<()> {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let clean = clean_runs(options.seed, options.clean_runs, threads);
    let results = Results {
        first_seed: options.seed,
        threads,
        max_runs_per_hunt: options.max_runs,
        bugs: hunt_all(options, threads),
        clean,
    };
    let table = markdown(&results);
    print!("{table}");
    save(
        &options.out,
        &(serde_json::to_string_pretty(&results)? + "\n"),
    )?;
    save(&options.out.with_extension("md"), &table)?;
    Ok(())
}

/// Runs `work(0..count)` on all threads and returns the results in order.
fn parallel<T: Send>(count: u64, threads: usize, work: impl Fn(u64) -> T + Sync) -> Vec<T> {
    let next = AtomicU64::new(0);
    let worker = || {
        let mut results = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            if index >= count {
                return results;
            }
            results.push((index, work(index)));
        }
    };
    let mut results: Vec<(u64, T)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(worker)).collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("worker panicked"))
            .collect()
    });
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

fn hunt_all(options: &Options, threads: usize) -> Vec<BugResult> {
    let bugs = if options.bugs.is_empty() {
        &Bug::ALL[..]
    } else {
        &options.bugs[..]
    };
    let catches = parallel(bugs.len() as u64 * options.hunts, threads, |index| {
        let bug = bugs[(index / options.hunts) as usize];
        // The first range belongs to the clean runs.
        let first_seed = options.seed + (index + 1) * SEEDS_PER_HUNT;
        catch(bug, first_seed, options.max_runs)
    });
    catches
        .chunks(options.hunts as usize)
        .zip(bugs)
        .map(|(catches, &bug)| summarize(bug, catches))
        .collect()
}

fn catch(bug: Bug, first_seed: u64, max_runs: u64) -> Option<Catch> {
    let start = Instant::now();
    let hunt = explore::hunt(Some(bug), first_seed, max_runs);
    let find = start.elapsed();
    let (scenario, violation): (Scenario, Violation) = hunt.found?;

    let start = Instant::now();
    let before = events(&scenario);
    let mut shrinker = Shrinker::new(scenario, violation.rule);
    while !shrinker.done() {
        shrinker.advance(u64::MAX / 2);
    }
    Some(Catch {
        runs: hunt.runs,
        find,
        rule: rule_name(violation.rule),
        before,
        after: events(shrinker.best()),
        shrink_runs: shrinker.runs(),
        shrink: start.elapsed(),
    })
}

fn events(scenario: &Scenario) -> u64 {
    (scenario.faults.len() + scenario.ops.len()) as u64
}

fn summarize(bug: Bug, catches: &[Option<Catch>]) -> BugResult {
    let found: Vec<&Catch> = catches.iter().flatten().collect();
    let sorted = |value: fn(&Catch) -> u64| {
        let mut values: Vec<u64> = found.iter().map(|catch| value(catch)).collect();
        values.sort_unstable();
        values
    };
    let median = |value: fn(&Catch) -> u64| percentile(&sorted(value), 50);
    let runs = sorted(|catch| catch.runs);
    BugResult {
        bug,
        hunts: catches.len(),
        found: found.len(),
        rules: count_rules(&found),
        median_runs: percentile(&runs, 50),
        p90_runs: percentile(&runs, 90),
        max_runs: percentile(&runs, 100),
        median_find_ms: median(|catch| catch.find.as_micros() as u64) as f64 / 1000.0,
        median_events_before: median(|catch| catch.before),
        median_events_after: median(|catch| catch.after),
        median_shrink_runs: median(|catch| catch.shrink_runs),
        median_shrink_ms: median(|catch| catch.shrink.as_micros() as u64) as f64 / 1000.0,
    }
}

fn count_rules(found: &[&Catch]) -> Vec<(&'static str, usize)> {
    let mut rules: Vec<(&str, usize)> = Vec::new();
    for catch in found {
        match rules.iter_mut().find(|(rule, _)| *rule == catch.rule) {
            Some((_, count)) => *count += 1,
            None => rules.push((catch.rule, 1)),
        }
    }
    rules.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    rules
}

/// Nearest-rank percentile of sorted values. 0 if there are none.
fn percentile(sorted: &[u64], percent: usize) -> u64 {
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted.get(rank - 1).copied().unwrap_or(0)
}

fn clean_runs(first_seed: u64, runs: u64, threads: usize) -> CleanResult {
    #[derive(Default)]
    struct Tally {
        violations: u64,
        first_failing_seed: Option<u64>,
        events: u64,
        simulated: u64,
    }
    let start = Instant::now();
    let tallies = parallel(runs.div_ceil(BLOCK), threads, |block| {
        let mut tally = Tally::default();
        for run in block * BLOCK..runs.min((block + 1) * BLOCK) {
            let seed = first_seed + run;
            let outcome = cluster::run(&explore::generate(seed, None));
            tally.events += outcome.events;
            tally.simulated += outcome.ended;
            if outcome.violation.is_some() {
                tally.violations += 1;
                tally.first_failing_seed.get_or_insert(seed);
            }
        }
        tally
    });
    let seconds = start.elapsed().as_secs_f64();
    let simulated = tallies.iter().map(|tally| tally.simulated).sum::<u64>() as f64 / 1e6;
    CleanResult {
        runs,
        violations: tallies.iter().map(|tally| tally.violations).sum(),
        first_failing_seed: tallies.iter().find_map(|tally| tally.first_failing_seed),
        seconds,
        runs_per_second: runs as f64 / seconds,
        events_per_second: tallies.iter().map(|tally| tally.events).sum::<u64>() as f64 / seconds,
        simulated_hours: simulated / 3600.0,
        speedup: simulated / seconds,
    }
}

fn markdown(results: &Results) -> String {
    let mut lines = vec![
        format!(
            "| {:<18} | {:>7} | {:>11} | {:>8} | {:>8} | {:>11} | {:>16} | {:>11} |",
            "Bug",
            "Found",
            "Median runs",
            "p90 runs",
            "Max runs",
            "Median time",
            "Events, shrunk",
            "Shrink runs"
        ),
        format!(
            "| {:-<18} | {:->6}: | {:->10}: | {:->7}: | {:->7}: | {:->10}: | {:->15}: | {:->10}: |",
            "", "", "", "", "", "", "", ""
        ),
    ];
    for bug in &results.bugs {
        lines.push(format!(
            "| {:<18} | {:>7} | {:>11} | {:>8} | {:>8} | {:>11} | {:>16} | {:>11} |",
            bug_id(bug.bug),
            format!("{}/{}", bug.found, bug.hunts),
            bug.median_runs,
            bug.p90_runs,
            bug.max_runs,
            format!("{:.0} ms", bug.median_find_ms),
            format!(
                "{} to {}",
                bug.median_events_before, bug.median_events_after
            ),
            bug.median_shrink_runs,
        ));
    }
    let clean = &results.clean;
    lines.push(String::new());
    lines.push(format!(
        "Correct implementation: {} violations in {} runs, {:.0} simulated hours in {:.0} s.",
        clean.violations, clean.runs, clean.simulated_hours, clean.seconds
    ));
    lines.push(format!(
        "Speed on {} threads: {:.0} runs/s, {:.2} million events/s, {:.0} times faster than real time.",
        results.threads,
        clean.runs_per_second,
        clean.events_per_second / 1e6,
        clean.speedup
    ));
    lines.push(String::new());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_use_the_nearest_rank() {
        let values: Vec<u64> = (1..=20).collect();
        assert_eq!(percentile(&values, 50), 10);
        assert_eq!(percentile(&values, 90), 18);
        assert_eq!(percentile(&values, 100), 20);
        assert_eq!(percentile(&[7], 50), 7);
        assert_eq!(percentile(&[], 50), 0);
    }

    #[test]
    fn parallel_results_keep_their_order() {
        assert_eq!(
            parallel(100, 4, |n| n * n),
            (0..100).map(|n| n * n).collect::<Vec<_>>()
        );
    }
}

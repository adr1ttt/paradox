use std::path::Path;

use crate::{load, report, Result};

pub fn command(file: &Path, times: u32) -> Result<()> {
    let scenario = load(file)?;
    let first = cluster::record(&scenario);
    report::print(&first);

    let expected = serde_json::to_string(&first)?;
    for attempt in 2..=times {
        if serde_json::to_string(&cluster::record(&scenario))? != expected {
            return Err(format!("run {attempt} differs from the first one").into());
        }
    }
    println!(
        "\n{times} runs, all identical: {} messages and {} state changes each",
        first.flights.len(),
        first.frames.len()
    );
    Ok(())
}

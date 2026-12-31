//! The engine as the web page sees it. Structured values cross the border as
//! JSON in the shape of `web/src/types.ts`.

use model::{Bug, Scenario, Violation};
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;

type Result<T> = std::result::Result<T, JsError>;

#[wasm_bindgen]
pub fn bugs() -> Result<String> {
    write(&Bug::ALL.map(Bug::info))
}

#[wasm_bindgen]
pub fn record(scenario: &str) -> Result<String> {
    write(&cluster::record(&read(scenario)?))
}

#[wasm_bindgen]
pub fn generate(seed: f64, bug: Option<String>) -> Result<String> {
    write(&explore::generate(seed as u64, bug_named(bug)?))
}

#[derive(Serialize)]
struct HuntResult {
    runs: u64,
    found: Option<Scenario>,
    violation: Option<Violation>,
}

#[wasm_bindgen]
pub fn hunt(bug: Option<String>, first_seed: f64, runs: u32) -> Result<String> {
    let hunt = explore::hunt(bug_named(bug)?, first_seed as u64, runs.into());
    let (found, violation) = hunt.found.unzip();
    write(&HuntResult {
        runs: hunt.runs,
        found,
        violation,
    })
}

#[wasm_bindgen]
pub struct Shrinker(explore::Shrinker);

#[wasm_bindgen]
impl Shrinker {
    #[wasm_bindgen(constructor)]
    pub fn new(scenario: &str) -> Result<Shrinker> {
        let scenario: Scenario = read(scenario)?;
        let violation = cluster::run(&scenario).violation.ok_or_else(|| {
            JsError::new("This scenario breaks no rule, so there is nothing to shrink.")
        })?;
        Ok(Shrinker(explore::Shrinker::new(scenario, violation.rule)))
    }

    pub fn advance(&mut self, runs: u32) -> Result<Option<String>> {
        self.0
            .advance(runs.into())
            .map(|step| write(&step))
            .transpose()
    }

    pub fn done(&self) -> bool {
        self.0.done()
    }

    pub fn best(&self) -> Result<String> {
        write(self.0.best())
    }
}

fn bug_named(id: Option<String>) -> Result<Option<Bug>> {
    Ok(id.map(|id| serde_json::from_value(id.into())).transpose()?)
}

fn read<T: DeserializeOwned>(json: &str) -> Result<T> {
    Ok(serde_json::from_str(json)?)
}

fn write<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

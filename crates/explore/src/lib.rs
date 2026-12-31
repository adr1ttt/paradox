//! Finds scenarios that break a rule, then cuts them down to what matters.

mod generate;
mod hunt;
mod rng;
mod shrink;

pub use generate::generate;
pub use hunt::{hunt, Hunt};
pub use shrink::{ShrinkStep, Shrinker};

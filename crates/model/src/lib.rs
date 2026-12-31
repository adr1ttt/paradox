//! Types shared by every part of Paradox, and by the web page through JSON.
//!
//! A [`Scenario`] is the complete input of a run. Running the same scenario
//! twice gives the same result down to the last message, so a scenario is also
//! the bug report.

mod bug;
mod recording;
mod scenario;

pub use bug::{Bug, BugInfo};
pub use recording::{
    Fate, Flight, LogCell, MsgKind, NodeFrame, OpRecord, Recording, Role, Rule, Status, StoreCell,
    Violation,
};
pub use scenario::{Action, Command, Fault, FaultKind, Op, Scenario};

/// Servers are numbered from 0. Clients come right after the last server.
pub type NodeId = u8;

/// Virtual time in microseconds since the start of the run.
pub type Time = u64;

pub const MS: Time = 1_000;
pub const SECOND: Time = 1_000_000;

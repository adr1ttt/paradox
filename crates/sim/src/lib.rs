//! A deterministic world for message-passing processes: virtual time, a
//! network, disks, clocks, and the faults that hit them.
//!
//! The kernel knows nothing about Raft. It runs any [`Process`].

mod disk;
mod kernel;
mod rand;

pub use disk::Disk;
pub use kernel::{Ctx, Observer, Process, Sim};
pub use rand::Dice;

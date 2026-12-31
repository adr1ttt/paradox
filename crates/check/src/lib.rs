//! Decides whether a run went wrong.
//!
//! [`Safety`] watches the servers while they run. [`linearizable`] looks only at
//! what the clients saw, so it also catches mistakes that leave every server in
//! agreement.

mod explain;
mod linearizable;
mod names;
mod safety;

pub use linearizable::linearizable;
pub use safety::Safety;

//! Leader leases, the shortcut behind [`Bug::TrustedLease`]. They would be safe
//! if all clocks ran at the same speed.

use super::*;

impl Server {
    pub(super) fn holds_lease(&self, ctx: &Ctx<'_, Machine>) -> bool {
        let confirmed = self.confirmed_round();
        confirmed > 0
            && ctx.clock() < self.leadership.rounds[confirmed as usize - 1] + MIN_ELECTION_TIMEOUT
    }

    /// A server that just heard from a leader promises not to elect another one
    /// until the lease is over.
    pub(super) fn lease_forbids(&self, msg: &Msg, ctx: &Ctx<'_, Machine>) -> bool {
        self.has(Bug::TrustedLease)
            && self.role == Role::Follower
            && matches!(msg, Msg::VoteRequest { .. })
            && ctx.clock() < self.heard_from_leader + MIN_ELECTION_TIMEOUT
    }
}

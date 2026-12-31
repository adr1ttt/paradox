use serde::{Deserialize, Serialize};

/// Mistakes that can be switched on in the Raft implementation. Each one is a
/// small, plausible change to correct code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Bug {
    UnsyncedVote,
    AckBeforeSync,
    StaleLogVote,
    CommitOldTerm,
    ShortQuorum,
    KeepConflict,
    EagerTruncate,
    LocalRead,
    TrustedLease,
    DoubleApply,
    ForgetfulSnapshot,
    BlindCommit,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BugInfo {
    pub id: Bug,
    pub title: &'static str,
    /// What the code does wrong.
    pub mistake: &'static str,
    /// What it takes for the mistake to matter.
    pub consequence: &'static str,
}

impl Bug {
    pub const ALL: [Bug; 12] = [
        Bug::UnsyncedVote,
        Bug::AckBeforeSync,
        Bug::StaleLogVote,
        Bug::CommitOldTerm,
        Bug::ShortQuorum,
        Bug::KeepConflict,
        Bug::EagerTruncate,
        Bug::LocalRead,
        Bug::TrustedLease,
        Bug::DoubleApply,
        Bug::ForgetfulSnapshot,
        Bug::BlindCommit,
    ];

    pub fn info(self) -> BugInfo {
        let (title, mistake, consequence) = match self {
            Bug::UnsyncedVote => (
                "Forgotten vote",
                "A server answers a vote request before its vote is safely on disk.",
                "If it crashes and restarts in the same term, it can vote again and elect a second leader.",
            ),
            Bug::AckBeforeSync => (
                "Early acknowledgement",
                "A follower confirms new entries before they are safely on disk.",
                "The leader counts copies that a crash can still erase, so confirmed data disappears.",
            ),
            Bug::StaleLogVote => (
                "Vote for anyone",
                "A server votes without checking that the candidate's log is up to date.",
                "A server that missed confirmed entries can become leader and overwrite them.",
            ),
            Bug::CommitOldTerm => (
                "Figure 8",
                "A leader commits entries from an earlier term by counting copies.",
                "A later leader can still replace those entries. The Raft paper shows this case in Figure 8.",
            ),
            Bug::ShortQuorum => (
                "Half is enough",
                "A leader commits an entry once half of the servers have it, instead of a majority.",
                "The other half can elect a leader that has never seen the entry.",
            ),
            Bug::KeepConflict => (
                "Kept conflict",
                "A follower keeps an old entry that disagrees with the leader's.",
                "Two servers apply different commands at the same position.",
            ),
            Bug::EagerTruncate => (
                "Late message, short log",
                "A follower cuts its log to match every append message, even an old one that arrives late.",
                "Entries it already confirmed are erased.",
            ),
            Bug::LocalRead => (
                "Stale read",
                "A leader answers reads from its own copy without checking that it is still the leader.",
                "A leader that was cut off keeps serving old data.",
            ),
            Bug::TrustedLease => (
                "Trusted clock",
                "A leader skips the leadership check while its lease lasts, measured on its own clock.",
                "A slow clock makes the lease outlive the leadership.",
            ),
            Bug::DoubleApply => (
                "Applied twice",
                "The store doesn't check whether it already ran a request.",
                "A client that retries after a lost reply changes the data twice.",
            ),
            Bug::ForgetfulSnapshot => (
                "Forgetful snapshot",
                "Snapshots leave out the list of requests that already ran.",
                "After a server restores a snapshot, a retried request runs again.",
            ),
            Bug::BlindCommit => (
                "Blind commit",
                "A follower trusts the leader's commit position without checking that its own entries match that far.",
                "It applies a leftover entry that was never committed.",
            ),
        };
        BugInfo {
            id: self,
            title,
            mistake,
            consequence,
        }
    }
}

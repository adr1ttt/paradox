use check::Safety;
use model::{Action, Command, Rule};

fn put(value: u32) -> Command {
    Command::Op {
        client: 0,
        seq: value,
        key: 0,
        action: Action::Put { value },
    }
}

fn log(terms: &'static [u64]) -> impl Fn(u64) -> Option<u64> {
    move |index| terms.get(index as usize - 1).copied()
}

#[test]
fn one_leader_per_term_is_fine() {
    let mut safety = Safety::new();
    assert_eq!(safety.elected(1, 0, 1, 0, 0, log(&[])), None);
    assert_eq!(safety.elected(2, 1, 2, 0, 0, log(&[])), None);
    assert_eq!(safety.elected(3, 1, 2, 0, 0, log(&[])), None);
}

#[test]
fn two_leaders_in_one_term() {
    let mut safety = Safety::new();
    safety.elected(1, 1, 3, 0, 0, log(&[]));
    let violation = safety.elected(2, 3, 3, 0, 0, log(&[])).unwrap();
    assert_eq!(violation.rule, Rule::ElectionSafety);
    assert_eq!((violation.at, violation.term), (2, Some(3)));
    assert_eq!(violation.nodes, [1, 3]);
    assert_eq!(violation.message, "S2 and S4 both won term 3.");
}

#[test]
fn different_entries_at_one_position() {
    let mut safety = Safety::new();
    assert_eq!(safety.applied(1, 0, 1, 1, 1, put(7)), None);
    assert_eq!(safety.applied(2, 1, 1, 1, 1, put(7)), None);
    let violation = safety.applied(3, 2, 2, 1, 2, put(7)).unwrap();
    assert_eq!(violation.rule, Rule::StateMachineSafety);
    assert_eq!(violation.nodes, [0, 2]);
    assert_eq!(
        violation.message,
        "S1 and S3 applied different entries at position 1."
    );
    assert!(safety.applied(4, 1, 1, 1, 1, put(8)).is_some());
}

#[test]
fn leader_without_a_committed_entry() {
    let mut safety = Safety::new();
    safety.applied(1, 0, 1, 1, 1, put(1));
    safety.applied(1, 0, 1, 2, 1, put(2));

    assert_eq!(safety.elected(2, 1, 2, 2, 0, log(&[1, 1])), None);

    let short = safety.elected(3, 2, 3, 1, 0, log(&[1])).unwrap();
    assert_eq!(short.rule, Rule::LeaderCompleteness);
    assert_eq!((short.term, short.index), (Some(3), Some(2)));
    assert_eq!(
        short.message,
        "S3 won term 3 without entry 2, which S1 had already applied."
    );

    let replaced = safety.elected(4, 2, 4, 2, 0, log(&[1, 3])).unwrap();
    assert_eq!(
        replaced.message,
        "S3 won term 4 with a different entry in place of entry 2, which S1 had already applied."
    );
}

#[test]
fn snapshots_count_as_having_the_entry() {
    let mut safety = Safety::new();
    safety.applied(1, 0, 1, 1, 1, put(1));
    assert_eq!(safety.elected(2, 1, 2, 1, 1, |_| None), None);
}

#[test]
fn slow_election_is_not_blamed_for_later_commits() {
    let mut safety = Safety::new();
    safety.applied(1, 0, 5, 1, 5, put(1));
    assert_eq!(safety.elected(2, 1, 4, 0, 0, log(&[])), None);
    assert_eq!(safety.elected(3, 2, 5, 0, 0, log(&[])), None);
}

#[test]
fn a_lagging_server_can_date_a_commit_earlier() {
    let mut safety = Safety::new();
    safety.applied(1, 0, 5, 1, 2, put(1));
    safety.applied(2, 1, 2, 1, 2, put(1));
    assert!(safety.elected(3, 2, 4, 0, 0, log(&[])).is_some());
}

use check::linearizable;
use model::{Action, OpRecord, Rule, Time};

struct History(Vec<OpRecord>);

impl History {
    fn new() -> Self {
        History(Vec::new())
    }

    fn op(
        mut self,
        client: u8,
        action: Action,
        invoked: Time,
        returned: Option<Time>,
        value: &[u32],
    ) -> Self {
        let op = self.0.len();
        self.0.push(OpRecord {
            op,
            client,
            key: 0,
            action,
            invoked,
            returned,
            value: value.to_vec(),
        });
        self
    }

    fn put(self, client: u8, value: u32, invoked: Time, returned: impl Into<Option<Time>>) -> Self {
        self.op(client, Action::Put { value }, invoked, returned.into(), &[])
    }

    fn append(
        self,
        client: u8,
        value: u32,
        invoked: Time,
        returned: impl Into<Option<Time>>,
    ) -> Self {
        self.op(
            client,
            Action::Append { value },
            invoked,
            returned.into(),
            &[],
        )
    }

    fn get(
        self,
        client: u8,
        invoked: Time,
        returned: impl Into<Option<Time>>,
        value: &[u32],
    ) -> Self {
        self.op(client, Action::Get, invoked, returned.into(), value)
    }

    fn assert_fine(self) {
        assert_eq!(linearizable(&self.0), None);
    }

    fn assert_broken(self, at: Time, ops: &[usize], message: &str) {
        let violation = linearizable(&self.0).expect("should not be linearizable");
        assert_eq!(violation.rule, Rule::Linearizability);
        assert_eq!(
            (
                violation.at,
                violation.ops.as_slice(),
                violation.message.as_str()
            ),
            (at, ops, message)
        );
        assert!(violation.nodes.is_empty());
    }
}

#[test]
fn empty_and_sequential() {
    History::new().assert_fine();
    History::new()
        .get(0, 1, 2, &[])
        .put(0, 1, 3, 4)
        .append(1, 2, 5, 6)
        .get(1, 7, 8, &[1, 2])
        .assert_fine();
}

#[test]
fn overlapping_requests_can_go_either_way() {
    History::new()
        .put(0, 1, 1, 10)
        .get(1, 2, 3, &[1])
        .get(2, 4, 5, &[1])
        .assert_fine();
    History::new()
        .put(0, 1, 1, 10)
        .get(1, 2, 3, &[])
        .get(2, 4, 5, &[1])
        .assert_fine();
    History::new()
        .append(0, 1, 1, 9)
        .append(1, 2, 1, 9)
        .get(2, 10, 11, &[2, 1])
        .assert_fine();
}

#[test]
fn unanswered_write_may_show_up_late_or_never() {
    History::new()
        .put(0, 1, 1, None)
        .get(1, 5, 6, &[])
        .get(1, 90, 95, &[1])
        .assert_fine();
    History::new()
        .put(0, 1, 1, None)
        .get(1, 5, 6, &[])
        .assert_fine();
    History::new()
        .get(0, 1, None, &[])
        .put(1, 1, 2, 3)
        .assert_fine();
}

#[test]
fn stale_read() {
    History::new()
        .put(0, 1, 1, 2)
        .get(2, 3, 4, &[1])
        .put(0, 4, 5, 6)
        .get(1, 7, 8, &[1])
        .get(2, 9, 10, &[4])
        .assert_broken(
            8,
            &[0, 2, 3],
            "C2 read x = [1] after C1's write of x = 4 had finished.",
        );
}

#[test]
fn lost_append() {
    History::new()
        .append(0, 1, 1, 2)
        .append(1, 2, 3, 4)
        .append(0, 3, 5, 6)
        .get(2, 7, 8, &[1, 3])
        .assert_broken(
            8,
            &[1, 3],
            "C3 read x = [1, 3] after C2's append of 2 to x had finished.",
        );
}

#[test]
fn append_applied_twice() {
    History::new()
        .put(0, 5, 1, 2)
        .append(0, 7, 3, 9)
        .get(1, 10, 11, &[5, 7, 7])
        .assert_broken(
            11,
            &[0, 1, 2],
            "C2 read x = [5, 7, 7], but 7 was only written once.",
        );
}

#[test]
fn value_from_nowhere() {
    History::new()
        .put(0, 1, 1, 2)
        .get(1, 3, 4, &[9])
        .assert_broken(4, &[1], "C2 read x = [9], but nobody had written 9.");
    History::new()
        .get(1, 3, 4, &[1])
        .put(0, 1, 5, 6)
        .assert_broken(4, &[0], "C2 read x = [1], but nobody had written 1.");
}

#[test]
fn unanswered_write_seen_and_then_unseen() {
    History::new()
        .put(0, 1, 1, None)
        .get(1, 2, 3, &[1])
        .get(2, 4, 5, &[])
        .assert_broken(
            5,
            &[0, 1, 2],
            "C3 read x = [] after C2 had already read x = [1].",
        );
}

#[test]
fn own_write_is_visible_even_without_a_gap() {
    History::new()
        .put(0, 1, 1, 2)
        .get(0, 2, 3, &[])
        .assert_broken(
            3,
            &[0, 1],
            "C1 read x = [] after C1's write of x = 1 had finished.",
        );
    // For another client, the same times leave the order open.
    History::new()
        .put(0, 1, 1, 2)
        .get(1, 2, 3, &[])
        .assert_fine();
}

#[test]
fn keys_are_separate_and_the_earliest_problem_wins() {
    let mut history = History::new()
        .put(0, 1, 1, 2)
        .get(1, 20, 21, &[])
        .put(0, 2, 3, 4)
        .get(1, 5, 6, &[])
        .0;
    history[2].key = 4;
    history[3].key = 4;
    let violation = linearizable(&history).unwrap();
    assert_eq!((violation.at, violation.ops), (6, vec![2, 3]));
    assert!(violation.message.contains("k4 = 2"));
}

#[test]
fn long_histories_with_many_unanswered_writes() {
    let mut history = History::new();
    for i in 0..300 {
        history = history.append(0, i, u64::from(i) * 10, None);
    }
    history.get(1, 5000, 5001, &[4, 2, 9]).assert_fine();
}

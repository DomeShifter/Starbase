//! Several requests can be under way, and answers come in any order (card 676): only the answer to the
//! newest one counts, and none does once the person has cancelled.

/// The numbers of one kind of request, such as "the picture to insert".
#[derive(Default)]
pub struct Newest {
    last: u64,
    waiting: bool,
}

impl Newest {
    /// A new request goes out: the number its answer has to carry. Earlier ones no longer count.
    pub fn ask(&mut self) -> u64 {
        self.last += 1;
        self.waiting = true;
        self.last
    }

    /// Nobody waits for the answer any more.
    pub fn cancel(&mut self) {
        self.waiting = false;
    }

    /// The newest request has no answer yet.
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// Whether the answer with this number is the one waited for. It is taken once.
    pub fn answered(&mut self, number: u64) -> bool {
        let ours = self.waiting && number == self.last;
        self.waiting &= !ours;
        ours
    }
}

#[cfg(test)]
mod tests {
    use super::Newest;

    #[test]
    fn only_the_newest_answer_counts() {
        let mut n = Newest::default();
        let (first, second) = (n.ask(), n.ask());
        assert!(!n.answered(first), "the first picture comes in late");
        assert!(n.waiting());
        assert!(n.answered(second));
        assert!(!n.waiting() && !n.answered(second), "taken once");
    }

    #[test]
    fn a_cancelled_request_has_no_answer() {
        let mut n = Newest::default();
        let first = n.ask();
        n.cancel();
        assert!(!n.waiting() && !n.answered(first));
        let second = n.ask();
        assert!(!n.answered(first), "nor does it answer the next one");
        assert!(n.answered(second));
    }
}

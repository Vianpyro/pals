use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub opens_at: SystemTime,
    pub closes_at: Option<SystemTime>,
}

impl Window {
    pub fn contains(&self, now: SystemTime) -> bool {
        self.opens_at <= now && self.closes_at.is_none_or(|closes_at| now < closes_at)
    }
}

#[cfg(test)]
mod tests {
    use crate::schedule::fixtures::{at, between, since};

    #[test]
    fn contains_its_opening_instant() {
        assert!(between(10, 20).contains(at(10)));
    }

    #[test]
    fn excludes_instants_before_opening() {
        assert!(!between(10, 20).contains(at(9)));
    }

    #[test]
    fn window_without_closing_never_closes() {
        assert!(!since(10).contains(at(9)));
        assert!(since(10).contains(at(u64::from(u32::MAX))));
    }
}

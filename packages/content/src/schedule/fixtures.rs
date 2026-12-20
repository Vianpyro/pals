use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::Window;
use crate::Activity;

pub(super) fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

pub(super) fn between(opens: u64, closes: u64) -> Window {
    Window {
        opens_at: at(opens),
        closes_at: Some(at(closes)),
    }
}

pub(super) fn since(opens: u64) -> Window {
    Window {
        opens_at: at(opens),
        closes_at: None,
    }
}

pub(crate) fn practice() -> Activity {
    "title = \"Sum\"\n[[slots]]\npool = [\"sum\"]\n"
        .parse()
        .unwrap()
}

pub(super) fn after_close(policy: &str) -> Activity {
    format!("title = \"Sum\"\nafter_close = \"{policy}\"\n[[slots]]\npool = [\"sum\"]\n")
        .parse()
        .unwrap()
}

pub(crate) fn timed(minutes: u32) -> Activity {
    format!("title = \"Quiz\"\nminutes = {minutes}\n[[slots]]\npool = [\"sum\"]\n")
        .parse()
        .unwrap()
}

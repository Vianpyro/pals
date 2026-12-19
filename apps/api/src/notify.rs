//! The queue's changes, passed on to every event stream of this process (ADR-0008)
//! One LISTEN connection per process rather than per stream, because an exam opens hundreds of streams

use std::time::Duration;

use contracts::AccountId;
use sqlx::{PgPool, postgres::PgListener};
use tokio::{sync::broadcast, time};
use uuid::Uuid;

/// A run that was created or changed state, or one of its visible cases that ended, and whose it is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Changed {
    Run {
        id: Uuid,
        author: AccountId,
    },
    Build {
        id: Uuid,
        author: AccountId,
    },
    Case {
        id: Uuid,
        position: u32,
        author: AccountId,
    },
}

impl Changed {
    pub(super) fn author(self) -> AccountId {
        match self {
            Self::Run { author, .. } | Self::Build { author, .. } | Self::Case { author, .. } => {
                author
            }
        }
    }
}

const CAPACITY: usize = 1024;
const RETRY: Duration = Duration::from_secs(1);

pub(super) fn channel() -> broadcast::Sender<Changed> {
    broadcast::channel(CAPACITY).0
}

/// Passes on the queue's notifications for as long as the process runs
pub(super) async fn forward(pool: PgPool, changes: broadcast::Sender<Changed>) {
    loop {
        if let Err(error) = listen(&pool, &changes).await {
            eprintln!("api: changes: {error}");
        }
        time::sleep(RETRY).await;
    }
}

async fn listen(pool: &PgPool, changes: &broadcast::Sender<Changed>) -> sqlx::Result<()> {
    let mut listener = PgListener::connect_with(pool).await?;
    listener.listen_all(["runs", "builds", "cases"]).await?;

    loop {
        let notification = listener.recv().await?;

        match parse(notification.channel(), notification.payload()) {
            Some(change) => drop(changes.send(change)),
            None => eprintln!("api: changes: unreadable notification"),
        }
    }
}

// "<run id> <author>" on runs, "<run id> <position> <author>" on cases,
// as `db/migrations/0009_run_events.sql` writes them
fn parse(channel: &str, payload: &str) -> Option<Changed> {
    match channel {
        "runs" => parse_run(payload).map(|(id, author)| Changed::Run { id, author }),
        "builds" => parse_run(payload).map(|(id, author)| Changed::Build { id, author }),
        "cases" => parse_case(payload),
        _ => None,
    }
}

fn parse_run(payload: &str) -> Option<(Uuid, AccountId)> {
    let (id, author) = payload.split_once(' ')?;
    Some((id.parse().ok()?, parse_author(author)?))
}

fn parse_author(author: &str) -> Option<AccountId> {
    author.parse::<Uuid>().ok().map(AccountId::from)
}

fn parse_case(payload: &str) -> Option<Changed> {
    let mut parts = payload.splitn(3, ' ');
    Some(Changed::Case {
        id: parts.next()?.parse().ok()?,
        position: parts.next()?.parse().ok()?,
        author: parse_author(parts.next()?)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0193a5e0-0000-7000-8000-000000000000";
    const AUTHOR: &str = "0193a5e0-0000-7000-8000-000000000001";

    fn author() -> AccountId {
        AUTHOR.parse::<Uuid>().unwrap().into()
    }

    #[test]
    fn reads_a_run() {
        assert_eq!(
            parse("runs", &format!("{ID} {AUTHOR}")),
            Some(Changed::Run {
                id: ID.parse().unwrap(),
                author: author()
            })
        );
    }

    #[test]
    fn reads_a_build() {
        assert_eq!(
            parse("builds", &format!("{ID} {AUTHOR}")),
            Some(Changed::Build {
                id: ID.parse().unwrap(),
                author: author()
            })
        );
    }

    #[test]
    fn reads_a_case() {
        assert_eq!(
            parse("cases", &format!("{ID} 3 {AUTHOR}")),
            Some(Changed::Case {
                id: ID.parse().unwrap(),
                position: 3,
                author: author()
            })
        );
    }

    #[test]
    fn an_unreadable_payload_is_none() {
        assert_eq!(parse("runs", &format!("not-a-uuid {AUTHOR}")), None);
        assert_eq!(parse("runs", &format!("{ID} etudiant1")), None);
        assert_eq!(parse("runs", ID), None);
        assert_eq!(parse("builds", ID), None);
        assert_eq!(parse("cases", &format!("{ID} -1 {AUTHOR}")), None);
        assert_eq!(parse("cases", &format!("{ID} 3")), None);
        assert_eq!(parse("elsewhere", &format!("{ID} {AUTHOR}")), None);
    }
}

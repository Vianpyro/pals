//! Creating a space with its roles (ADR-0049)

use contracts::{Id, LdapSubject, ProviderSlug, Subject};
use sqlx::PgPool;

use super::accounts::{self, IdentityKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "capability", rename_all = "snake_case")]
pub(super) enum Capability {
    Run,
    ViewResults,
    ViewPrivateContent,
    ViewAccommodations,
    ManageAccommodations,
    ManageSchedules,
    ManageSources,
    ManageMembers,
    ManageRoles,
    Rejudge,
    AllGroups,
}

impl From<Capability> for contracts::Capability {
    fn from(capability: Capability) -> Self {
        match capability {
            Capability::Run => Self::Run,
            Capability::ViewResults => Self::ViewResults,
            Capability::ViewPrivateContent => Self::ViewPrivateContent,
            Capability::ViewAccommodations => Self::ViewAccommodations,
            Capability::ManageAccommodations => Self::ManageAccommodations,
            Capability::ManageSchedules => Self::ManageSchedules,
            Capability::ManageSources => Self::ManageSources,
            Capability::ManageMembers => Self::ManageMembers,
            Capability::ManageRoles => Self::ManageRoles,
            Capability::Rejudge => Self::Rejudge,
            Capability::AllGroups => Self::AllGroups,
        }
    }
}

/// What a role allows beyond the one ranked just below it
struct Preset {
    role: &'static str,
    adds: &'static [Capability],
}

/// The role a new offering starts with, lowest rank first
const OFFERING: [Preset; 4] = {
    use Capability::*;
    [
        Preset {
            role: "student",
            adds: &[Run],
        },
        Preset {
            role: "ta",
            adds: &[ViewResults],
        },
        Preset {
            role: "instructor",
            adds: &[
                ViewPrivateContent,
                ViewAccommodations,
                ManageAccommodations,
                ManageSchedules,
                ManageSources,
                ManageMembers,
                Rejudge,
            ],
        },
        Preset {
            role: "coordinator",
            adds: &[ManageRoles, AllGroups],
        },
    ]
};

pub(super) struct Offering {
    pub(super) id: Id,
    pub(super) course: Id,
    pub(super) term: Id,
    pub(super) owner: LdapSubject,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Creation {
    Created,
    Existing,
}

pub(super) async fn create_offering(
    pool: &PgPool,
    provider: &ProviderSlug,
    offering: &Offering,
) -> sqlx::Result<Creation> {
    let mut transaction = pool.begin().await?;
    let owner = IdentityKey {
        provider: provider.clone(),
        subject: Subject::Ldap(offering.owner.clone()),
    };
    let owner = accounts::find_or_create(&mut transaction, &owner).await?;

    let inserted = sqlx::query!(
        r#"
            INSERT INTO spaces (id, course, term, owner)
            VALUES ($1::text, $2::text, $3::text, $4)
            ON CONFLICT (id) DO NOTHING
        "#,
        offering.id.as_str(),
        offering.course.as_str(),
        offering.term.as_str(),
        owner.uuid()
    )
    .execute(&mut *transaction)
    .await?;
    if inserted.rows_affected() == 0 {
        return Ok(Creation::Existing);
    }

    let mut capabilities = Vec::new();
    for (rank, preset) in (1..).zip(&OFFERING) {
        capabilities.extend_from_slice(preset.adds);
        sqlx::query!(
            r#"
                WITH created AS (
                    INSERT INTO roles (space, name, rank) VALUES ($1::text, $2::text, $3)
                    RETURNING space, name
                )
                INSERT INTO role_capabilities (space, role, capability)
                SELECT created.space, created.name, granted.capability
                FROM created, unnest($4::capability[]) AS granted (capability)
            "#,
            offering.id.as_str(),
            preset.role,
            rank,
            &capabilities as &[Capability]
        )
        .execute(&mut *transaction)
        .await?;
    }

    transaction.commit().await?;
    Ok(Creation::Created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{account, provider};
    use sqlx::types::Uuid;
    use std::collections::BTreeSet;

    fn log200(owner: &str) -> Offering {
        Offering {
            id: "log200-a26".parse().unwrap(),
            course: "log200".parse().unwrap(),
            term: "a26".parse().unwrap(),
            owner: owner.parse().unwrap(),
        }
    }

    async fn capabilities(pool: &PgPool, role: &str) -> BTreeSet<String> {
        sqlx::query_scalar("SELECT capability::text FROM role_capabilities WHERE role = $1")
            .bind(role)
            .fetch_all(pool)
            .await
            .unwrap()
            .into_iter()
            .collect()
    }

    async fn count(pool: &PgPool, query: &'static str) -> i64 {
        sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn offering_gets_ranked_roles(pool: PgPool) {
        let creation = create_offering(&pool, &provider(&pool).await, &log200("enseignant1")).await;
        assert_eq!(creation.unwrap(), Creation::Created);
        let roles: Vec<(String, i32)> =
            sqlx::query_as("SELECT name::text, rank FROM roles ORDER BY rank")
                .fetch_all(&pool)
                .await
                .unwrap();
        let expected = [
            ("student", 1),
            ("ta", 2),
            ("instructor", 3),
            ("coordinator", 4),
        ];
        assert_eq!(roles, expected.map(|(name, rank)| (name.to_owned(), rank)));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn owner_is_recorded(pool: PgPool) {
        create_offering(&pool, &provider(&pool).await, &log200("enseignant1"))
            .await
            .unwrap();
        let owner: Uuid = sqlx::query_scalar("SELECT owner FROM spaces")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(owner, account(&pool, "enseignant1").await.uuid());
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn staff_see_what_they_need(pool: PgPool) {
        create_offering(&pool, &provider(&pool).await, &log200("enseignant1"))
            .await
            .unwrap();
        assert_eq!(
            capabilities(&pool, "student").await,
            ["run"].map(str::to_owned).into()
        );
        assert_eq!(
            capabilities(&pool, "ta").await,
            ["run", "view_results"].map(str::to_owned).into()
        );
        let instructor = capabilities(&pool, "instructor").await;
        assert!(instructor.contains("view_private_content"));
        assert!(!instructor.contains("all_groups"));
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn coordinator_holds_whole_catalog(pool: PgPool) {
        create_offering(&pool, &provider(&pool).await, &log200("enseignant1"))
            .await
            .unwrap();
        let catalog: Vec<String> =
            sqlx::query_scalar("SELECT unnest(enum_range(NULL::capability))::text")
                .fetch_all(&pool)
                .await
                .unwrap();
        let catalog: BTreeSet<_> = catalog.into_iter().collect();
        assert_eq!(capabilities(&pool, "coordinator").await, catalog);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn second_creation_changes_nothing(pool: PgPool) {
        create_offering(&pool, &provider(&pool).await, &log200("enseignant1"))
            .await
            .unwrap();
        let again = create_offering(&pool, &provider(&pool).await, &log200("enseignant2")).await;
        assert_eq!(again.unwrap(), Creation::Existing);
        assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
        assert_eq!(count(&pool, "SELECT count(*) FROM roles").await, 4);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn term_has_one_space(pool: PgPool) {
        create_offering(&pool, &provider(&pool).await, &log200("enseignant1"))
            .await
            .unwrap();
        let copy = Offering {
            id: "log200-copy".parse().unwrap(),
            ..log200("enseignant2")
        };
        create_offering(&pool, &provider(&pool).await, &copy)
            .await
            .unwrap_err();
        assert_eq!(count(&pool, "SELECT count(*) FROM spaces").await, 1);
        assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
    }
}

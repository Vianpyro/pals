//! Creating a space with its roles, and listing the spaces of an account (ADR-0049)

use axum::{Json, extract::State, http::StatusCode};
use content::Title;
use contracts::{Id, InvalidId, SpaceEntry};
use sqlx::PgPool;

use super::{
    accounts::{self, IdentityKey},
    runs::internal_error,
    session::Session,
};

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
    pub(super) title: Title,
    pub(super) owner: IdentityKey,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Creation {
    Created,
    Existing,
}

pub(super) async fn create_offering(pool: &PgPool, offering: &Offering) -> sqlx::Result<Creation> {
    let mut transaction = pool.begin().await?;
    let owner = accounts::find_or_create(&mut transaction, &offering.owner).await?;

    let inserted = sqlx::query!(
        r#"
            INSERT INTO spaces (id, course, term, title, owner)
            VALUES ($1::text, $2::text, $3::text, $4, $5)
            ON CONFLICT (id) DO NOTHING
        "#,
        offering.id.as_str(),
        offering.course.as_str(),
        offering.term.as_str(),
        String::from(offering.title.clone()),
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

/// Every space the account owns or holds a role in, each once, for its home page
pub(super) async fn listed(
    session: Session,
    State(pool): State<PgPool>,
) -> Result<Json<Vec<SpaceEntry>>, StatusCode> {
    let rows = sqlx::query!(
        r#"
            SELECT id::text AS "id!", course::text AS "course!", term::text AS "term!", title
            FROM spaces
            WHERE owner = $1
                OR EXISTS (SELECT FROM member_roles WHERE space = spaces.id AND account = $1)
            ORDER BY course, term
        "#,
        session.account.uuid()
    )
    .fetch_all(&pool)
    .await
    .map_err(|error| internal_error("spaces", error))?;

    let entries = rows
        .into_iter()
        .map(|row| {
            Ok(SpaceEntry {
                id: row.id.try_into()?,
                course: row.course.try_into()?,
                term: row.term.try_into()?,
                title: row.title,
            })
        })
        .collect::<Result<_, InvalidId>>()
        .map_err(|error| internal_error("spaces", error))?;
    Ok(Json(entries))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        directory::Directory,
        fixtures::{self, account, key, provider},
        notify, session,
    };
    use axum::{
        body::{self, Body},
        http::{Request, StatusCode, header},
    };
    use sqlx::types::Uuid;
    use std::{collections::BTreeSet, path::PathBuf};
    use tower::ServiceExt;

    fn log200(owner: &str) -> Offering {
        Offering {
            id: "log200-a26".parse().unwrap(),
            course: "log200".parse().unwrap(),
            term: "a26".parse().unwrap(),
            title: "Structures de données et algorithmes"
                .to_owned()
                .try_into()
                .unwrap(),
            owner: key(owner),
        }
    }

    async fn create(pool: &PgPool, owner: &str) -> sqlx::Result<Creation> {
        provider(pool).await;
        create_offering(pool, &log200(owner)).await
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
        let creation = create(&pool, "enseignant1").await;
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
        create(&pool, "enseignant1").await.unwrap();
        let owner: Uuid = sqlx::query_scalar("SELECT owner FROM spaces")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(owner, account(&pool, "enseignant1").await.uuid());
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn title_is_recorded(pool: PgPool) {
        create(&pool, "enseignant1").await.unwrap();
        let title: String = sqlx::query_scalar("SELECT title FROM spaces")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(title, "Structures de données et algorithmes");
    }

    async fn listed(pool: &PgPool, cookie: Option<String>) -> (StatusCode, String) {
        let mut request = Request::get("/spaces");
        if let Some(token) = cookie {
            request = request.header(header::COOKIE, format!("{}={token}", session::COOKIE));
        }
        let router = crate::app(
            pool.clone(),
            fixtures::ldap_only(Some(Directory::unreachable())),
            PathBuf::new(),
            notify::channel(),
        );
        let response = router
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn member(pool: &PgPool, space: &str, person: &str, role: &str) {
        sqlx::query("INSERT INTO member_roles VALUES ($1, $2, $3)")
            .bind(space)
            .bind(account(pool, person).await.uuid())
            .bind(role)
            .execute(pool)
            .await
            .unwrap();
    }

    const LOG121: &str =
        r#"{"id":"log121","course":"log121","term":"a26","title":"Conception orientée objet"}"#;
    const LOG200: &str = r#"{"id":"log200","course":"log200","term":"a26","title":"Structures de données et algorithmes"}"#;
    const LOG201: &str =
        r#"{"id":"log201","course":"log201","term":"a26","title":"Programmation avancée"}"#;

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn member_lists_each_space_once(pool: PgPool) {
        member(&pool, "log200", "tina", "student").await;
        member(&pool, "log200", "tina", "ta").await;
        member(&pool, "log121", "tina", "student").await;
        let token = fixtures::token(&pool, "tina").await;
        assert_eq!(
            listed(&pool, Some(token)).await,
            (StatusCode::OK, format!("[{LOG121},{LOG200}]"))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn owner_lists_owned_spaces(pool: PgPool) {
        let token = fixtures::owner_token(&pool).await;
        assert_eq!(
            listed(&pool, Some(token)).await,
            (StatusCode::OK, format!("[{LOG121},{LOG200},{LOG201}]"))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn stranger_lists_nothing(pool: PgPool) {
        let token = fixtures::token(&pool, "alice").await;
        assert_eq!(
            listed(&pool, Some(token)).await,
            (StatusCode::OK, "[]".to_owned())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn signed_out_lists_nothing(pool: PgPool) {
        assert_eq!(listed(&pool, None).await.0, StatusCode::UNAUTHORIZED);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn staff_see_what_they_need(pool: PgPool) {
        create(&pool, "enseignant1").await.unwrap();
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
        create(&pool, "enseignant1").await.unwrap();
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
        create(&pool, "enseignant1").await.unwrap();
        let again = create(&pool, "enseignant2").await;
        assert_eq!(again.unwrap(), Creation::Existing);
        assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
        assert_eq!(count(&pool, "SELECT count(*) FROM roles").await, 4);
    }

    #[sqlx::test(migrations = "../../db/migrations")]
    #[ignore = "needs PostgreSQL"]
    async fn term_has_one_space(pool: PgPool) {
        create(&pool, "enseignant1").await.unwrap();
        let copy = Offering {
            id: "log200-copy".parse().unwrap(),
            ..log200("enseignant2")
        };
        create_offering(&pool, &copy).await.unwrap_err();
        assert_eq!(count(&pool, "SELECT count(*) FROM spaces").await, 1);
        assert_eq!(count(&pool, "SELECT count(*) FROM accounts").await, 1);
    }
}

//! An activity's grades, for the staff reading its results (ADR-0044, ADR-0049)

use std::{
    collections::{HashMap, hash_map::Entry},
    error::Error,
    io, path,
    sync::Arc,
};

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderName, StatusCode, header},
};
use content::{Activity, Final, Release, Revision};
use contracts::{AccountId, Id, Identity, Invitation, InvitationStatus, ResultRow, StudentGrade};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    export::Export,
    gate::{self, ActivityKey},
    providers::Protocol,
    runs::{JobState, internal_error},
    schedule,
    session::Session,
    sittings,
    spaces::Capability,
};

/// A member the activity grades, if their schedule seats them
struct Member {
    account: AccountId,
    identity: Identity,
    group: Option<Id>,
}

pub(super) async fn results(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path(key): Path<ActivityKey>,
) -> Result<Json<Vec<ResultRow>>, StatusCode> {
    grades(&pool, &courses, &session, &key).await.map(Json)
}

/// The grades as a file to download, in the format `E` writes
pub(super) async fn download<E: Export>(
    session: Session,
    State(pool): State<PgPool>,
    State(courses): State<Arc<path::Path>>,
    Path(key): Path<ActivityKey>,
) -> Result<([(HeaderName, String); 2], String), StatusCode> {
    let grades = grades(&pool, &courses, &session, &key).await?;
    // Safe in a header: identifiers hold only [a-z0-9-] (ADR-0023)
    let file = format!(
        "attachment; filename=\"{}-{}.{}\"",
        key.space.as_str(),
        key.activity.as_str(),
        E::EXTENSION
    );
    Ok((
        [
            (header::CONTENT_TYPE, E::CONTENT_TYPE.to_owned()),
            (header::CONTENT_DISPOSITION, file),
        ],
        E::write(&grades),
    ))
}

async fn grades(
    pool: &PgPool,
    courses: &path::Path,
    session: &Session,
    key: &ActivityKey,
) -> Result<Vec<ResultRow>, StatusCode> {
    let (space, id) = (&key.space, &key.activity);
    let course_dir = gate::course_dir(
        pool,
        courses,
        space,
        session.account,
        Capability::ViewResults,
    )
    .await?;
    let internal = |error: sqlx::Error| internal_error("results", error);
    let members = members(pool, space, session.account)
        .await
        .map_err(internal)?;
    let accounts: Vec<AccountId> = members.iter().map(|member| member.account).collect();
    let schedules = schedule::windows(pool, space, id, &accounts)
        .await
        .map_err(internal)?;
    let pins = sittings::pins(pool, space, id).await.map_err(internal)?;
    let mut finals = finals(pool, space, id, &accounts).await.map_err(internal)?;
    let active = Release::active(&course_dir).map_err(gate::status_of)?;

    let mut activities = HashMap::new();
    let mut grades = Vec::with_capacity(members.len());
    for member in members {
        // The schedule says for whom: no window, no sitting to grade (ADR-0044)
        let Some(seat) = schedules[&member.account].seat(space, id, member.account) else {
            continue;
        };
        let release = pins.release(seat.sitting).unwrap_or(active.revision());
        let activity = read(&mut activities, &course_dir, id, release).map_err(gate::status_of)?;
        let mut own = finals.remove(&member.account).unwrap_or_default();
        let grade = activity.grade(seat, |exercise| {
            own.remove(exercise).unwrap_or(Final::Missing)
        });
        grades.push(ResultRow::Member(StudentGrade {
            identity: member.identity,
            group: member.group,
            grade,
        }));
    }
    let invited = invitations(pool, space, id, session.account)
        .await
        .map_err(internal)?;
    grades.extend(invited.into_iter().map(ResultRow::Invited));

    Ok(grades)
}

fn read<'c>(
    activities: &'c mut HashMap<Revision, Activity>,
    course_dir: &path::Path,
    id: &Id,
    release: &Revision,
) -> io::Result<&'c Activity> {
    match activities.entry(release.clone()) {
        Entry::Occupied(entry) => Ok(entry.into_mut()),
        Entry::Vacant(entry) => {
            let activity = content::activity(&Release::at(course_dir, release.clone()), id)?;
            Ok(entry.insert(activity))
        }
    }
}

/// Who runs without reading results, in the holder's group or its subgroups unless they reach every group (ADR-0049)
async fn members(pool: &PgPool, space: &Id, holder: AccountId) -> sqlx::Result<Vec<Member>> {
    let rows = sqlx::query!(
        r#"
            SELECT
                members.account AS "account!",
                identities.provider::text AS "provider!",
                identities.protocol AS "protocol!: Protocol",
                identities.subject,
                identities.name,
                identities.email,
                group_members.group_id::text AS "group"
            FROM (SELECT DISTINCT account FROM member_roles WHERE space = $1::text) AS members
            JOIN identities ON identities.account = members.account
            LEFT JOIN group_members ON group_members.space = $1::text AND group_members.account = members.account
            LEFT JOIN groups ON groups.space = $1::text AND groups.id = group_members.group_id
            WHERE holds($1, members.account, 'run') AND NOT holds($1, members.account, 'view_results')
                AND (holds($1, $2, 'all_groups') OR (
                    SELECT holder.group_id FROM group_members AS holder
                    WHERE holder.space = $1::text AND holder.account = $2
                ) IN (group_members.group_id, groups.parent))
            ORDER BY identities.provider, identities.subject
        "#,
        space.as_str(),
        holder.uuid()
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            let subject = row.protocol.subject(&row.subject);
            Ok(Member {
                account: row.account.into(),
                identity: Identity {
                    provider: row.provider.parse().map_err(invalid)?,
                    subject: subject
                        .ok_or_else(|| sqlx::Error::Decode("invalid subject".into()))?,
                    name: row.name,
                    email: row
                        .email
                        .map(|email| email.parse())
                        .transpose()
                        .map_err(invalid)?,
                },
                group: row
                    .group
                    .map(|group| group.parse())
                    .transpose()
                    .map_err(invalid)?,
            })
        })
        .collect()
}

/// Who a roster names by an email no one has signed in with yet, as a student of the space. Only a
/// holder of every group reads them, and only where a member in no group would sit the activity.
async fn invitations(
    pool: &PgPool,
    space: &Id,
    activity: &Id,
    holder: AccountId,
) -> sqlx::Result<Vec<Invitation>> {
    let rows = sqlx::query!(
        r#"
            SELECT
                pending.provider::text AS "provider!",
                pending.email,
                (SELECT count(*) FROM identities
                    WHERE identities.provider = pending.provider AND identities.email = pending.email) > 1
                    AS "conflict!"
            FROM pending_enrollments AS pending
            WHERE pending.space = $1::text
                AND EXISTS (SELECT FROM role_capabilities AS granted
                    WHERE granted.space = $1::text AND granted.role = pending.role AND granted.capability = 'run')
                AND NOT EXISTS (SELECT FROM role_capabilities AS granted
                    WHERE granted.space = $1::text AND granted.role = pending.role AND granted.capability = 'view_results')
                AND holds($1, $3, 'all_groups')
                AND EXISTS (SELECT FROM schedules
                    WHERE schedules.space = $1::text AND schedules.activity = $2::text
                        AND schedules.group_id IS NULL AND schedules.account IS NULL)
            ORDER BY pending.provider, pending.email
        "#,
        space.as_str(),
        activity.as_str(),
        holder.uuid()
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(Invitation {
                provider: row.provider.parse().map_err(invalid)?,
                email: row.email.parse().map_err(invalid)?,
                status: if row.conflict {
                    InvitationStatus::Conflict
                } else {
                    InvitationStatus::NotJoined
                },
            })
        })
        .collect()
}

/// Each student's final of each exercise; a judgeable draft becomes one at the close (ADR-0040)
async fn finals(
    pool: &PgPool,
    space: &Id,
    activity: &Id,
    students: &[AccountId],
) -> sqlx::Result<HashMap<AccountId, HashMap<Id, Final>>> {
    let ids: Vec<Uuid> = students.iter().map(|student| student.uuid()).collect();
    let jobs = sqlx::query!(
        r#"
            SELECT
                id,
                author,
                exercise::text AS "exercise!",
                state AS "state: JobState",
                result->'cases' <@ '["passed"]' AS passed,
                (result->>'score')::smallint AS score
            FROM jobs
            WHERE kind = 'final' AND space = $1::text AND activity = $2::text AND author = ANY($3)
        "#,
        space.as_str(),
        activity.as_str(),
        &ids
    )
    .fetch_all(pool)
    .await?;

    let mut finals: HashMap<AccountId, HashMap<Id, Final>> = HashMap::new();
    for job in jobs {
        let final_ = final_of(job.state, job.passed, job.score)
            .ok_or_else(|| sqlx::Error::Decode(format!("final {} is unreadable", job.id).into()))?;
        finals
            .entry(job.author.into())
            .or_default()
            .insert(job.exercise.parse().map_err(invalid)?, final_);
    }

    let drafts = sqlx::query!(
        r#"
            SELECT author, exercise::text AS "exercise!"
            FROM drafts
            WHERE space = $1::text AND activity = $2::text AND author = ANY($3) AND judgeable(work)
        "#,
        space.as_str(),
        activity.as_str(),
        &ids
    )
    .fetch_all(pool)
    .await?;
    for draft in drafts {
        finals
            .entry(draft.author.into())
            .or_default()
            .entry(draft.exercise.parse().map_err(invalid)?)
            .or_insert(Final::Pending);
    }

    Ok(finals)
}

/// None for a state no final reaches, or a done one without its result: a broken database is a 500
fn final_of(state: JobState, passed: Option<bool>, score: Option<i16>) -> Option<Final> {
    match (state, passed, score) {
        (JobState::Waiting | JobState::Running, _, _) => Some(Final::Pending),
        (JobState::Failed, _, _) => Some(Final::Failed),
        (JobState::Done, Some(passed), None) => Some(Final::Judged { passed }),
        (JobState::Done, None, Some(score)) => u8::try_from(score)
            .ok()
            .filter(|score| *score <= 100)
            .map(Final::Scored),
        _ => None,
    }
}

fn invalid(error: impl Error + Send + Sync + 'static) -> sqlx::Error {
    sqlx::Error::Decode(Box::new(error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{directory::Directory, fixtures::account, notify, session};
    use axum::{
        body::{self, Body},
        http::{Request, header},
        response::Response,
    };
    use std::{assert_matches, env, fs, path::PathBuf};
    use tower::ServiceExt;

    const GRADED: &str = "title = \"Somme\"\nscale = [0, 100]\n[[slots]]\npool = [\"sum\"]\n";
    const PRACTICE: &str = "title = \"Somme\"\n[[slots]]\npool = [\"sum\"]\n";

    // Each release publishes the activity sum; the last one is current
    fn courses(name: &str, releases: &[(&str, &str)]) -> PathBuf {
        let courses = env::temp_dir().join("api-results").join(name);
        let _ = fs::remove_dir_all(&courses); // left by a previous run
        for (release, activity) in releases {
            let dir = courses.join("log200/releases").join(release);
            fs::create_dir_all(dir.join("exercises/sum")).unwrap();
            fs::create_dir_all(dir.join("activities")).unwrap();
            fs::write(dir.join("activities/sum.toml"), activity).unwrap();
            fs::write(courses.join("log200/current"), release).unwrap();
        }
        courses
    }

    // alice and bob are in g01 with tina, their TA; carol and erin in g02; dave, uma (a TA)
    // and irene (an instructor) in no group
    async fn members(pool: &PgPool) {
        for statement in [
            "INSERT INTO groups VALUES ('log200', 'g01'), ('log200', 'g02')",
            "INSERT INTO roles VALUES ('log200', 'instructor', 3)",
            "INSERT INTO role_capabilities VALUES ('log200', 'instructor', 'view_results'), ('log200', 'instructor', 'all_groups')",
        ] {
            sqlx::query(statement).execute(pool).await.unwrap();
        }
        for (person, role, group) in [
            ("alice", "student", Some("g01")),
            ("bob", "student", Some("g01")),
            ("tina", "ta", Some("g01")),
            ("carol", "student", Some("g02")),
            ("erin", "student", Some("g02")),
            ("dave", "student", None),
            ("uma", "ta", None),
            ("irene", "instructor", None),
        ] {
            let person = account(pool, person).await.uuid();
            sqlx::query("INSERT INTO member_roles VALUES ('log200', $1, $2)")
                .bind(person)
                .bind(role)
                .execute(pool)
                .await
                .unwrap();
            if let Some(group) = group {
                sqlx::query("INSERT INTO group_members VALUES ('log200', $1, $2)")
                    .bind(person)
                    .bind(group)
                    .execute(pool)
                    .await
                    .unwrap();
            }
        }
    }

    // g01-a, a lab of g01, takes these people from g01
    async fn lab(pool: &PgPool, people: &[&str]) {
        sqlx::query("INSERT INTO groups VALUES ('log200', 'g01-a', 'g01')")
            .execute(pool)
            .await
            .unwrap();
        for person in people {
            sqlx::query(
                "UPDATE group_members SET group_id = 'g01-a' WHERE space = 'log200' AND account = $1",
            )
            .bind(account(pool, person).await.uuid())
            .execute(pool)
            .await
            .unwrap();
        }
    }

    async fn schedule(pool: &PgPool, group: Option<&str>) {
        sqlx::query(
            "INSERT INTO schedules (space, activity, group_id, opens_at) VALUES ('log200', 'sum', $1, now() - interval '2 hours')",
        )
        .bind(group)
        .execute(pool)
        .await
        .unwrap();
    }

    // Waiting, or else claimed and finished at once
    async fn final_job(pool: &PgPool, person: &str, state: &str, result: Option<&str>) {
        sqlx::query(
            r#"
                INSERT INTO jobs (contract, kind, space, activity, exercise, release, author, work, state, claimed_at, renewed_at, finished_at, result)
                SELECT 1, 'final', 'log200', 'sum', 'sum', 'abc123', $1, '{"type":"code","language_pack":"python","files":[]}', $2::job_state, at, at, at, $3::jsonb
                FROM (SELECT CASE WHEN $2 = 'waiting' THEN NULL ELSE now() END AS at) AS claimed
            "#,
        )
        .bind(account(pool, person).await.uuid())
        .bind(state)
        .bind(result)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn draft(pool: &PgPool, person: &str, source: &str) {
        sqlx::query(
            r#"
                INSERT INTO drafts (author, space, activity, exercise, revision, work)
                VALUES ($1, 'log200', 'sum', 'sum', 1, jsonb_build_object('type', 'code', 'language_pack', 'python',
                    'files', jsonb_build_array(jsonb_build_object('path', 'main.py', 'source', $2::text))))
            "#,
        )
        .bind(account(pool, person).await.uuid())
        .bind(source)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn get(pool: &PgPool, courses: PathBuf, person: &str, uri: &str) -> Response {
        let token = session::open(pool, account(pool, person).await)
            .await
            .unwrap();
        let request = Request::get(uri)
            .header(header::COOKIE, format!("{}={token}", session::COOKIE))
            .body(Body::empty())
            .unwrap();
        let router = crate::app(
            pool.clone(),
            crate::fixtures::ldap_only(Some(Directory::unreachable())),
            courses,
            notify::channel(),
        );
        router.oneshot(request).await.unwrap()
    }

    async fn text(response: Response) -> String {
        let body = body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    }

    async fn get_results(pool: &PgPool, courses: PathBuf, person: &str) -> (StatusCode, String) {
        let response = get(
            pool,
            courses,
            person,
            "/spaces/log200/activities/sum/results",
        )
        .await;
        (response.status(), text(response).await)
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn ta_reads_own_group(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, None).await;
        final_job(&pool, "alice", "done", Some(r#"{"cases":["passed"]}"#)).await;
        let courses = courses("own-group", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "tina").await,
            (
                StatusCode::OK,
                r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01","status":"graded","grade":100.0},{"kind":"member","provider":"dev","subject":"bob","name":null,"email":null,"group":"g01","status":"absent"}]"#.to_owned()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn all_groups_reads_every_student(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, None).await;
        let courses = courses("all-groups", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "irene").await,
            (
                StatusCode::OK,
                [
                    r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01","status":"absent"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"bob","name":null,"email":null,"group":"g01","status":"absent"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"carol","name":null,"email":null,"group":"g02","status":"absent"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"dave","name":null,"email":null,"group":null,"status":"absent"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"erin","name":null,"email":null,"group":"g02","status":"absent"}]"#,
                ]
                .join(",")
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn ta_reads_group_labs(pool: PgPool) {
        members(&pool).await;
        lab(&pool, &["alice"]).await;
        schedule(&pool, None).await;
        let courses = courses("group-labs", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "tina").await,
            (
                StatusCode::OK,
                r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01-a","status":"absent"},{"kind":"member","provider":"dev","subject":"bob","name":null,"email":null,"group":"g01","status":"absent"}]"#.to_owned()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn lab_ta_reads_own_lab(pool: PgPool) {
        members(&pool).await;
        lab(&pool, &["alice", "tina"]).await;
        schedule(&pool, None).await;
        let courses = courses("own-lab", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "tina").await,
            (
                StatusCode::OK,
                r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01-a","status":"absent"}]"#.to_owned()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn groupless_holder_reads_nobody(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, None).await;
        let courses = courses("groupless", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "uma").await,
            (StatusCode::OK, "[]".to_owned())
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn results_need_view_results(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, None).await;
        let courses = courses("student", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "alice").await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn unseated_student_left_out(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, Some("g01")).await;
        let courses = courses("unseated", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "irene").await,
            (
                StatusCode::OK,
                r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01","status":"absent"},{"kind":"member","provider":"dev","subject":"bob","name":null,"email":null,"group":"g01","status":"absent"}]"#.to_owned()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn finals_read_as_grades(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, None).await;
        final_job(
            &pool,
            "alice",
            "done",
            Some(r#"{"cases":["passed","passed"]}"#),
        )
        .await;
        final_job(
            &pool,
            "bob",
            "done",
            Some(r#"{"cases":["passed","failed"]}"#),
        )
        .await;
        draft(&pool, "carol", "print(1)").await;
        final_job(&pool, "dave", "failed", None).await;
        final_job(&pool, "erin", "done", Some(r#"{"score":100}"#)).await;
        let courses = courses("finals", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "irene").await,
            (
                StatusCode::OK,
                [
                    r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01","status":"graded","grade":100.0}"#,
                    r#"{"kind":"member","provider":"dev","subject":"bob","name":null,"email":null,"group":"g01","status":"graded","grade":0.0}"#,
                    r#"{"kind":"member","provider":"dev","subject":"carol","name":null,"email":null,"group":"g02","status":"pending"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"dave","name":null,"email":null,"group":null,"status":"pending"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"erin","name":null,"email":null,"group":"g02","status":"graded","grade":100.0}]"#,
                ]
                .join(",")
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn empty_draft_stays_absent(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, Some("g01")).await;
        draft(&pool, "alice", "").await;
        final_job(&pool, "bob", "waiting", None).await;
        let courses = courses("empty-draft", &[("abc123", GRADED)]);
        assert_eq!(
            get_results(&pool, courses, "tina").await,
            (
                StatusCode::OK,
                r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01","status":"absent"},{"kind":"member","provider":"dev","subject":"bob","name":null,"email":null,"group":"g01","status":"pending"}]"#.to_owned()
            )
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn grade_follows_pinned_release(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, Some("g01")).await;
        schedule(&pool, Some("g02")).await;
        sqlx::query("INSERT INTO sittings (space, activity, group_id, release) VALUES ('log200', 'sum', 'g01', 'abc123')")
            .execute(&pool)
            .await
            .unwrap();
        final_job(&pool, "alice", "done", Some(r#"{"cases":["passed"]}"#)).await;
        let courses = courses("pinned", &[("abc123", GRADED), ("def456", PRACTICE)]);
        assert_eq!(
            get_results(&pool, courses, "irene").await,
            (
                StatusCode::OK,
                [
                    r#"[{"kind":"member","provider":"dev","subject":"alice","name":null,"email":null,"group":"g01","status":"graded","grade":100.0}"#,
                    r#"{"kind":"member","provider":"dev","subject":"bob","name":null,"email":null,"group":"g01","status":"absent"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"carol","name":null,"email":null,"group":"g02","status":"ungraded"}"#,
                    r#"{"kind":"member","provider":"dev","subject":"erin","name":null,"email":null,"group":"g02","status":"ungraded"}]"#,
                ]
                .join(",")
            )
        );
    }

    #[test]
    fn unreadable_final_is_refused() {
        assert_matches!(final_of(JobState::Replaced, None, None), None);
        assert_matches!(final_of(JobState::Done, None, None), None);
        assert_matches!(final_of(JobState::Done, Some(true), Some(100)), None);
        assert_matches!(final_of(JobState::Done, None, Some(101)), None);
        assert_matches!(final_of(JobState::Done, None, Some(-1)), None);
    }

    #[test]
    fn readable_final_is_read() {
        assert_matches!(
            final_of(JobState::Running, None, None),
            Some(Final::Pending)
        );
        assert_matches!(final_of(JobState::Failed, None, None), Some(Final::Failed));
        assert_matches!(
            final_of(JobState::Done, Some(false), None),
            Some(Final::Judged { passed: false })
        );
        assert_matches!(
            final_of(JobState::Done, None, Some(99)),
            Some(Final::Scored(99))
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn csv_export_is_a_file(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, Some("g01")).await;
        final_job(&pool, "alice", "done", Some(r#"{"cases":["passed"]}"#)).await;
        let courses = courses("csv", &[("abc123", GRADED)]);
        let uri = "/spaces/log200/activities/sum/results.csv";
        let response = get(&pool, courses, "irene", uri).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/csv; charset=utf-8"
        );
        assert_eq!(
            response.headers()[header::CONTENT_DISPOSITION],
            "attachment; filename=\"log200-sum.csv\""
        );
        assert_eq!(
            text(response).await,
            "provider,subject,name,email,grade,status\r\ndev,alice,,,100,graded\r\ndev,bob,,,,absent\r\n"
        );
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn csv_export_needs_view_results(pool: PgPool) {
        members(&pool).await;
        schedule(&pool, None).await;
        let courses = courses("csv-student", &[("abc123", GRADED)]);
        let uri = "/spaces/log200/activities/sum/results.csv";
        assert_eq!(
            get(&pool, courses, "alice", uri).await.status(),
            StatusCode::FORBIDDEN
        );
    }

    // celine signed in at Dex and joined g01; new@ waits; shared@ is held by two accounts; ta@ would be a TA
    async fn invited(pool: &PgPool) {
        sqlx::query("INSERT INTO identity_providers VALUES ('dex', 'oidc', 'https://dex.invalid')")
            .execute(pool)
            .await
            .unwrap();
        for (sub, email) in [
            ("celine", "celine@pals.ca"),
            ("one", "shared@pals.ca"),
            ("two", "shared@pals.ca"),
        ] {
            sqlx::query(
                r#"
                    WITH account AS (INSERT INTO accounts (id) VALUES (uuidv7()) RETURNING id)
                    INSERT INTO identities (provider, protocol, subject, account, name, email)
                    SELECT 'dex', 'oidc', $1, id, 'Céline', $2 FROM account
                "#,
            )
            .bind(sub)
            .bind(email)
            .execute(pool)
            .await
            .unwrap();
        }
        for statement in [
            "INSERT INTO member_roles SELECT 'log200', account, 'student' FROM identities WHERE subject = 'celine'",
            "INSERT INTO group_members SELECT 'log200', account, 'g01' FROM identities WHERE subject = 'celine'",
            "INSERT INTO pending_enrollments VALUES ('log200', 'dex', 'new@pals.ca', 'student'), ('log200', 'dex', 'shared@pals.ca', 'student'), ('log200', 'dex', 'ta@pals.ca', 'ta')",
        ] {
            sqlx::query(statement).execute(pool).await.unwrap();
        }
    }

    const CELINE: &str = r#"{"kind":"member","provider":"dex","subject":"celine","name":"Céline","email":"celine@pals.ca","group":"g01","status":"absent"}"#;
    const NEW: &str =
        r#"{"kind":"invited","provider":"dex","email":"new@pals.ca","status":"not-joined"}"#;
    const SHARED: &str =
        r#"{"kind":"invited","provider":"dex","email":"shared@pals.ca","status":"conflict"}"#;

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn invited_follow_members(pool: PgPool) {
        members(&pool).await;
        invited(&pool).await;
        schedule(&pool, None).await;
        let courses = courses("invited", &[("abc123", GRADED)]);
        let (status, body) = get_results(&pool, courses, "irene").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(CELINE), "{body}");
        assert!(body.ends_with(&format!(",{NEW},{SHARED}]")), "{body}");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn invited_need_every_group(pool: PgPool) {
        members(&pool).await;
        invited(&pool).await;
        schedule(&pool, None).await;
        let courses = courses("invited-ta", &[("abc123", GRADED)]);
        let (_, body) = get_results(&pool, courses, "tina").await;
        assert!(body.contains(CELINE), "{body}");
        assert!(!body.contains("invited"), "{body}");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn invited_need_offering_window(pool: PgPool) {
        members(&pool).await;
        invited(&pool).await;
        schedule(&pool, Some("g01")).await;
        let courses = courses("invited-unseated", &[("abc123", GRADED)]);
        let (_, body) = get_results(&pool, courses, "irene").await;
        assert!(!body.contains("invited"), "{body}");
    }

    #[sqlx::test(
        migrations = "../../db/migrations",
        fixtures(path = "../../../db/fixtures", scripts("spaces"))
    )]
    #[ignore = "needs PostgreSQL"]
    async fn csv_lists_invited(pool: PgPool) {
        members(&pool).await;
        invited(&pool).await;
        schedule(&pool, None).await;
        let courses = courses("csv-invited", &[("abc123", GRADED)]);
        let response = get(
            &pool,
            courses,
            "irene",
            "/spaces/log200/activities/sum/results.csv",
        )
        .await;
        let csv = text(response).await;
        assert!(
            csv.starts_with("provider,subject,name,email,grade,status\r\n"),
            "{csv}"
        );
        assert!(
            csv.contains("\r\ndex,celine,Céline,celine@pals.ca,,absent\r\n"),
            "{csv}"
        );
        assert!(
            csv.ends_with(
                "\r\ndex,,,new@pals.ca,,not-joined\r\ndex,,,shared@pals.ca,,conflict\r\n"
            ),
            "{csv}"
        );
    }
}

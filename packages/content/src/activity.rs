//! An activity, the exercises a student is given and their order (ADR-0044)

use std::{collections::HashSet, fs, io, num::NonZeroU32, str::FromStr};

use contracts::{Access, AccountId, Grade, Id};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{Final, Release, Seat, Title, exercise::exercise_dir, grade::Grading};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SlotFile {
    pool: Vec<Id>,
    points: Option<NonZeroU32>,
}

#[derive(Debug)]
struct Slot {
    pool: Vec<Id>,
}

// Whose seed picks the exercise of each pool
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Draw {
    #[default]
    Sitting,
    Student,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Order {
    #[default]
    Shuffled,
    Fixed,
}

/// What a student may still do once their window has closed
#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum AfterClose {
    #[default]
    Hidden,
    ReadOnly,
    Open,
}

impl AfterClose {
    pub(crate) fn access(self) -> Option<Access> {
        match self {
            AfterClose::Hidden => None,
            AfterClose::ReadOnly => Some(Access::Read),
            AfterClose::Open => Some(Access::Write),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityFile {
    title: Title,
    minutes: Option<NonZeroU32>,
    #[serde(default)]
    draw: Draw,
    #[serde(default)]
    order: Order,
    #[serde(default)]
    after_close: AfterClose,
    scale: Option<Vec<u8>>,
    slots: Vec<SlotFile>,
}

#[derive(Debug, Deserialize)]
#[serde(try_from = "ActivityFile")]
pub struct Activity {
    title: Title,
    minutes: Option<NonZeroU32>,
    draw: Draw,
    order: Order,
    after_close: AfterClose,
    slots: Vec<Slot>,
    grading: Grading,
}

impl FromStr for Activity {
    type Err = toml::de::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        toml::from_str(text)
    }
}

impl TryFrom<ActivityFile> for Activity {
    type Error = &'static str;

    fn try_from(file: ActivityFile) -> Result<Self, Self::Error> {
        (!file.slots.is_empty()).ok_or("an activity has no slot")?;
        let mut seen = HashSet::new();
        for slot in &file.slots {
            (!slot.pool.is_empty()).ok_or("a pool is empty")?;
            for exercise in &slot.pool {
                seen.insert(exercise).ok_or("an exercise is in two pools")?;
            }
        }
        let grading = grading(file.scale, &file.slots)?;

        Ok(Self {
            title: file.title,
            minutes: file.minutes,
            draw: file.draw,
            order: file.order,
            after_close: file.after_close,
            slots: file
                .slots
                .into_iter()
                .map(|slot| Slot { pool: slot.pool })
                .collect(),
            grading,
        })
    }
}

fn grading(scale: Option<Vec<u8>>, slots: &[SlotFile]) -> Result<Grading, &'static str> {
    let points: Option<Vec<NonZeroU32>> = slots.iter().map(|slot| slot.points).collect();
    let unpointed = slots.iter().all(|slot| slot.points.is_none());
    match (scale, points) {
        (None, _) if unpointed => Ok(Grading::Practice),
        (None, Some(points)) => Ok(Grading::Points(points)),
        (None, None) => Err("either every slot has points, or none"),
        (Some(scale), _) if unpointed => {
            let fits = scale.len() == slots.len() + 1
                && scale.is_sorted()
                && scale.iter().all(|grade| *grade <= 100);
            fits.then_some(Grading::Scale(scale)).ok_or("a scale gives a grade out of 100 for each number of slots solved, never decreasing")
        }
        (Some(_), _) => Err("an activity has a scale or points, not both"),
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Sitting<'a> {
    Space,
    Group(&'a Id),
    Student(AccountId),
}

impl<'a> Sitting<'a> {
    // Prefixed so a group and a student never share a draw
    fn seed(self) -> String {
        match self {
            Sitting::Space => "space".to_owned(),
            Sitting::Group(group) => format!("group/{}", group.as_str()),
            Sitting::Student(student) => format!("student/{}", student.uuid()),
        }
    }

    /// Who the sitting belongs to, as schedules and sittings store it
    pub fn owner(self) -> (Option<&'a Id>, Option<AccountId>) {
        match self {
            Sitting::Space => (None, None),
            Sitting::Group(group) => (Some(group), None),
            Sitting::Student(student) => (None, Some(student)),
        }
    }
}

impl Activity {
    pub fn title(&self) -> &Title {
        &self.title
    }

    pub fn minutes(&self) -> Option<NonZeroU32> {
        self.minutes
    }

    pub fn exercises(&self) -> impl Iterator<Item = &Id> {
        self.slots.iter().flat_map(|slot| &slot.pool)
    }

    pub(crate) fn after_close(&self) -> AfterClose {
        self.after_close
    }

    pub fn has_final_submission(&self) -> bool {
        !matches!(self.grading, Grading::Practice)
    }

    /// One exercise per slot, in slot order, as staff see a sitting
    pub fn drawn(&self, seat: Seat<'_>) -> Vec<&Id> {
        let sitting = match self.draw {
            Draw::Sitting => seat.sitting,
            Draw::Student => Sitting::Student(seat.student),
        };
        let sitting = sitting.seed();
        self.slots
            .iter()
            .enumerate()
            .map(|(slot, Slot { pool })| {
                let word = word(&[
                    seat.space.as_str(),
                    seat.activity.as_str(),
                    &sitting,
                    &slot.to_string(),
                ]);
                &pool[(word % pool.len() as u64) as usize]
            })
            .collect()
    }

    /// The sitting's exercises in the student's own order, as the student sees them
    pub fn draw(&self, seat: Seat<'_>) -> Vec<&Id> {
        let mut drawn = self.drawn(seat);
        match self.order {
            Order::Fixed => {}
            Order::Shuffled => {
                let student = seat.student.uuid().to_string();
                drawn.sort_by_cached_key(|exercise| {
                    word(&[
                        seat.space.as_str(),
                        seat.activity.as_str(),
                        &student,
                        exercise.as_str(),
                    ])
                });
            }
        }
        drawn
    }

    /// Graded on the sitting's slots, so each final meets its slot's points
    pub fn grade(&self, seat: Seat<'_>, final_of: impl FnMut(&Id) -> Final) -> Grade {
        if !self.has_final_submission() {
            return Grade::Ungraded;
        }
        let finals: Vec<Final> = self.drawn(seat).into_iter().map(final_of).collect();
        if finals.iter().all(|final_| matches!(final_, Final::Missing)) {
            return Grade::Absent;
        }
        let mut solved = Vec::with_capacity(finals.len());
        for final_ in finals {
            match final_ {
                Final::Missing => solved.push(false),
                Final::Pending | Final::Failed => return Grade::Pending,
                Final::Judged { passed } => solved.push(passed),
                Final::Scored(score) => solved.push(score == 100),
            }
        }
        self.grading.grade(&solved)
    }
}

// The draw is recomputed on every request and never stored, so SHA-256 rather than DefaultHasher keeps it stable (ADR-0043)
fn word(parts: &[&str]) -> u64 {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    let digest = hasher.finalize();
    let (chunks, _) = digest.as_chunks::<8>();
    u64::from_le_bytes(chunks[0])
}

pub fn activity(release: &Release, id: &Id) -> io::Result<Activity> {
    let file = release
        .dir()
        .join("activities")
        .join(format!("{}.toml", id.as_str()));
    let text = fs::read_to_string(file)?;
    let activity = text
        .parse::<Activity>()
        .map_err(|error| invalid(&error.to_string()))?;

    for exercise in activity.exercises() {
        exercise_dir(release.dir(), exercise)?;
    }

    Ok(activity)
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{ACTIVITY as VALID, course_with_activity as course, student};
    use std::assert_matches;

    fn id(value: &str) -> Id {
        value.parse().unwrap()
    }

    fn read(name: &str, text: &str) -> io::Result<Activity> {
        activity(&Release::active(&course(name, text))?, &id("weekly"))
    }

    fn names(ids: Vec<&Id>) -> Vec<String> {
        ids.into_iter().map(|id| id.as_str().to_owned()).collect()
    }

    fn sorted(mut names: Vec<String>) -> Vec<String> {
        names.sort();
        names
    }

    fn seat<'a>(space: &'a Id, weekly: &'a Id, group: &'a Id, student: AccountId) -> Seat<'a> {
        Seat {
            space,
            activity: weekly,
            sitting: Sitting::Group(group),
            student,
        }
    }

    fn drawn(activity: &Activity, group: &str, n: u128) -> Vec<String> {
        let (space, weekly, group) = (id("log200-a26"), id("weekly"), id(group));
        names(activity.draw(seat(&space, &weekly, &group, student(n))))
    }

    fn slots(activity: &Activity, group: &str) -> Vec<String> {
        let (space, weekly, group) = (id("log200-a26"), id("weekly"), id(group));
        names(activity.drawn(seat(&space, &weekly, &group, student(0))))
    }

    fn graded(activity: &Activity, final_of: impl FnMut(&Id) -> Final) -> Grade {
        let (space, weekly, group) = (id("log200-a26"), id("weekly"), id("01"));
        activity.grade(seat(&space, &weekly, &group, student(1)), final_of)
    }

    fn solved<'a>(exercises: &'a [&str]) -> impl FnMut(&Id) -> Final + 'a {
        |exercise| match exercises.contains(&exercise.as_str()) {
            true => Final::Judged { passed: true },
            false => Final::Missing,
        }
    }

    fn with_points(points: [&str; 3]) -> String {
        let mut text = VALID.to_owned();
        for (pool, points) in [r#"["a", "b"]"#, r#"["c"]"#, r#"["d"]"#]
            .into_iter()
            .zip(points)
        {
            text = text.replace(pool, &format!("{pool}\n{points}"));
        }
        text
    }

    #[track_caller]
    fn assert_kind(result: io::Result<Activity>, kind: io::ErrorKind) {
        assert_matches!(result, Err(error) if error.kind() == kind);
    }

    #[test]
    fn pools_are_read_in_order() {
        let activity = read("activity-valid", VALID).unwrap();
        let first: Vec<&str> = activity.slots[0].pool.iter().map(Id::as_str).collect();
        assert_eq!(first, ["a", "b"]);
        assert_eq!(activity.slots.len(), 3);
        assert_eq!(
            activity.title(),
            &Title::try_from("Weekly contest".to_owned()).unwrap()
        );
    }

    #[test]
    fn missing_activity_not_found() {
        let release = Release::active(&course("activity-missing", VALID)).unwrap();
        assert_kind(activity(&release, &id("other")), io::ErrorKind::NotFound);
    }

    #[test]
    fn one_slot_is_enough() {
        let text = "title = \"Sum\"\n[[slots]]\npool = [\"a\"]\n";
        let activity = read("activity-one-slot", text).unwrap();
        assert_eq!(drawn(&activity, "01", 1), ["a"]);
    }

    #[test]
    fn no_slot_is_refused() {
        let text = "title = \"Empty\"\nslots = []\n";
        assert_kind(read("activity-no-slot", text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn empty_pool_is_refused() {
        let text = VALID.replace(r#"["c"]"#, "[]");
        assert_kind(read("activity-empty", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn shared_exercise_is_refused() {
        let text = VALID.replace(r#"["c"]"#, r#"["a"]"#);
        assert_kind(read("activity-shared", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn unknown_exercise_not_found() {
        let text = VALID.replace(r#"["c"]"#, r#"["z"]"#);
        assert_kind(read("activity-unknown", &text), io::ErrorKind::NotFound);
    }

    #[test]
    fn invalid_id_is_refused() {
        let text = VALID.replace(r#"["c"]"#, r#"["A B"]"#);
        assert_kind(read("activity-bad-id", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn mode_field_is_refused() {
        let text = format!("mode = \"contest\"\n{VALID}");
        assert_kind(read("activity-mode", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn unknown_after_close_refused() {
        let text = format!("after_close = \"visible\"\n{VALID}");
        assert_kind(
            read("activity-after-close", &text),
            io::ErrorKind::InvalidData,
        );
    }

    #[test]
    fn missing_title_is_refused() {
        let text = VALID.replace("title = \"Weekly contest\"", "");
        assert_kind(read("activity-no-title", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn untimed_has_no_minutes() {
        let text = VALID.replace("minutes = 120", "");
        let activity = read("activity-untimed", &text).unwrap();
        assert_eq!(activity.minutes(), None);
    }

    #[test]
    fn timed_keeps_its_minutes() {
        let activity = read("activity-timed", VALID).unwrap();
        assert_eq!(activity.minutes().map(NonZeroU32::get), Some(120));
    }

    #[test]
    fn zero_duration_is_refused() {
        let text = VALID.replace("minutes = 120", "minutes = 0");
        assert_kind(read("activity-zero", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn unknown_draw_is_refused() {
        let text = format!("draw = \"group\"\n{VALID}");
        assert_kind(read("activity-draw", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn sittings_can_draw_differently() {
        let activity = read("activity-sittings", VALID).unwrap();
        let draws: HashSet<_> = (0..20)
            .map(|i| sorted(drawn(&activity, &format!("{i:02}"), 1)))
            .collect();
        assert!(draws.len() > 1);
    }

    #[test]
    fn draw_never_changes() {
        let activity = read("activity-pinned", VALID).unwrap();
        assert_eq!(drawn(&activity, "01", 1), ["b", "d", "c"]);
    }

    #[test]
    fn staff_see_slot_order() {
        let activity = read("activity-slots", VALID).unwrap();
        for group in ["01", "02", "03", "04", "05"] {
            let names = slots(&activity, group);
            assert!(names[0] == "a" || names[0] == "b");
            assert_eq!(names[1..], ["c", "d"]);
        }
    }

    #[test]
    fn student_sees_sitting_reordered() {
        let activity = read("activity-reordered", VALID).unwrap();
        let sitting = sorted(slots(&activity, "01"));
        let orders: HashSet<_> = (0..20)
            .map(|i| drawn(&activity, "01", i))
            .inspect(|names| assert_eq!(sorted(names.clone()), sitting))
            .collect();
        assert!(orders.len() > 1);
    }

    #[test]
    fn fixed_order_keeps_slots() {
        let text = format!("order = \"fixed\"\n{VALID}");
        let activity = read("activity-fixed", &text).unwrap();
        for i in 0..20 {
            assert_eq!(drawn(&activity, "01", i), slots(&activity, "01"));
        }
    }

    #[test]
    fn student_draw_ignores_sitting() {
        let text = format!("draw = \"student\"\n{VALID}");
        let activity = read("activity-student", &text).unwrap();
        let groups: HashSet<_> = (0..20)
            .map(|i| sorted(drawn(&activity, &format!("{i:02}"), 1)))
            .collect();
        let students: HashSet<_> = (0..20).map(|i| sorted(drawn(&activity, "01", i))).collect();
        assert_eq!(groups.len(), 1);
        assert!(students.len() > 1);
    }

    #[test]
    fn sittings_never_share_a_seed() {
        let group = id("g01");
        assert_ne!(
            Sitting::Group(&group).seed(),
            Sitting::Student(student(1)).seed()
        );
        assert_ne!(Sitting::Space.seed(), Sitting::Student(student(1)).seed());
    }

    #[test]
    fn practice_takes_no_final() {
        let activity = read("activity-practice", VALID).unwrap();
        assert!(!activity.has_final_submission());
        assert_eq!(graded(&activity, solved(&["c"])), Grade::Ungraded);
    }

    #[test]
    fn scale_takes_a_final() {
        let text = format!("scale = [0, 50, 90, 100]\n{VALID}");
        let activity = read("activity-scale", &text).unwrap();
        assert!(activity.has_final_submission());
    }

    #[test]
    fn scale_counts_solved_slots() {
        let text = format!("scale = [0, 50, 90, 100]\n{VALID}");
        let activity = read("activity-scale-grade", &text).unwrap();
        let failed = |_: &Id| Final::Judged { passed: false };
        assert_eq!(graded(&activity, failed), Grade::Graded(0.0));
        assert_eq!(graded(&activity, solved(&["d"])), Grade::Graded(50.0));
        assert_eq!(graded(&activity, solved(&["c", "d"])), Grade::Graded(90.0));
        assert_eq!(
            graded(&activity, solved(&["a", "b", "c", "d"])),
            Grade::Graded(100.0)
        );
    }

    #[test]
    fn pending_final_blocks_grade() {
        let text = format!("scale = [0, 50, 90, 100]\n{VALID}");
        let activity = read("activity-pending", &text).unwrap();
        for blocking in [Final::Pending, Final::Failed] {
            let mut blocking = Some(blocking);
            let grade = graded(&activity, |exercise| match exercise.as_str() {
                "c" => blocking.take().unwrap(),
                _ => Final::Judged { passed: true },
            });
            assert_eq!(grade, Grade::Pending);
        }
    }

    #[test]
    fn points_weigh_their_slot() {
        let text = with_points(["points = 1", "points = 1", "points = 2"]);
        let activity = read("activity-points", &text).unwrap();
        assert!(activity.has_final_submission());
        assert_eq!(graded(&activity, solved(&["c", "d"])), Grade::Graded(75.0));
    }

    #[test]
    fn choice_solves_at_full_score() {
        let text = format!("scale = [0, 50, 90, 100]\n{VALID}");
        let activity = read("activity-choice-grade", &text).unwrap();
        for (score, grade) in [(100, 50.0), (99, 0.0)] {
            let graded = graded(&activity, |exercise| match exercise.as_str() {
                "c" => Final::Scored(score),
                _ => Final::Missing,
            });
            assert_eq!(graded, Grade::Graded(grade), "{score}");
        }
    }

    #[test]
    fn no_final_is_absent() {
        let text = format!("scale = [0, 50, 90, 100]\n{VALID}");
        let activity = read("activity-absent", &text).unwrap();
        assert_eq!(graded(&activity, solved(&[])), Grade::Absent);
    }

    #[test]
    fn short_scale_is_refused() {
        let text = format!("scale = [0, 50, 100]\n{VALID}");
        assert_kind(
            read("activity-short-scale", &text),
            io::ErrorKind::InvalidData,
        );
    }

    #[test]
    fn falling_scale_is_refused() {
        let text = format!("scale = [0, 90, 50, 100]\n{VALID}");
        assert_kind(read("activity-falling", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn scale_over_100_is_refused() {
        let text = format!("scale = [0, 50, 90, 101]\n{VALID}");
        assert_kind(read("activity-over-100", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn partial_points_are_refused() {
        let text = with_points(["points = 1", "", ""]);
        assert_kind(read("activity-partial", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn zero_points_are_refused() {
        let text = with_points(["points = 0", "points = 1", "points = 1"]);
        assert_kind(
            read("activity-zero-points", &text),
            io::ErrorKind::InvalidData,
        );
    }

    #[test]
    fn scale_and_points_refused() {
        let points = with_points(["points = 1", "points = 1", "points = 1"]);
        let text = format!("scale = [0, 50, 90, 100]\n{points}");
        assert_kind(read("activity-both", &text), io::ErrorKind::InvalidData);
    }

    #[test]
    fn text_parses_without_release() {
        let activity: Activity = "title = \"Sum\"\n[[slots]]\npool = [\"z\"]\n"
            .parse()
            .unwrap();
        assert_eq!(names(activity.exercises().collect()), ["z"]);
    }

    #[test]
    fn exercises_cover_every_pool() {
        let activity = read("activity-exercises", VALID).unwrap();
        assert_eq!(names(activity.exercises().collect()), ["a", "b", "c", "d"]);
    }

    #[test]
    fn owner_is_group_or_student() {
        let group = id("01");
        assert_eq!(Sitting::Space.owner(), (None, None));
        assert_eq!(Sitting::Group(&group).owner(), (Some(&group), None));
        assert_eq!(
            Sitting::Student(student(1)).owner(),
            (None, Some(student(1)))
        );
    }
}

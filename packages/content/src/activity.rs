//! An activity: the exercises a student is given, in which order (ADR-0044)

use std::{collections::HashSet, fs, io, num::NonZeroU32, path::Path};

use contracts::{AccountId, Id};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{Seat, Title, active_release, exercise::exercise_dir};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Activity {
    title: Title,
    minutes: Option<NonZeroU32>,
    #[serde(default)]
    draw: Draw,
    #[serde(default)]
    order: Order,
    slots: Vec<Slot>,
}

#[derive(Debug, Clone, Copy)]
pub enum Sitting<'a> {
    Space,
    Group(&'a Id),
    Student(AccountId),
}

impl Sitting<'_> {
    // Prefixed: a group and a student never share a draw
    fn seed(self) -> String {
        match self {
            Sitting::Space => "space".to_owned(),
            Sitting::Group(group) => format!("group/{}", group.as_str()),
            Sitting::Student(student) => format!("student/{}", student.uuid()),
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

    /// One exercise per slot, in slot order: what staff see of a sitting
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

    /// What the student sees: the sitting's exercises, in their own order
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
}

// Recomputed on every request, never stored: SHA-256, not DefaultHasher, so the draw never changes (ADR-0043)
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

pub fn activity(course_dir: &Path, id: &Id) -> io::Result<Activity> {
    let release = active_release(course_dir)?;
    let file = release
        .join("activities")
        .join(format!("{}.toml", id.as_str()));
    let text = fs::read_to_string(file)?;
    let activity: Activity = toml::from_str(&text).map_err(|error| invalid(&error.to_string()))?;

    (!activity.slots.is_empty()).ok_or_else(|| invalid("an activity has not slot"))?;
    let mut seen = HashSet::new();
    for slot in &activity.slots {
        (!slot.pool.is_empty()).ok_or_else(|| invalid("a pool is empty"))?;
        for exercise in &slot.pool {
            seen.insert(exercise)
                .ok_or_else(|| invalid("an exercise is in two pools"))?;
            exercise_dir(&release, exercise)?;
        }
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
        activity(&course(name, text), &id("weekly"))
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
        let course = course("activity-missing", VALID);
        assert_kind(activity(&course, &id("other")), io::ErrorKind::NotFound);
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
}

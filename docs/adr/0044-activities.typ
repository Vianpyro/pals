#import "../template.typ": adr, course, ext, mermaid, validation

== ADR-0044 — Activities <adr-0044>

*Status:* proposed. Supersedes #adr("0043"); refines #adr("0014"), #adr("0015"), #adr("0020") and #adr("0040"). Refined by #adr("0050"), #adr("0052"), #adr("0053") and #adr("0054"). \
*See also:* #adr("0005"), #adr("0012"), #adr("0023"), #adr("0033"), #adr("0038").

=== Context

#adr("0043") made the contest a category of its own: exactly three slots, a fixed scale, a `contests/` directory and a grade function written for that format. Instructors name and shape their assessments themselves (a contest, a midterm, a lab, a quiz, free practice), and a format can change from one term to the next, and each new one would need a new mode in the code. #adr("0015") already described an exam as a list of slots; #adr("0043") hard-coded one configuration of it.

Instructors will maintain these definitions through a web interface that only creates and edits files, so they can be exported, and often with AI agents, so the format must be strict, self-describing and checkable offline. No content repository holds a contest yet; the code is limited to `packages/content`, so changing now costs one package.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A mode per format in the code (#adr("0043"))], [Each format is simple and tested once.], [Every new format is a code change; instructors cannot name or shape their own.],
  [One activity file for every format], [One model for practice, assignments and exams; a format is a configuration.], [A larger schema to validate; grading becomes an extension point.],
  [Definitions in the database], [Edited without a release.], [The release no longer says what an activity holds (#adr("0005")); nothing to export, nothing for an agent to edit.],
  [An implicit activity per exercise], [No file for a lone practice exercise.], [Two access paths; an exercise and an activity share one namespace, so a schedule row could open a pooled exercise and bypass the draw.],
)

=== Decision

*An activity is a file of the content*, `activities/<id>.toml`, published in the release. Every activity has one, practice included, and no exercise is reachable outside an activity. Its `title` is the instructor's name for it; "contest", "midterm" or "lab 3" are titles and configurations, never categories known to the code. Activities and exercises are two namespaces. One identifier may name one of each, since every access goes through an activity.

*The file says what; the database says when and for whom.* A file holds no date and no nominative data. Dates, extensions, accommodations and memberships stay in #ext("postgresql")[PostgreSQL] (#adr("0020")), which is the source of truth; a schedule can be imported and exported as a file, as tooling only. A schedule row names an activity, never an exercise.

The file holds an ordered list of slots, each a pool of exercise identifiers; a pool of one is a fixed item. It sets `draw = "sitting" | "student"` (default `sitting`) and `order = "shuffled" | "fixed"` (default `shuffled`), which use the SHA-256 seeds of #adr("0043"). The sitting is the row that seats the student, which is their subgroup's, group's or offering's. An extension moves the window only and keeps its sitting's draw; only a student with no other row has a sitting of their own.

Policy is made of plain settings, not a mode. The file sets `minutes` (a timed session from its start), whether a check is allowed (#adr("0040")), the feedback shown, whether #ext("seb")[Safe Exam Browser] is required, when grades are released, and `after_close = "hidden" | "read-only" | "open"`. Read-only shows the statement and the student's own drafts and results, and refuses any run or submission. It also sets `competitor` (#adr("0053")) and, for a game, a `[ladder]` or a `[tournament]` table (#adr("0054")). This replaces the "activity mode" extension point of #adr("0014").

Two policies are deduced and never written. Accommodations apply to an individual activity with `minutes`, and to no other. A timed session that forgets them therefore cannot be written, and extra time does not extend an assignment (#adr("0020")). An activity has a final submission if it has a grading rule (`points`, `scale` or a formula). Without one it is practice (#adr("0040")). A leaderboard that counts final verdicts (#adr("0052")) therefore names graded activities only.

Templates work through `extends = "<name>"`, which names a file of `templates/`. Inheritance is one level deep, and a template does not extend. The activity overrides it field by field. The publisher resolves and validates every activity and publishes the resolved file; the API and the judge never read a template. `validate --resolved` prints what will be published.

*Grading is a catalog of rules, with a formula as fallback.*
- An item scores all or nothing (every case passed, hidden ones included), with partial credit (#adr("0033")), or with negative marking inside the item, e.g. +1 right, 0 blank, −0.5 wrong in a choice item (#adr("0015")).
- The grade is the sum of `points` per slot, or a `scale` on the number of items solved. #course("LOG200")'s contest, for example, is `scale = [0, 50, 90, 100]`.
- A penalty per failed attempt is off unless the activity turns it on; #adr("0040")'s "clicks cost no points" stays the default. A failed attempt is a `check` job in state `done` with a case not `passed`. A `replaced` or `failed` job never counts.
- The formula is a bounded, pure expression: no loop or recursion, limited size and depth, inputs limited to slot scores, points, items solved and failed attempts. NaN and infinity are refused and the result is clamped to [0, 100]. The publisher evaluates it on every combination of solved and unsolved slots, at the attempt bounds, and refuses the release on any error, because content is untrusted (#adr("0023")).
- A grade exists only once every final job of the student is done; a failed job blocks it (#adr("0043")).

*A graded sitting pins its release.* The release active when a sitting of a graded activity first opens is recorded with it. Draw, access, tests and grade use that release; a later publication only reaches later sittings. Practice has no grade to protect and follows the active release, so a fix reaches it at once. Every job records its release, practice included.

A release names its hidden tests, since its identifier also covers the manifest and the assessment data of every exercise, which stay out of the projection (#adr("0005")). The judges keep the content of each release and read the tests of the job's release, so a test changed during a sitting changes no verdict of that sitting, and correcting a wrong test is an explicit rejudge.

A student's window has one rule, written in Rust. The window needs settings of the file (`minutes`, the grading rule, `competitor`) that the database does not hold, so `Schedule::window` is the only rule. It takes the extension, else the subgroup, else the group, else the offering. The closing is then the row's start plus `minutes` for a timed activity, otherwise the row's `closes_at`, and the accommodation comes last. A timed activity's row carries no `closes_at`, and the schedule import refuses one. The judge creates final submissions with this rule, from the rows and the pinned release, and skips activities without a final submission. A group row, an extension or an accommodation thus gets its final submission at its own close. No SQL function repeats the rule.

A group may have one parent group. Such a subgroup (`g01-a`, `g01-b`) splits a group for labs. A student is in one group and at most one of its subgroups, recorded as the innermost one; subgroups never nest. A holder without `all_groups` reaches their group and its subgroups, or only their subgroup when placed in one. Labs where A and B alternate are just different rows per activity. Exercises open to every student live in an offering open to every signed-in account, with its own content repository, so the gate is the same and there is no special case. A team activity's rows bind a team set (#adr("0053")).

For agents, activity and template files are TOML with a published JSON Schema. Unknown fields are refused, and `validate` runs offline and reports the file and line of every error.

The switch happens at once, without migration. No deployment holds data, so the routes by exercise, `contests/` and the contest-only code are removed when the API serves activities, and the example content gains its activity files. The two access paths never coexist.

The web editor, which only edits these files, and penalties on time are out of scope. Teams (#adr("0053")) and live rankings (#adr("0052"), #adr("0054")) left this list on 2026-12-06.

=== Consequences

- A new format is a file. A new grading rule is a catalog entry or a formula, never a mode.
- Every practice exercise needs an activity file, written by its author, an agent or the editor.
- A statement or a test fixed during a graded sitting reaches only later sittings.
- A formula is grading logic written by an instructor. It is bounded and tested at publication, but a wrong formula still gives a wrong grade. `validate --resolved` and the publication report show it with its values at the bounds for review.
- With attempt penalties on, a grade depends on the verdicts of finished checks, never on the queue or on a judge failure.
- The schema grows: `groups.parent`, the release of a sitting and of a job, and the SQL window function. Subgroups and sitting releases are purged with their offering (#adr("0012")).

#validation(id: "V-0044")[
  An activity file with an unknown field, an exercise in two pools, a template that extends another, or a formula leaving [0, 100] is refused at publication with its file and line. A schedule row that names no activity opens nothing, even if an exercise has that name. A 50 % accommodation extends a timed activity and not an assignment; a practice activity that closes creates no final submission. A release published during a graded sitting, even one that changes only a hidden test, changes neither its draw nor its verdicts nor its grades; a statement fixed in an open practice is shown at once. A student of `g01-a` gets the `g01-a` row over the `g01` row; an extension added during a sitting keeps the same three exercises. A group row, an extension and a 50 % accommodation each produce their final submission at their own close. A replaced or judge-failed check costs no point. #course("LOG200")'s contest is one file, and a quiz scored +1, 0 and −0.5 is another, with no code change. A read-only activity shows its statement and the student's results after its close and refuses a run.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Concept], [One generic activity, practice included; contests, exams and labs are configurations], [A fixed category per format breaks when a course changes its format], [Interview], [2026-12-02],
  [D2], [File], [`activities/<id>.toml` mandatory for every activity, free `title`], [One model and one access path; the editor and agents only edit files], [Interview], [2026-12-02],
  [D3], [Data split], [Files say what; the database says when and for whom; no date and no nominative data in a file], [Files stay shareable across groups and terms, and exportable], [Interview], [2026-12-02],
  [D4], [Dates], [Database is the source of truth; schedule import and export are tooling], [A postponement applies without a release (#adr("0020"))], [Interview], [2026-12-02],
  [D5], [Personal data], [Extensions and accommodations stay in the database], [Health data must not enter a Git repository or an agent prompt], [Interview], [2026-12-02],
  [D6], [Draw], [`draw` and `order` per activity; defaults sitting and shuffled], [Both variants are known (#adr("0015"), #adr("0043"))], [Interview], [2026-12-02],
  [D7], [Grading], [Catalog of rules (points, scale, partial credit) plus a formula fallback], [Several known rules; the formula covers the rest], [Interview], [2026-12-02],
  [D8], [Penalties], [Negative marking inside an item, and per failed attempt, opt-in per activity], [Instructors use both; #adr("0040")'s free clicks stay the default], [Interview], [2026-12-02],
  [D9], [Templates], [`extends`, one level, field-by-field override, resolved view], [Shared settings in one place without unreadable chains], [Interview], [2026-12-02],
  [D10], [Teams], [Superseded by D27], [Shared drafts and hand-ins double the scope], [Interview], [2026-12-02],
  [D11], [Policy], [Plain settings replace the activity mode], [A mode is a fixed category again], [Interview], [2026-12-02],
  [D12], [Delivery], [This ADR and the generic model for code exercises first], [Unblocks #course("LOG200") without a second refactor], [Interview], [2026-12-02],
  [D13], [Release], [A sitting pins the release active at its opening; jobs record theirs], [A publication must not change open draws or past grades], [Red Team], [2026-12-02],
  [D14], [Final submissions], [Superseded by D25], [Final submissions only followed offering rows], [Red Team], [2026-12-02],
  [D15], [Failed attempt], [A `check` job `done` with a case not `passed`; `replaced` and `failed` never count], [A grade must not depend on the queue or on judge failures], [Red Team], [2026-12-02],
  [D16], [Formula safety], [Bounded pure grammar, publication test on every solved combination, result clamped to [0, 100]], [Content is untrusted (#adr("0023"))], [Red Team], [2026-12-02],
  [D17], [Identifiers], [Schedule rows name activities; the disjoint identifiers are superseded by D29], [A row must not open a pooled exercise and bypass the draw], [Red Team], [2026-12-02],
  [D18], [Migration], [Superseded by D30], [No scheduled practice closes, no draft is orphaned], [Red Team], [2026-12-02],
  [D19], [Template resolution], [Resolved by the publisher; the API never reads a template], [A broken template fails a publication, not an open sitting], [Red Team], [2026-12-02],
  [D20], [Extension draw], [An extension moves the window and keeps its sitting's draw], [A student must not get other exercises mid-sitting], [Red Team], [2026-12-02],
  [D21], [Subgroups], [Nested groups; extension > subgroup > group > offering], [Labs split groups in A and B], [Interview], [2026-12-02],
  [D22], [Open to all], [An offering open to every signed-in account], [Same gate, no special case], [Interview], [2026-12-02],
  [D23], [After close], [`after_close = "hidden" | "read-only" | "open"` in the file], [A setting, not a date], [Interview], [2026-12-02],
  [D24], [Agents], [TOML, published JSON Schema, offline `validate` with file and line], [Instructors will generate files with AI agents], [Interview], [2026-12-02],
  [D25], [Window rule], [`Schedule::window` in Rust is the only rule; the judge creates final submissions with it; no SQL copy], [The window needs file settings the database does not hold (D11)], [Interview], [2026-12-02],
  [D26], [Timed closing], [A timed activity closes at its row's start plus `minutes`; its row carries no `closes_at`], [One source for the end of a session], [Interview], [2026-12-02],
  [D27], [Teams], [Supersedes D10: `competitor` in the file, team sets bound by schedule rows (#adr("0053"))], [#course("LOG200")'s game labs rank teams], [Interview], [2026-12-06],
  [D28], [Live ranking], [Brought back into scope as leaderboard files (#adr("0052")) and game activities with `[ladder]` or `[tournament]` (#adr("0054"))], [#course("LOG200") ranks a lab during the term], [Interview], [2026-12-06],
  [D29], [Namespaces], [An activity and an exercise may share an identifier, amending D17], [With one access path, a row cannot open an exercise: the rule protected nothing and forced a second name on every practice], [Interview], [2026-12-06],
  [D30], [Switch], [Supersedes D18: no migration tool, the routes by exercise are removed at once], [No deployment holds data; two access paths are two gates to keep identical], [Interview], [2026-12-06],
  [D31], [Accommodations], [Deduced from `minutes`, for individual activities; no setting], [A timed session that ignores extra time must not be writable], [Interview], [2026-12-06],
  [D32], [Final submission], [Deduced from the grading rule; no setting], [A graded activity without a final submission must not be writable], [Interview], [2026-12-06],
  [D33], [Order], [After steps 1 to 3 of #adr("0049")], [The routes of activities are written once, with the names of spaces], [Interview], [2026-12-06],
  [D34], [Pinned tests], [A release's identifier covers the hidden tests, and the judge reads those of the job's release], [Students of one sitting must be judged on the same tests], [Interview], [2026-12-08],
  [D35], [Pinned sittings], [Only graded activities pin, amending D13; deduced from the grading rule, no setting], [A practice open all term would keep its mistakes until the end], [Interview], [2026-12-08],
  [D36], [Subgroup reach], [A member is recorded in their innermost group; a holder reaches their group and its subgroups, a lab's holder only their lab], [Each fact is stored once, and a TA can be given one lab], [Interview], [2026-12-11],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    W[1 Final submissions by Schedule::window] --> F[4 Release pinning]
    C[2 Activity reader in content] --> P[3 Publisher: validate, resolve extends]
    C --> A[5 API: activity route + gate]
    P --> M[6 Catalog of activities]
    A --> M
    F --> A
    W --> S[7 Subgroups]
    A --> R[8 after_close]
    C --> G[9 Partial credit, penalties, formula]
    M --> O[10 Open offering]
  ",
  document-context: true,
  width: 100%,
)

+ The judge creates final submissions with `Schedule::window` instead of the SQL `enqueue_finals`: a bug today, independent of the rest; accommodations and `minutes` join it with step 2.
+ The activity reader in `content`: N slots, `draw`, `order`, policy, `points` and `scale`; it replaces the contest reader and `contest_grade`.
+ The publisher: schema, `extends` resolved, resolved files published.
+ Release pinning per sitting and per job.
+ The API: an activity's drawn exercises, and every exercise read through its activity.
+ The catalog lists activities; the routes by exercise are removed.
+ Subgroups and their precedence.
+ `after_close`.
+ Partial credit, penalties, then the formula.
+ The open offering.

Steps 1, 2 and 5 come first (D12), after steps 1 to 3 of #adr("0049") (D33); the rest follows without changing the model.

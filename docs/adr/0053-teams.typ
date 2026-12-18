#import "../template.typ": adr, course, ext, mermaid, validation

== ADR-0053 — Teams <adr-0053>

*Status:* proposed. Refines #adr("0020"), #adr("0044") and #adr("0049"). \
*See also:* #adr("0038"), #adr("0052"), #adr("0054").

=== Context

#adr("0044") left teams to their own ADR (D10). They are now needed, because #course("LOG200")'s game labs rank teams instead of people (#adr("0054")). Courses differ. Some hand in individually and others in teams, and some keep the same teams for the whole term while others form new ones for each activity. Spaces outside courses (#adr("0049")) want members to form teams themselves.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Teams declared in the activity file], [Everything in one file.], [Nominative data in a file (#adr("0044"), D3); a new file per change of team.],
  [A team scope setting: per space or per activity], [Says both cases out loud.], [A mode; two code paths for one concept.],
  [Team sets in the database, bound by schedule rows], [Per term and per activity are the same model: one set bound to many activities, or to one.], [A new schedule binding to validate.],
)

=== Decision

*The file says whether; the database says who.* An activity sets `competitor = "individual" | "team"` (default `individual`). Teams never appear in a file.

*A team belongs to a team set.* A team set is a database entity of a space, with its formation rule and sizes. A team belongs to one set, and an account is in at most one team of a set. A schedule row of a team activity names the set it uses, and the schedule import refuses a team activity without a set, as well as an individual activity with one. One set bound to every lab of a term gives teams for the term, and a set bound to one activity gives teams for that activity. No scope setting exists.

Formation is a setting of the set, made of `formation = "staff" | "members" | "both"`, `min_size`, `max_size` and `locks_at`. Staff (`manage_members`) create teams through the interface or a CSV import. Members create a team, invite by handle and accept. After `locks_at`, only staff change a team. A team below `min_size` at the lock cannot submit, and the dashboard lists it.

*A team shares its competition, not its workspace.* Submissions, results, grade and leaderboard row belong to the team. Any member submits for it, and every job records the member who submitted. Drafts stay personal (#adr("0038")), so there is no shared editing. Every member receives the team's grade.

A team activity's window comes from the rows that target the team's group, the set, or the team itself, which means an extension can target a team. Individual accommodations do not apply to a team activity, since applying one would reveal it to teammates. Staff grant a team extension instead.

A team has a name, unique in its set and shown as plain text. It ranks as one row (#adr("0052")) and its members are not listed. The row shows the team's name only if every member opted in for that space, and is anonymous otherwise.

A member leaving a space leaves its teams. The team keeps its submissions and results, with the submitter shown as a former member, and they are purged with the set's space (#adr("0049")).

#mermaid(
  "
  erDiagram
    SPACE ||--o{ TEAM_SET : \"defines\"
    TEAM_SET ||--o{ TEAM : \"holds\"
    TEAM ||--o{ TEAM_MEMBER : \"has\"
    ACCOUNT ||--o{ TEAM_MEMBER : \"is\"
    SCHEDULE_ROW }o--o| TEAM_SET : \"binds, for a team activity\"
    TEAM ||--o{ JOB : \"submits, each with its member\"
    TEAM_SET {
      string formation \"staff, members or both\"
      int min_size
      int max_size
      timestamp locks_at
    }
  ",
  document-context: true,
  width: 100%,
)

=== Consequences

- Teams for a term and teams for one activity are one model. The only difference is how many rows bind the set.
- A grade, a leaderboard row and an entry in a game (#adr("0054")) have one owner type, the competitor, which is an account or a team.
- Accommodations stay private in team activities, at the cost of a team extension when one is needed.
- Out of scope: shared drafts, collaborative editing, peer evaluation.

#validation(id: "V-0053")[
  A team activity row without a set, and an individual activity row with one, are refused at import. An account cannot join two teams of one set. After `locks_at`, a member can no longer leave or invite. A team below `min_size` cannot submit. A submission by one member shows in every member's results with its submitter. A member with a 33 % accommodation gets no extra time in a team activity; a team extension moves the whole team's window. A team row is anonymous until every member opts in. The same set bound to three labs keeps its teams across them.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Competitor], [`competitor = "individual" | "team"` in the activity file], [Some courses hand in alone, others in teams], [Interview], [2026-12-06],
  [D2], [Formation], [`staff`, `members` or `both`, with sizes and a lock date, per team set], [A course locks its teams; a community lets members form them], [Interview], [2026-12-06],
  [D3], [Lifetime], [Team sets bound by schedule rows; no scope setting], [Teams for a term and for one activity are the same model], [Interview], [2026-12-06],
  [D4], [Sharing], [Submissions, results, grade and ranking shared; drafts personal], [Shared editing needs write-conflict rules (#adr("0038"))], [Interview], [2026-12-06],
  [D5], [Accommodations], [Not applied to team activities; team extensions instead], [Applying one would reveal it to teammates], [Red Team], [2026-12-06],
  [D6], [Privacy], [A team's name shows on a leaderboard only if every member opted in], [A name can identify its members (#ext("law25")[Law 25])], [Red Team], [2026-12-06],
  [D7], [Departures], [Team data stays with the team, submitter shown as a former member], [One member leaving must not erase the team's work], [Red Team], [2026-12-06],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    C[1 competitor setting] --> S[2 Team sets and teams]
    S --> B[3 Schedule rows bind a set]
    B --> J[4 Team jobs and results]
    J --> W[5 Team windows and extensions]
    S --> F[6 Formation by members]
  ",
  document-context: true,
  width: 100%,
)

+ `competitor` in the activity reader.
+ Team sets and teams, created by staff and by CSV.
+ Schedule rows bind a set; the import checks it.
+ Jobs, results and grades owned by a competitor.
+ Team windows and team extensions.
+ Formation by members, invitations and the lock.

Steps 1 to 5 are part of the #course("LOG200") MVP; step 6 follows with the communities of #adr("0049").

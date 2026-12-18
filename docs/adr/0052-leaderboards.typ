#import "../template.typ": adr, course, ext, mermaid, validation

== ADR-0052 — Leaderboards <adr-0052>

*Status:* proposed. Refines #adr("0044"). Applies #adr("0007"), #adr("0046"), #adr("0049"), #adr("0050") and #adr("0053"). Refined by #adr("0054"). \
*See also:* #adr("0033"), #adr("0040"), #adr("0043").

=== Context

#adr("0044") put a live ranking out of scope, but #course("LOG200") ranks a lab during the term (#adr("0054")), and communities (#adr("0049")) want leaderboards like those on #ext("codingame")[CodinGame] and #ext("hackerrank")[HackerRank], on several criteria: points, an #ext("icpc")[ICPC] contest, performance, code size, a game rating. A ranking shows a person's results to others, and in a course those results are academic records under #ext("law25")[Law 25].

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A criterion field in the activity file], [No new file.], [No ranking across activities: a season or a month of challenges.],
  [An implicit ranking per space], [Nothing to configure.], [One criterion for every use; a course gets a ranking nobody chose.],
  [A leaderboard file naming its activities and its rule], [One model for one or many activities; nothing exists unless declared.], [A new file type to validate.],
)

=== Decision

*A leaderboard is a file of a source*, `leaderboards/<id>.toml`, published like an activity, with a published JSON Schema and unknown fields refused. It names one or more activities of its space, a rule and when it is shown. No leaderboard exists unless a file declares it.

*The rule is a catalog entry or a formula.*
- `points`: the activity grades summed, with a tie going to the earlier time of the last improvement.
- `icpc`: items solved, then the sum of solve times plus a penalty per failed attempt, where a failed attempt is as defined by #adr("0044") (a `check` job `done` with a case not `passed`).
- `instructions`: instructions counted by #adr("0007") on the passing submission and summed over items. Fewer is better.
- `size`: bytes of the passing submission's files. Fewer is better.
- `elo` (with `initial` and `k`) over the matches of ladder activities, and `bracket`, a tournament's final standings (#adr("0054")). Other rules refuse a game activity, and these two refuse any other.
- a formula in #adr("0044")'s bounded grammar, over points, items solved, failed attempts, solve times, instructions and size.

Only a final verdict counts, hidden cases included, and a `replaced` or `failed` job never counts. For games, only a checked match result counts, and a match discarded by the judge never counts (#adr("0054")).

A row is a competitor. A leaderboard ranks the competitors of its activities, which are accounts, or teams for a team activity (#adr("0053")).

*Languages are not compared.* The setting is `partition = "language" | "none"`. With `"none"`, `instructions` and `size`, alone or in a formula, are refused unless every named activity allows exactly one language (#adr("0046")).

When the ranking is shown is a setting, `reveal = "live" | "frozen" | "after_close"`. `"frozen"` requires `freeze_minutes`, the time before the close from which others see the ranking as it stood, while a member always sees their own row live. The schema refuses `freeze_minutes` with any other value.

*Appearing is the member's choice.* Every member is ranked, but appears under their handle or a per-space pseudonym only if they opt in for that space. Otherwise their row shows as anonymous to others and in full to themselves. The pseudonym is generated, stable within the space and unlinkable across spaces. The default is not to appear, in every space. Staff holding `view_results` read results through the dashboard instead of the leaderboard. A team appears under its name only if every member opted in (#adr("0053")).

Each leaderboard keeps one row per competitor, updated when a final job or a match finishes, and the ordering is done at read time. Leaving a community turns the member's rows in it anonymous (#adr("0049")).

#mermaid(
  "
  flowchart LR
    J[Final job done] --> U[Row of the member<br/>in each leaderboard naming the activity]
    U --> O{reveal}
    O -->|live| SHOW[Ranking shown]
    O -->|frozen, inside the freeze| SNAP[Ranking as at the freeze<br/>own row live]
    O -->|after_close, still open| OWN[Own row only]
    SHOW --> P{Member opted in?}
    SNAP --> P
    P -->|yes| NAME[Handle or space pseudonym]
    P -->|no| ANON[Anonymous row]
  ",
  document-context: true,
  width: 100%,
)

=== Consequences

- A season, a monthly challenge or a single contest is one file. A new criterion is a catalog entry or a formula, never a mode.
- `instructions` depends on #adr("0007") being built, whereas the other rules need only verdicts, times and match results.
- No one appears in a ranking without having chosen to.
- #adr("0044")'s "a live ranking" leaves its out-of-scope list.
- Leaderboards are part of the #course("LOG200") MVP, every rule but `instructions`.

#validation(id: "V-0052")[
  A leaderboard ranking `instructions` over activities allowing Python and C with `partition = "none"` is refused. `freeze_minutes` with `reveal = "live"` is refused. A replaced or judge-failed check costs no ICPC penalty. During the freeze, others see the ranking as it stood and a member sees their own row live. A member who did not opt in appears as anonymous to others and with their rank to themselves. The same account's pseudonyms differ in two spaces. A member leaving a community turns their row anonymous. An `elo` leaderboard naming a non-game activity, and an `icpc` leaderboard naming a ladder, are refused. A team activity ranks one row per team.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Scope], [`leaderboards/<id>.toml` naming one or more activities], [One model for a contest and a season], [Interview], [2026-12-06],
  [D2], [Criteria], [`points`, `icpc`, `instructions`, `size`, or a bounded formula], [The four known uses; the formula covers the rest (#adr("0044"))], [Interview], [2026-12-06],
  [D3], [Privacy], [Opt-in per member and space, handle or space pseudonym, default off everywhere], [A ranking discloses results (#ext("law25")[Law 25])], [Interview], [2026-12-06],
  [D4], [Languages], [`partition` per language; `instructions` and `size` refused across languages], [Counts and sizes do not compare between Python and C], [Interview], [2026-12-06],
  [D5], [Reveal], [`live`, `frozen` with `freeze_minutes`, or `after_close`], [A policy is a setting, not a mode (#adr("0044"))], [Interview], [2026-12-06],
  [D6], [Verdicts], [Final verdicts only; replaced or failed jobs never count], [A ranking must not depend on the queue or judge failures], [Red Team], [2026-12-06],
  [D7], [Games], [`elo` and `bracket` rules over match results (#adr("0054"))], [#course("LOG200") ranks its game lab by rating, then by tournament], [Interview], [2026-12-06],
  [D8], [Competitor], [A row is an account or a team (#adr("0053"))], [Some courses compete in teams], [Interview], [2026-12-06],
  [D9], [Delivery], [Every rule but `instructions` in the #course("LOG200") MVP], [`instructions` waits for #adr("0007") without changing the schema], [Interview], [2026-12-06],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    F[1 File, schema, validation] --> R[2 Rows updated by final jobs]
    R --> P[3 Opt-in and pseudonyms]
    P --> V[4 Reveal and freeze]
    R --> I[5 instructions rule, after ADR-0007]
  ",
  document-context: true,
  width: 100%,
)

+ The leaderboard file, its schema and the publisher's checks.
+ Rows per competitor updated when a final job finishes; `points`, `icpc`, `size` and the formula.
+ Opt-in, handles and per-space pseudonyms.
+ `reveal` and the freeze.
+ The `instructions` rule, once #adr("0007") measures.

Steps 1 to 4 are part of the #course("LOG200") MVP; `elo` and `bracket` come with #adr("0054")'s steps 4 and 6.

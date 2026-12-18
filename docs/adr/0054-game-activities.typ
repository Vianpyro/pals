#import "../template.typ": adr, course, ext, mermaid, validation

== ADR-0054 — Game activities: matches, ladders and tournaments <adr-0054>

*Status:* proposed. Refines #adr("0014"), #adr("0044") and #adr("0048"). Applies #adr("0013"), #adr("0021"), #adr("0022"), #adr("0023"), #adr("0052") and #adr("0053"). \
*See also:* #adr("0002"), #adr("0030"), #adr("0039"), #adr("0046").

=== Context

#course("LOG200") ranks its Isolation lab with #ext("log200-scoreboard")[LOG200-Scoreboard]. Teams submit a Java jar. A ladder makes the teams play each other around the clock, in #ext("gvisor")[gVisor] sandboxes under a referee. An Elo ranking, replays and a live view of the games in progress follow. A double-elimination tournament is rehearsed every week, then decides the final standings. A second #course("LOG200") game is known.

Nothing in the platform fits this, since an item is judged against cases, a job judges one submission, and a leaderboard ranks verdicts (#adr("0052")). Running the Scoreboard beside the platform would mean two queues, two databases and team tokens outside accounts, with a load that escapes exam priority (#adr("0022")).

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The Scoreboard as a linked service], [Already works.], [Two queues and databases; capacity outside exam priority; identities outside the platform.],
  [Game logic in the core], [One less contract.], [A branch per game in the core (#adr("0014"), rule 1).],
  [A game pack extension point and a generic arena in the core], [Two known games; the core knows no rule of any game.], [A new job kind, a new family and a contract to keep stable.],
)

=== Decision

*A game is a family of item.* `exercises/<id>/exercise.toml` holds a `[game]` table (#adr("0048")): `pack`, `players`, `move_ms` and the options the pack's schema allows. The statement and public files are those of any item, but there are no cases. The reference solution is a player that must complete a game against the pack's baseline bot at publication.

*A game pack is an extension point* (#adr("0014")), justified by two known games. `packs/games/<id>/` holds:
- a referee, run in the sandbox. Its contract is the Scoreboard's referee contract v1, generalized to N seats. The referee writes a ready marker, then players connect in seat order. It may write one-line event objects, flushed as written, and it ends with one result object (version, outcome per seat, reason, the game record, time per move) and exit code 0;
- the schema of its options and of its records;
- a baseline bot for the acceptance check;
- a viewer component that renders a record and a live event stream as data;
- a conformance suite: golden records replayed, illegal moves refused, every reason produced.

The Scoreboard's `isolation-core` and referee become the Isolation pack.

A competitor, which is an account or a team (#adr("0053")), submits a program built by its language pack (#adr("0013"), #adr("0046")). An acceptance check plays it against the baseline bot. Only an accepted build becomes the competitor's entry, and its latest accepted build is its current entry.

*A match is a job kind.* It names its entries, their seats, an opening and `move_ms`. The judge starts the referee and one sandbox per player, each on its own dedicated cores so that every player has the same computing power. A private network joins each player to the referee only, and there is no other network. The result is untrusted (#adr("0023")), so its schema and size are checked before it is stored. A match that fails on the judge's side is discarded and never counted.

*An activity runs a ladder or a tournament, one table or the other.*
- `[ladder]`: during the activity's window, the scheduler keeps pairing entries, in pairs that share an opening with seats swapped. An entry plays one pair at a time. Ladder matches run in the background priority class and never use judges reserved for an exam (#adr("0021"), #adr("0022")).
- `[tournament]`: `format` from a catalog (first `double_elimination`), `best_of`, `final_best_of`, `move_ms`, and `seeds`, the leaderboard whose order seeds the bracket. Schedule rows say when it runs (#adr("0020")), so a weekly rehearsal is one row per week. At its start, a tournament pins each competitor's current entry, as a sitting pins its releases (#adr("0044")). Its judges are reserved from its number of entries, as for an exam but below exams.

Referee event lines are streamed to the browser in the same way as the run pipeline (#adr("0030")), and every match stores its record. The pack's viewer shows both the live stream and the replay. What is visible follows the leaderboard's `reveal` (#adr("0052")).

#adr("0052") gains two rules: `elo` (with `initial` and `k`) over the matches of ladder activities, and `bracket`, a tournament's final standings. A tournament's matches never change a ladder's Elo.

Remote play is out of scope, because the platform would check neither the code nor the hardware. So are analysis, profiling and head-to-head statistics, which can come back as viewer features.

#mermaid(
  "
  flowchart LR
    SUB[Competitor submits] --> BUILD[Language pack builds]
    BUILD --> ACC{Acceptance:<br/>game vs baseline bot}
    ACC -->|fails| REJ[Rejected, reason shown]
    ACC -->|passes| ENTRY[Current entry]
    ENTRY --> LAD[Ladder scheduler<br/>pairs, seats swapped]
    ENTRY -->|pinned at start| TOUR[Tournament bracket]
    LAD --> MATCH[Match job:<br/>referee + one sandbox per player,<br/>dedicated cores, private network]
    TOUR --> MATCH
    MATCH -->|event lines| LIVE[Live view, SSE]
    MATCH -->|result checked| REC[(Record and result)]
    REC --> ELO[Leaderboard rule elo]
    REC --> BR[Leaderboard rule bracket]
    REC --> VIEW[Replay in the pack's viewer]
  ",
  document-context: true,
  width: 100%,
)

=== Consequences

- The judge gains a job kind and slots of dedicated cores, and #adr("0039")'s sizing must include a ladder running all day beside the exams.
- The platform's queue, database, accounts and interface replace the Scoreboard's SQLite store, pages and team tokens. Its game crates live on as the Isolation pack.
- A new game is a pack, never a change to the core.
- How a lab's grade follows from its ranking remains to be decided with the instructor. The grading formula of #adr("0044") can take rank and rating as inputs without a schema change.

#validation(id: "V-0054")[
  The Isolation pack passes its conformance suite, and so does the second #course("LOG200") game. A jar that loses on time to the baseline bot is not accepted. In a match, a player can reach the referee and nothing else, and both players get the same cores. A referee result over the size limit, or failing its schema, is discarded and counts nowhere. Under a simulated exam, no exam job waits behind a ladder match. A tournament started on Wednesday plays the entries current at its start, even if a team submits during it. A tournament's matches leave the ladder's Elo unchanged. A game in progress shows in the live view move by move, and its replay matches the live moves.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Need], [Live ranking kept and brought into the #course("LOG200") MVP], [The course ranks a lab during the term], [Interview], [2026-12-06],
  [D2], [Basis], [The Scoreboard is ported as a game pack, not linked as a service], [One queue, one priority for exams, one identity], [Interview], [2026-12-06],
  [D3], [Extension point], [Game pack under #adr("0014")], [Two #course("LOG200") games are known], [Interview], [2026-12-06],
  [D4], [Features], [Ladder with Elo and replays, live view, tournament], [What #course("LOG200") uses], [Interview], [2026-12-06],
  [D5], [Excluded], [Remote play; analysis, profiling and duel statistics], [Unchecked code and hardware; not needed to rank], [Interview], [2026-12-06],
  [D6], [Fairness], [Dedicated cores per player, private network to the referee only], [Time per move must mean the same for both players], [Red Team], [2026-12-06],
  [D7], [Priority], [Ladder in the background class; tournaments reserved below exams], [The exam is the platform's critical load], [Red Team], [2026-12-06],
  [D8], [Pinning], [A tournament pins every entry at its start], [A submission during a bracket must not change it], [Red Team], [2026-12-06],
  [D9], [Trust], [Referee results schema- and size-checked; judge failures never counted], [Content is untrusted (#adr("0023")); a ranking must not depend on the judge's health], [Red Team], [2026-12-06],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    T[ADR-0053 Teams] --> E[2 Entries and acceptance]
    P[1 Game pack contract, Isolation pack] --> E
    E --> M[3 Match job kind]
    M --> L[4 Ladder scheduler and elo]
    M --> V[5 Records, replays, live view]
    L --> TO[6 Tournament and bracket]
  ",
  document-context: true,
  width: 100%,
)

+ The game pack contract and the Isolation pack, with its conformance suite.
+ Entries and the acceptance check (needs #adr("0053") for team entries).
+ The match job kind in the judge, with dedicated cores and the private network.
+ The ladder scheduler and the `elo` rule.
+ Records, replays and the live view.
+ Tournaments, pinning and the `bracket` rule.

All six steps are part of the #course("LOG200") MVP; the second game's pack follows step 1.

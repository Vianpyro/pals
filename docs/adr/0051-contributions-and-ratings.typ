#import "../template.typ": adr, ext, mermaid, validation

== ADR-0051 — Community contributions, approval and ratings <adr-0051>

*Status:* proposed. Refines #adr("0038"), #adr("0048") and #adr("0050"). \
*See also:* #adr("0005"), #adr("0023"), #adr("0044"), #adr("0049").

=== Context

The commons (#adr("0050")) needs content. As in #ext("codingame")[CodinGame]'s community contributions, any account should be able to propose an exercise on the platform, without a Git repository; it starts as a draft and becomes official only once other users approve it. Every exercise can also be rated up or down.

#adr("0044") refuses definitions stored in the database, since the release must say what it holds; and the publisher reads trees from Git objects under #adr("0023")'s refusals. The API runs on several machines (#adr("0010")), so a repository on one machine's disk cannot be its working copy.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Pull requests on a public catalog repository], [Nothing to build.], [Votes happen outside the platform; a GitHub account is required.],
  [Contribution files in the database until approval], [Edited like a draft.], [Two formats to keep in step; the release no longer comes from a tree.],
  [Working copy as a draft, versions committed to an internal Git tree], [The working copy is replicated like any draft; the publisher reads the same format as a source.], [A Git store to back up.],
)

=== Decision

*A contribution is an exercise in #adr("0048")'s format proposed for the commons.* Its working copy is a draft (#adr("0038")), stored in #ext("postgresql")[PostgreSQL] and edited in the web editor, or filled from an uploaded archive. The archive goes through #adr("0023")'s refusals before anything is stored: no link, no `..`, no special file, and file, size and count limits.

*Submitting creates a version.* The publisher, the only writer, commits the draft into the contributions repository, an internal Git store with no exposed server, backed up with the database. It validates the version as any source: schema, sanitizer, and the reference solution run through the real judge on every case, charged to the commons budget and to the contributor's.

*A version has one state.* A typed state machine: `in_review`, then `official` or `rejected`; `official` can become `withdrawn` (#adr("0050")). Editing an official exercise opens a new version in review; the previous version stays official, and pinned references keep it, until the new one is approved.

*Approval needs N qualified approvals.* N is a platform setting. An approval counts only from an account that solved that version (every case passed, hidden ones included) and is not its author. Reviewers see the statement and visible cases and run the exercise; hidden cases and the solution are visible only to the author and to holders of `view_private_content` in the commons. A holder of `moderate` in the commons can reject a version, veto its approval or withdraw it.

*Ratings are one vote per account and exercise.* `+1` or `−1`, changeable, open only after the account has at least one judged submission on that exercise. In an activity that releases grades, voting opens when that activity closes for the student. Only totals are shown; a vote is stored to keep it unique and deleted with its account. Ratings exist in every space: a commons exercise's total is platform-wide, a source exercise's total is shown inside its space.

*Licence.* Submitting accepts #ext("cc-by-sa")[CC BY-SA 4.0] for statements and prose, and the #ext("mit")[MIT] licence for code (stub, templates, tests, solution). When an author deletes their account, the attribution becomes "former member" and the exercise stays. Approvals given by a deleted account stay, anonymous.

*Bounds.* An account has a maximum number of versions in review; each submission is charged as a publication.

#mermaid(
  "
  stateDiagram-v2
    [*] --> Draft: web editor or archive
    Draft --> InReview: submit (publisher commits, validates)
    InReview --> Official: N approvals from solvers, no veto
    InReview --> Rejected: moderator
    InReview --> Draft: author withdraws for changes
    Official --> Withdrawn: moderator
    Official --> Official: new version approved, old one kept for pins
  ",
  document-context: true,
  width: 100%,
)

=== Consequences

- Anyone can grow the commons without Git; the publisher remains the only path into a release.
- A new kind of platform data, the contributions repository, joins the backups (#adr("0010")).
- Approvals reflect people who solved the exercise; a group of friends can still approve together, which moderation answers.
- Ratings give the commons a quality signal and authors feedback, without exposing who voted.

#validation(id: "V-0051")[
  An archive holding a symbolic link, a `../` path or a 10 GB file is refused before storage. A version whose reference solution fails a case does not enter review. An approval from the author or from an account that did not solve the version does not count. A moderator's veto keeps a version out of the commons. A new version in review leaves activities pinned to the previous one unchanged. A vote before any judged submission, or during a graded activity, is refused. A deleted author's exercise stays, credited to a former member. A second API machine edits the same contribution's draft.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Contributions], [Exercises proposed on the platform, draft first, official after approval], [CodinGame's community model], [Interview], [2026-12-06],
  [D2], [Storage], [Internal Git tree written by the publisher; no exposed Git server], [One format and one pipeline with the sources (#adr("0050"))], [Interview], [2026-12-06],
  [D3], [Approval], [N approvals from accounts that solved the version, author excluded; moderator veto and withdrawal], [Approvers must have tried it; moderation answers collusion], [Interview], [2026-12-06],
  [D4], [Versions], [Each new version is reviewed again; the previous one stays official until then], [Pins must keep working; a fix must not skip review], [Interview], [2026-12-06],
  [D5], [Ratings], [+1/−1 per account and exercise after a judged submission, everywhere; closed during a graded activity], [Signal without noise or exam interference], [Interview], [2026-12-06],
  [D6], [Licence], [CC BY-SA 4.0 for prose, MIT for code, accepted at submission], [Official exercises outlive their author's account], [Red Team], [2026-12-06],
  [D7], [Archive], [#adr("0023")'s refusals applied before the draft is stored], [An archive is an injection vector], [Red Team], [2026-12-06],
  [D8], [Working copy], [The working copy is a #adr("0038") draft in PostgreSQL; the publisher is the only writer of the tree], [A disk repository breaks stateless API machines (#adr("0010"))], [Red Team], [2026-12-06],
  [D9], [Departures], [Approvals and authorship stay, anonymous, after account deletion], [An approval is an event; official status must not flip], [Red Team], [2026-12-06],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    D[1 Contribution drafts and archive import] --> V[2 Versions committed and validated]
    V --> A[3 Approval and moderation]
    A --> C[4 Official versions in the commons]
    V --> R[5 Ratings]
  ",
  document-context: true,
  width: 100%,
)

+ Contribution drafts in the web editor, archive import under #adr("0023")'s refusals.
+ Versions committed to the contributions repository and validated by the publisher.
+ Approval, veto and withdrawal.
+ Official versions published in the commons (#adr("0050")).
+ Ratings, which apply to source exercises as soon as step 1 of #adr("0050") exists.

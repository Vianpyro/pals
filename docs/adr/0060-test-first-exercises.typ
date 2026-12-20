#import "../template.typ": adr, mermaid, validation

== ADR-0060 — Test-first exercises <adr-0060>

*Status:* proposed, deferred to V1. Extends #adr("0032") and #adr("0048"); refines #adr("0040"). \
*See also:* #adr("0008"), #adr("0013"), #adr("0015"), #adr("0022"), #adr("0023"), #adr("0033"), #adr("0038"), #adr("0042"), #adr("0045"), #adr("0059").

=== Context

An instructor wants an exercise that checks whether a student understands a statement and can work test first. The student reads the statement and writes their tests, then validates them and writes the code. After validation the tests can no longer change. The tests count in the grade, and tests that cover the edge cases of the statement should earn more.

#adr("0032") already grades student tests. A test counts when the reference solution $R$ passes it and a defective program $D_i$ fails it. Each $D_i$ can miss exactly one edge case, so "the student tested the empty array" becomes "the student's tests reveal the mutant that mishandles the empty array". What #adr("0032") lacks for this exercise is an order between the two parts. Its find-and-fix exercise is two items in a section with sequential navigation (#adr("0015")), and nothing there stops a student from going back to the first item and editing it. The final submission is the last draft at the close, and no button ends an item early (#adr("0040")).

A test that only the reference passes can also pin down a behaviour the statement leaves open, such as the order of equal elements, the spacing of a free format or one answer among several valid ones. That test would be graded as valid while it rejects correct programs.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Two items in a sequential section, as in #adr("0032")], [Nothing new.], [The tests stay editable; the statement is written twice or cross-referenced; the activity must keep the two items together.],
  [Two items linked by a dependency declared in the activity], [The code item can be reused alone.], [A cross-item rule in the activity schema for a pair that is never used apart; the statement still lives twice.],
  [One item of a `test-first` family, with a tests phase and a code phase], [One directory, one statement, one reference; the lock belongs to the item.], [A new family, and two drafts for one item.],
)

=== Decision

*A test-first exercise is one item of the `test-first` family, in two phases.* In the tests phase the student writes tests. Validating them locks the tests and opens the code phase, and nothing returns to the tests phase except a staff action.

#mermaid(
  "
  flowchart LR
    T[Tests phase<br/>tests editable] -->|student validates| C[Code phase<br/>tests read-only]
    C -.->|staff reopens, recorded| T
    T -->|close without validation| G0[Tests graded, code earns nothing]
    C -->|close| G[Tests and code graded]
  ",
  document-context: true,
  width: 100%,
)

==== Content

```text
exercises/<id>/
├── exercise.toml                [test-first] table
├── statement.md
├── public/<pack>/               starter files of the code phase
├── solution/<pack>/             reference R
├── alternatives/<name>/<pack>/  other correct programs, optional
├── mutants/<name>/<pack>/       defective programs
├── mutants.toml                 name, title and weight of each mutant
└── assessment/                  cases of the code phase (ADR-0048, ADR-0059)
```

```toml
# exercise.toml
title = "Sort a list of grades"

[test-first]
compare = "lines"
tests_share = 40
max_tests = 10

# mutants.toml
[[mutant]]
name = "empty"
title = "Empty list"
weight = 2
```

The `[test-first]` table accepts every field of `[code]` (#adr("0048")), which apply to the code phase, and two of its own. `tests_share` is the percentage of the item's points that the tests earn, from 1 to 99, and the cases of `assessment/` earn the rest. `max_tests` is the number of tests a student may write, 10 by default and at most 30. A mutant's `title` names the defect and its `weight` is 1 by default. Names and titles follow the rules of cases (#adr("0048")).

`alternatives/` and `mutants/` are mounted only in the sandbox that runs them, as `solution/` is (#adr("0048")). A student's test is the form of the code phase's runner. For standard I/O it is an input and an expected output, like a personal test (#adr("0042")), and it does not depend on the language, so one pack per mutant is enough. For unit tests (#adr("0045")) it is a test source in the student's pack, and every allowed pack needs every mutant.

The publication proves the item before publishing it. Every alternative passes every case of `assessment/`. Every mutant fails at least one of those cases, since a mutant that no instructor case reveals may be equivalent to $R$, and no student could earn its points. An item holds at most 20 mutants.

==== Tests phase

The tests are a draft of their own, saved with the protocol of #adr("0038"), because they are graded. Personal tests keep the "last write wins" of #adr("0042") only because they are not graded. The draft holds at most `max_tests` tests, each with the limits of #adr("0042").

A test is *valid* when $R$ and every alternative pass it, and it *reveals* a mutant when it is valid and the mutant fails it. Alternatives refuse tests that pin down a behaviour the statement leaves open. What the student sees of a test run is the feedback setting of #adr("0032"), unchanged: each test's validity and the mutants it reveals, only whether one test is invalid, or no run at all.

*Validation locks the tests for good.* The student validates with an explicit action and confirms it in a dialog that says the tests can no longer change. The API refuses it while the draft holds no test or has unsaved changes. It records the draft revision, which becomes the tests' final submission. The phase is an enum, `tests` or `code { revision, at }`, and the API refuses any write to the tests draft in the code phase. Staff may return a student to the tests phase. The action is recorded with its author and time, and the student's code draft is kept.

A student who never validates is graded on their last tests draft at the close, and the code phase earns nothing, because the order of the phases is the exercise.

==== Code phase

The code phase is a code exercise as in #adr("0048"), with the cases of `assessment/` and every disclosure and verdict form of #adr("0059"). The locked tests stay visible, read-only, in a tab of their own beside the personal tests. They run with every precheck and check as personal tests do (#adr("0042")), in the browser for a retained language and copied into the `precheck` or `check` job otherwise. Their results are shown, and they never change the verdict, the draft saved by a passing precheck, or the score of the code. The code is graded on the instructor's cases only, so a student who wrote few or easy tests gains nothing in this phase. Personal tests remain available.

==== Grade

The tests earn `tests_share` percent of the item times the share of mutant weight revealed by at least one valid locked test. An invalid test earns nothing and costs nothing. The code earns the rest of the item from its cases. Once the grade is released (#adr("0040")), the student sees each test's validity and the title of each mutant, revealed or not. Staff see in addition which test revealed which mutant.

Performance defects, which #adr("0032") reveals by an instruction factor, are not mutants of this family yet. `mutants.toml` reserves a `budget` field and refuses it as "not yet supported".

=== Consequences

- The family table gains `[test-first]`, beside the reserved names of #adr("0048").
- An item has two drafts and a phase. The API stores the phase with its lock revision, and the staff action that reopens it.
- Judging a test run costs one run per program, with all tests in one sandbox per program (#adr("0033")): $1 + a + m$ runs for $a$ alternatives and $m$ mutants, bounded by `max_tests`, the 20 mutants and the offering's quota (#adr("0022")).
- A mutant that no instructor case reveals is refused, so the author writes a case for every edge case the mutants cover. Those cases also grade the code phase.
- With the validity feedback on, $R$ and the alternatives are oracles the student can query, as #adr("0032") accepts.
- A mutant is a short program that an agent can write from a list of edge cases, and the publication proof catches the equivalent ones.

#validation(id: "V-0060")[
  A test-first exercise in standard I/O has a reference, one alternative that orders equal grades differently, and three mutants weighted 2, 1 and 1. A test that only $R$ passes is invalid. A test that reveals the mutants of weight 2 and 1 earns 75% of `tests_share`. Validation with an empty or unsaved draft is refused, and after validation a `PUT` on the tests draft is refused. A staff reopen is recorded and keeps the code draft. A student who never validates scores zero on the code. In the code phase, a failing locked test leaves the precheck passing and the code score unchanged. A mutant that no case of `assessment/` reveals, and an alternative that fails a case, are refused at publication. In a unit-test exercise, a pack missing a mutant is refused. Validating, reading the locked tests and the reopen dialog work by keyboard and pass an accessibility check.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Shape], [One `test-first` item with two phases], [One statement and reference; the lock belongs to the item], [Interview], [2026-12-20],
  [D2], [Edge cases], [Weighted mutants named by their defect, as in #adr("0032")], [A revealed mutant proves the edge case was tested], [Interview], [2026-12-20],
  [D3], [Validity], [Valid means passed by $R$ and every alternative], [Tests must not pin down what the statement leaves open], [Red Team], [2026-12-20],
  [D4], [Lock], [Explicit, confirmed and final; staff may reopen, recorded], [The point of the exercise is the order; a misclick needs a way back], [Interview], [2026-12-20],
  [D5], [Locked tests], [Visible read-only in the code phase and run as personal tests], [Hiding a student's own tests would make no sense], [Interview], [2026-12-20],
  [D6], [Grade], [Tests count by `tests_share`; the code is graded on instructor cases only], [The exercise grades understanding and TDD], [Interview], [2026-12-20],
  [D7], [Mutant proof], [Every mutant fails an instructor case at publication], [Equivalent mutants would give unearnable points], [Red Team], [2026-12-20],
)

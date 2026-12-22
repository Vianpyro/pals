#import "../template.typ": adr, course, mermaid, validation

== ADR-0060 — Test-first exercises <adr-0060>

*Status:* proposed, deferred to V1. Extends #adr("0032"), #adr("0045"), #adr("0047") and #adr("0048"); refines #adr("0040"); applies #adr("0044"). \
*See also:* #adr("0008"), #adr("0013"), #adr("0015"), #adr("0022"), #adr("0023"), #adr("0033"), #adr("0038"), #adr("0042"), #adr("0046"), #adr("0059").

=== Context

An instructor wants an exercise that checks whether a student understands a statement and can work test first. The student reads the statement and writes their tests, then validates them and writes the code. After validation the tests can no longer change. The tests count in the grade, and tests that cover the edge cases of the statement should earn more.

#adr("0032") already grades student tests. A test counts when the reference solution $R$ passes it and a defective program $D_i$ fails it. Each $D_i$ can miss exactly one edge case, so "the student tested the empty array" becomes "the student's tests reveal the mutant that mishandles the empty array". What #adr("0032") lacks for this exercise is an order between the two parts. Its find-and-fix exercise is two items in a section with sequential navigation (#adr("0015")), and nothing there stops a student from going back to the first item and editing it. The final submission is the last draft at the close, and no button ends an item early (#adr("0040")).

A test that only the reference passes can also pin down a behaviour the statement leaves open, such as the order of equal elements, the spacing of a free format or one answer among several valid ones. That test would be graded as valid while it rejects correct programs. A test whose input lies outside the statement's domain, such as a negative count where the statement promises a positive one, raises the same problem, because the programs may disagree there without any of them being wrong.

The runners differ in what a student test can reach. In standard I/O, $R$ only reads the student's input. A unit test (#adr("0045")) is code linked into the program it tests, so a test run against $R$ executes student code in $R$'s process. That code can read $R$'s source or memory and turn each test's validity into the answer to a question about $R$, one bit per test and per run. A few well-chosen bits are enough to learn the algorithm, and with it the code phase. The hidden unit tests of #adr("0045") are exposed through a similar channel, but they are worth less than a reference solution.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Two items in a sequential section, as in #adr("0032")], [Nothing new.], [The tests stay editable; the statement is written twice or cross-referenced; the activity must keep the two items together.],
  [Two items linked by a dependency declared in the activity], [The code item can be reused alone.], [A cross-item rule in the activity schema for a pair that is never used apart; the statement still lives twice.],
  [One item of a `test-first` family, with a tests phase and a code phase], [One directory, one statement, one reference; the lock belongs to the item.], [A new family, and two drafts for one item.],
)

For unit tests, three options were weighed.

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Test and $R$ in one process, the channel bounded by the quota], [The runner of #adr("0045") is unchanged.], [The channel stays open, and every allowed pack needs every mutant.],
  [No feedback in the tests phase for unit tests], [Closes the channel at little cost.], [Unit-test students lose the validity feedback that standard I/O students get, and every pack still needs every mutant.],
  [$R$ in a sandbox of its own, reached through a proxy generated from a declared interface], [The student learns only what $R$ answers, the oracle that #adr("0032") accepts. A mutant needs one pack in both runners.], [Grammar 1.1 of #adr("0047"), and proxy and server templates in each pack. The interface carries values only.],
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
├── stub.txt                     input format or interface (ADR-0047), required
├── alternatives/<name>/         other correct programs, optional
├── mutants/<name>/              defective programs
├── mutants.toml                 name, title and weight of each mutant
└── assessment/                  cases of the code phase (ADR-0048, ADR-0059)
```

```toml
# exercise.toml
title = "Sort a list of grades"

[test-first]
compare = "lines"
reference_pack = "python"
tests_share = 40
max_tests = 10

# mutants.toml
[[mutant]]
name = "empty"
title = "Empty list"
weight = 2
```

The `[test-first]` table accepts every field of `[code]` (#adr("0048")), which apply to the code phase, and three of its own. `reference_pack` names the pack in which $R$, the alternatives and the mutants are judged against student tests, so that they all run under the same limits. `solution/` must hold that pack, and `alternatives/<name>/` and `mutants/<name>/` each hold one program in that pack and in no other. `tests_share` is the percentage of the item's points that the tests earn, from 1 to 99, and the cases of `assessment/` earn the rest. `max_tests` is the number of tests a student may write, 10 by default and at most 30. A mutant's `title` names the defect and its `weight` is 1 by default. Names and titles follow the rules of cases (#adr("0048")).

`alternatives/` and `mutants/` are mounted only in the sandbox that runs them, as `solution/` is (#adr("0048")). A student's test is the form of the code phase's runner. For standard I/O it is an input and an expected output, like a personal test (#adr("0042")), compared by the exercise's rule. For unit tests (#adr("0045")) it is a test source in the student's pack. One test is one entry of the runner's report, and this is what `max_tests` counts.

The stub is required, because in both runners it defines the statement's domain. In standard I/O it holds the `read` and `write` statements of grammar 1.0. For unit tests it holds the interface described below and nothing else. The publication refuses an item whose stub and `assessment/` imply different runners.

The publication proves the item before publishing it. Every alternative passes every case of `assessment/`. Every mutant builds, and fails at least one of those cases by a wrong answer, a crash or a time limit that counts as a reveal (see the tests phase). A mutant that no instructor case reveals may be equivalent to $R$, and no student could earn its points. A mutant that does not build would be revealed by any valid test. The publication refuses both. An item holds at most 20 mutants.

==== Interface for unit tests

A unit test never shares a process with $R$, an alternative or a mutant. The program under test runs in a sandbox of its own, behind a server generated for `reference_pack`. The student's test runs in another sandbox and calls the functions of the interface through a proxy generated for the student's pack. The proxy writes the arguments to a pipe that the judge opens, and reads the result back. The student's sandbox therefore holds no file of $R$, and a test learns only the values that $R$ returns.

Grammar 1.1 of #adr("0047") adds function declarations, and the interface is made of them.

```text
function median(grades: integer[] where 0 <= length(grades) <= 1000) returns real,
    fails with empty_list
function sort_grades(changes grades: integer[] where 0 <= grades <= 100)
```

A function takes parameters with the types and constraints of grammar 1.0. `integer[]` is an array whose length travels with it. `changes` marks a parameter that the function may modify, whose new value comes back to the caller. `returns` gives the type of the result, and `fails with` names the errors the function may signal. A function has no body in grammar 1.1, and the starter renders it with a statement hole. Each pack renders a declared error in its own idiom (an exception in Java and Python, an `Err` in Rust, a return code in C) from its `[stub]` templates. The interface carries values only. Pointers shared between caller and callee, callbacks and state shared across calls cannot be declared. Objects with state, reached through handles, will come with a later amendment once an exercise needs them.

Values cross the pipe in the text format of `read` and `write`, which every renderer already writes and reads. A `real` crosses in the shortest decimal form that reads back to the same value. The proxy refuses a value outside a parameter's constraint, and the test is then invalid, just as an input outside the stub is in standard I/O. If the server crashes, or the function signals an error it does not declare, the test ends as `crashed`. Each test starts a new server, so no state carries over from one test to the next, and the test's time limit covers both processes.

The proxy and the starter are generated from the same interface and expose the same signatures. In the code phase, the locked tests therefore compile against the student's own code and run in one process with it, which is safe because that code is the student's. A pack without proxy and server templates cannot host unit tests in this family, and it drops out of the exercise as a pack with a missing capability does (#adr("0046")).

==== Tests phase

The tests are a draft of their own, saved with the protocol of #adr("0038"), because they are graded. Personal tests keep the "last write wins" of #adr("0042") only because they are not graded. The draft holds at most `max_tests` tests, each with the limits of #adr("0042").

A test is *valid* when its input matches the stub and $R$ and every alternative pass it. It *reveals* a mutant when it is valid and the mutant fails it by a wrong answer, a crash or the time limit. The time limit counts only if $R$ and every alternative finish that test within half of the limit. If they do not, the test stays valid but reveals nothing about that mutant. A mutant that is merely slower than $R$ near the limit is therefore never revealed by machine load, while a mutant that loops forever still is. An input outside the stub is reported with its line and column, as #adr("0047") reports it. Alternatives refuse tests that pin down a behaviour the statement leaves open, and the stub refuses tests outside the domain. An author who wants students to test invalid inputs, as #course("LOG240") teaches, widens the stub's constraints and states the expected output for those inputs. What the student sees of a test run is the feedback setting of #adr("0032"), unchanged: each test's validity and the mutants it reveals, only whether one test is invalid, or no run at all.

*Validation locks the tests for good.* The student validates with an explicit action and confirms it in a dialog that says the tests can no longer change. The API refuses it while the draft holds no test or has unsaved changes. It records the draft revision, which becomes the tests' final submission. The phase is an enum, `tests` or `code { revision, at }`, and the API refuses any write to the tests draft in the code phase. Staff may return a student to the tests phase. The action is recorded with its author and time, and the student's code draft is kept.

The locked tests are judged on the release that the sitting pins (#adr("0044")). When the author corrects $R$, adds an alternative or changes a mutant, the correction reaches locked tests only through an explicit rejudge. A rejudge may make a test that was valid at the lock invalid, for instance when an added alternative shows that the statement was ambiguous. Its report names every student who has a locked test whose validity changed. Staff may reopen the tests phase for those students, with an extension if the activity has closed.

A student who never validates is graded on their last tests draft at the close, and the code phase earns nothing, because the order of the phases is the exercise.

==== Code phase

The code phase is a code exercise as in #adr("0048"), with the cases of `assessment/` and every disclosure and verdict form of #adr("0059"). The locked tests stay visible, read-only, in a tab of their own beside the personal tests. They run with every precheck and check as personal tests do (#adr("0042")), in the browser for a retained language and copied into the `precheck` or `check` job otherwise. Their results are shown, and they never change the verdict, the draft saved by a passing precheck, or the score of the code. The code is graded on the instructor's cases only, so a student who wrote few or easy tests gains nothing in this phase. Personal tests remain available.

==== Grade

The tests earn `tests_share` percent of the item times the share of mutant weight revealed by at least one valid locked test. An invalid test earns nothing and costs nothing. The code earns the rest of the item from its cases. Once the grade is released (#adr("0040")), the student sees each test's validity and the title of each mutant, revealed or not. Staff see in addition which test revealed which mutant.

Performance defects, which #adr("0032") reveals by an instruction factor, are not mutants of this family yet. `mutants.toml` reserves a `budget` field and refuses it as "not yet supported".

=== Consequences

- The family table gains `[test-first]`, beside the reserved names of #adr("0048").
- An item has two drafts and a phase. The API stores the phase with its lock revision, and the staff action that reopens it.
- Judging a test run costs one run per program, with all tests in one sandbox per program (#adr("0033")): $1 + a + m$ runs for $a$ alternatives and $m$ mutants, bounded by `max_tests`, the 20 mutants and the offering's quota (#adr("0022")). For unit tests each run uses two sandboxes, and each test starts a server.
- An author writes each alternative and each mutant once, in `reference_pack`, whatever the runner and however many packs are allowed.
- Grammar 1.1 of #adr("0047") adds `function`, `returns`, `changes` and `fails`, and `integer[]` without a length. Each pack that offers unit tests in this family gains proxy and server templates, which its conformance suite tests.
- Every test-first item has a stub, so its Input, Output and Constraints sections are generated (#adr("0048")).
- A mutant that no instructor case reveals is refused, so the author writes a case for every edge case the mutants cover. Those cases also grade the code phase.
- With the validity feedback on, $R$ and the alternatives are oracles the student can query, as #adr("0032") accepts.
- A mutant is a short program that an agent can write from a list of edge cases, and the publication proof catches the equivalent ones.

#validation(id: "V-0060")[
  A test-first exercise in standard I/O has a reference, one alternative that orders equal grades differently, and three mutants weighted 2, 1 and 1. A test that only $R$ passes is invalid. A test that reveals the mutants of weight 2 and 1 earns 75% of `tests_share`. Validation with an empty or unsaved draft is refused, and after validation a `PUT` on the tests draft is refused. A staff reopen is recorded and keeps the code draft. A student who never validates scores zero on the code. In the code phase, a failing locked test leaves the precheck passing and the code score unchanged. A mutant that no case of `assessment/` reveals, and an alternative that fails a case, are refused at publication. The publication refuses a mutant that does not build, a mutant that fails the instructor's cases only by a time limit of which $R$ uses more than half, and an item without a stub. A student input outside the stub's constraints is invalid and reported with its line and column. A mutant 10% slower than $R$, on a test where $R$ uses 90% of the limit, is not revealed, and a mutant that loops forever on the empty list is. In a unit-test exercise with `reference_pack = "python"`, a Java student's tests reveal a Python mutant through the proxy. A test that tries to open $R$'s source finds no such file, a value outside a parameter's constraint makes the test invalid, and a declared error reaches the test as a Java exception. In the code phase, the same locked tests compile against the student's Java code. A rejudge that adds an alternative names the student whose locked test became invalid, and the resulting reopen is recorded. Validating, reading the locked tests and the reopen dialog work by keyboard and pass an accessibility check.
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
  [D8], [Mutant build], [A mutant must build and fail by a wrong answer, a crash or a counted time limit], [Any valid test would reveal a mutant that does not build], [Interview], [2026-12-22],
  [D9], [Reference pack], [$R$, alternatives and mutants are judged in one pack, `reference_pack`], [Same limits for all programs, and one program per mutant], [Interview], [2026-12-22],
  [D10], [Input domain], [The stub is required, and a test outside it is invalid], [Programs may disagree outside the domain without being wrong], [Interview], [2026-12-22],
  [D11], [Unit isolation], [$R$ runs in its own sandbox behind a proxy generated from a grammar 1.1 interface], [Student code in $R$'s process can leak $R$ bit by bit, and a quota only slows it down], [Interview], [2026-12-22],
  [D12], [Rejudge], [Locked tests follow the pinned release and explicit rejudges, the report names changed tests, and staff may reopen], [The grade stays correct, and a student misled by a stale verdict has a way back], [Interview], [2026-12-22],
  [D13], [Time limit], [A time limit reveals a mutant only when $R$ and every alternative use at most half of it], [Machine load must not award points, while infinite loops are still revealed], [Interview], [2026-12-22],
)

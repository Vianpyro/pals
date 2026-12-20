#import "../template.typ": adr, validation

== ADR-0059 — Case disclosure and verdict forms <adr-0059>

*Status:* proposed. Disclosure is deferred to V1; complexity replaces step 7 of #adr("0048") whenever that step is built. Refines #adr("0007"), #adr("0033"), #adr("0040") and #adr("0048"). \
*See also:* #adr("0005"), #adr("0008"), #adr("0014"), #adr("0022"), #adr("0023"), #adr("0042"), #adr("0045"), #adr("0060").

=== Context

A case is visible or hidden, and its directory says which (#adr("0048")). Instructors want more variety. They ask for visible cases, hidden cases, hidden cases that become visible once the student passes them, and tests of the order of complexity of a solution, with other kinds expected later.

These requests answer two separate questions. One is who sees the case and when. The other is what makes the case pass: an output compared with the expected one, or a growth measured over several input sizes. A complexity test can be visible or hidden, so a single list of kinds would either refuse valid combinations or repeat each verdict once per disclosure.

Complexity sits today in `assessment/performance.toml`, apart from the cases, with its own share of the points (#adr("0048")). An exercise therefore has at most one complexity test, without a name or a disclosure. #adr("0007") grades it by the log-log slope of the instruction counts compared with the reference's. That slope is constant for a polynomial and keeps growing for $2^n$ or $n!$. Instructors want to tell $O(n)$ from $O(n^2)$ and from $O(n!)$, and the slope cannot place an exponential solution on a scale, or compare it with an exponential reference.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [One list of kinds (visible, hidden, revealed, performance)], [One field to read.], [A hidden complexity test has no place, and each new verdict is repeated once per disclosure.],
  [A third directory, complexity kept in `performance.toml`], [Small change to #adr("0048").], [Two models of a test, one unnamed complexity test per exercise, a share apart from the weights.],
  [Two axes on every case: disclosure is the directory, the verdict is the form of the case], [Every combination can be written, and a new kind adds one value on one axis.], [`performance.toml` and its share disappear, so #adr("0048") and #adr("0007") change before they are built.],
)

=== Decision

*Every case has a disclosure and a verdict form, and the two are independent.* The disclosure is the directory of its `cases.toml`, as in #adr("0048"). The form is the way the case is declared in that file. Unit tests (#adr("0045")) follow the same rules in `assessment/<pack>/<disclosure>/`.

==== Disclosure

There are three directories:

- `visible/`: published with the projection (#adr("0005")) and shown to every student.
- `hidden/`: shown to staff only. A check tells the student only whether at least one hidden case fails (#adr("0040")).
- `revealed/`: hidden until the student passes the case, then shown to that student as a visible case is, with its title, input and expected output.

The projection still publishes `visible/` alone. A revealed case reaches a student only through the API, after a pass recorded for that student, so no published file holds it. In `content`, `Visibility` gains a third value, and the API stores the reveals.

A revealed case is scored as a hidden one. It takes a `weight` or a `group`, and in `examples` mode it may validate a visible case with `validates`.

*A pass reveals the case for good.* When a `check` or `final` job gives the case a passing verdict, the API records the student, the offering, the exercise, the case's name and the digest of its input, expected output and comparison. A later failure does not hide it again, and the student sees its latest verdict beside it, as for a visible case. A new release that changes the digest hides the case until the student passes the new version, and a release that only changes its title keeps the reveal.

A check runs revealed cases after the visible ones and before the hidden ones, and it runs all of them. The stop at the first failure of #adr("0040") still applies to hidden cases. Without this, a failing revealed case would leave the next ones `not-run`, and a student could never earn their reveal. The student therefore learns how many revealed cases still fail, which is what this disclosure is for. A revealed case does not join the precheck. The browser only holds projected cases (#adr("0008")), and a revealed case that regresses shows at the next check.

The behaviour is the same in every activity mode, exams included, and no setting changes it. When checks are off, only the final job reveals, and the student sees the case whenever the exercise is next shown to them.

==== Verdict forms

A case in `cases.toml` takes exactly one of these forms, and a case that mixes two is refused:

- *Output*, as today. Its data are `<name>.in` and `<name>.out`, or `generate = { by, args, seed }`, and the exercise's `compare` judges it (#adr("0048")).
- *Complexity*, declared by a `complexity` table. It has no data file.

```toml
# assessment/hidden/cases.toml
[[case]]
name = "growth"
title = "Large inputs"
weight = 3
complexity = { by = "big", sizes = [1_000, 4_000, 16_000, 64_000], expected = "n log n", levels = [
  { above = 0, score = 100 },
  { above = 1, score = 50 },
] }
```

Later forms are reserved and refused as "not yet supported" until they are built: `budget` (a factor of the reference's instructions on one input, pass or fail), `memory` (#adr("0007")) and `speedup` (#adr("0036")). The `interactor` of #adr("0048") is one more form. In `content`, the form is an enum carried by the case, so a complexity case holds no expected output and an output case no sizes.

==== Complexity

The generator `generators/<by>/` receives the seed, then the size, then any `args`, as in #adr("0048"). At each size the student's output must match the reference's under `compare`, otherwise the case takes that failure's verdict and earns nothing. Instructions are counted as in #adr("0007"), in the measurement pass, after the close and on the final submission.

*A solution is placed in a class from an ordered catalog:* `1`, `log n`, `n`, `n log n`, `n^2`, `n^3`, `2^n`, `n!`. For each class $f$, the counts are fitted by least squares to $a f(n) + b$ with $a > 0$. The constant $b$ absorbs the start of the program, and $a$ absorbs the language. The class with the smallest relative residual is the solution's class. The catalog grows by addition, at its end or between two classes, and never changes the meaning of an existing name.

The author declares the reference's class in `expected`. The publication measures the reference and refuses the case if its class differs from `expected`, or if the second-best class fits within a margin of the best. The platform sets that margin, and V-0059 calibrates it. Sizes that cannot separate the classes are thus refused at publication, before any student is graded. An $n!$ case uses small sizes, such as 6 to 11, and an $n$ case uses large ones. Each case chooses its own.

A student is compared with the declared class, and no longer with a reference in their language. The class does not depend on the language, so one reference in any pack is enough for the outputs. This replaces the slope scale of #adr("0007").

`levels` lists, from best to worst, how many classes above `expected` a solution may be and the percentage of the case's weight it then earns. A class at or below `expected` counts as 0 above. A solution earns the first level it fits and nothing beyond the last. A single level makes the case pass or fail. A complexity case passes when it earns its first level, and only a pass reveals it. A complexity case is already a group of its own, since its sizes are runs judged together and scored once. It therefore cannot belong to a `group`, whose all-or-nothing score (#adr("0033")) would also cancel its levels. In `examples` mode, a visible complexity case weighs nothing and is validated by a hidden complexity case. A validator with the same generator, `args` and `sizes` is refused.

A visible or revealed complexity case shows its title, its sizes and its expected class, and after measurement the class found and the level earned. During the activity its verdict reads as measured after the close. A practice activity has no final submission (#adr("0040")), so there each check enqueues a measurement of its complexity cases in the lower-priority queue of #adr("0007"). One measurement waits per student and exercise, and a newer check replaces it.

`assessment/performance.toml` and its `share` disappear. A complexity case earns points through its weight, as every case does, which amends D14 of #adr("0048").

=== Consequences

- Every kind of test is a named case, so verdicts, titles, translations and displays have a single model.
- A new disclosure or verdict form changes one axis, and its combinations with the other axis need no further design.
- The API gains a table of reveals keyed by student, offering, exercise, case name and digest. It holds student data and is purged with the offering (#adr("0012")).
- The contract of a case result gains the complexity outcome (class found, expected class, level), and the bindings and the interface's messages follow.
- A check runs every revealed case, which lengthens it by at most their count. Sizing (#adr("0039")) measures it.
- In practice activities, complexity measurement runs on checks, bounded to one pending job per student and exercise and charged like any job (#adr("0022")).
- `performance.toml` and the slope scale of #adr("0007") are removed before being built, and #adr("0048") changes its step 7.

#validation(id: "V-0059")[
  An exercise has a visible case, a hidden case, two revealed cases and a complexity case. A check where the first revealed case fails and the second passes runs both, reveals the second with its title, input and expected output, and shows only whether a hidden case fails. A later failure keeps the second revealed, with its failing verdict. A release that changes its expected output hides it again, and one that changes its title does not. The projection holds no revealed case, and student B cannot read a case revealed to student A. A reference in $O(n log n)$, $O(n^2)$ and $O(n!)$ is placed in its declared class on two runs, in C, Java and Python. A quadratic solution against `expected = "n log n"` with the levels above earns 50%, and a cubic one earns nothing. Sizes too close to separate `n` from `n log n` are refused at publication. A complexity case in a group, or with both `complexity` and data files, is refused. Over the conformance exercises, measure the smallest residual gap between the best and second-best classes and set the margin below it.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Axes], [Disclosure and verdict form are independent; disclosure stays a directory], [Every combination is writable; the projection still filters nothing], [Interview], [2026-12-20],
  [D2], [Revealed], [`revealed/`, shown after a pass with title, input and expected output, as a visible case], [The student sees what they earned, in the same form as a visible case], [Interview], [2026-12-20],
  [D3], [Every mode], [A revealed case behaves the same in exams, with no setting], [This disclosure exists for that behaviour], [Interview], [2026-12-20],
  [D4], [Permanence], [A reveal survives later failures and title changes; a new digest hides it again], [A regression must not hide a case already seen], [Interview], [2026-12-20],
  [D5], [Check order], [Visible, then every revealed case, then hidden cases until the first failure], [A stop on failure would make later reveals unreachable], [Red Team], [2026-12-20],
  [D6], [Complexity], [A class from an ordered catalog up to `n!`, fitted on instruction counts], [The slope cannot place exponential growth], [Interview], [2026-12-20],
  [D7], [Expected class], [Declared by the author and proven on the reference at publication, with a margin], [Sizes that cannot separate the classes are caught before grading], [Red Team], [2026-12-20],
  [D8], [Points], [A complexity case is weighted like any case; `performance.toml` and `share` removed], [One scoring model], [Interview], [2026-12-20],
  [D9], [Groups], [A complexity case is its own group and cannot join a `group`], [Its sizes are already judged together; all or nothing would cancel its levels], [Interview], [2026-12-20],
)

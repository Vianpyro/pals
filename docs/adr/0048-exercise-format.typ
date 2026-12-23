#import "../template.typ": adr, arch, course, ext, mermaid, validation

== ADR-0048 — Exercise format <adr-0048>

*Status:* proposed. Refines #adr("0007"), #adr("0014"), #adr("0015"), #adr("0029"), #adr("0032"), #adr("0033"), #adr("0045") and #adr("0047"). Refined by #adr("0051"), #adr("0054") and #adr("0059"); extended by #adr("0060"). \
*See also:* #adr("0005"), #adr("0013"), #adr("0023"), #adr("0036"), #adr("0040"), #adr("0041"), #adr("0044"), #adr("0046"); #arch("content-proof")[Content proof].

=== Context

The content format grew one ADR at a time. It now has `exercise.json` from #ext("ctester")[CTester], numbered `.in`/`.out` pairs in `assessment/visible/` and `assessment/hidden/`, unit tests per pack (#adr("0045")), a stub (#adr("0047")), checkers (#adr("0032")), measurement inputs from a generator (#adr("0007")), and non-code items in a second shape, `bank/<id>.json` (#adr("0015")). Activities meanwhile are TOML with a published schema (#adr("0044")).

The format must last. It must express programming exercises in the manner of #ext("leetcode")[LeetCode] and #ext("codingame")[CodinGame] and the #course("LOG200") contest first, then networking (sockets, a protocol against a peer, addressing, trace analysis), mathematics (programs, numerical and symbolic answers, written proofs, #ext("lean")[Lean] proofs), parallel and distributed programming, and tests of performance beside visible and hidden ones. Instructors will mostly write and migrate their exercises with AI agents, so the format must have one canonical form, a published schema, and offline diagnostics that an agent can fix alone.

CodinGame's contribution form is the authoring model. It has a title, a statement split into story, input, output and constraints, named test cases each paired with a hidden validator, a reference solution and a stub. Its gaps are known too. It has no tolerance or checker, no generated inputs and no performance test, and a statement has only one language.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Keep the CTester format, extended field by field], [No migration.], [JSON without comments, two item shapes, unnamed cases, metadata of hidden cases in a projected file.],
  [One file per exercise, CodinGame style (cases inline)], [Compact, close to the form.], [Visible and hidden data in one file that the projection must filter; binary or exact inputs (NUL, trailing spaces) do not fit TOML strings, so a second form appears for them.],
  [A directory per item, a TOML manifest, one case list per visibility, data in files], [One shape for every family; visibility stays a directory; any input size; one place per fact.], [More files than a form; a strict validator to write.],
)

=== Decision

==== Shape

*Every item is a directory*, `exercises/<id>/`, whatever its family (code, choice, numerical, math expression, essay), and `bank/` disappears. An item's manifest names its family, so a multiple-choice question is just a manifest and a statement.

```text
course.toml                    locale, tags, languages and libraries (ADR-0046)
checkers/<name>/<pack>/        output checkers, shared by the course's exercises
exercises/<id>/
├── exercise.toml              title, tags, exactly one family table
├── statement.md               or .typ or .tex: the story; never two
├── stub.txt                   input format (ADR-0047), optional
├── public/<pack>/             starter and read-only files (ADR-0041)
├── solution/<pack>/           reference solution, one or more packs, required
├── generators/<name>/<pack>/  input generators
└── assessment/
    ├── performance.toml       performance tests
    ├── visible/               cases.toml and its data files
    ├── hidden/                cases.toml and its data files
    └── <pack>/visible|hidden/ unit tests (ADR-0045), each with cases.toml
```

A pack is always named by a directory, as in `public/<pack>/`, `solution/<pack>/`, `generators/<name>/<pack>/` and `checkers/<name>/<pack>/`. The pack's `source` is the entry point of an author program, as it is of a submission (#adr("0041")).

*Each directory is mounted only in the sandbox that runs it.* The student's sandbox receives the case it runs and the reference's sandbox receives `solution/`. A generator's sandbox receives its own directory, and a checker's receives its own directory and the case. A student's code can therefore never read the reference, a generator or a checker. This refines the "`assessment/` subtree" of #adr("0023").

==== Manifest

The manifest is `exercise.toml`, TOML with a published JSON Schema, as activities are (#adr("0044")). Unknown fields are refused. `validate` runs offline and reports every error at once, each with its file, line and column.

```toml
title = "Trace of a square matrix"
tags = ["arrays-2d", "loops"]

[code]
compare = "lines"
visible_cases = "examples"
time_ms = 1000
memory_mib = 256
```

*The family is exactly one table*: `[code]`, and later `[choice]`, `[numerical]`, `[math]`, `[essay]`… Each table accepts only its family's fields, so a choice item with a time limit cannot be written. Only `[code]` is implemented, and `[game]` is defined by #adr("0054"). The other families of #adr("0015") are reserved names that `validate` refuses as "not yet supported", and their private parts will live in `assessment/`, with their family's schema.

The `[code]` table holds the existing exercise settings: `compare`, `visible_cases`, `time_ms`, `memory_mib`, `languages` and `libraries` (#adr("0046")), `files` (#adr("0041")), `cpus` and `runs` (#adr("0036")), and `network = "none" | "loopback"` (#adr("0013")), where `loopback` is reserved. Limits stay capped by the pack. `time_ms` goes from 1000 to 10000, the default, for each case or unit test, and neither the compilation nor the start of the sandbox counts against it. `memory_mib` is refused as "not yet supported" until the judge applies it. The runner is still inferred from the files (#adr("0045")), and no field names it.

Tags are a vocabulary of the course. `course.toml` declares every tag with its title, and an exercise that names an unknown tag is refused, which catches an agent's typing mistakes. Pools of #adr("0015") draw by these tags.

==== Test cases

*A case is declared in the `cases.toml` of its visibility directory.* `assessment/visible/cases.toml` and `assessment/hidden/cases.toml` each hold an ordered list. Visibility is the directory and never a field, so the projection publishes `visible/` and has no field to filter (#adr("0005")). The titles and generator arguments of hidden cases never reach a projected file.

```toml
# assessment/visible/cases.toml
[[case]]
name = "simplest"
title = "Simplest matrix"

# assessment/hidden/cases.toml
[[group]]
name = "scale"
weight = 2

[[case]]
name = "simplest-validator"
title = "Validator: simplest matrix"
validates = "simplest"

[[case]]
name = "large"
title = "n = 100 000"
group = "scale"
generate = { by = "big", args = ["100000"], seed = 7 }
```

- *Names.* A `name` is an identifier (`Id`), unique in the exercise across visible and hidden cases, and unique in the pack for unit tests. Verdicts are kept by name (#adr("0033")).
- *Titles.* `title` is optional. It is the text shown for the case, chosen by the instructor. Without one, a case is shown by its number ("Test 2") and a unit test by its function name. A hidden title is shown to staff only.
- *Data.* A literal case's data are `<name>.in` and `<name>.out` beside its `cases.toml`, stored as bytes so that any input fits. A generated case has no file.
- *Order.* The list's order is the order of the run and of the display, and nothing depends on file names.
- *Both directions are checked.* Every data file is declared and every declaration has its data. A file left over, a `.in` without `.out`, or a name used twice is refused with its file and line.
- *Unit tests.* A unit-test exercise declares its tests the same way, in `assessment/<pack>/visible|hidden/cases.toml`, where `name = "trace_single"` declares `void test_trace_single(void)`. The publisher still finds the tests in the source (#adr("0045")), refuses a test that is not declared or a declaration without its test, and runs them in the order of `cases.toml`.

What visible cases are for is a setting, `visible_cases = "examples" | "graded"`, with `examples` as the default:

- `examples`, as in CodinGame. Visible cases weigh nothing in the grade, and each one is validated by at least one hidden case that names it in `validates`. A validator whose input is identical to its visible case's is refused. Hidden cases that validate nothing are allowed.
- `graded`, as in #adr("0033"). Every case has a `weight`, 1 by default, and `validates` is refused.

In `examples`, a `weight` or a `group` on a visible case is refused. Groups score all or nothing (#adr("0033")), and a group is declared in one `cases.toml` and holds cases of that file only. What a check shows of hidden cases does not change (#adr("0040")).

==== Comparison

`compare` is chosen from a catalog, once for the whole exercise:

#table(
  columns: (4.6cm, 1fr),
  stroke: 0.5pt,
  [*Value*], [*Meaning*],
  [`"lines"` (default)], [Line by line, trailing spaces and final newlines ignored (the judge's current rule).],
  [`"tokens"`], [Sequences of tokens separated by any whitespace.],
  [`"unordered-lines"`], [The same multiset of lines.],
  [`{ real = { absolute = 1e-6, relative = 1e-9 } }`], [Tokens; a numeric token matches within either tolerance, any other token exactly.],
  [`{ checker = "<name>" }`], [The checker `checkers/<name>/` of the course (#adr("0032")): several valid answers, a property of the output.],
)

Checkers belong to the course. They sit at the root of its content repository and are named by identifier, never by path. A checker is generic by nature, and one copy per exercise would multiply the author code to audit. A change to a checker proves again every exercise that uses it. A comparison that the catalog lacks and that several courses need is added to the catalog, not written as a checker in each.

A `lines` comparison that fails is tried again as `tokens`. When the second one matches, the case's verdict is `wrong-format` instead of `wrong-answer`, so a student whose values are right but whose spacing or line breaks are not is told which of the two to fix. It is still a failure. The case earns nothing, a group that holds it fails, and every rule that counts failures counts it like a wrong answer. The other comparisons never give this verdict, because they already ignore layout or leave it to a checker. A crash or a timeout keeps its own verdict whatever the output. What a check shows of hidden cases is unchanged (#adr("0040")), so a hidden `wrong-format` appears only as a failure. The browser compares visible cases with the same rule as the judge (#adr("0008")).

==== Inputs from generators

A generated case runs an author program at publication. Any case may be generated, visible or hidden. `generate = { by, args, seed }` names `generators/<by>/`, which receives the seed and then `args` as arguments, and writes the case's input on its standard output. The seed is required, and `args` is empty by default and holds at most 4096 bytes. A generator has exactly one pack, because two would be two programs for the same input. `validate` refuses a `by` that names no generator, a generator that no case uses, and a data file beside a generated case. The generator runs in its pack's sandbox as a deferred job charged to the offering (#adr("0023")). It runs twice, and if the two outputs differ the publication is refused. The reference then produces the expected output. A generator has 10 seconds, and an output over the size limit of a case file is refused.

Generated inputs and outputs are a private artifact that `judge prove` writes with its proof, and the judges read it beside the content repository (#adr("0005")). The proof holds a digest of each generated case's data, and the release's hash covers these digests, so other data make another release. The artifact keeps visible and hidden cases in two directories. `publish` receives the visible one only, checks it against the proof and projects it, so whatever writes a release still has no hidden test to leak. The data are generated again at each proof. The deployment already keeps a proof for as long as the content and the packs do not change. The size limit of a case file applies to them.

Expected outputs of literal cases are always written down. `judge prove --fix` writes a missing `.out` from the reference, but a `.out` is never derived silently at publication, so a reviewer sees every expected output in the diff.

==== Reference solution

*Every code exercise has a reference solution*, in `solution/<pack>/`, for one pack or more. The publication refuses an exercise whose reference does not pass every case under its `compare`, or whose references in two packs disagree on a case. The "unproven" exercise of the #arch("content-proof")[content proof] no longer exists, since an exercise is either proven or not published. Generated cases, expected outputs written by `--fix` and performance tests all need this reference.

`validate` reads each `solution/<pack>/` into the file set of a submission (#adr("0041")), so a reference has a student's limits on files, size and paths. It refuses links, any file larger than the size limit before reading it, and a reference whose files are all empty. A unit-test exercise needs a reference in each pack of `assessment/<pack>/`, since only a program in that language can pass those tests. Whether the pack exists and holds its entry file is checked when the reference runs in the judge, the only step that needs the platform's packs.

`validate` reads each exercise once, and the projection, the references and the later checks all work from that reading. A second reader of the same files would report each of their errors twice.

The judge proves the references with `judge prove <content> <packs> <proof>`, a command that needs neither the queue nor the database. `<proof>` is a directory, which receives `proof.json` and the generated data, whole or not at all. It validates the content with the publisher's own `validate`, so it proves exactly what will be published. Then it runs every reference on every case, and the reference of each unit-test pack on that pack's suites, one sandbox at a time and in the sandbox a student gets. A reference must pass within half of the exercise's `time_ms`, which leaves a correct student solution of the same speed a margin on a busy judge. Each failure is one diagnostic that names the case's file, the pack and the verdict. The content of a case is never printed, because the CI log of a content repository may be public.

*Only proven content is published.* `judge prove` writes a proof that holds, for each exercise, the digest `validate` computes over its manifest, assessment and references, and the digest of the `pack.toml` of each pack it ran, whose image is pinned by digest. `publisher publish` requires a proof and refuses any exercise whose content digest is missing or differs. It cannot read the packs, so the pack digests serve a later cache, which would prove again only the exercises whose content or packs changed. The deployment proves on a judge host, with the archive it already sends there and the packs the judge uses, then brings the proof back to the controller, which publishes. It refuses to prove while a graded sitting is open, unless it is forced. A proof is never taken from elsewhere, and the proof made by a content repository's CI only tells its instructor, on the pull request, that a reference fails.

`judge prove --fix` writes the `.out` of a literal case that has none, from the reference's output, in the author's working copy. When two references give different outputs, it writes nothing and reports the case.

==== Performance

Performance tests are declared in `assessment/performance.toml`, beside the cases and separate from them, as #adr("0007") separates their points. Its first section is complexity:

```toml
[complexity]
generator = "big"
sizes = [1_000, 2_000, 4_000, 8_000, 16_000]
share = 30
levels = [
  { above = 0.2, score = 100 },
  { above = 1.2, score = 60 },
]
```

The generator receives the seed, chosen at measurement time (#adr("0007")), then the size, then any `args`. `share` is the percentage of the item's points that performance earns, and the cases earn the rest. Each level gives the largest excess of slope over the reference's and the percentage of the performance share it earns. A solution gets the first level it fits.

Later sections are reserved and refused as "not yet supported" until they are built. The first is a `budget` per hidden case, which allows at most a factor of the reference's instructions and is judged pass or fail, as a stable equivalent of a time limit exceeded. Then come `[memory]` (#adr("0007")) and `[speedup]` (#adr("0036")).

==== Statement

The author writes the story and the platform writes the format. When an exercise has a stub, its Input, Output and Constraints sections are generated from it (types, bounds, comments) and shown after the story, in the student's display language. #adr("0047") left this to a later decision, and with it the format of the input now exists in one place. Without a stub, the author writes those sections in the statement.

==== Languages

The source language is declared once, as `locale` in `course.toml`, and an exercise may override it in its manifest. It is never absent, because `course.toml` requires it. `locale` is the language of the text, while `languages` stays the list of packs (#adr("0046")).

A translation is a file beside its source, named `<file>.<locale>.<extension>`: `statement.en.md`, `exercise.en.toml` (title), `assessment/visible/cases.en.toml` (titles by case name), `stub.en.toml`. It inherits the visibility of its directory, so the translation of a hidden title stays hidden. It may hold only keys that exist in its source, and a missing key falls back to the source.

Stub comments are translated by key. A comment at the end of a `read` line is translated by its first variable's name. Any other comment that should be translated carries a key, as in `# [sort] Sort first`, and `stub.en.toml` maps variables and keys to their text. A translated key that the stub does not hold is refused. This amends grammar 1.0 of #adr("0047") before it is stable.

==== Reserved for later

Interactive cases come later. A case may name an `interactor`, an author program that talks with the submission over its standard streams or loopback, in place of an expected output. This covers sockets, a protocol against a reference peer and turn-by-turn games. The schema knows the field, but `validate` refuses it as "not yet supported" until the ADR on matches (#adr("0047")) defines its contract.

Several needs fit without a new concept. Addressing and calculated networking questions are numerical or key-match items (#adr("0015")). Trace analysis is either an item or a code exercise whose read-only input file is in `public/`. Numerical and symbolic answers and written proofs are the `[numerical]`, `[math]` and `[essay]` families. A Lean proof is a code exercise of a Lean pack whose checker refuses `sorry` and any axiom outside an allowed list, and parallel programs use `cpus` and `runs` (#adr("0036")). None of them is built by this decision.

CodinGame's game modes (Shortest, Reverse, Fastest) are out of scope.

==== Evolution

Authored files declare no version, just as stubs do not (#adr("0047")). An addition never changes the meaning of a valid file, so the latest schema reads every earlier one. A change of meaning is an edition, declared on the file's first line (`edition = 2`), and comes with a `migrate` command that rewrites a file from one edition to the next. The versioned schemas of #adr("0014") (N and N-1) remain for machine contracts, namely the runner report, the release's projected files and the pack schema.

==== Import

Moodle XML and GIFT (#adr("0029")) are the only deterministic importers, and they now write `exercises/<id>/` directories with a family table. Agents convert CTester and CodinGame exercises against the schema, `validate` and `judge prove --fix`. CodinGame's Test N / Validator N pairs map to a visible case and a hidden case that `validates` it.

=== Consequences

- Every item has one shape, one manifest schema and one validator, so agents learn a single format.
- A case has a stable name and, if the instructor wants one, a title, in stdio and in unit tests alike. Numbered files disappear.
- The projection publishes directories whole, and no field of a published file needs filtering.
- An exercise without a reference can no longer be published, so existing exercises gain a `solution/` before migration.
- Tolerances and unordered outputs no longer need author code.
- `wrong-format` is a new case verdict. The contract, the database enum of the judge, the API and the interface's messages all gain it.
- Large inputs cost a generator instead of megabytes in Git. Generated data are a private artifact of the release, which adds a store to the publication.
- Statements no longer repeat the input format when a stub exists.
- A course in a second language translates file by file, without copying cases or solutions.
- Reserved fields (`interactor`, `budget`, `[memory]`, `[speedup]`, `loopback`, non-code families) appear in the schema before they work, and an author who uses one gets "not yet supported", not "unknown field".
- The current reader of numbered cases, the `exercise.json` of #course("TCH009") and the example exercise are rewritten.

#validation(id: "V-0048")[
  The trace exercise above, written in this format with a Rust reference, publishes; its projection holds `visible/` and no hidden title. Each of these is refused with its file and line: a `.in` without `.out`, an undeclared data file, a declaration without data, a name used twice across `visible/` and `hidden/`, a visible case without a validator in `examples`, a validator with its visible case's input, a `weight` on a visible case in `examples`, an unknown tag, an unknown field, a reserved field, two family tables, a reference that fails a case, two references that disagree, a generator that writes two different outputs for one seed, a translation holding a key its source lacks. `judge prove --fix` writes a missing `.out`. A `real` comparison accepts `0.3333333` for `1/3` at `absolute = 1e-6`. Under `lines`, the output `1 2` for an expected `1\n2` is `wrong-format` in the judge and in the browser, `1 3` is `wrong-answer`, and a hidden `wrong-format` shows only that a hidden case fails. A change to a course checker proves again every exercise that names it. A #course("TCH009") unit-test exercise converted by an agent passes `validate` and runs its tests in the order of its `cases.toml`. The complexity of a quadratic solution against a linear reference earns the last level or none.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Item shape], [One directory per item, every family; `bank/` removed], [One shape to validate, import and teach to agents], [Interview], [2026-12-05],
  [D2], [Manifest], [`exercise.toml`, TOML with a published JSON Schema, unknown fields refused], [Consistent with activities and packs; written by agents], [Interview], [2026-12-05],
  [D3], [Family], [Exactly one family table; only `[code]` implemented, others reserved], [A field of another family cannot be written], [Interview], [2026-12-05],
  [D4], [Case list], [`cases.toml` per visibility directory, ordered, data in files, checked both ways], [Visibility stays a directory; order explicit; hidden metadata never projected], [Interview], [2026-12-05],
  [D5], [Case identity], [Required `name` unique in the exercise and `title` shown; verdicts kept by name], [Instructor's names instead of numbers or function names], [Interview], [2026-12-05],
  [D6], [Visible cases], [`visible_cases = "examples" | "graded"`, `examples` by default with hidden validators], [CodinGame's validators by default, without a boolean], [Interview], [2026-12-05],
  [D7], [Check feedback], [Unchanged: whether a hidden case fails, nothing more], [Keep #adr("0040")'s single bit], [Interview], [2026-12-05],
  [D8], [Comparison], [Catalog `compare`, `lines` by default, checker as fallback], [No author code for tolerances and orderings], [Interview], [2026-12-05],
  [D9], [Checkers], [Course-level `checkers/<name>/`, named by identifier], [Generic code written and audited once], [Interview], [2026-12-05],
  [D10], [Large inputs], [Generators with seed, run at publication, kept in a private artifact], [Reproducible, reviewable, nothing heavy in Git], [Interview], [2026-12-05],
  [D11], [Expected outputs], [Always written for literal cases; `validate --fix` writes them from the reference], [Every expected output is reviewed], [Interview], [2026-12-05],
  [D12], [Reference], [Required in `solution/<pack>/`; "unproven" removed], [Generated cases, outputs and performance depend on it; one state], [Red Team], [2026-12-05],
  [D13], [Mounts], [Each directory mounted only in the sandbox that runs it], [Student code never reads a reference, generator or checker], [Interview], [2026-12-05],
  [D14], [Performance], [`performance.toml`; complexity first, per-case budget next, memory and speedup later, reserved], [MVP then V1 order chosen by the instructor], [Interview], [2026-12-05],
  [D15], [Statement], [Story by the author; Input, Output, Constraints generated from the stub], [One copy of the input format], [Interview], [2026-12-05],
  [D16], [Locale], [`locale` in `course.toml`, overridable; translations as sibling files with fallback], [No per-exercise obligation, never undefined, ready for a second language], [Interview], [2026-12-05],
  [D17], [Stub comments], [Translated by variable and by explicit key], [Nothing implicit in translations], [Red Team], [2026-12-05],
  [D18], [Interactive], [`interactor` reserved and refused until defined], [No format to break when matches arrive], [Interview], [2026-12-05],
  [D19], [Game modes], [Shortest, Reverse, Fastest out of scope], [No course asks for them], [Interview], [2026-12-05],
  [D20], [Evolution], [Editions for authored files; N/N-1 kept for machine contracts], [One rule for all content, as for stubs], [Interview], [2026-12-05],
  [D21], [Import], [Moodle XML and GIFT only; CTester and CodinGame by agents], [Agents cover the rest with the schema], [Interview], [2026-12-05],
  [D22], [Scope], [Networking, mathematics and Lean expressible, not built], [Programming and the LOG200 contest first], [Interview], [2026-12-05],
  [D23], [Determinism], [A generator runs twice at publication; a difference refuses it], [A case must not change between publications], [Red Team], [2026-12-05],
  [D24], [Validators], [A validator with its visible case's input is refused], [It would validate nothing], [Red Team], [2026-12-05],
  [D25], [Checker change], [Proves again every exercise that names it], [A shared checker must not change verdicts silently], [Red Team], [2026-12-05],
  [D26], [References], [Generators and checkers named by identifier, never by path], [No path leaves the repository], [Red Team], [2026-12-05],
  [D27], [Tags], [Vocabulary declared in `course.toml`], [Catches typing mistakes of agents], [Interview], [2026-12-05],
  [D28], [Two references], [References in two packs that disagree on a case are refused], [The expected output must not depend on a pack], [Red Team], [2026-12-05],
  [D29], [Translations], [A translation holds only keys of its source and inherits its directory's visibility], [A hidden title stays hidden in every language], [Red Team], [2026-12-05],
  [D30], [Unit tests], [`visible_cases` applies to unit tests as to cases; only the same-input check does not], [One model of visible cases for every runner], [Interview], [2026-12-06],
  [D31], [Titles], [A title is one line without surrounding spaces, unique in the exercise, visible and hidden together], [Catches an agent's copies; staff read both lists without ambiguity], [Interview], [2026-12-06],
  [D32], [Diagnostics], [Syntax and schema errors one per file, as the parser stops; every rule's error at once, as `file:line:column`], [What a parser can and cannot go on from], [Interview], [2026-12-06],
  [D33], [Groups], [Weight 1 by default; a grouped case has no weight; a group holds a case; group names unique in the exercise], [Only a group's weight counts (#adr("0033"))], [Interview], [2026-12-06],
  [D34], [Empty visibility], [An absent directory; a `cases.toml` without a case is refused], [One canonical form], [Interview], [2026-12-06],
  [D35], [Early translations], [`cases.<locale>.toml` refused as "not yet supported" until translations exist], [Reserved, never "undeclared"], [Interview], [2026-12-06],
  [D36], [Optional titles], [`title` is optional, amending D5: without one, the case is shown by its number and a unit test by its function name], [A number is enough for most cases; a title is for those worth naming], [Interview], [2026-12-06],
  [D37], [Limits], [`time_ms` and `memory_mib` reserved, refused as "not yet supported" until the judge applies them without counting the start of the sandbox], [A limit that is ignored, or that fails a correct solution, is worse than none], [Interview], [2026-12-06],
  [D38], [Time limit], [`time_ms` accepted from 1000 to 10000, the default, amending D37; `memory_mib` stays reserved], [Below a second, the start of a language and a busy judge would fail correct solutions], [Interview], [2026-12-07],
  [D39], [Wrong format], [A failed `lines` comparison that matches as `tokens` gives `wrong-format`, a failure like `wrong-answer`; other comparisons never give it], [A strict grader that calls a layout slip a wrong answer is the main complaint students make about Codio], [Interview], [2026-12-20],
  [D40], [Reference files], [Each `solution/<pack>/` is read into a submission's file set, with its limits; links, oversized files and an all-empty reference are refused], [Parsed once where it enters, and the judge receives what it already accepts from a student], [Interview], [2026-12-20],
  [D41], [Pack check], [`validate` checks only the form of a pack's name; its existence and entry file are checked when the reference runs], [Only that step needs the platform's packs, and the content proof runs offline], [Interview], [2026-12-20],
  [D42], [Unit references], [Each pack of `assessment/<pack>/` needs a reference in the same pack], [Unit tests are tied to a language, so a reference in another pack proves none of them], [Interview], [2026-12-20],
  [D43], [One reading], [`validate` reads each exercise once into a model that the projection and the checks derive from], [A second reader reports each error twice, and steps 4 to 7 need the same reading], [Red Team], [2026-12-20],
  [D44], [Choice items], [Every exercise needs a reference, since `[code]` is the only family (D3); an exercise with the legacy `assessment/choice.toml` is not exempt], [A family that has no reference will say so when it is built], [Red Team], [2026-12-20],
  [D45], [Proof command], [`judge prove <content> <packs> <proof>` runs the references without the queue or the database], [The publisher stays offline and needs no Docker; the content proof can run it in CI], [Interview], [2026-12-21],
  [D46], [Proof gate], [Per exercise, the proof holds the content digest of `validate` and the digests of the `pack.toml` it ran; `publish` refuses a missing or different content digest], [Content changed after its proof is refused; the publisher cannot read packs, so their digests serve a later cache], [Interview], [2026-12-21],
  [D47], [Deployment], [The deployment proves on a judge host with its archive and packs, and never takes a proof from elsewhere], [The references run in the sandbox and packs that judge the students], [Interview], [2026-12-21],
  [D48], [Reference time], [A reference passes within half of `time_ms`], [A correct student solution of the same speed keeps a margin on a busy judge], [Interview], [2026-12-21],
  [D49], [Fix], [`judge prove --fix` writes missing `.out` files, amending D11; nothing is written when two references disagree], [Only the judge runs a reference], [Interview], [2026-12-21],
  [D50], [CI proof], [The content proof runs `judge prove` from the attested image, then publishes with that proof], [An instructor sees a failing reference on the pull request], [Interview], [2026-12-21],
  [D51], [Failure report], [One diagnostic per failure with the case's file, the pack and the verdict; never a case's content], [A content repository's CI log may be public], [Interview], [2026-12-21],
  [D52], [Shared reading], [`judge prove` calls `publisher::validate`, so the digests are computed once, in the publisher], [The proof covers exactly what is published], [Red Team], [2026-12-21],
  [D53], [Open sittings], [The proof runs one sandbox at a time; the deployment refuses to prove while a graded sitting is open, unless forced], [A deployment must not slow an exam], [Red Team], [2026-12-21],
  [D54], [Generated cases], [Any case may be generated, visible or hidden], [One rule for authors; allowing visible cases later would change the proof, the artifact and `publish`], [Interview], [2026-12-22],
  [D55], [Generator], [Exactly one pack; the seed is required; a generator no case uses is refused], [One program writes an input, and a mistyped name is caught], [Red Team], [2026-12-22],
  [D56], [Generated artifact], [Written by `judge prove`, visible and hidden apart; `publish` receives the visible part and the digests of all], [The publisher never holds a hidden test], [Interview], [2026-12-22],
  [D57], [Regeneration], [At each proof, without a cache per case, amending D10], [Nothing can be stale, and determinism is checked again], [Interview], [2026-12-22],
  [D58], [Early duplicates], [`validate` refuses a validator with its visible case's recipe; `judge prove` compares the inputs once generated], [Only the bytes tell that two recipes write the same input], [Red Team], [2026-12-22],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    M[1 exercise.toml and course.toml] --> C[2 cases.toml and data]
    C --> P[3 Projection and JSON Schema]
    C --> R[4 Reference proof and --fix]
    R --> K[5 compare catalog]
    R --> G[6 Generators and artifact]
    G --> X[7 Complexity]
    K --> CH[8 Course checkers]
    M --> T[9 Translations]
    S[Stub generator, ADR-0047] --> ST[10 Generated statement sections]
    T --> ST
    X --> B[11 Budget per case]
    M --> I[12 Moodle import realigned]
  ",
  document-context: true,
  width: 100%,
)

+ The manifest reader in `packages/content`: `exercise.toml`, the `[code]` table, reserved families and fields, `course.toml` with `locale` and tags.
+ The case reader (`cases.toml` per visibility, both-way check, names, titles, `visible_cases`, validators, groups), which replaces the reader of numbered files. The example exercise is rewritten.
+ The publisher projects `visible/` and publishes the JSON Schemas, and `validate` reports every error with its file and line.
+ The reference: `validate` reads each exercise once (D43) and requires its references (D40 to D42). `judge prove` runs them and writes the proof that `publish` requires, and `judge prove --fix` writes missing `.out` files (D45 to D53).
+ The `compare` catalog in the judge.
+ Generators, their determinism check and the private artifact of generated cases.
+ Complexity (#adr("0007")), the MVP of performance.
+ Course checkers (#adr("0032")).
+ Translations and their fallback.
+ Input, Output and Constraints generated from the stub, once the generator exists.
+ The per-case budget, V1 of performance.
+ The Moodle importer writes item directories.

Steps 1 to 4 come first, because they are the format itself. Memory, speedup, interactors and the non-code families each come with their own decision.

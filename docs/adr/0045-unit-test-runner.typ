#import "../template.typ": adr, course, ext, validation

== ADR-0045 — Unit-test runner <adr-0045>

*Status:* proposed. Extends #adr("0013"); applies #adr("0023"), #adr("0030") and #adr("0033"). Refined by #adr("0048"). Extended by #adr("0060"). \
*See also:* #adr("0008"), #adr("0040"), #adr("0041").

=== Context

#adr("0013") plans a unit-test runner beside the standard I/O one (#ext("junit")[JUnit], #ext("pytest")[pytest] and a C framework) but does not describe it. For C, the framework is #ext("unity")[Unity], which #course("TCH009") already uses.

- #adr("0033") requires a suite to resume after a crash, without the tests already done. A test file that writes its own `main`, as Unity's examples do, runs every test it lists in one go, so a crash loses the rest and nothing can skip the tests already done.
- A test runs in the same process as the student's code, which can write anything on the standard output, including a forged result line.
- An assertion message such as "Expected 7 Was 0" reveals what a hidden test expects.
- C tests are often `static` functions, out of reach of a `main` compiled apart.

=== Options considered

#table(
  columns: (3cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The author's `main`], [Test files used as they are.], [No resume (#adr("0033")). Results read from the framework's text, which the student's code can forge.],
  [One sandbox per test], [Each test isolated; no resume to write.], [One sandbox start per test even when nothing crashes (0.1 to 0.16 s each); a framework that starts slowly, such as the JVM, pays it per test.],
  [A generated `main`, given the tests to run], [Resume as #adr("0033") states it. The runner owns the result format. A suite without a crash runs once.], [A generator to write and test per framework. Authors write no `main`.],
)

=== Decision

*The test files declare the runner.* `assessment/<pack>/visible/` and `assessment/<pack>/hidden/` hold the unit tests of a pack, for example `assessment/c/hidden/test_strutils.c`, and the headers they share sit in `assessment/<pack>/`. A pack with such files is judged by the unit-test runner, and an exercise cannot hold both unit tests and standard I/O cases for the same pack. No setting names the runner, because it would repeat what the files say and could contradict them.

*An author writes tests, never a `main`.* A test is a function `void test_<name>(void)`, `static` or not, starting a line, which is how Unity's own generator finds them. Each test file is one suite, with its own `setUp` and `tearDown`. The publisher lists the tests of each file, in path then declaration order, and refuses with its file and line: a file without a test, a name used twice in a pack, a `main`, and `TEST_IGNORE`, since an ignored test would be neither passed nor failed. The release publishes this list, so the judge never parses C.

*The runner generates the `main`.* For each test file, the judge writes the table of its tests and a `main`, taken from the pack, that includes the file so that a `static` test is reachable. Each file thus becomes one program. The `main` runs the tests named in its arguments, in that order, and writes two lines per test: one as it starts, and one with its verdict and, on failure, the assertion message, which the framework's output hook captures instead of printing it.

A suite resumes after a crash, as #adr("0033") states. The judge reads the lines as they come. A test that started and has no verdict when the program ends is `crashed`. A test that exceeds its time limit is `timed-out`, and the judge stops the sandbox at once. The judge then starts the program again, in a new sandbox, with the tests not yet done. A suite of $n$ tests starts at most $n$ times, and once when nothing crashes. A check stops the hidden tests at the first failure (#adr("0040")).

*A result line carries a nonce.* The judge gives each run a random nonce on the standard input, which the `main` reads before any test. Only the lines that start with it count, so a `printf` in the student's code cannot forge a result. Code that reads the nonce from its own process's memory still can. The report of a runner is untrusted (#adr("0023")), and this limit is accepted for code that runs in the tests' process.

The build has two steps, in the compilation sandbox of #adr("0033"). The student's files are first compiled alone into one relocatable object, and the student sees these diagnostics (#adr("0030")). This object is then linked with each test program and the framework. Since the linker's messages quote the tests, the student only sees the names of the functions their code lacks. A failure of either step passes no test.

The framework belongs to the pack. The pack's `[unit]` section (#adr("0013")) holds its commands, and the pack's directory holds the `main` and the framework's sources, pinned (Unity 2.6.1 for C). Content never provides them (#adr("0023")).

Each test is a case with a name, in the published order. Its verdict is `passed`, `failed` for a failed assertion, `crashed` (including a memory error found by a sanitizer) or `timed-out`. `failed` is a new case verdict, since a failed assertion is not an output that differs. The job's result keeps each test's name, verdict and message.

A visible test is shown to the student and a hidden one is not. The student sees a visible test's source, as they see a visible standard I/O case's input and expected output, and its name, verdict and message as soon as it ends (#adr("0030")). Of the hidden tests, the student sees on a check only whether they all passed, and never their source, names or messages.

=== Consequences

- A test file that has its own `main` is converted by deleting it. #course("TCH009")'s exercises are converted outside the platform.
- A unit test has a name, which a standard I/O case does not, and a `failed` verdict. The case contracts gain both, and the interface gains a text for `failed`.
- Each framework needs its generator and its conformance suite. JUnit and pytest follow the same contract later.
- A program that crashes on every test starts $n$ times, which is bounded like $n$ cases of #adr("0033").
- The assertion messages of hidden tests are kept for staff and never shown to the student.
- No category exists for a test whose name the student may see but whose source must stay private. A test is either visible, with its source, or hidden. Such a category is added if a course needs it.
- Running a single visible test, which students ask for, needs only a selection of names in a precheck. It is left to a later decision.

#validation(id: "V-0045")[
  Measured on 2026-12-03 under gVisor, on a #course("TCH009") exercise with its `main` removed, the generated `main` runs the tests named in its arguments, a crash leaves a started test without a verdict, the run resumed with the remaining tests, and a forged line without the nonce was ignored. The conformance suite of the C unit-test runner: every test passing; a failed assertion with its message; a crash in the middle, which loses that test only; an endless test, timed out while the next ones run; student code calling `exit`; a forged result line; a missing function, for which the student sees its name only; a syntax error. The converted exercises pass with their solution and fail named tests with their template. A file with a `main`, a `TEST_IGNORE` or two tests of the same name is refused at publication.
]

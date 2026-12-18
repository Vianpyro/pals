#import "../template.typ": adr, arch, course, ext, mermaid, validation

== ADR-0013 — Language packs and test runners <adr-0013>

*Status:* proposed. Applies #adr("0014"). Extended by #adr("0041"). \
*See also:* #arch("purpose-of-the-document")[architecture], sections #arch("multi-language-abstraction")[Multi-language abstraction] and #arch("language-catalog")[Language catalog].

=== Context

#course("LOG200") wants as many languages as possible, prioritized by industry use and its expected trend, with the union of the #ext("leetcode")[LeetCode] and #ext("codingame")[CodinGame] catalogs as the horizon. The other courses add specific toolchains: C89 and C99, #ext("pep8")[Pep/8] assembly, Bash, #ext("oracle")[Oracle] SQL, Java and Kotlin. Maintaining thirty languages alone is only possible if a language is data rather than code.

=== Options considered

- *Languages hard-coded in the judge*: each language adds branches to the core.
- *A generic "run any command" runner*: no conformance guarantee and no declared capability.
- *Declarative language packs and a small set of test runners*.

=== Decision

*Language pack.* Each language has a directory that describes the image (built in CI, pinned), the compile and run commands, the language version and options (for C, the standard `c89`, `c99` or `c11` is an option chosen by the exercise, not a separate pack), default limits with a time multiplier (the JVM, .NET and Kotlin start slowly), and capabilities: runnable in the browser (#adr("0008")), measurable by instruction counting (#adr("0007")). A pack is accepted when its conformance suite passes: a correct solution, a timeout, a memory overrun and a hostile program.
The pack names its image and environment, and each runner it offers has its own section (`[stdio]`, later `[unit]`), with the runner's compile and run commands.

Languages are grouped into tiers:

#table(
  columns: (3cm, 1fr, 3cm),
  stroke: 0.5pt,
  [*Tier*], [*Languages*], [*When*],
  [P1], [Java, Python 3, JavaScript, TypeScript, C, C++, C\#, Go, Rust, Kotlin], [With LOG200],
  [P2], [PHP, Ruby, Swift, Dart, Scala, Bash, SQL (#ext("postgresql")[PostgreSQL])], [After load validation],
  [P3], [Haskell, OCaml, Elixir, Erlang, Racket, Clojure, Lua, Perl, F\#, Groovy, VB.NET, Pascal, D, Objective-C, Pep/8], [On request or contribution],
)

Within P1, the LOG200 priority is Java, then Python, then C\#, as ranked by the #arch("appendix-student-survey")[LOG200 student survey]. Python, the simplest, is delivered first to build the end-to-end path. Java comes next and completes the two real implementations required by #adr("0014") with the opposite profile (compiled, slow start, memory-hungry JVM). The remaining P1 languages follow in the survey's order: C\#, TypeScript, C++, JavaScript, C, Rust, Go, Kotlin.

P1 images are preloaded on every judge. P2 and P3 images are pulled on first use, never during an exam.

*Judges and sandboxes.* Judges are generic. Every judge holds every P1 image, and jobs are not routed to judges by language. Each submission gets its own sandbox, created from its pack's image only. Since the language is known from the submission, choosing the image costs nothing. An image on disk uses no memory (only running sandboxes do), so concurrency per judge is bounded by the sandboxes running and not by the number of installed languages. Specialized judges (Java-only VMs, for example) would split capacity, and a burst in one language would wait while judges for other languages sit idle. Pre-started sandboxes per language may be kept to hide startup time. Their number is sized from the observed language mix, since each one holds memory while idle.

*Test runners.* The judge only knows the contract "exercise and artifact in, JSON report out". There are three runners:

- *Standard I/O* (CodinGame style): the default for LOG200, since one set of tests is valid for every language. A function-signature harness (LeetCode style) requires a driver per language and is added per exercise only if needed.
- *Unit tests*: #ext("junit")[JUnit], #ext("pytest")[pytest] and a C framework, for #course("LOG121") and courses testing classes or functions.
- *SQL*: queries run against a disposable environment provided by a judging service, either an ephemeral PostgreSQL inside the sandbox or, for Oracle (#course("TCH055")), a schema created then dropped on a shared Oracle instance outside the sandbox, with quotas and a time limit, since one Oracle instance per submission is too heavy.

#mermaid(
  "
  flowchart LR
    SUB[Submission<br/>language known] --> J[Generic judge]
    PACK[Language pack<br/>pinned image, commands, options,<br/>limits, capabilities] --> J
    J --> SB[Its own sandbox<br/>from the pack's image only]
    SB --> IO[Standard I/O runner]
    SB --> UT[Unit test runner]
    SB --> SQL[SQL runner]
    SQL --> JS[Judging service<br/>ephemeral PostgreSQL<br/>or shared Oracle schema]
    IO --> REP[Same JSON report]
    UT --> REP
    SQL --> REP
  ",
  document-context: true,
  width: 100%,
)

Network access is denied by default. An exercise may declare loopback-only networking (a namespace with no external interface) for socket exercises (#course("LOG100"), #course("GTI611")).

The following are out of scope: mobile emulation (a WebAssembly emulator may be considered later), Windows commands and Windows Server roles, which do not run in a Linux sandbox (#ext("powershell-linux")[PowerShell 7] on Linux covers part of the commands), VBA, which only exists inside Office (VB.NET is the closest judgeable language), and multi-service projects.

=== Consequences

- Adding a language is a directory and a passing conformance suite, without changing the judge.
- Instruction counting is reliable for compiled languages and noisy for JIT or garbage-collected languages. A pack that declares itself unmeasurable gets a complexity verdict against a reference in the same language only.
- The judge image footprint grows with P1, so the shared base layer must be kept small.
- C\#, the third language students ask for, runs on the judge only (#adr("0008")), so it shortens no queue. Its completion depends on measuring Roslyn in the browser, with the index tier as fallback (#adr("0035")).
- The Java pack caps the heap (`-Xmx`) below the sandbox memory limit, so that an overrun yields a memory verdict rather than a killed JVM. Java has no browser capability (#adr("0008")).
- The Java pack compiles a submission once, into one jar. The class that runs is the only one with a `main` method, whatever its name; a submission with none or several is a compilation error that says so.
- Every program waits in its started sandbox for the judge's signal, so no time limit counts the start of a sandbox. The image of a pack therefore holds a `sh`, which runs one fixed script of the judge. The program is passed as that script's arguments, and no command is ever built as text (#adr("0018")).
- The shared Oracle instance is a component outside the sandbox and must be isolated from the application's database and secrets.

#validation(id: "V-0013")[
  Check that each P1 pack passes its conformance suite under #ext("gvisor")[gVisor], that the same LOG200 standard I/O exercise is judged identically in every P1 language, that two concurrent SQL submissions cannot see each other's schema, and that a loopback-only exercise cannot reach the outside network. For each P1 language under gVisor, measure cold and pre-started sandbox startup time and the idle memory of one pre-started sandbox, then the maximum number of concurrent sandboxes per judge under a mixed-language load.
]

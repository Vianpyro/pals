#import "../template.typ": adr, arch, ext, validation

== ADR-0047 — Starter code generated from a stub <adr-0047>

*Status:* proposed. Extends #adr("0013") and #adr("0041"); feeds #adr("0046"). \
*See also:* #adr("0004"), #adr("0014"), #adr("0023"), #adr("0029"), #adr("0035").

=== Context

A standard I/O exercise is valid in every language (#adr("0013")), but its starter code is not: reading "an integer, then $n$ lines of two integers" is written differently in each of about ten languages. #adr("0041") takes the starter files from `public/<pack>/`, written by hand: ten files per exercise, to keep in step whenever the input format changes. Most exercises therefore offer starter code in one or two languages, and the students of the others start from nothing.

#adr("0046") derives the allowed libraries from the starter code (`libraries = "starter"`). If the starter code exists in one language only, the rule only exists in that language.

#ext("codingame")[CodinGame] solves both with a #ext("codingame-stub")[stub generator]: the author describes the input once, in a few lines, and the platform writes the starter code of every language. Its syntax is known to the authors of contest problems, and found in material that may be imported (#adr("0029")).

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Starter files by hand, per pack (#adr("0041"))], [Full control.], [Ten files per exercise, kept in step by hand.],
  [Starter files translated by an agent when the exercise is written], [No generator to write.], [Ten files to review per exercise, and again at every change of the format.],
  [A function-signature harness, LeetCode style], [The student writes a function, not the input parsing.], [A driver per language and per exercise, which #adr("0013") already declined as the default.],
  [A stub, generated per pack at publication], [The format is written once; every pack gets the same starter code; the stub says which capabilities are allowed (#adr("0046")).], [A generator to write, and generation templates per pack.],
)

=== Decision

*An exercise may hold a stub*, `stub.txt` beside its statement. It describes, line by line, what the program reads and writes:

```
read n:int
loop n read x:int y:int
loopline n weight:long
read name:word(20)
uses priority-queue
write answer
```

- `read <var>:<type> …` reads one line of values separated by spaces.
- `loop <count> <statement>` repeats a `read`, `loopline` or `write` `<count>` times.
- `loopline <count> <var>:<type> …` reads `<count>` values on one line.
- `write <text>` writes one line; the text is a placeholder that the student replaces.
- `gameloop` repeats the statements that follow at every turn, for programs that play (a later ADR on matches).
- `uses <capability>` names a capability of `packs/capabilities.toml` (#adr("0046")); its imports are added to the starter code.
- `<count>` is an integer literal or an `int` variable read before.
- Types are `int`, `long`, `float`, `bool`, `word(<max>)` (no space) and `string(<max>)` (the rest of the line).
- Variable names match `[a-z][A-Za-z0-9]*`.
- An `INPUT` section may describe each variable in one sentence, which becomes a comment in the starter code.

The grammar is the platform's own, close to CodinGame's so that existing stubs need little or no change. Unknown statements are refused.

*The generator is a project of its own, which knows nothing of the platform.* It is a Rust library, `packages/stub`, with an optional command line, under a permissive licence (MIT or Apache-2.0) from its first commit, unlike the platform (AGPL): its directory holds its own licence files, and its manifest declares it. It depends on no other crate of the workspace and nothing of the workspace depends on its internals, so that it can leave without a change to its code. It holds the grammar, documented and versioned; the parser, with its file and line on every error; its own syntax tree, independent of the platform's exercise model; and the renderer that applies a language's templates to that tree. It reads no file: the caller gives it the stub's text, the templates of one language, and the imports of each capability the stub `uses`, or the answer that the language lacks it.

*Languages are templates, not code.* The generator carries built-in templates for the common languages, so that it is useful on its own; a caller may give its own, or override part of a built-in set. A language is thus added or adjusted without changing the generator, and its code follows its version (Java 25 is not written like Java 8). The platform keeps what is its own: a pack starts from the built-in templates of its language and overrides what it needs, so that a language stays one directory (#adr("0013")); and the capabilities (#adr("0046")).

*It starts in the monorepo and leaves when its grammar is stable* (#adr("0004")). While the grammar changes, a change to the generator and to its use is one commit and one review. Once it is stable, the crate moves to a repository of its own, with its history, and is published on #ext("crates-io")[crates.io]; the workspace then depends on a released version, pinned by `Cargo.lock`, checked by `cargo deny` like any dependency and updated by Renovate. A developer who changes both at once points the workspace at a local clone with a `[patch.crates-io]` entry that is never committed. Neither a Git dependency, which `deny.toml` refuses, nor a Git submodule is used: a submodule gives nothing a published version does not, and adds a recursive clone to remember, a pointer to commit at each update and an update Renovate does not follow.

*The publisher generates the starter files.* For each pack the exercise supports, it writes `public/<pack>/<source>` into the release: the imports for reading the input and those of the capabilities, the reading of every variable with its comment, and the `write` lines. The generated files are not committed to the content repository; `validate --resolved` writes them out for review. A file written by hand in `public/<pack>/` replaces the generated one for that pack only, and #adr("0046") then reads its imports instead.

*A pack holds its generation templates.* Its `[stub]` section names the generator's built-in set it starts from, if any, and gives what it overrides, as strings with placeholders and no logic: how to import a module, read a line and split it, convert each type, write a loop, write a line, write a comment, and the case of its identifiers (`snake_case` or `camelCase`). It also lists its reserved words: the publisher refuses, with its file and line, a stub whose variable is a reserved word of a supported pack, rather than rename it differently in each language. A pack without `[stub]` gets no generated starter code and keeps the files written by hand.

*Every pack has a default starter*: the output of an empty stub, which imports what the pack needs to read the standard input and nothing else. It is the starter code of an exercise without a stub or a hand-written file, and the base of `libraries = "starter"` there (#adr("0046")).

*A capability a pack lacks removes the pack.* A stub that `uses` a capability that a pack does not map is not generated for that pack, and the exercise does not support it (#adr("0046")); `validate --resolved` says so.

*Generated code is proven.* The content proof (#arch("content-proof")[architecture]) compiles every generated starter in its pack's sandbox and runs it on the exercise's first visible case: it must read the whole input without error. A pack's conformance suite does the same on a stub that uses every statement and type.

*Out of scope.* Function signatures for unit-test exercises (#adr("0045")), whose starter files stay written by hand; generating a reference solution; types beyond those listed (arrays on one line are a `loopline`).

=== Consequences

- An instructor writes the input format once, and every supported language gets starter code that reads it.
- Adding a language means naming a built-in set or writing its `[stub]` templates, about ten short strings, and passing the conformance stub.
- A change of the input format is one change of the stub; the starter code of every pack follows at the next release.
- Starter code exists in every language, so `libraries = "starter"` holds the same rule in every language (#adr("0046")).
- A student's draft does not change when a release changes the generated starter code: drafts already keep the student's copy (#adr("0041")).
- The generator can be used outside the platform, by its command line or another judge, once it has left the monorepo. Its permissive licence lets anyone do so; the platform stays under the AGPL, and the README names the exception.
- Until it leaves, a change of the grammar is one commit; afterwards, it is a release of the generator, then an update of the workspace.
- The built-in templates and a pack's overrides can drift apart; the conformance stub of each pack catches a broken result, not a merely different one.
- Stubs from CodinGame material may need small edits; the import of course material (#adr("0029")) reports the statements it does not know.

#validation(id: "V-0047")[
  The stub above generates starter code for every P1 pack that compiles, reads the first visible case entirely and writes one line, under #ext("gvisor")[gVisor]. A stub with an unknown statement, a `<count>` naming a variable not read before or not an `int`, or a variable named `class` is refused with its file and line. A stub that uses `priority-queue` generates no C and no JavaScript starter, and `validate --resolved` says why. A hand-written `public/java/Main.java` replaces the generated Java starter only. An exercise without a stub gets each pack's default starter. Five stubs taken from public CodinGame problems are accepted unchanged or with the edits the import reports.
]

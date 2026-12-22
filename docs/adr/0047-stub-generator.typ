#import "../template.typ": adr, arch, ext, validation

== ADR-0047 — Starter code generated from a stub <adr-0047>

*Status:* proposed. Extends #adr("0013") and #adr("0041"); feeds #adr("0046"). Refined by #adr("0048"). Extended by #adr("0060"). \
*See also:* #adr("0004"), #adr("0014"), #adr("0023"), #adr("0029"), #adr("0032"), #adr("0035"), #adr("0045").

=== Context

A standard I/O exercise is valid in every language (#adr("0013")), but its starter code is not, since reading "an integer, then $n$ lines of two integers" is written differently in each of about ten languages. #adr("0041") takes the starter files from `public/<pack>/`, written by hand, which means ten files per exercise to keep in step whenever the input format changes. Most exercises therefore offer starter code in one or two languages, and the students of the others start from nothing.

#adr("0046") derives the allowed libraries from the starter code (`libraries = "starter"`). If the starter code exists in one language only, the rule only exists in that language.

Platforms such as #ext("codingame")[CodinGame] solve this with a #ext("codingame-stub")[stub generator]. The author describes the input once and the platform writes the starter code of every language. Such formats describe the input and nothing else; in them a `write` holds free text, and a loop holds one statement. Instructors here also want starter code that goes further than reading the input, up to a program that is complete or nearly so in every language: a skeleton with its helper code, the defective programs of a find-and-fix exercise (#adr("0032")), a model solution. The format chosen now decides whether that can come later without a second format.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Starter files by hand, per pack (#adr("0041"))], [Full control.], [Ten files per exercise, kept in step by hand.],
  [Starter files translated by an agent when the exercise is written], [No generator to write.], [Ten files to review per exercise, and again at every change of the format.],
  [A function-signature harness, LeetCode style], [The student writes a function, not the input parsing.], [A driver per language and per exercise, which #adr("0013") already declined as the default.],
  [A declarative input format, CodinGame style], [Small; known to contest authors.], [Describes the input only: it cannot grow into a program, and its free-text `write` and one-statement loops would have to be replaced, not extended.],
  [A small program with holes, in a language-neutral model, rendered per pack], [The format is written once; it starts as an input description and grows, by additions, into complete programs; the same tree also validates the test cases.], [A grammar, a type checker and a renderer to write; the semantics must be defined once for every target.],
)

=== Decision

==== The model

*A stub is a small program with holes.* An exercise may hold `stub.txt` beside its statement. The stub is written in a language-neutral model rather than in any pack's language, and the publisher renders it in every pack. A hole (`?`) marks what the student writes. The starter code is the program rendered with its holes, and a stub without holes would be a complete program.

```
uses priority-queue

read t: integer where 1 <= t <= 10               # number of test cases
repeat t:
    read n: integer where 2 <= n <= 100_000,
         m: integer where 0 <= m <= 200_000
    read w: integer[n] where 1 <= w <= 10^9      # weight of each vertex
    repeat m:
        read u: integer where 1 <= u <= n,
             v: integer where 1 <= v <= n        # an edge
        ?
    write ?answer: integer
```

The model is not a general-purpose language. It has no library of its own, no I/O beyond reading and writing lines, and no construct that one of the supported packs cannot write plainly. It is their common denominator, meant to be translated, and is never run by students or offered as a pack. What it can name beyond that comes from the capabilities of #adr("0046").

A stub reads like pseudocode. Stubs are written by instructors, teaching assistants and mathematicians, not only by programmers, so a stub must be readable without knowing any programming language. Keywords and type names are whole English words in their everyday meaning (`read`, `repeat`, `integer`, `length`), never abbreviations (`int`, `len`) or a particular language's jargon (`fn`, `def`, `var`, `elif`). A construct is added only once it has such a spelling.

The first version of the grammar, 1.0, covers reading the input, writing the output and holes:

- `uses <capability>` names a capability of `packs/capabilities.toml` (#adr("0046")), and its imports are added to the starter code. It comes before any statement.
- `read <var>: <type> [where <constraint>], …` reads one line of values separated by single spaces. A line that ends with a comma continues on the next.
- `repeat <expr>:` repeats the indented block that follows `<expr>` times. Blocks nest. Indentation is spaces only, with the same width throughout a file, and a tab is refused.
- `write <expr>, …` writes one line, its values separated by single spaces. A `real` is written `with <n> decimals` (`write ?area: real with 3 decimals`), and a `real` without it is refused.
- `?` alone is a statement hole, "your code here". `?<name>` is an expression hole, rendered as the neutral value of its type (`0`, `0.0`, `false`, `""`) with a comment naming it, so that the starter compiles and runs. Its type comes from its context, or is declared (`?answer: integer`).
- Expressions are integer literals (`100_000`, `10^9`), variables read before, `+`, `-`, `*`, parentheses and holes. `repeat n - 1` reads the edges of a tree. Constraints add comparisons (below).
- `#` starts a comment. A comment at the end of a `read` line describes its variables and is copied into the starter code, and other comments are copied where they stand. They are written in the statement's language.
- Names are `snake_case` (`[a-z][a-z0-9]*(_[a-z0-9]+)*`), and each pack renders them in its own case.

Types belong to the model, not to the target.

- `integer` is an integer. Its bounds choose the target type. Bounds that fit in 32 signed bits give `int` in Java and `int32_t` in C, while wider bounds or none give a 64-bit type, and a bound that names a variable takes that variable's bounds. There is no `long`, because the bounds say how large it is.
- `real` is a real number, stored as a 64-bit floating-point number.
- `boolean` is written `0` or `1` in the input.
- `word` is a token without spaces. `line` is the rest of the line and must be the last value of its `read`.
- `<type>[<expr>]` is an array of that many values of a scalar type, on the same line. It replaces the `loopline` of other formats.

Constraints are part of the type, and optional where nothing depends on them. Without one, an `integer` is 64-bit, the starter's comment names no bound, and the test cases are checked for their format only. A value used as a count, a length or an operand needs the bounds that the checker must prove (below). A constraint is written as in a problem statement, after `where`. It uses the comparisons `<`, `<=`, `=`, `>=`, `>`, chained in one direction (`1 <= n <= 20`) and joined by `and`, between expressions over literals and variables read so far (`1 <= u <= n`). `length(<var>)` is the length of a `word`, a `line` or an array (`where 1 <= length(name) <= 20`). In the constraint of an array, its name stands for each of its elements (`where 1 <= w <= 10^9`). `=` always compares, and no statement assigns with a bare `=`. Constraints choose the target types, are copied into the starter's comments, and validate the test cases (below).

The semantics are written once, for every target. The grammar's specification defines what each construct means, and each renderer must preserve it: integer overflow is an error, not a wrap-around; a value outside its constraint is an invalid input; a `real` written `with <n> decimals` is its exact binary value rounded to the nearest, ties to even (as C and Python do, and as Java does only when asked), in fixed notation. A construct a pack cannot render faithfully removes that pack from the exercise, as a missing capability does (#adr("0046")).

*The model grows by additions.* Later versions of the grammar (1.1, 1.2, …) may add assignment (`let`, `set`), conditions and loops (`if`, `while`, `for i from 1 to n`, `for each x in a`), functions, division, comparisons outside constraints, and the operations of capabilities, until a stub without holes is a complete solution rendered in every pack. Each step is decided when an exercise needs it, by an amendment to this ADR or a later one. To keep those steps additive, grammar 1.0 already reserves these keywords beside its own: `let`, `set`, `if`, `else`, `while`, `for`, `each`, `from`, `to`, `in`, `function`, `return`, `or`, `not`, `true`, `false`, `edition`. In it, every statement that takes a value takes an expression, never free text. Unknown statements are refused. A generator that meets a keyword reserved for a later version says so, and says that it must be updated.

A stub declares no version. An addition never changes the meaning of a stub that was valid before it, so the latest grammar holds every earlier one. A stub is therefore read once, with the generator's grammar, and is either accepted or refused. Nobody chooses a version, and no version is tried in turn. Each construct records the grammar version that introduced it. The version a stub requires is the latest among the constructs it uses, computed after the check, and `validate --resolved` reports it.

If a construct ever has to mean something else, the change is, as a last resort, a new edition rather than a new version. A stub that says nothing is read in edition 1, forever. A stub written for a later edition says so on its first line (`edition 2`), and `stub migrate` rewrites a stub from one edition to the next, as `cargo fix --edition` does. An edition is never guessed or tried in turn, because the same text could be valid in two editions with two meanings.

==== The checker

*A stub that the checker accepts is correct in every pack.* Instructors write and convert their exercises with AI tools as well as by hand. An author, human or not, must be able to correct a stub from the checker's answers alone, without trying it in each language. The checker is therefore strict, in the manner of Rust's borrow checker. What it accepts renders and runs correctly in every supported pack, and what it refuses comes with the reason and the fix.

- The strictest rule of all targets applies. A variable read in a block does not exist after it, as in Java, even though Python would allow it. A name is defined once in a stub, never redefined or shadowed. Two names that become the same in a pack's case (`x_1` and `x1` in camelCase) are refused, as is a reserved word of any supported pack.
- Bounds are proven from the constraints. The checker derives from the constraints the interval of every expression. `repeat n - 1` is refused unless `n >= 1` is guaranteed, `integer[n]` unless `n >= 0`, and `n * m` unless the product is guaranteed to fit in 64 signed bits. A constraint that no value satisfies (`5 <= n <= 3`) is refused.
- No value is lost. Every value read is used afterwards: in a constraint, a count, a length or a `write`, or followed by a hole in its block or a block nested in it, where the student can store it. A value skipped on purpose is read as `_` (a provisional spelling).
- Nothing is implicit. A hole whose type the context does not give declares it, and a `real` is written with its decimals. An unknown statement, type or keyword is refused, never ignored.
- There are no warnings. A diagnostic is an error or nothing, so whatever is suspicious enough to mention is refused, and there is an explicit way to say that it is meant, such as `_`.
- A stub has one canonical form. The generator has a formatter. A stub that is not in canonical form (indentation, spacing, line breaks, order of `uses`) is refused, and the formatter fixes it. Two authors, or two runs of an AI tool, write the same stub the same way.

==== The generator

*The generator is a project of its own, which knows nothing of the platform.* It is a Rust library, `packages/stub`, with an optional command line, under a permissive licence (MIT or Apache-2.0) from its first commit, unlike the platform (AGPL). Its directory holds its own licence files, and its manifest declares it. It depends on no other crate of the workspace and nothing of the workspace depends on its internals, so that it can leave without a change to its code. It reads no file. The caller gives it the stub's text, the templates of one language, and the imports of each capability the stub `uses`, or the answer that the language lacks it.

It is built as a compiler. The parser turns the text into a syntax tree, with the file, line and column of every error. The checker resolves names, types, constraints and holes and produces a typed intermediate representation, and the renderer turns that representation into one language's code. Only the renderer knows a target language. The tree is the generator's own, independent of the platform's exercise model.

Its diagnostics are written for a reader who fixes them alone. Each one has a stable code with a long explanation (`stub explain S0012`); the file, line and column, with the part of the stub it concerns and the lines that explain it; and, where possible, a `help` with the exact edit. An edit that is certainly right is applied by `--fix`. All the errors of a stub are reported at once, not only the first, and `--format json` gives them to tools. A code never changes meaning once published, because codes are versioned with the grammar.

```
error[S0012]: `repeat n - 1` may repeat a negative number of times
 --> stub.txt:3:8
  |
1 | read n: integer
  |      - n has no lower bound
3 | repeat n - 1:
  |        ^^^^^ may be below 0
  |
help: bound n, for example
  |
1 | read n: integer where 1 <= n
  |                 ++++++++++++
```

Its reference fits on one page. Beside the full specification, the generator's documentation holds a one-page reference (the grammar in EBNF, the rules of the checker, examples, the diagnostic codes) written to be given whole to an AI tool as context.

The generator validates inputs as well as rendering them. Given a stub and an input, it says whether the input matches the format and its constraints, and if not, where (line and column of the input, and the stub line that expected it). This reading of the input is the executable definition of what `read` means, and every renderer is tested against it.

Languages are templates for as long as the model allows it. For grammar 1.0, a language is a set of strings with placeholders and no logic: how to import a module, read a line and split it, convert each type, write a loop, write a line, write a comment, render a hole, and the case of its identifiers. The generator carries built-in sets for the common languages, so it is useful on its own. A caller may give its own set, or override part of a built-in one, so that a language is added or adjusted without changing the generator and its code follows its version (Java 25 is not written like Java 8). When the model grows beyond what templates can express, the built-in renderers become code in the generator, and callers keep overriding their templates.

The generator starts in the monorepo and leaves when its grammar is stable (#adr("0004")). While the grammar changes, a change to the generator and to its use is one commit and one review. Once grammar 1.0 is stable, the crate moves to a repository of its own, with its history, and is published on #ext("crates-io")[crates.io]. The workspace then depends on a released version, pinned by `Cargo.lock`, checked by `cargo deny` like any dependency and updated by Renovate. A developer who changes both at once points the workspace at a local clone with a `[patch.crates-io]` entry that is never committed. Neither a Git dependency, which `deny.toml` refuses, nor a Git submodule is used. A submodule gives nothing a published version does not, and it adds a recursive clone to remember, a pointer to commit at each update and an update Renovate does not follow.

==== Use by the platform

The publisher generates the starter files. For each pack the exercise supports, it writes `public/<pack>/<source>` into the release: the imports for reading the input and those of the capabilities, the reading of every variable with its comment and constraint, the `write` lines and the holes. The generated files are not committed to the content repository, and `validate --resolved` writes them out for review. A file written by hand in `public/<pack>/` replaces the generated one for that pack only, and #adr("0046") then reads its imports instead.

A pack holds its generation templates. Its `[stub]` section names the generator's built-in set it starts from, if any, and gives what it overrides. It also lists its reserved words. The publisher refuses, with its file and line, a stub whose variable is a reserved word of a supported pack, rather than rename it differently in each language. A pack without `[stub]` gets no generated starter code and keeps the files written by hand.

Every pack has a default starter, which is the output of an empty stub and imports what the pack needs to read the standard input and nothing else. It is the starter code of an exercise without a stub or a hand-written file, and the base of `libraries = "starter"` there (#adr("0046")).

A capability a pack lacks removes the pack. A stub that `uses` a capability that a pack does not map is not generated for that pack, and the exercise does not support it (#adr("0046")). `validate --resolved` says so.

A construct a pack cannot render also removes the pack. A pack whose `[stub]` section starts from no built-in set, or from one older than the grammar, may lack the template of a construct a stub uses. The check is made construct by construct, not by version. The exercise is then not generated for that pack and does not support it, and `validate --resolved` names the missing construct.

Test cases are checked against the stub. The content proof (#arch("content-proof")[architecture]) validates every case of the exercise, visible and hidden, against its stub, and refuses a case that does not match, with the case's file, line and column. A wrong bound or a missing line in a hidden case is found at publication, not by a student.

Generated code is proven. The content proof compiles every generated starter in its pack's sandbox and runs it on the exercise's first visible case, and the starter must read the whole input without error. A pack's conformance suite does the same on a stub that uses every statement, type and hole.

Several things are out of scope: function signatures for unit-test exercises (#adr("0045")), whose starter files stay written by hand until the model has functions; running the model itself; generating test cases from the constraints, which the model makes possible later; reading until the end of the input; and programs that play turn by turn, left to a later ADR on matches. Generating the "Input" section of the statement from the stub (its format, constraints and comments) would remove the second copy of the format that an author keeps in step by hand. It is left to a later decision.

=== Consequences

- An instructor writes the input format once, with its constraints, and every supported language gets starter code that reads it and test cases that are checked against it.
- Adding a language means naming a built-in set or writing its `[stub]` templates, about ten short strings, and passing the conformance stub.
- A change of the input format is one change of the stub, and the starter code of every pack follows at the next release.
- Starter code exists in every language, so `libraries = "starter"` holds the same rule in every language (#adr("0046")).
- A student's draft does not change when a release changes the generated starter code, because drafts already keep the student's copy (#adr("0041")).
- The format is not CodinGame's, so CodinGame stubs are rewritten, usually line for line, when an exercise is imported (#adr("0029")).
- An author, or the AI tool they use, can write a stub by trial and error against the checker alone. The price is a checker that refuses more than a human might find necessary, such as a value read and never used, or a stub that is merely not in canonical form.
- The diagnostic codes become part of the generator's public interface, versioned like its grammar.
- The model can grow into complete programs without a second format, but each step costs a renderer change in every built-in language and a stricter semantics to preserve. Until then, stubs stop at reading, writing and holes.
- The generator can be used outside the platform, by its command line or another judge, once it has left the monorepo. Its permissive licence lets anyone do so. The platform stays under the AGPL, and the README names the exception.
- Until the generator leaves, a change of the grammar is one commit. Afterwards, it is a release of the generator, then an update of the workspace.
- The built-in templates and a pack's overrides can drift apart. The conformance stub of each pack catches a broken result, not a merely different one.

#validation(id: "V-0047")[
  The stub above generates starter code for every P1 pack that compiles, reads the first visible case entirely and writes one line, under #ext("gvisor")[gVisor]; in Java, `n` and each `w` are `int`, and a bound of `10^12` gives a `long`. A stub that reads `x: real` and writes `x with 2 decimals` writes `0.12` for `0.125` and `0.38` for `0.375` in every P1 pack; a `real` written without decimals is refused. A stub with an unknown statement, a tab, a `repeat` count naming a variable not read before or not an `integer`, a constraint naming a variable not read before, a reserved keyword as a name, a variable named `class`, or both `x_1` and `x1` is refused with its file, line and column. `repeat n - 1` with `n` unbounded below is refused with a help that proposes `where 1 <= n`. A value read in a loop, never used and followed by no hole is refused; read as `_`, it is accepted. A stub with three errors reports all three, in text and in JSON, each with its code. A stub without any version line is accepted, and `validate --resolved` reports that it requires grammar 1.0; a pack whose templates lack `repeat` is left out of an exercise whose stub repeats, with `repeat` named. A stub not in canonical form is refused, and the formatter's output is accepted and left unchanged by a second run. A hidden case with a value outside its constraint, or one line short, is refused at publication with its line and column. A stub that uses `priority-queue` generates no C and no JavaScript starter, and `validate --resolved` says why. A hand-written `public/java/Main.java` replaces the generated Java starter only. An exercise without a stub gets each pack's default starter.
]

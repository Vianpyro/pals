#import "../template.typ": adr, ext, validation

== ADR-0046 — Allowed languages and libraries <adr-0046>

*Status:* proposed. Refines #adr("0044"); extends #adr("0013") and #adr("0041"); applies #adr("0023"). \
*See also:* #adr("0007"), #adr("0021"), #adr("0035"), #adr("0040"), #adr("0047").

=== Context

Nothing says which languages a student may use. The API accepts any installed pack and the judge only checks that the pack exists. #adr("0041") lets an exercise declare its files per pack, which says what an exercise supports, not what an instructor allows. #adr("0007") says that "the instructor specifies the allowed libraries" for an exercise, without saying how this is checked.

Instructors need both, at several levels:

- a course where contests are open to every language but the libraries are limited, so that any import beyond the given ones scores 0;
- an exercise where `java.util.PriorityQueue` is the only class allowed, and its equivalent in every other language;
- an assignment of the same course that ends in a tournament, where everyone must write the same language;
- a lab where group A writes Java and group B Python.

About ten languages are offered. A list of modules written per exercise and per language would have to be kept by instructors in ten vocabularies, and in practice nobody would keep it.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Languages on the schedule row, per group], [A group can differ without a new file.], [The database would say what is allowed, against #adr("0044") (D3); the release would no longer say what an activity accepts.],
  [Languages on the exercise only], [One place.], [The same exercise cannot be open to every language in practice and restricted to one in a tournament.],
  [Languages in the content files: course, template, activity, each intersected with what the exercise supports], [One rule; the release says everything; `validate --resolved` shows the result.], [A group with other languages needs its own activity.],
  [Libraries listed by module, per exercise and per language], [Exact.], [Ten vocabularies to know and to keep, for every exercise.],
  [Libraries limited by a hook at run time (Python import hook, Java `SecurityManager`, `LD_PRELOAD`)], [Sees dynamic imports.], [Code in the student's process, which can undo it (#adr("0045")); a different mechanism per language; Java's `SecurityManager` is disabled since JDK 24.],
  [A mode in one word, the starter code as the list, checked by #ext("tree-sitter")[tree-sitter]], [The instructor writes no list; capabilities are named once per pack; the same word for every language; the student reads the rule in their starter code; the result names a file and a line.], [Each pack carries a query and a capability table; code written to hide a name can get through.],
)

=== Decision

==== Languages

*Allowed languages are content, never the database.* `languages` is either `"all"` or a list of pack names. It may be set at four levels, and the nearest one wins:

+ the activity (`activities/<id>.toml`, #adr("0044"));
+ its template (`extends`);
+ the course default, `course.toml` at the root of the content repository (the release published for a term carries the default of that term);
+ absent everywhere: `"all"`.

The exercise limits what it supports. A unit-test exercise supports the packs that have tests (#adr("0045")). A standard I/O exercise supports every pack with a `[stdio]` section, unless its own `languages` narrows them (an exercise on pointers may say `["c"]`), and except the packs that lack a capability its stub uses (#adr("0047")). The languages offered for an item are the activity's languages intersected with the exercise's. The publisher refuses, with its file and line, an activity where any exercise of a pool has an empty intersection, and an activity that explicitly names a language one of its exercises does not support.

The publisher resolves `"all"`, so the resolved activity lists the packs of the release by name. A pack added later therefore reaches only the activities of a later release, just as a sitting already pins its release (#adr("0044")). `validate --resolved` prints the list, with the reason each pack was left out.

A group with other languages gets its own activity. Group A's `lab3-java.toml` and group B's `lab3-python.toml` extend the same template and differ by `languages`, and each schedule row names its own activity. The database still says only when and for whom.

*The API and the judge refuse a pack that is not allowed.* A draft write, a precheck, a check or a final submission with such a pack is refused with the code `language_not_allowed`. The judge checks again, from the pinned release, since it does not trust the queue (#adr("0041")). The interface offers only the allowed packs.

==== Libraries

The library rule is one word, the same for every language: `libraries = "any" | "std" | "starter"`, with `std` as the default. It is set at the same levels as `languages`, and an exercise may set it too. The stricter of the activity's and the exercise's value applies, `starter` being stricter than `std`, which is itself stricter than `any`.

- `any`: whatever the pack's image holds. Nothing is checked.
- `std`: the standard library only. Images hold no third-party library, so this costs nothing, since a missing module fails to compile or to load. A pack that installs extras (NumPy, say) lists them, since it installs them, and `std` refuses them.
- `starter`: only the names that the starter code of the item gives, for its pack. Anything else scores as a violation.

*In `starter`, the starter code is the list.* The allowed names are:

- the names imported by the item's starter files for that pack, whether written by hand in `public/<pack>/` (#adr("0041")) or generated from the exercise's stub (#adr("0047"));
- for a generated starter, exactly the names of the capabilities its stub uses, even when the import that brings them brings more;
- with neither, the names of the pack's default starter, which reads the standard input and nothing else (#adr("0047"));
- always, the pack's implicit names (`java.lang`, Python's `builtins`) and the student's own files and declarations (#adr("0041")).

The student reads the rule in the code they start from, and the interface also lists the allowed capabilities beside the statement.

Capabilities are named once and mapped once per pack. `packs/capabilities.toml` lists the capability names and their description in English and French (#adr("0011")): `priority-queue`, `hash-map`, `hash-set`, `deque`, `stack`, `sorting`, `big-integer`, `regex`, … A pack maps the ones it has, in its `[capabilities]` section, to the imports and names they give:

```toml
# packs/languages/java/pack.toml
[capabilities]
priority-queue = { imports = ["java.util.PriorityQueue"] }

# packs/languages/python/pack.toml
[capabilities]
priority-queue = { imports = ["heapq"] }

# packs/languages/cpp/pack.toml
[capabilities]
priority-queue = { imports = ["queue"], names = ["std::priority_queue"] }

# packs/languages/csharp/pack.toml
[capabilities]
priority-queue = { imports = ["System.Collections.Generic"], names = ["PriorityQueue"] }
```

A pack without a capability cannot offer an exercise that uses it. C and JavaScript have no priority queue in their standard library, so an exercise whose stub uses `priority-queue` is not offered in them. A capability is added when a course needs it, one line per pack, with a conformance case that uses it.

The check reads imports and names. The pack's `[imports]` section names a tree-sitter grammar and a query that captures:

- the imports: `import`, `from … import`, `using`, `#include`, `use`;
- the qualified names (`java.util.ArrayList` written in full, `std::queue`) and, where an import brings a whole namespace or header, the unqualified names that the pack's standard library index (#adr("0035")) lists as members of an imported module and that the student did not declare. A pack whose imports bring more than one name, as C\# and C++ do, must have this index;
- the constructs that load code dynamically: `__import__`, `importlib`, `exec` and `eval`; `Class.forName`, `ClassLoader` and `java.lang.reflect`; `dlopen`. They are refused whenever `std` or `starter` is checked.

A pack without `[imports]` can only be offered with `any`. The publisher refuses an activity in `std` or `starter` that names such a pack, and leaves it out of `"all"` with its reason.

For rare cases, `[libraries.<pack>]` may `allow` or `forbid` a few names in addition to the mode, for example `forbid = ["heapq"]` in an exercise that asks for a heap written by hand. Nothing requires it.

The check runs first in the compilation sandbox (#adr("0033")), since it parses untrusted source with a C parser. The checker is the platform's, mounted read-only, while the grammar, the query and the index belong to the pack. A violation ends the job with the verdict `forbidden_library`, its file, line and name, and no case runs, as for a compilation error. The editor runs the same grammar, query and index in the browser (#adr("0035")) to show the violation as it is typed, but the judge stays the reference.

Prechecks and checks report a violation as they report a compilation error (#adr("0040")), so it does not come as a surprise.

`on_violation` is a rule of the grading catalog (#adr("0044")) and applies to final submissions only. With `"item"`, the default, a final submission that violates the policy scores 0 on its item, as it would for a compilation error. With `"activity"`, the activity's whole grade is 0 if any final submission violates it. Staff see the violation, its file and line, in the results.

Two things are out of scope. The first is forbidding builtin functions, such as `sorted()` in the example of #adr("0007"). An alias (`s = sorted`) defeats a syntax check, so this needs a decision of its own. The second is tournaments and matches between submissions. This ADR only gives them a common language (`languages = ["java"]`), and a match runner, with a referee, is its own ADR. The #ext("codingame-engine")[CodinGame game engine] is a candidate for that ADR, not for this one. It is a Java SDK for game referees, published under #ext("cc-by-nc")[CC BY-NC 4.0], a non-commercial licence that must be checked against the platform's own before any reuse.

=== Consequences

- An instructor writes one word and at most a stub, and never a list of modules per language.
- A group with other languages is one more activity file, not a database setting.
- A language pack gains an `[imports]` section, a `[capabilities]` table and a conformance case for each dynamic construct and each capability. A pack without them can only be offered with `any`.
- The same capability does not give the same freedom in every language. Python's lists and dictionaries are builtins, whereas Java's `ArrayList` is an import, and `starter` restricts what is imported, not the language.
- The static check is a matter of enforcement, not of security. Code written to hide a name (a string built at run time and passed to a construct the query misses) can get through. The sandbox remains the boundary (#adr("0002")), and staff can review a suspect submission. In C, a function declared by hand without its header still links with the C library, and the C pack documents this limit.
- An unqualified name checked against the index can be refused when it is a member of an imported namespace that the student uses without declaring it. The conformance suite of each pack holds such cases.
- An exam's allowed packs are known before it starts, so the reservation of #adr("0021") pulls the images of the P2 and P3 packs it allows and none is pulled during the exam (#adr("0013")).
- The case and job contracts gain `forbidden_library` and `language_not_allowed`, and the interface a text for each.
- `drafts` already records its pack (#adr("0041")). A draft whose pack is no longer allowed after a release stays readable and asks for another language at the next write.

#validation(id: "V-0046")[
  An activity with `languages = ["java"]` refuses a Python draft, precheck, check and final submission in the API, and the judge refuses the same job inserted straight into the queue. A course default of `"all"`, a template with `["java", "python"]` and an activity with `["java"]` resolve to Java; `validate --resolved` lists the packs `"all"` stands for and why each other pack was left out. An exercise limited to C in a pool of an activity limited to Python is refused at publication with its file and line. With a stub that uses `priority-queue` in `starter`: the exercise is not offered in C or JavaScript; Java accepts `java.util.PriorityQueue` and refuses `java.util.ArrayList`, imported or written in full, and `Class.forName`; Python accepts `heapq` and refuses `import collections` and `importlib.import_module("collections")`; C\# refuses `List<int>` under the same `using`; C++ refuses `std::queue` under the same `#include`, with and without `using namespace std`. A student's own class named `List` is accepted. In `std`, Python refuses an extra installed by the pack and accepts `collections`. A violating final submission scores 0 on its item with `"item"` and 0 on the activity with `"activity"`; a violating precheck costs nothing. The editor and the judge report the same violations on the conformance suite of each P1 pack.
]

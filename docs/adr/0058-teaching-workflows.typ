#import "../template.typ": adr, ext, validation

== ADR-0058 — Teaching-team workflows <adr-0058>

*Status:* proposed, deferred until after the MVP. Refines #adr("0044") and #adr("0049"); applies #adr("0014") and #adr("0023"). \
*See also:* #adr("0013"), #adr("0019"), #adr("0020"), #adr("0021"), #adr("0022"), #adr("0032"), #adr("0033"), #adr("0048"), #adr("0050").

=== Context

Teaching teams want the platform to do work around the judging, not only the judging itself. Known needs:

- *Submission analysis*: naming conventions, style or complexity of a submission, reported to the staff beside the verdict, not in it.
- *Memory report*: running #ext("valgrind")[Valgrind] on students' C projects to show leaks and invalid accesses to the staff, and possibly to count them in the grade.
- *End-of-activity review*: when an activity closes, the recurring failures and the exercises that most students missed.
- *Course-specific exports*: results shaped as one course's spreadsheet or grading tool expects them.

Each of these, built into the core, is a special case for one course, which #adr("0014") forbids. Left out, each stays a script a teacher runs by hand on exported data, outside any trace. They share one shape, borrowed from #ext("github-actions")[GitHub Actions]: an event starts a sequence of steps, each step an action whose output feeds the next. #adr("0014") allows an extension point once two real cases are known; there are four.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [One core feature per need],
  [Each feature typed and reviewed.],
  [Every course's need becomes platform code; the maintainer is the bottleneck (#adr("0014")).],

  [An external engine (GitHub Actions, a low-code automation tool)],
  [Mature, with an editor.],
  [It needs the platform's data, a network path and secrets, outside the confinement of #adr("0023"); another service to operate.],

  [Workflows that may also grade],
  [One mechanism for every automation.],
  [A second path to a grade beside runners, checkers and partial credit (#adr("0013"), #adr("0032"), #adr("0033")); a slow script would delay an exam's verdicts.],

  [Workflows as course content that never grade],
  [Versioned with the course, confined to its space, no core change per need.],
  [A measure the staff wants in the grade, such as Valgrind's, must first be rewritten as an assessment case.],

  [Workflows as course content that propose grade adjustments a person decides],
  [The cases of the option above, plus a measure counted in the grade without becoming a case; no script writes a grade.],
  [An orchestrator, a catalog of actions, a schema and an adjustment queue to maintain.],
)

=== Decision

*A workflow automates the teaching team's work; it proposes and never decides.* It reads what its space allows and produces staff reports, staff notes on a submission, exports and grade adjustment proposals. It writes no verdict, grade, schedule, membership or role. Verdicts stay with the assessment (#adr("0013"), #adr("0032"), #adr("0033")): a workflow adds to a grade only through a person.

*A grade adjustment is proposed by a workflow and accepted by a person.* The action `grade.propose` names a student's final submission of a graded activity, a number of points, positive or negative, and a reason. A proposal changes nothing until a holder of `adjust_grades` accepts it; they may accept several at once from a list that shows each one, and each acceptance records who accepted it. An accepted adjustment is added to the grade after the grading rule of #adr("0044"), and the result is clamped to [0, 100]. The bound of a proposal is set by the activation, not by the content: a proposal beyond it is refused, so a script cannot propose more than the person who enabled it allowed. An adjustment is bound to the final job it was computed on: a re-judge that replaces that job withdraws it, and the workflow, run again, proposes anew. The student sees an accepted adjustment and its reason, as plain text, when grades are released.

A measure can thus count in the grade in two ways: as an assessment case, decided by the judge and identical for every student, or as an adjustment, decided by a person. The Valgrind report of a C project takes the second path at first, and the first once the instructor makes it a case.

*A definition is content.* A workflow is `workflows/<id>.toml` in a source of the space (#adr("0050")), TOML with a published JSON Schema, refused at publication on an unknown field and checked offline by `validate` with file, line and column, like an exercise (#adr("0048")). Its scripts live beside it. Workflows are private: never projected to students (#adr("0005")). Text suits teachers' AI agents, which author the content (#adr("0048")).

```toml
# workflows/memory-report.toml
title = "Memory report"
trigger = { on = "submission.judged", activities = ["tp2"] }

[[step]]
id = "valgrind"
action = "script.run"
pack = "c"
script = "scripts/valgrind.sh"
output = "scripts/valgrind.schema.json"

[[step]]
id = "report"
action = "report.write"
from = "valgrind"

[[step]]
id = "penalty"
action = "grade.propose"
from = "valgrind"
```

*Activation is a setting of the space, not content.* A shared repository holds definitions; each space enables the ones it wants, with their parameters and, for a scheduled trigger, its time, as group dates live in the space and not in the repository (#adr("0020")). A published workflow does nothing until a holder of `manage_workflows` enables it. A run uses the definition of the release active when it starts and records that release.

*Triggers are a closed enumeration:* `submission.judged`, `activity.opened`, `activity.closed` (#adr("0044")), `schedule` and `manual`. A workflow emits no event, so no workflow can start another: loops are impossible by construction, not detected.

*Actions are a closed catalog in the core.* `results.read`, `submissions.read`, `script.run`, `report.write`, `note.append`, `export.write` and `grade.propose`, each with typed inputs and outputs. Steps run in order; a step reads only the outputs of earlier steps, by `from`. Conditions, branches and parallel steps are left out until a case needs them, through a new ADR. A new action is a reviewed change to the platform (#adr("0014")).

*A script is author code, run as #adr("0023") runs author code.* `script.run` is a deferred job in the judge's sandbox, in the image of a language pack of the course (#adr("0013")), which also declares the tools it offers scripts (Valgrind in the C pack). It receives JSON on its standard input, the submission's files when the trigger has one, and answers JSON on its standard output, checked against the schema the step names and against a size limit. No network, no secret, no database: a script sees only what earlier steps read within the space.

*A workflow acts with the rights of whoever enabled it, at most.* An activation grants the run a set of capabilities of #adr("0049"), each held by the activator, and checks it again at every run: a run never reads more than its activator could. Three capabilities join the catalog: `run_workflows` starts an enabled workflow by hand (the `ta` preset); `manage_workflows` enables, configures and disables workflows, and `adjust_grades` accepts or rejects adjustments (the `instructor` preset). Enabling a workflow that uses `grade.propose` requires `adjust_grades`. Reports, notes and proposals are read with `view_results`.

*Staff only, until a person decides.* Reports, notes and pending proposals are never shown to a student. A staff member can forward a note to its student, as plain text, by an explicit act; an accepted adjustment is shown as above. Since nothing a workflow produces reaches a grade or a student without a person, a manual run on past submissions is its simulation: no separate mode is needed.

*Bounded and traced.* Runs are charged to the space's quota, in the lowest priority class (#adr("0022")), never on judges reserved for an exam (#adr("0021")); steps, run time and output size are capped. Each run records its workflow, release, trigger, activator, step outputs, logs, duration and outcome, purged with the space's data (#adr("0049")).

*No external integration.* No HTTP action, no secret, no notification. Reaching #ext("moodle")[Moodle] or a chat service is a native action of a future ADR, with its own threat model.

*Text first.* Workflows are written as files. A form-based editor, if one comes, writes the same TOML; no graphical editor holds a second model.

=== Consequences

- The four needs above are content: a course gains an analysis, a report or an export with a push, without a core change.
- The orchestrator, a job kind in the queue (#adr("0001")), and the catalog of actions become platform code with their own conformance tests.
- Language packs declare the tools they offer to scripts; the C pack declares Valgrind.
- A grade becomes the grading rule's result plus accepted adjustments; the grade export and the student's view show both parts.
- Every adjustment has a person accountable for it, which a review of grades can question.
- Workflows reach no other space and no outside service; sharing them between spaces goes through the commons (#adr("0050")), as exercises do.

#validation(id: "V-0058")[
  A workflow with an unknown field, an unknown trigger or action, or a `from` naming a later step is refused at publication with its file and line. A published workflow runs only once enabled. A script that opens a socket, reads another exercise or writes 1 GB on its output fails its step and nothing else; a script that answers outside its schema fails its step. An activator who loses `view_results` stops their workflows from reading results at the next run. No workflow can change a verdict or a schedule, and none starts another. A workflow run during an exam does not delay any exam verdict. A student never sees a report, an unforwarded note or a pending proposal. A memory report on a C project lists Valgrind's leaks and proposes a penalty that leaves the grade unchanged until a holder of `adjust_grades` accepts it; a proposal beyond the activation's bound is refused; a grade of 98 with a +5 adjustment is 100; a re-judge of the final job withdraws its adjustment. A member without `adjust_grades` can neither accept a proposal nor enable a workflow that proposes.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Scope], [Superseded by D6], [One path to a grade; exams never wait for a script], [Interview], [2026-12-15],
  [D2], [Format], [TOML with a published JSON Schema], [Every content file is TOML (#adr("0044"), #adr("0048")); one format, one validator], [Interview], [2026-12-15],
  [D3], [Outside], [No network, secret or notification; integrations in a future ADR], [Keeps the confinement of #adr("0023")], [Interview], [2026-12-15],
  [D4], [Cases], [Submission analysis, memory report, end-of-activity review, custom exports], [Four known cases justify the extension point (#adr("0014"))], [Interview], [2026-12-15],
  [D5], [Valgrind], [Superseded by D6], [Follows D1 without losing the need], [Interview], [2026-12-15],
  [D6], [Scope], [Workflows propose bounded grade adjustments that a holder of `adjust_grades` accepts; they never write a verdict or a grade], [Valgrind's report can count in the grade without becoming a case; a person stays accountable for every point], [Interview], [2026-12-15],
)

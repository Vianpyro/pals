#import "../template.typ": adr, arch, ext, plan, validation

== ADR-0056 — Problem reports on exercises <adr-0056>

*Status:* proposed. Applies #adr("0020"), #adr("0023") and #adr("0049"). \
*See also:* #adr("0005"), #adr("0012"), #adr("0019"), #adr("0040"), #adr("0051").

=== Context

A student who finds an error in an exercise (an ambiguous statement, a wrong expected output, a verdict that looks wrong) has no way to say so on the platform. They write an e-mail without the release, the language or the run, and the staff must ask for each. The error costs most during an exam, where it falls on every student at once.

#ext("leetcode")[LeetCode] puts four things under each problem: votes, comments, favourites and a feedback form. Votes are already decided in #adr("0051"), and of the rest only the form answers the need above.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Nothing: e-mail, or the course's forum], [Nothing to build.], [No context; unavailable under #ext("seb")[Safe Exam Browser]; each report is found by whoever reads that mailbox.],
  [Comments under each exercise], [Students help each other.], [Solutions get shared; someone must moderate; a social feature, which the #plan("scope")[project plan] excludes.],
  [A report with a reason, read by the staff], [The context comes with it; can be counted and closed; nothing is published to other students.], [A table, its routes, and a list to look at.],
)

=== Decision

*A report names one problem of one exercise.* Its reason comes from a closed set: the statement is ambiguous or wrong, a visible test is wrong, the verdict looks wrong, the time limit is too strict, or another problem. A text may go with it, and is required for "another problem", which says nothing by itself. Each report has one reason, so that each can be settled alone. Opinions, such as a difficulty found too high, are not reasons. They call for no correction, and votes (#adr("0051")) carry them.

*The context is recorded by the server.* With the report, the API stores the active release (#adr("0005")) and the author's latest run of the exercise, if any. The browser sends only the reason, the text and the language pack in use. The staff therefore find what the student saw, even after a new release.

Reporting goes through the gate of #adr("0020"), like a draft, which means it is possible only while the exercise is open, exams included. The form says that nobody answers live, and that an urgent problem goes to the invigilator. Whether LOG200 wants it during exams is to be confirmed with its instructor.

*A report is not anonymous, and the form says so before it is sent.* The staff may have to write to the student or correct a grade.

The staff read and settle reports in the web application, beside the activity's results, since the dashboard of #adr("0019") is read-only. This takes `view_results` (#adr("0049")), within the same groups as the results, so no new capability is needed. A report is `open`, then `fixed` or `dismissed`, and can be opened again. The list is grouped by exercise.

The text holds at most 2000 characters, without a NUL byte, and a student has at most 10 open reports per exercise. Beyond that, the API answers `422`. The text is shown as text, never as HTML or Markdown (#adr("0023")), and it never reaches the logs.

Reports are purged with their space, and with their author's account where #adr("0049") deletes its data.

Out of scope are replies and threads, which would make a messaging system, and comments between students. Favourites are out of scope too: they are of little use while an instructor chooses the exercises, and are worth another look once the commons (#adr("0050")) has a large catalog.

=== Consequences

- A reported error can be fixed in the next release, and the runs it touched judged again by a holder of `rejudge`.
- A new table holds personal data under #ext("law25")[Law 25] and joins the purge of an offering (#adr("0012")).
- A student learns that their report was received but not what came of it, since the staff answer through their usual channel.
- The labels go through the interface's translations (#adr("0011")).

#validation(id: "V-0056")[
  A report sent on a closed exercise is refused by the gate. "Another problem" without a text, a text of 2001 characters, a NUL byte and an eleventh open report get `422`. A report made before a new release still names the former one. A browser that names another student's run changes nothing in what is stored. A TA sees the reports of their groups only, and a student none. A text holding `<script>` is shown as typed. The form and the list work by keyboard and pass an accessibility check, under SEB for Windows and for macOS.
]

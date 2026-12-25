#import "../template.typ": adr, arch, ext, mermaid, validation

== ADR-0061 — Judging outages <adr-0061>

*Status:* proposed. Refines #adr("0001"); applies #adr("0011"), #adr("0049") and #adr("0055"). \
*See also:* #adr("0008"), #adr("0010"), #adr("0019"), #adr("0021"), #adr("0024"); #arch("purpose-of-the-document")[architecture], section #arch("maintenance-notice")[Maintenance notice].

=== Context

When the judges stop, a student sees "Waiting for a judge…" and nothing else. They cannot tell a long queue from a failure, and in an exam room they have nothing to show the invigilator. The first deployment has a single judge, so one failure stops judging for everyone.

Two causes were found while testing. About once in 26,000 starts, #ext("gvisor")[gVisor] hangs before the student's program begins. The judge then waits 30 s and stops, as #adr("0001") requires, and the job is reclaimed two minutes later, so the student waits about two and a half minutes. The second cause is a Docker daemon that stays down. The judge restarts every 5 s, claims a job, fails and stops again. Each claim counts, and `claim_job` fails a job after its third one, so an outage of several minutes ends by failing jobs that nothing was wrong with.

Grafana (#adr("0019")) shows a stopped judge to the operators only.

=== Options considered

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [The page says a run takes longer than usual], [No server change.], [Each browser guesses alone; nothing the staff can check.],
  [The staff publish a notice], [Simple; covers any kind of problem.], [Someone has to notice first, during an exam.],
  [Judges write a heartbeat], [Direct.], [A judge that restarts in a loop still beats. One more write per judge, and the scaler of #adr("0021") makes an absent judge normal.],
  [The API derives the outage from the queue and records it], [Measures what the student suffers, verdicts that do not come; leaves a record.], [A table and a query every few seconds.],
)

For the interface, a notification centre was weighed against one notice at a fixed place.

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Toasts], [Familiar.], [They disappear, so a student who was typing misses them and has nothing left to show.],
  [A notification centre], [Keeps a history; could carry other news.], [Unread states, a panel and preferences for one kind of message; the outage hides behind a badge.],
  [One notice in the status bar], [Always in sight; the row exists already, so nothing moves under the pointer; the maintenance notice can use it.], [One message at a time.],
)

=== Decision

==== A start that hangs is tried once more

A sandbox that is not ready within 30 s is removed and started again, once. No program has run yet, so nothing can run twice. A start that Docker refuses is not retried. When the second start hangs too, the judge gives the job back to the queue, without counting the claim, and stops.

A judge starts one empty sandbox before its first claim, and stops if that fails. A judge that cannot run anything therefore claims nothing, and an outage no longer uses up the three claims of the waiting jobs.

==== The queue tells when judging is interrupted

Judging is interrupted when a job has been without a judge for 45 s and, during those 45 s, no judge has renewed a lease or answered a job. A job is without a judge while it waits, or once its judge stops renewing its lease. An answer is a verdict, or the failure of a job that cannot be judged. A judge renews every 30 s (#adr("0001")), so a long queue behind a working judge is not an outage. A claim is no sign of life, since a judge that fails in a loop also claims.

The API evaluates this every 5 s. The `outages` table holds a start and an end. The start is the time the oldest of these jobs was enqueued, or the last sign of life if it came later, since a long queue may have formed while judging still worked. The end is the time of the first answer written afterwards. At most one outage is open, whatever the number of API processes. The table names no student.

#mermaid(
  "
  stateDiagram-v2
    direction LR
    [*] --> judging
    judging --> interrupted: 45 s without a judge or a sign of life
    interrupted --> judging: a job is answered
  ",
  document-context: true,
  width: 80%,
)

==== Everyone signed in sees one notice

The notice goes through the event stream (#adr("0008")) to every open page, whether or not its student has a run waiting. It is shown in the status bar at the bottom of the window, which stays in sight on every screen, with an icon, the warning colours and the server's times:

```text
Judging interrupted since 10:42. Your work is saved and will be judged once
service is back. During an exam, tell the invigilator.

Judging is back. It was interrupted from 10:42 to 10:45.
```

The notice cannot be hidden while the outage lasts. Once judging is back, it stays until the student closes it, and no timer removes it. A page opened later still shows an outage that ended less than three hours ago. The run that waits says "interrupted" where it said "waiting", since the student is looking there. The notice is announced politely (`role="status"`), because an assertive announcement would interrupt a student who is writing and has nothing to do about it.

A page that has lost the server for 10 s says so in the same place, with the browser's own time. That case leaves no record on the server.

The maintenance notice, once built, uses the same place and the same stream. It wins over an outage, whose cause it explains.

==== The staff can check it

The results of an activity list the outages that overlap its window, or that came later while a student with extra time was still working, with their start, end and duration, for the holders of `view_results` (#adr("0049")). A screenshot can be forged and this list cannot, so the invigilator or the teaching assistant compares the two. Whether the student gets more time is their decision. They grant it as an accommodation, and the platform adds none by itself.

=== Consequences

- A single hang costs about 30 s instead of two and a half minutes. Two in a row cost a little over one minute.
- Jobs wait through an outage, however long it lasts, instead of failing after three claims.
- An outage appears within about 50 s. Shorter interruptions are neither shown nor recorded.
- A judge killed without warning still leaves its job for two minutes (#adr("0001")).
- An outage that starts while no job waits goes unnoticed until someone submits.
- Docker can report the end of a container about 5 s late when another one runs beside it. In CI this happened once per fresh machine, at the first overlap, and a correct program with a 5 s limit was reported as timed out. A judge runs its sandboxes one at a time, but that queue belongs to its process. Two judges on one VM (#adr("0021")), or `judge prove` beside a running judge, can still overlap. This has to be solved before a VM runs more than one judge, for instance with a lock shared by the processes of the VM.
- The texts go through the interface's translations (#adr("0011")).
- A general notification centre stays out of scope until a second kind of message needs a history.

#validation(id: "V-0061")[
  With Docker stopped during a load test, every page shows the notice within 50 s, no job is failed, and every job is judged once Docker is back. The notice then gives the same start and end as the staff's list. A queue of five minutes behind one working judge raises no notice. Two API processes record one outage. A judge that restarts in a loop does not close the outage. A first start that hangs is retried and the run gets its verdict; a refused one is not retried. A student is refused the list of outages. The notice moves nothing on the page, can be closed by keyboard once judging is back, passes axe in both themes and is announced without interrupting.
]

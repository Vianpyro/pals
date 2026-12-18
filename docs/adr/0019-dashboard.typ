#import "../template.typ": adr, arch, ext, validation

== ADR-0019 — Operations and teaching dashboard <adr-0019>

*Status:* proposed. The teaching view is carried over from #ext("ctester")[CTester], where it is in production; the operations view is implemented in Ansible, pending V-0019. \
*See also:* #arch("purpose-of-the-document")[architecture], section #arch("observability")[Observability]; #adr("0001"), #adr("0012").

=== Context

During an exam, someone must be able to tell within seconds whether judges are alive, how long the queue is and whether a VM is running out of disk or memory, and an instructor wants to see how an exercise is going. CTester answers both with a small, separate, read-only dashboard, used during every TCH009 lab. It shows the live workers, the queue (waiting, running, oldest job, estimated wait), the published revision, the history of runs, per-exercise statistics and the number of open windows, refreshed every five seconds.

The two questions differ. The operations one is about machines and services, needs history ("since when?") and should warn someone, but it never needs a student's name or code. The teaching one is about an offering's runs and code, and is restricted per course (#adr("0012")).

=== Options considered

- *Pages inside the student API*. Nothing more has to be deployed, but the student-facing process gains routes that read every student's code, and those routes cannot be exposed separately.
- *One separate read-only application for both views*, as in CTester. This is a single tool, but its operations view must rebuild what a monitoring stack already does (machine metrics, history, alerting), in code the platform then maintains.
- *A generic monitoring stack* (#ext("prometheus")[Prometheus], #ext("grafana")[Grafana]) for operations, and a separate application for teaching. It adds services, which a VM of their own absorbs, and those services come packaged and only need configuring.

=== Decision

*Operations: Prometheus and Grafana on a `monitoring` VM.*

- Every VM runs the #ext("node-exporter")[node exporter], with its systemd collector restricted to the platform's units, so a stopped judge, API or database shows up within one scrape (15 s) on whichever VM it runs. Only the `monitoring` VMs may reach it.
- The queue serves as the journal. In CTester the judge appends a JSON line per run and the dashboard ingests it, because its queue is a directory. Here the queue is a table (#adr("0001")), and every run stays in it, including cache hits, reclaimed and abandoned jobs. Grafana reads it directly as the `metrics` database role, which may select the queue's states and timings and nothing else (no code, no author). No exporter or copy is needed.
- Prometheus and Grafana listen on the loopback only. Operators reach Grafana through an SSH tunnel, and that tunnel is the sign-in, so Grafana keeps no account. Its dashboards come from the repository, and a change made in the interface is not kept.
- Prometheus and the node exporter are installed from Ubuntu packages, and Grafana from its own repository, as PostgreSQL and gVisor are.

*Teaching: a separate application, `apps/admin/`,* connected to #ext("postgresql")[PostgreSQL] with a read-only role. It can be exposed on the VPN only, independently of the student site. It never writes a verdict, a grade or a student's row.

- Access is restricted by role (#adr("0012")). The runs, per-exercise statistics and submitted code of an offering are shown to its `instructor` and `coordinator` only.
- Live updates arrive through #ext("sse")[server-sent events] on a five-second tick, with one query per tick for all open tabs. The stream ends periodically so that reconnecting rechecks the session. nginx buffering is disabled for that route (`X-Accel-Buffering: no`).
- Names and code are hidden by default, for the projector and for people looking over a shoulder; student names and code are only sent when explicitly asked for. Code is inserted with `textContent` under a strict #ext("csp")[CSP], since the page holds a privileged session.
- Open windows are counted from recent session activity in PostgreSQL rather than from process memory, since the API runs several processes.

=== Consequences

- The ÉTS is asked for one more VM. For the MVP the monitoring can share a VM with the others, at the cost of going blind when that VM struggles.
- Grafana warns no one yet, because alerting needs a contact point from the ÉTS (SMTP, Teams).
- On-demand judges (#adr("0021")) will stop by design. Once the scaler exists, "stopped services" must count only the judges that should run.
- The teaching view is one more process to deploy, with its own Ansible role and its own database role.
- The dashboards answer #arch("open-questions")[open question 12] for the queue, the judges and the VMs, and logs cover the rest (#arch("observability")[Observability]).
- Runs are kept in the queue table, and their retention follows the offering (#adr("0012")).

#validation(id: "V-0019")[
  During a load test, stopping a judge shows it as stopped within one scrape, and the queue's oldest job and wait follow the load. Grafana's database user reads the queue's states but fails to read a job's code (`tests/deploy/run.sh`). An instructor of LOG121 sees no LOG200 run in the teaching view. With the database role in place, any write from the teaching view fails.
]

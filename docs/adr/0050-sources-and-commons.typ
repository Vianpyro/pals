#import "../template.typ": adr, arch, course, ext, mermaid, validation

== ADR-0050 — Content sources and the public catalog <adr-0050>

*Status:* proposed. Refines #adr("0005"), #adr("0023"), #adr("0044") and #adr("0049"). Refined by #adr("0051"). \
*See also:* #adr("0007"), #adr("0012"), #adr("0038"), #adr("0046"), #adr("0048"); #arch("content-lifecycle")[Content lifecycle].

=== Context

Each course has one content repository, configured by an `admin` with a read-only deploy key and an HMAC-signed webhook, and one `current` pointer (#adr("0005"), #adr("0023")). Communities (#adr("0049")) need two things this does not give them. One is exercises open to everyone that any space can use. The other is custom exercises from one or more repositories they plug in themselves, on #ext("github-deploy-keys")[GitHub], a GitLab or elsewhere.

The platform stays behind the ÉTS VPN (#adr("0049")), so a webhook sent by a public Git host cannot reach it.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A Git repository hosted by the platform per space], [Nothing to configure to start.], [A Git server and push credentials to expose and harden; a second ingestion path for courses.],
  [One external repository per space, as for courses], [Unchanged pipeline.], [A group cannot combine its own exercises with a partner's, and nothing is shared between spaces.],
  [Any number of sources per space, plus a platform-wide catalog], [One ingestion path for every space; shared exercises.], [Qualified identifiers; a sitting pins several releases.],
)

=== Decision

*A source is an external Git repository bound to one space.* A holder of `manage_sources` binds it, and a space may hold several, up to a platform cap for communities. The source's identifier (`[a-z0-9-]+`, unique in its space) is chosen at binding and stored by the server, never read from the content (#adr("0023")). Courses take the same path, since a course repository is the single source of an offering space, so there is one ingestion path.

*Binding proves control.* The platform generates a deploy key per source, and binding completes only after a fetch succeeds with it, public repositories included. Only an administrator of the repository can add the key, so nobody binds someone else's repository. Private keys and webhook secrets are held by the fetch service on the publisher's machine and encrypted at rest. The database stores only public keys and fingerprints, and the API never reads a secret.

Every source is polled every few minutes, outbound only, and a holder of `manage_sources` can ask for an immediate fetch, which is rate-limited. A source whose host can reach the platform (a GitLab inside ÉTS) can add a signed webhook. The webhook only shortens the wait and carries no data. Polling stays on, so a lost webhook costs latency but never a publication.

Each source has its own `current` pointer, release area and rendering cache, prefixed by space and source on the server side. A bad push to one source therefore leaves the others published.

Inside a source, an identifier names that source's item. Elsewhere it is qualified, as `<source>/<id>` for a source of the same space or `commons/<id>@<version>` for the catalog. A reference to another space's source is refused at publication.

*The commons is the public catalog.* It is the `commons` space of #adr("0049"), and its content is the approved versions of contributions (#adr("0051")), each version immutable. Any space, offerings included, may use a commons exercise in its activities, always pinned to a version. A fix by its author reaches an activity only through an edit of that activity, so a release still says what an activity holds (#adr("0005"), #adr("0044")).

*Capabilities over content are checked where the content lives.* Referencing an exercise grants running and submitting it, and nothing more. `view_private_content` in a community never reaches the hidden tests or solution of a commons exercise or of another space's source, because those are governed by the space that owns the source.

A sitting pins every release it uses. The pinned release of #adr("0044") becomes the set of `(source, release)` the activity resolves to when the sitting first opens, while commons exercises are already pinned by version.

Graded use of the commons is warned, not refused. An activity that releases grades or requires #ext("seb")[Safe Exam Browser] and references the commons gets a warning in the publication report and in `validate`, because the hidden tests of a commons exercise are known to its author, its moderators and possibly other students. The instructor decides, in their own space.

A moderator of the commons can withdraw a version (plagiarism, offensive content, a broken test). Its statement is then hidden and new runs are refused, but verdicts and grades already obtained stay. The spaces referencing it are notified, and their next publication reports it.

Fetches, publications and reference runs are charged to the space and its owner's budget (#adr("0049")). They are rate-limited per source and run in the space's priority class.

#mermaid(
  "
  flowchart TD
    subgraph SPACE[Community space]
      S1[Source group-a<br/>GitHub repository]
      S2[Source partner<br/>GitLab repository]
      ACT[Activity file]
    end
    POLL[Fetch service<br/>deploy keys, polling] --> S1
    POLL --> S2
    S1 --> PUB[Publisher, one container per source]
    S2 --> PUB
    PUB --> P1[current of group-a]
    PUB --> P2[current of partner]
    COM[(Commons<br/>immutable versions)]
    ACT -->|group-a/x| P1
    ACT -->|partner/y| P2
    ACT -->|commons/z@3| COM
  ",
  document-context: true,
  width: 100%,
)

=== Consequences

- #adr("0023")'s admin-configured deploy key and webhook become a source binding that an instructor or a community does alone.
- Under polling, the publication log no longer has a push identity from the Git host. It records the commit fetched and the account that bound the source, who answers for it. Open question 23 narrows to which hosts the VM may reach outbound.
- An activity resolves exercises across several releases, and the identifier rule of #adr("0044") (activities and exercises disjoint) applies inside each source.
- The commons makes a catalog that #ext("codingame")[CodinGame] users expect without copying content between spaces.

#validation(id: "V-0050")[
  Binding a public repository without adding its deploy key fails. A broken push to one source leaves the other sources of the space published. An activity naming another space's source is refused. A community member holding `view_private_content` cannot read a commons exercise's hidden tests. A new version of a commons exercise changes no activity until it is edited. A sitting opened before a publication keeps its releases. A graded activity referencing the commons publishes with a warning. A withdrawn version refuses new runs and keeps past verdicts. A source with no webhook publishes a push within the polling interval. No API process can read a deploy key.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Sources], [Several external repositories per space, bound by the space itself; no hosted Git], [Communities bring their own repositories; no Git server to expose], [Interview], [2026-12-06],
  [D2], [Commons], [A platform-wide catalog any space may use], [Exercises open to everyone, as on CodinGame], [Interview], [2026-12-06],
  [D3], [One path], [Courses bind their repository as a source too], [One ingestion path to harden], [Interview], [2026-12-06],
  [D4], [Pointer], [One `current` per source], [A bad push in one repository must not block another (CTester's lesson)], [Interview], [2026-12-06],
  [D5], [Identifiers], [`<source>/<id>` and `commons/<id>@<version>`], [Two sources may hold the same identifier], [Interview], [2026-12-06],
  [D6], [Pinning], [Commons references pinned by version; a sitting pins every source release], [A release must say what an activity holds (#adr("0044"))], [Interview], [2026-12-06],
  [D7], [Control], [Binding requires the generated deploy key, public repositories included], [Nobody binds a repository they do not administer], [Red Team], [2026-12-06],
  [D8], [Secrets], [Keys and webhook secrets only in the fetch service, encrypted at rest], [The API holds no secret that opens a repository], [Red Team], [2026-12-06],
  [D9], [Triggers], [Polling always, signed webhook optional where reachable], [Public hosts cannot reach a host behind the VPN], [Red Team], [2026-12-06],
  [D10], [Capabilities], [Checked in the space that owns the content; a reference grants run and submit only], [Otherwise any new community could read the commons' hidden tests], [Red Team], [2026-12-06],
  [D11], [Exams], [Graded use of the commons warned, not refused], [The instructor's decision, inside their space (#adr("0023"))], [Red Team], [2026-12-06],
  [D12], [Withdrawal], [Statement hidden, new runs refused, past results kept, referencing spaces notified], [A takedown must act without rewriting grades], [Red Team], [2026-12-06],
)

=== Dependency Graph & Implementation Order

#mermaid(
  "
  flowchart LR
    B[1 Source binding and fetch service] --> P[2 Pointer, release and cache per source]
    P --> Q[3 Qualified identifiers]
    Q --> PIN[4 Sitting pins a set of releases]
    Q --> C[5 Commons space and pinned references]
    C --> W[6 Warning and withdrawal]
  ",
  document-context: true,
  width: 100%,
)

+ Source binding with a generated deploy key, the fetch service and polling. The course repository becomes a source.
+ Pointer, release area and cache per source.
+ Qualified identifiers in the reader and the publisher.
+ A sitting pins the releases of every source it uses.
+ The commons space and version-pinned references.
+ The publication warning and withdrawal.

Steps 1 and 2 replace #adr("0023")'s configured repository, and they can follow #adr("0049")'s step 2 directly.

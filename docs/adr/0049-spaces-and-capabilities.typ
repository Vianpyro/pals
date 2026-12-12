#import "../template.typ": adr, course, ext, mermaid, validation

== ADR-0049 — Spaces, capabilities and membership <adr-0049>

*Status:* proposed. Refines #adr("0012") and #adr("0017"). Refined by #adr("0050"), #adr("0051"), #adr("0052") and #adr("0057"). \
*See also:* #adr("0014"), #adr("0020"), #adr("0021"), #adr("0022"), #adr("0023"), #adr("0038"), #adr("0044").

=== Context

Student groups want to use the platform outside courses. Their needs are those of #ext("codingame")[CodinGame] or #ext("hackerrank")[HackerRank] inside a #ext("discord")[Discord] server: anyone creates a group as easily as a group chat, the group is open or closed, its managers have fine-grained control, its members propose exercises and compete on leaderboards.

The model of #adr("0012") cannot hold it. The offering is the tenant of everything (access gate, queue quota, retention, the blast radius of a content author under #adr("0023")), but only an `admin` creates one, and it is tied to a course and a term. Roles are a closed enumeration of four (`student`, `ta`, `instructor`, `coordinator`), one per person and offering, so neither a group nor an instructor can shape them. An account is an #ext("ldap")[LDAP] identifier (#adr("0017")), so no second identity provider can ever join without migrating every row that names an account.

No #course("LOG200") data exists yet: changing the model now costs one migration, later it costs a data migration.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A group is a course with a perpetual offering, created by an `admin`], [No new code.], [No self-service, no control for the group; the four roles stay fixed.],
  [A community concept beside the offering], [Courses untouched.], [A second access gate, quota, retention and content boundary to keep identical to the first.],
  [The offering generalized into a space of typed kinds], [One gate, one quota, one boundary; courses gain configurable roles too.], [Every table keyed by offering is renamed; a capability model to test against escalation.],
)

=== Decision

*A space generalizes the offering.* Everything an offering owned (activities, schedules, runs, results, sources, quota, retention) belongs to a space, and the blast radius of #adr("0023") is the space. A space has one kind, a sum type in Rust and a check in SQL, so that no invalid combination exists:

- `offering { course, term }`: created by an `admin` or by binding an #ext("lti")[LTI] context (#adr("0012")); membership comes from enrollment sources; purged with its term.
- `community { admission }`: created by any account; permanent; membership by admission.
- `commons`: the single platform-wide catalog of #adr("0050").

*An account is not an identity.* `accounts` hold a stable identifier, a unique `handle` and a display name; `identities (provider, subject)` point to an account. Providers are declared by each host (#adr("0057")); another one is a new provider row, never a migration. An account is created the first time the platform meets an identity, at sign-in or at enrollment, and an LDAP directory, which ignores case, gives its subjects in lowercase. Communities and the commons show handles; real names are shown only inside offering spaces.

*Capabilities are a closed set; roles are sets of capabilities.* The catalog is an enumeration in Rust and SQL, extended only by a reviewed change to the platform: `run`, `view_results`, `view_private_content`, `manage_sources`, `manage_schedules`, `manage_members`, `manage_invitations`, `manage_roles`, `rejudge`, `view_accommodations`, `manage_accommodations`, `all_groups`, `moderate`. Without `all_groups`, the other capabilities reach only the groups of their holder (#adr("0020")). A role is a named set of capabilities with a rank inside its space; a member holds one or more roles and their capabilities add up. Every access check reads "this capability in this space".

*No escalation, by rule.* A member edits, grants or revokes only roles ranked strictly below their highest role, and adds to a role only capabilities they hold themselves. A space has exactly one owner, a column and not a role: the owner holds every capability, cannot be removed, transfers ownership explicitly and cannot leave before doing so.

*Presets and frozen copies.* The platform ships presets: for offerings, `student`, `ta`, `instructor` and `coordinator` with today's meaning (#adr("0012")); for communities, `member`, `author` and `moderator`. Creating a space, or later on request, copies the roles of a preset or of a space where the actor holds `manage_roles`. The copy keeps no link: editing the source changes no other space, which would cross the boundary of #adr("0023").

*Enrollment sources map to roles.* An offering space maps each LTI role (`Learner`, `TeachingAssistant`, `Instructor`, ...) to one of its roles; a CSV import names roles of the space and grants only roles ranked below the importer's (#adr("0023")). `view_accommodations` and `manage_accommodations` exist only in offering spaces and can never be held by a role mapped from `Learner`. `admin` stays global and never comes from an enrollment source.

*Admission is one typed setting; invitations are grants.* A community's `admission` is `open` (a click), `on_request` (a holder of `manage_members` accepts) or `invite_only`. In any mode, a holder of `manage_invitations` creates invitation links (stored hashed, with an expiry, a maximum number of uses and the role granted, which ranks at most the creator's; revocable) and nominative invitations by handle or ÉTS identifier. The join page lists which roles can see a member's results before they join.

*Creation is free and bounded.* Any account owns at most a platform-set number of communities. Everything a community starts (runs, publications, reference runs) is charged to its quota and to a budget aggregated over its owner's spaces, runs in the lowest priority class (#adr("0022")) and never uses judges reserved for an exam (#adr("0021")). Any member can report a space; an `admin` can freeze a space (publications, runs and joins) and suspend its quota without gaining any access to its results.

*Retention.* An offering space is purged with its term (#adr("0012")). Leaving a community deletes the member's drafts, runs and results there; their leaderboard rows become anonymous (#adr("0052")); approvals and ratings they gave stay as anonymous events (#adr("0051")). Membership of an offering comes from enrollment, so it cannot be left. A community with no run, publication or join for 12 months is archived, its owner notified, and purged 90 days later unless reactivated. Deleting one's account removes identities, sessions and community data; offering data follows its term.

*Hosting.* Communities live on the ÉTS instance, behind the VPN, beside the courses.

#mermaid(
  "
  erDiagram
    ACCOUNT ||--o{ IDENTITY : \"signs in through\"
    ACCOUNT ||--o{ SPACE : \"owns\"
    SPACE ||--o{ ROLE : \"defines\"
    ROLE ||--o{ ROLE_CAPABILITY : \"grants\"
    SPACE ||--o{ MEMBERSHIP : \"admits\"
    ACCOUNT ||--o{ MEMBERSHIP : \"holds\"
    MEMBERSHIP }o--o{ ROLE : \"carries\"
    SPACE ||--o{ INVITATION : \"issues\"
    SPACE ||--o{ SOURCE : \"binds (ADR-0050)\"
    SPACE ||--o{ ACTIVITY : \"schedules\"
    SPACE {
      string kind \"offering, community or commons\"
      string owner
    }
    IDENTITY {
      string provider \"a name pinned by the host (ADR-0057)\"
      string subject
    }
    ROLE {
      int rank
    }
  ",
  document-context: true,
  width: 100%,
)

=== Consequences

- `offerings` becomes `spaces`, `offering_role` and `offering_roles` disappear, and sessions name an account, not a directory identifier. Done before #course("LOG200") holds data.
- #adr("0012")'s guarantee that a TA cannot read private tests becomes a property of the `ta` preset: an instructor can change it in their own space, which is governance under #adr("0023"), not a breach.
- A group starts in minutes without an `admin`: a community needs nothing more than this ADR and #adr("0050").
- Free creation is bounded by caps and budgets, not by review: abuse costs its owner's budget and can be frozen.
- The catalog of capabilities is a platform decision: a need it cannot express is a change to this repository (#adr("0014")).

#validation(id: "V-0049")[
  A member holding `manage_roles` cannot add a capability they lack, edit a role at or above their rank, or remove the owner. An invitation link granting a role above its creator's is refused. Mapping `Learner` to a role holding `view_accommodations` is refused. A copied role set is unchanged after its source space edits its roles. An account at the community cap cannot create another. A frozen space refuses runs, publications and joins, and its `admin` still reads no result. A member leaving a community loses their drafts and runs there, and their leaderboard row turns anonymous. A community idle for 12 months is archived. The `ta` preset reproduces V-0012. A test provider linked to an existing account signs in to it with no migration.
]

=== Decisions Log

#table(
  columns: (0.8cm, 2.2cm, 1fr, 1fr, 1.6cm, 1.9cm),
  stroke: 0.5pt,
  [*ID*], [*Topic*], [*Decision*], [*Rationale*], [*Source*], [*Date*],
  [D1], [Model], [The offering generalizes into a space of kinds `offering`, `community`, `commons`], [One gate, quota and content boundary instead of two], [Interview], [2026-12-06],
  [D2], [Identity], [Accounts linked to identities `(provider, subject)`; only the ÉTS directory implemented], [Members are ÉTS students; another provider must not need a migration], [Interview], [2026-12-06],
  [D3], [Permissions], [Closed catalog of capabilities; roles are named, ranked sets of them, in every kind of space], [Discord-like control without per-resource overrides], [Interview], [2026-12-06],
  [D4], [Courses], [Offerings use free roles too, started from presets or copied from another space], [Instructors shape their own staff roles], [Interview], [2026-12-06],
  [D5], [Copies], [A role copy is frozen; no link to its source], [A link would let one space change another's permissions (#adr("0023"))], [Interview], [2026-12-06],
  [D6], [Admission], [`open`, `on_request` or `invite_only`, plus invitation links and nominative invitations in any mode], [One typed setting; invitations are grants, not modes], [Interview], [2026-12-06],
  [D7], [Hosting], [Communities on the ÉTS instance, behind the VPN], [One platform to operate], [Interview], [2026-12-06],
  [D8], [Creation], [Free for any account, capped per account, low initial quota, reports, `admin` freeze], [Ease of a group chat, bounded abuse], [Interview], [2026-12-06],
  [D9], [Retention], [Leaving deletes; 12 idle months archive; purge 90 days later; account deletion], [A community has no term to purge it (#ext("law25")[Law 25])], [Interview], [2026-12-06],
  [D10], [Delivery], [This ADR's model before #course("LOG200") holds data; self-service after the MVP], [A model change now is a migration, later a data migration], [Interview], [2026-12-06],
  [D11], [Escalation], [Edit and grant only below one's rank, only capabilities one holds; a single owner column], [Discord's rules close the known escalations], [Red Team], [2026-12-06],
  [D12], [Guarded], [Accommodation capabilities only in offerings, never on a role mapped from `Learner`], [Health-adjacent data stays on a need-to-know basis], [Interview], [2026-12-06],
  [D13], [Budget], [Quota per space plus a budget aggregated per owner; lowest priority; no reserved judge], [A cap times a quota would otherwise multiply; exams come first], [Red Team], [2026-12-06],
  [D14], [Invitations], [Links stored hashed, expiring, rate-limited, granting at most the creator's rank], [A link is a bearer secret], [Red Team], [2026-12-06],
  [D15], [Names], [Handles in communities and the commons; real names only in offering spaces], [Minimal disclosure across a platform-wide catalog], [Red Team], [2026-12-06],
  [D16], [Leaving], [Only communities can be left; offering membership follows enrollment], [An academic record is not a community membership], [Red Team], [2026-12-06],
  [D17], [Subjects], [A directory subject is visible ASCII in lowercase, checked in Rust and in SQL], [A roster typed in capitals must not create a second account], [Interview], [2026-12-06],
  [D18], [Names], [`handle` and the display name are added with the first page that shows them], [No row that names an account changes; no personal data is kept before it is used (#ext("law25")[Law 25])], [Interview], [2026-12-06],
  [D19], [Kinds], [The table of spaces gets its `kind`, its check and the fields of a kind with the first space that is not an offering], [Renaming keys once data exists is costly, adding a kind is not; until then no row or branch exists for a space the platform cannot serve], [Interview], [2026-12-07],
  [D20], [Groups], [`all_groups`, held by the `coordinator` preset and not by `instructor`], [#adr("0020") lets an instructor change the dates of their groups only, which no capability expressed], [Drift Accepted], [2026-12-07],
  [D21], [Presets], [Each preset role adds capabilities to the one ranked below; `ta` does not see accommodations], [A higher role cannot lack what a lower one holds; an instructor can grant them in their own space (#adr("0012"))], [Interview], [2026-12-07],
  [D22], [Catalog], [`manage_invitations` and `moderate` enter the catalog with communities], [No offering role holds them (D19)], [Drift Accepted], [2026-12-07],
)

=== Dependency Graph & Implementation Order

Across #adr("0049") to #adr("0052"):

#mermaid(
  "
  flowchart LR
    A[1 Accounts and identities] --> S[2 Spaces replace offerings]
    S --> C[3 Capabilities, roles, presets]
    C --> E[4 Enrollment mapping]
    C --> M[5 Communities: creation, admission, invitations]
    M --> B[6 Budgets, freeze, reports]
    M --> R[7 Retention jobs]
    S --> SRC[ADR-0050 Sources]
    SRC --> CAT[ADR-0050 Commons]
    CAT --> CON[ADR-0051 Contributions and ratings]
    SRC --> LB[ADR-0052 Leaderboards]
  ",
  document-context: true,
  width: 100%,
)

+ Accounts and identities; sessions name an account.
+ Spaces replace offerings; every key renamed.
+ Capabilities, roles and presets; the gate checks a capability in a space; the offering presets reproduce #adr("0012").
+ LTI and CSV mapping to the space's roles, with the guarded capabilities.
+ Communities: creation and its cap, admission, invitations, requests.
+ Budget per owner, priority class, freeze and reports.
+ Retention: leaving, idle archive, account deletion.

Steps 1 to 3 come before #course("LOG200") holds data (D10); the rest follows the MVP without changing the model.

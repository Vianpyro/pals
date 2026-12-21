#import "../template.typ": adr, course, ext, mermaid, validation

== ADR-0049 — Spaces, capabilities and membership <adr-0049>

*Status:* proposed. Refines #adr("0012") and #adr("0017"). Refined by #adr("0050"), #adr("0051"), #adr("0052") and #adr("0057"). \
*See also:* #adr("0014"), #adr("0020"), #adr("0021"), #adr("0022"), #adr("0023"), #adr("0038"), #adr("0044").

=== Context

Student groups want to use the platform outside courses. What they need looks like #ext("codingame")[CodinGame] or #ext("hackerrank")[HackerRank] inside a #ext("discord")[Discord] server. Anyone creates a group as easily as a group chat, and the group is open or closed. Its managers have fine-grained control, and its members propose exercises and compete on leaderboards.

The model of #adr("0012") cannot hold this. The offering is the tenant of everything (access gate, queue quota, retention, the blast radius of a content author under #adr("0023")), but only an `admin` creates one, and it is tied to a course and a term. Roles are a closed enumeration of four (`student`, `ta`, `instructor`, `coordinator`), one per person and offering, so neither a group nor an instructor can shape them. An account is an #ext("ldap")[LDAP] identifier (#adr("0017")), so no second identity provider can ever join without migrating every row that names an account.

No #course("LOG200") data exists yet. Changing the model now costs one migration, whereas later it would cost a data migration.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [A group is a course with a perpetual offering, created by an `admin`], [No new code.], [No self-service, no control for the group; the four roles stay fixed.],
  [A community concept beside the offering], [Courses untouched.], [A second access gate, quota, retention and content boundary to keep identical to the first.],
  [The offering generalized into a space of typed kinds], [A single gate, quota and content boundary; courses gain configurable roles too.], [Every table keyed by offering is renamed; a capability model to test against escalation.],
)

=== Decision

*A space generalizes the offering.* Everything an offering owned (activities, schedules, runs, results, sources, quota, retention) now belongs to a space, and the blast radius of #adr("0023") becomes the space. Each space has exactly one kind, written as a sum type in Rust and checked in SQL so that no invalid combination can be stored:

- `offering { course, term, admission }` is created by an `admin` or by binding an #ext("lti")[LTI] context (#adr("0012")). Its membership comes from enrollment sources, and also from admission once it is opened. It is purged with its term.
- `community { admission }` is created by any account and is permanent. Membership comes by admission and invitations.
- `commons` is the single platform-wide catalog of #adr("0050").

*An account is not an identity.* `accounts` hold a stable identifier, a unique `handle` and a display name, and `identities (provider, subject)` point to an account. Providers are declared by each host (#adr("0057")), so adding one is a new provider row and never a migration. An account is created the first time the platform meets an identity, at sign-in or at enrollment. An LDAP directory ignores case, so it gives its subjects in lowercase. Communities and the commons show handles, and real names are shown only inside offering spaces.

*Capabilities are a closed set; roles are sets of capabilities.* The catalog is an enumeration in Rust and SQL, and only a reviewed change to the platform extends it. It holds `run`, `view_results`, `view_private_content`, `manage_sources`, `manage_schedules`, `manage_members`, `manage_invitations`, `manage_roles`, `rejudge`, `view_accommodations`, `manage_accommodations`, `all_groups`, `moderate`. Without `all_groups`, the other capabilities reach only the groups of their holder (#adr("0020")). A role is a named set of capabilities with a rank inside its space. A member holds one or more roles, and their capabilities add up. Every access check asks for "this capability in this space".

*No escalation, by rule.* A member edits, grants or revokes only roles ranked strictly below their highest role, and adds to a role only capabilities they hold themselves. A space has exactly one owner, stored as a column and not as a role. The owner holds every capability and cannot be removed; ownership is transferred explicitly, and the owner cannot leave before doing so.

The platform ships presets. For offerings these are `student`, `ta`, `instructor` and `coordinator`, with today's meaning (#adr("0012")), and for communities `member`, `author` and `moderator`. Creating a space, or a later request, copies the roles of a preset or of a space where the actor holds `manage_roles`. The copy keeps no link to its source, so editing the source changes no other space (a link would cross the boundary of #adr("0023")).

Enrollment sources map to roles. An offering space maps each LTI role (`Learner`, `TeachingAssistant`, `Instructor`, ...) to one of its own roles, and a CSV import names roles of the space and grants only roles ranked below the importer's (#adr("0023")). `view_accommodations` and `manage_accommodations` exist only in offering spaces and can never be held by a role mapped from `Learner`. `admin` stays global and never comes from an enrollment source.

Admission is one typed setting of offerings and communities, and invitations are grants. A space's `admission` is `open` (a click), `on_request` (a holder of `manage_members` accepts) or `closed`. A closed space admits only through its grants, which are the enrollment sources in an offering and invitations in a community. Grants work in every mode. An offering is created `closed`, so only its roster admits, as before. A holder of `manage_members` opens it when the course is meant for anyone who can sign in, such as former students that no roster names. In any mode, a holder of `manage_invitations` creates invitation links and nominative invitations by handle or ÉTS identifier in a community. A link is stored hashed and is revocable; it has an expiry, a maximum number of uses and the role it grants, which ranks at most the creator's. Before someone joins, the join page lists which roles can see a member's results.

Admission grants the role ranked lowest in the space, the same for everyone it admits. That role falls under the guard of a role mapped from `Learner`, so opening a space refuses while its lowest role holds an accommodation capability. A signed-in account sees the spaces it may join, those whose admission is `open` or `on_request`, with their title and kind, next to its own spaces. Closing a space again stops new joins, and the members it admitted keep their role.

Each role a member holds records the grant it came from, which is an enrollment source, an invitation or the admission. A source replaces only the roles it granted, so a new roster removes the people it no longer lists and leaves those the admission let in.

*Creation is free and bounded.* Any account owns at most a platform-set number of communities. Everything a community starts (runs, publications, reference runs) is charged to its quota and to a budget aggregated over its owner's spaces. It runs in the lowest priority class (#adr("0022")) and never uses judges reserved for an exam (#adr("0021")). Any member can report a space. An `admin` can freeze a space (publications, runs and joins) and suspend its quota without gaining any access to its results.

An offering space is purged with its term (#adr("0012")). Leaving a community deletes the member's drafts, runs and results there. Their leaderboard rows become anonymous (#adr("0052")), and the approvals and ratings they gave stay as anonymous events (#adr("0051")). A role that enrollment granted in an offering cannot be left, since it is an academic record. A role that came from the admission can be left in any space, which deletes the member's drafts, runs and results there as in a community. A community with no run, publication or join for 12 months is archived and its owner notified, and it is purged 90 days later unless reactivated. Deleting one's account removes identities, sessions and community data, while offering data follows its term.

Communities are hosted on the ÉTS instance, behind the VPN, beside the courses.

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
      string admission \"open, on_request or closed\"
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

- `offerings` becomes `spaces`, `offering_role` and `offering_roles` disappear, and sessions name an account instead of a directory identifier. This is done before #course("LOG200") holds data.
- #adr("0012")'s guarantee that a TA cannot read private tests becomes a property of the `ta` preset. An instructor can change it in their own space, which is governance under #adr("0023") and not a breach.
- A group starts in minutes without an `admin`, since a community needs nothing more than this ADR and #adr("0050").
- Free creation is bounded by caps and budgets instead of review. Abuse costs its owner's budget, and the space can be frozen.
- The catalog of capabilities is a platform decision, so a need it cannot express is a change to this repository (#adr("0014")).
- `member_roles` gains the grant of each role, and the roster import replaces only its own. `create-offering` takes the admission, `closed` by default.
- An open offering lets anyone who can sign in run code there, which its quota bounds as for any space (D13). On a host whose provider has `accounts = open` (#adr("0057")), that is anyone who registers.

#validation(id: "V-0049")[
  A member holding `manage_roles` cannot add a capability they lack, edit a role at or above their rank, or remove the owner. An invitation link granting a role above its creator's is refused. Mapping `Learner` to a role holding `view_accommodations` is refused. A copied role set is unchanged after its source space edits its roles. An account at the community cap cannot create another. A frozen space refuses runs, publications and joins, and its `admin` still reads no result. A member leaving a community loses their drafts and runs there, and their leaderboard row turns anonymous. A community idle for 12 months is archived. The `ta` preset reproduces V-0012. A test provider linked to an existing account signs in to it with no migration. A closed offering refuses a join. Joining an open space grants its lowest role and nothing more, and a new roster keeps that role. Opening a space whose lowest role holds `view_accommodations` is refused. A member admitted to an offering can leave it, and an enrolled one cannot. A signed-in account lists an open space it does not belong to, and no closed one.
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
  [D23], [Admission], [Offerings get an `admission` too, `closed` when created], [A course can be meant for anyone who signs in, like TCH009 for former students that no roster names], [Interview], [2026-12-21],
  [D24], [Modes], [`invite_only` becomes `closed`, amending D6; a closed space admits only through its grants], [An offering has no invitations, so `invite_only` would name a grant it lacks], [Interview], [2026-12-21],
  [D25], [Admitted role], [Admission grants the lowest-ranked role, under the guard of D12], [Nobody picks their own role, and opening a space hands out no accommodation capability], [Interview], [2026-12-21],
  [D26], [Grants], [Each held role records its grant; a source replaces only the roles it granted], [Otherwise a new roster would remove everyone the admission let in], [Interview], [2026-12-21],
  [D27], [Leaving], [A role from the admission can be left in any space; one from enrollment cannot (D16)], [Only enrollment makes an academic record], [Interview], [2026-12-21],
  [D28], [Discovery], [A signed-in account lists the `open` and `on_request` spaces, with title and kind], [An open space that nobody can find is closed in practice], [Interview], [2026-12-21],
)

=== Dependency Graph & Implementation Order

The order below spans #adr("0049") to #adr("0052"):

#mermaid(
  "
  flowchart LR
    A[1 Accounts and identities] --> S[2 Spaces replace offerings]
    S --> C[3 Capabilities, roles, presets]
    C --> AD[4 Admission and grants]
    AD --> E[5 Enrollment mapping]
    AD --> M[6 Communities: creation, invitations]
    M --> B[7 Budgets, freeze, reports]
    M --> R[8 Retention jobs]
    S --> SRC[ADR-0050 Sources]
    SRC --> CAT[ADR-0050 Commons]
    CAT --> CON[ADR-0051 Contributions and ratings]
    SRC --> LB[ADR-0052 Leaderboards]
  ",
  document-context: true,
  width: 100%,
)

+ Accounts and identities, with sessions that name an account.
+ Spaces replace offerings, and every key is renamed.
+ Capabilities, roles and presets. The gate checks a capability in a space, and the offering presets reproduce #adr("0012").
+ Admission of offerings, with the grant of each role, leaving what the admission granted, and the list of spaces one may join.
+ LTI and CSV mapping to the space's roles, with the guarded capabilities.
+ Communities, with creation and its cap, invitations and requests.
+ Budget per owner, priority class, freeze and reports.
+ Retention, covering leaving, the idle archive and account deletion.

Steps 1 to 3 come before #course("LOG200") holds data (D10). Step 4 adds the grant of each role before any space is opened, and the rest follows the MVP without changing the model.

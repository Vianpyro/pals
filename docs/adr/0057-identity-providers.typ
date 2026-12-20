#import "../template.typ": adr, course, ext, mermaid, validation

== ADR-0057 — Identity providers <adr-0057>

*Status:* proposed. Refines #adr("0017"), #adr("0049") and #adr("0012"). \
*See also:* #adr("0010"), #adr("0014"), #adr("0023").

=== Context

#adr("0017") signs people in through one directory, the ÉTS Active Directory over #ext("ldap")[LDAP], and the name `ets-ldap` is written into the schema, the account code, the roster, the grade export and the owner of a space. The ÉTS deployment stays so. But the platform is meant to be hosted elsewhere too, starting with its author's own server, whose people already sign in through an #ext("oidc")[OpenID Connect] provider (#ext("rauthy")[Rauthy]). Such a host must be able to declare an LDAP directory, OIDC providers, or both.

#adr("0049") already separates an account from its identities `(provider, subject)`, so that another provider needs no data migration. What it does not settle is everything a second provider breaks. An OIDC `sub` is opaque and case-sensitive, it is unknown before the person's first sign-in, and a provider open to the public would give anyone an account.

The two protocols do not have the same shape. LDAP receives a password through the platform's own form, whereas OIDC redirects the browser to the provider and comes back with a code. The design follows the #course("LOG210") principles (GRASP), so the variation is protected where both protocols meet instead of being forced into one interface where they differ.

=== Options considered

#table(
  columns: (3.2cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [One trait `IdentityProvider { start; finish }`],
  [A single polymorphic entry point.],
  [LDAP has no redirect, so one of the methods would be empty or false for it.],

  [A plug-in registry under #adr("0014")],
  [Open to any protocol.],
  [#adr("0014") wants declarative data, a contract and a conformance suite discovered from a directory, which does not fit compiled protocol code, and there are only two protocols.],

  [One adapter per protocol, converging on a verified identity],
  [Each protocol keeps its own entry; everything after the identity is written once.],
  [Two entry routes, and the sign-in page must list the providers.],
)

=== Decision

*Two adapters, one convergence point.* The LDAP adapter (`POST /sessions`, unchanged on the wire) and the OIDC adapter (`GET /sessions/oidc/{provider}` then its callback) each produce a `VerifiedIdentity`, made of a key `(provider, subject)` and a profile (name, e-mail). A single function then turns that identity into an account and a session in one transaction. It holds the creation policy, the profile refresh and the pending enrollments. In GRASP terms, each adapter is an Indirection to its protocol, the convergence function is a Pure Fabrication, and the subject is a Protected Variation. The protocols form a closed enumeration in the core, configured by data, and are not an extension point of #adr("0014").

#mermaid(
  "
  flowchart LR
    F[sign-in form] -->|POST /sessions| L[LDAP adapter]
    B[provider button] -->|redirect, callback| O[OIDC adapter]
    L --> V[VerifiedIdentity]
    O --> V
    V --> S[accounts: policy, profile, enrollment]
    S --> C[session cookie]
  ",
  document-context: true,
  width: 100%,
)

*The subject belongs to its protocol.* A directory ignores case, so the LDAP adapter lowercases its subjects, and SQL checks this for LDAP rows only. An OIDC `sub` is kept byte for byte, because folding its case could merge two people.

Providers are declared by the host, in its Ansible inventory. A host declares at most one LDAP directory and any number of OIDC providers, with at least one provider in all. Ansible renders a typed file, and the API refuses to start without it. Secrets are files readable by the API alone, never environment variables. Each provider has a short name chosen by the host (`ets`, `vhome`), and that name is what rosters and exports show.

*A provider's name is pinned to what it names.* The database records, for each name, the OIDC issuer or the LDAP directory it stands for. The API refuses to start if the configuration points a known name elsewhere, since the subjects of another provider would otherwise land on existing accounts. A legitimate move goes through an explicit operator command, which is logged. A name removed from the configuration keeps its identities and is retired, which ends its sessions. The retirement is stored in the database, so every instance refuses that provider at once, even one still running the old configuration. Declaring the name again takes an operator command that reinstates it, and its former sessions stay ended.

OIDC uses the authorization code flow and keeps nothing. It relies on #ext("oidc-discovery")[Discovery], #ext("pkce")[PKCE] S256, a nonce and a single-use state, bound to the browser by a short-lived cookie and checked in the database before any network call. The ID token is verified (signature, issuer, audience, expiry, nonce) by the #ext("openidconnect")[`openidconnect`] crate, never by hand. The response comes back in the query string, so the binding cookie stays `SameSite=Lax`. Access, refresh and ID tokens are dropped once the identity is known. A provider's keys are refetched at most once a minute, so forged callbacks cannot drive outbound requests.

Outside the platform, people are designated by `(provider, subject)`, and they are shown by name. Rosters, the grade export and the owner of a new space name the provider and the subject. The name and e-mail come from the provider at every sign-in, and an OIDC e-mail is kept only if the provider says it is verified. Both are read only through the capabilities of #adr("0049") and deleted with the account.

Account creation is a setting of each provider. With `open`, an account is created at the first sign-in (the ÉTS, an open platform). With `enrolled`, anyone whom no enrollment awaits is refused.

*Enrollment by e-mail, on trusted providers only.* An OIDC person cannot be named by subject before they sign in, and invitation links (#adr("0049")) do not reach courses. A roster line therefore names a provider and either a subject or an e-mail. An e-mail line is accepted only for an OIDC provider that the host declares authoritative on e-mails, so the rigor is required of the host, not of the students. The pending enrollment is resolved once, by that provider, with a verified e-mail. It is then bound to the subject for as long as the roster lists the line, so a later change of e-mail at the provider keeps the role. If two identities of the provider hold the e-mail, nothing is resolved and the conflict is reported. Pending enrollments are deleted on resolution, with their space, or when a new roster no longer lists them.

Sign-in is rate-limited at two levels. nginx applies a broad limit to each address, sized for a lab behind one NAT. The API counts LDAP failures per identifier and address, which stops an attacker without blocking their victim elsewhere. It also counts them per identifier, just under the directory's lockout threshold, so that the platform cannot be used to lock an Active Directory account. OIDC sign-ins are never blocked by these counts.

Sessions keep their 12 hours and become revocable. A six-hour exam with extra time reaches eight hours, and people sign in before it starts. Each session names the identity that opened it. An operator command revokes the sessions of an account, whichever of its identities opened them, or those of a provider. An open event stream checks its session before each update and ends once that session is revoked.

Sign-out is local. The provider's single sign-on is kept, and a shared computer is protected by its own per-person session, as the ÉTS requires.

=== Consequences

- The ÉTS configuration declares one directory, `open`, and nothing changes for its students.
- `DirectoryId` gives way to a subject per protocol. The roster becomes `provider,subject,email,role` and the export `provider,subject,name,email,grade,status`.
- The rate limiting #adr("0017") promised, absent until now, ships with this decision.
- A host must register `https://<server>/api/sessions/oidc/<provider>/callback` with its provider.
- Under #ext("seb")[Safe Exam Browser], an OIDC provider's domain must be allowed. The ÉTS uses LDAP only and is unaffected.
- #ext("dex")[Dex] joins the development container as the OIDC provider of the tests.
- Linking two identities to one account stays possible later without a migration, but is not built.

#validation(id: "V-0057")[
  A configuration with no provider, two directories, a duplicated name or an `ldap://` URL is refused at start, as is a known name pointed at another issuer. Two OIDC subjects differing only by case give two accounts. A replayed state, a wrong nonce, a foreign issuer and a `return_to` of `//evil.example` are refused. An `enrolled` provider refuses an unknown person and admits one whose verified e-mail a roster awaits; an unverified e-mail, or one held by two identities, resolves nothing. An e-mail line for an LDAP or non-authoritative provider is refused at import. Failures from one address stop that address only, and the per-identifier count stays below the directory's threshold (to confirm with the ÉTS IT service). A revoked provider's sessions are refused at once. No password, code, token or claim appears in the logs.
]

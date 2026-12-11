# P.A.L.S. — Programming Assessment and Learning System

[![CI](https://github.com/Vianpyro/pals/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Vianpyro/pals/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/Vianpyro/pals/badge)](https://scorecard.dev/viewer/?uri=github.com/Vianpyro/pals)

**A modular, self-hostable platform for programming education and automated code assessment.**

PALS provides an environment where students can write, execute and submit programming exercises, with submissions evaluated in isolated sandboxes. Built in Rust, it separates the web platform, assessment infrastructure and course-specific content into independent components.

Originally developed for [LOG200 at ÉTS](https://www.etsmtl.ca/), PALS aims to provide a reusable foundation for programming courses, supporting multiple programming languages, customizable exercises and automated evaluation workflows.

The architecture, Architecture Decision Records (ADRs) and project roadmap are publicly documented at <https://vianpyro.github.io/pals/>.

A [live demo](https://vianpyro.github.io/pals/demo/) of the page, as a student, a teaching assistant, an instructor or a coordinator sees it, is rebuilt on every push to `main`. It has no server: Python runs in your browser, not on the judge, and the class is made up.

## Getting started

The server code is a Cargo workspace in Rust (ADR-0025), its version pinned by [`rust-toolchain.toml`](rust-toolchain.toml). Everything runs in the dev container: Rust, PostgreSQL, a local LDAP directory, Docker with gVisor, Typst and Ansible.

1. Open the repository in VS Code and choose **Reopen in Container**, or in Zed and choose **Open in Container** (Docker required).
2. Wait for the first build. It installs the web dependencies (`npm ci`), then `check.sh` prints one line per service; every line should read `ok`.
3. Run the checks CI runs: `cargo clippy --all-targets`, `cargo test` and `bash tests/architecture/boundaries.sh`.

Common commands are VS Code tasks (**Tasks: Run Task**):

| Task | What it does |
|------|--------------|
| `demo: start` | Runs on folder open: the example course behind the page (**Ports** → `80`) |
| `rust: check` | Format, Clippy and tests, as CI does |
| `web: dev` | The page with hot reload (**Ports** → `5173`), API proxied, no CSP |
| `web: check` | Svelte check, tests, build, size budget and nginx's headers |
| `web: e2e` | The student's journeys in Chromium and WebKit, with the demo running, and every screen compared with `tests/e2e/baselines` (after an intended change: `npm run e2e -- screens --update-snapshots`, then review the pictures) |
| `web: lighthouse` | Every screen of the demo page through Lighthouse: layout shift, accessibility and best practices held to their budgets (`tests/lighthouse`) |
| `architecture: check` | Check component boundaries in the crate graph, as CI does |
| `env: check` | Check that every local service answers |
| `docs: build site` | Build every document into `_site/` |
| `db: psql` | Open a shell on the local database |
| `gvisor: sandbox shell` | A shell in a gVisor sandbox with no network |

In Zed, the same tasks are under **task: spawn** ([`.zed/tasks.json`](.zed/tasks.json)). Zed has no task that runs on folder open, so run `demo: start` yourself; the page is then at <http://localhost/>. `docs: watch` is one task per document, and `ldap: find user` searches the selected text.

Test accounts for the local directory are in [`.devcontainer/ldap/`](.devcontainer/ldap/); the lldap admin interface is forwarded on port 17170.

Outside the dev container, install [rustup](https://rustup.rs/): it reads `rust-toolchain.toml` and installs the right toolchain on the first `cargo` command. The services and gVisor are then yours to provide.

## Layout

| Path | Contents |
|------|----------|
| `apps/` | `api`, `judge`, `publisher`, `admin` (Rust binaries) and `web` (Svelte, built to static files) |
| `packages/` | Code shared by the apps: `contracts` (JSON Schemas and their Rust types), `content` (release reader, opening rule) |
| `packs/` | Language packs, test runners and question types: data, not core code |
| `db/migrations/` | PostgreSQL schema |
| `infrastructure/ansible/` | Machine configuration and operations |
| `tests/` | Cross-component tests: architecture, conformance, load |
| `spikes/` | Throwaway study code, deleted once its ADR is decided |
| `docs/`, `report/`, `site/` | Architecture, ADRs, project plan, final report, documentation site |

The full description is in the *Code organization* section of the architecture document.

## Rules

- The API and the judge never depend on each other, and `packages/` depends on no app. `tests/architecture/boundaries.sh` checks the crate graph in CI (ADR-0014).
- No `unsafe` code: the workspace forbids it.
- A language, a course or a question type is added as data under `packs/` or in content, never as a special case in the core.
- An accepted ADR is never edited: a new ADR supersedes it. A new ADR is also listed in [`docs/adr/index.typ`](docs/adr/index.typ). CI refuses an edit to an accepted ADR unless a commit says why, with an `ADR-edit: <reason>` trailer (`tests/policy/adr.sh`).
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) (see [`.copilot/commit-message-instructions.md`](.copilot/commit-message-instructions.md)). The [`commit-msg`](.githooks/commit-msg) hook refuses the others; the dev container enables it, elsewhere run `git config core.hooksPath .githooks`. CI checks every pushed commit the same way.
- Releases are automatic. After a green CI on `main`, [`release.yml`](.github/workflows/release.yml) bumps the workspace version when the commits call for it (`feat`, `fix`, `perf`, breaking changes) and commits the bump, so run `git pull` afterwards. It then publishes any untagged version as a GitHub release and builds its images. A version raised by hand in `Cargo.toml` is kept. 1.0.0 is always set by hand.
- CI runs only what a change concerns ([`.github/paths`](.github/paths)), and its `gate` job sums it up. The project's own rules are scripts in [`tests/policy/`](tests/policy), each with its self-test. Locally: `BASE=origin/main bash tests/policy/run.sh`.
- Pinned versions are updated by Renovate ([`.github/renovate.json5`](.github/renovate.json5)) after 7 days. Security fixes don't wait. Reporting a vulnerability: [`SECURITY.md`](SECURITY.md).

## Contributing

See [`CONTRIBUTING.md`](CONTRIBUTING.md). A pull request is merged once its author has signed the contributor license agreement.

## License

Copyright © 2026 Vianney Veremme (Vianpyro).

P.A.L.S. is free software under the [GNU Affero General Public License, version 3 or later](LICENSE). Anyone who runs a modified version for users over a network must offer those users its source code (section 13).

The copyright holder also offers P.A.L.S. under other terms, for example a commercial license without the AGPL's obligations: contact [Vianpyro](https://github.com/Vianpyro).

Course content (statements, tests, solutions) lives in each course's own repository and is not covered by this license (ADR-0004).

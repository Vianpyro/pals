# Contributing to P.A.L.S.

Thank you for your interest. Bug reports, ideas and pull requests are welcome.

- **A vulnerability** is never reported in a public issue or pull request: follow [`SECURITY.md`](SECURITY.md).
- **A bug or an idea**: open an issue first. For anything beyond a small fix, agree on the approach in the issue before writing the code.
- **A change of architecture** (a new component, a new extension point, a change to a contract) is decided in an ADR under [`docs/adr/`](docs/adr), listed in [`docs/adr/index.typ`](docs/adr/index.typ).

## Contributor license agreement

P.A.L.S. is published under the [GNU AGPL, version 3 or later](LICENSE), and its copyright holder may also offer it under other terms, such as a commercial license. To keep that possible, every contributor signs a contributor license agreement (CLA) before their first pull request is merged:

- you keep the copyright of your contribution;
- you grant the copyright holder a broad license to it, including the right to distribute it under other licenses;
- you confirm that you have the right to grant it: if your employer or school may own what you write, ask them first.

The CLA bot comments on your first pull request with a link to the agreement. You sign it once, with your GitHub account; it then covers your later pull requests.

## Making a change

The project's rules are in the [*Rules*](README.md#rules) section of the README. In short:

1. Branch from `main`.
2. Enable the commit hook: `git config core.hooksPath .githooks`. Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/) ([`.copilot/commit-message-instructions.md`](.copilot/commit-message-instructions.md)).
3. Keep a language, a course or a question type as data under `packs/` or in content, never as a special case in the core.
4. Run the tests of what you changed, and the project's policies: `BASE=origin/main bash tests/policy/run.sh`.
5. Open a pull request that says what it changes and why. CI must be green before review.

An accepted ADR is never edited: a new ADR supersedes it.

## License of contributions

A contribution is published under the project's license, the GNU AGPL version 3 or later, and licensed to the copyright holder under the CLA.

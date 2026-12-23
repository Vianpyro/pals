# Deployment

One playbook builds the whole platform on the ÉTS VMs, and rerunning it changes nothing (ADR-0006, ADR-0010). It runs from an operator's machine connected to the ÉTS VPN, because the VMs cannot be reached any other way. No CI job deploys.

```
ansible-playbook -i inventory/ets site.yml
```

## What runs where

| Group | Roles | Holds |
|---|---|---|
| `db` | common, postgresql | PostgreSQL 18 (PGDG repository), a nightly dump in `/var/backups/pals` kept for 14 days |
| `web` | common, nginx, content, api | nginx on 443 (HTTPS only), the page, the releases, the API on 127.0.0.1:8080 |
| `judge` | common, docker, gvisor, content, judge | Docker with runsc, the releases and the raw content with its hidden tests, `pals-judge@N` |
| `monitoring` | common, monitoring | Prometheus on 127.0.0.1:9090, Grafana on 127.0.0.1:3000 with the operations dashboard |

Every VM also runs the node exporter on 9100, which only the `monitoring` VMs may reach (ADR-0019).

For the MVP, a single VM can belong to every group. The monitoring is better on a VM apart, so it still answers when the others struggle.

On the operator's machine, the `artifacts` role does two things:
- It verifies the build provenance of each image that `images.yml` pushed, then extracts the files the image holds. The VMs receive only these files: nothing on them pulls from GitHub.
- It archives each course's content at the revision named in the inventory. The first judge runs every reference solution on that archive with its packs (`judge prove`), then the operator's machine publishes with that proof, which refuses content the proof does not cover. The proof comes with the data of the generated cases. The publisher receives those of the visible cases only, and the judges receive all of them beside the raw content. A proof is kept for the same content and packs, so a rerun proves nothing again. Proving slows the judges, so it waits until no graded sitting is open (`judge sittings`); `-e force=true` proves anyway. Releases (statements only) go to the web and judge VMs. The raw content, hidden tests included, goes to the judges only, one copy per release, readable by `pals-judge` alone.

## The operator's machine

The dev container works. Otherwise, a Linux machine with:
- `pip install --require-hashes -r .devcontainer/requirements.txt`, then `ansible-galaxy collection install -r requirements.yml` from this directory;
- `docker` and `git`;
- `gh`, signed in with `gh auth login`;
- `docker login ghcr.io`, if the images are private.

## Before the first run

1. In `inventory/ets/hosts.yml`, list the VMs the ÉTS provides.
2. In `inventory/ets/group_vars/all/main.yml`, set:
   - `pals_version`, an image tag such as `0.1.46`;
   - the courses, each at a tag or commit of its content repository, and under `path` when the content is a subdirectory of it;
   - the server name;
   - the directory, under `api_identity.ldap`: an `ldaps://` URL without a path, and the CA that signs the directory's certificate, which is the only one the API trusts (ADR-0017). Its `slug` (`ets`) names it in the database: the first start pins it to `{url}/{base_dn}`, and a later run that changes either is refused (ADR-0057). `lockout_budget` and `lockout_window_minutes` have no default: ask the ÉTS how many failures make Active Directory lock an account, and within what window, then set fewer failures over the same window. The API stops asking the directory once an identifier has spent them; `accounts` is `open` (anyone the directory knows gets an account, as at the ÉTS) or `enrolled` (only people a roster names);
   - on a host other than the ÉTS, OpenID providers under `api_identity.oidc`, instead of the directory or beside it (see `roles/api/defaults/main.yml`). Register PALS with each provider as a confidential client whose redirect URI is `https://<server name>/api/sessions/oidc/<slug>/callback`; the `issuer` is the provider's exactly as its discovery document names it, pinned by the slug like the directory's URL. `emails` is `authoritative` only if the provider's verified email means the person controls that mailbox: a roster may then enroll people by email; otherwise `informative`. `ca_certificate` only for a provider behind a private CA;
   - optionally, `nginx_sign_in_rate` and `nginx_sign_in_burst` (`2r/s` and `120` by default): the sign-in attempts nginx lets through per address. Students in a lab sign in from behind one NAT, so the burst covers a whole class.
   - on a host whose own reverse proxy sits in front of nginx, `nginx_trusted_proxies`: its addresses, so the limits and the API count each client it forwards rather than the proxy, and `nginx_tls_source: self-signed` when that proxy presents the public certificate.
3. Create the vault. Use passwords without URL characters, for example from `openssl rand -hex 32`:

   ```
   ansible-vault create inventory/ets/group_vars/all/vault.yml
   ```

   ```yaml
   vault_database_owner_password: ...
   vault_database_api_password: ...
   vault_database_judge_password: ...
   vault_database_metrics_password: ...
   vault_ldap_bind_password: ...      # with a directory
   vault_oidc_client_secrets:         # with OpenID providers, under each slug
     vhome: ...
   # PEM, when nginx_tls_source is files
   nginx_tls_certificate: |
     -----BEGIN CERTIFICATE-----
   nginx_tls_certificate_key: |
     -----BEGIN PRIVATE KEY-----
   ```

4. Run `ansible-playbook -i inventory/ets site.yml --ask-vault-pass`.

## Still open

- **Alerts.** Grafana shows the problems but warns no one yet: it needs a contact point the ÉTS provides (SMTP, Teams).
- **The certificate.** By default (`nginx_tls_source: files`), the certificate and key come from the vault. certbot cannot validate a host reachable only through the VPN over HTTP, and whether the ÉTS terminates TLS itself is still to be confirmed.

## Everyday operations

| To | Run |
|---|---|
| Deploy a new version | Change `pals_version`, then run `site.yml` |
| Publish a course's new content | Change the course's `version`, then run `site.yml`. Nothing restarts. |
| Create a course's space for a term | `ansible-playbook -i inventory/ets create-offering.yml -e space=log200-a26 -e course=log200 -e term=a26 -e "title=<course title>" -e owner=<provider>:<subject>` (the owner holds every capability; running it again changes nothing) |
| Replace a space's roster | `ansible-playbook -i inventory/ets enroll.yml -e space=log200-a26 -e roster=roster.csv` (CSV `provider,subject,email,role`, a subject or an email per line, an email only for an OpenID provider with `emails = "authoritative"`; whoever is missing loses their role; the output lists the emails still waiting for a first sign-in, and the conflicts to list by subject instead; the space must exist) |
| Erase a person's account on request (Law 25) | `ansible-playbook -i inventory/ets delete-account.yml -e person=<provider>:<subject>`: deletes the account with its sessions, drafts, runs, groups and accommodations, and prints only its uuid and counts. Refused while the person holds a role in a space or owns one, which it lists: drop them from those rosters with `enroll.yml` first, so no grade goes by accident |
| Sign a person out everywhere | `ansible-playbook -i inventory/ets revoke-account.yml -e person=<provider>:<subject>`: ends every session of their account, whichever identity opened it, and prints only the count. Open pages lose their live updates at the next one. The person can sign in again |
| Sign out everyone a provider let in | `ansible-playbook -i inventory/ets revoke-provider.yml -e provider=<slug>`, for instance after a leak at that provider. The provider stays declared |
| Remove a provider | Drop it from `api_identity`, then run `site.yml`. The first API to restart retires it and ends its sessions, and every instance refuses it from then on. Its accounts stay |
| Declare a removed provider again | `ansible-playbook -i inventory/ets reinstate-provider.yml -e provider=<slug>`, then add it back to `api_identity` and run `site.yml`. Until then the API refuses to start with it declared. Its former sessions stay ended |
| Move the directory to a new address | `ansible-playbook -i inventory/ets repoint-provider.yml -e provider=ets -e anchor=ldaps://<host>/<base-dn>`, then change `api_identity.ldap` and run `site.yml` (the same directory only: its accounts stay; another directory takes a new slug) |
| Check what would change | `ansible-playbook -i inventory/ets site.yml --check --diff` |
| Check that nothing drifted | `bash drift.sh`: the same check, which fails if any VM differs from `site.yml` |
| See the dashboards | `ssh -L 3000:127.0.0.1:3000 <monitoring VM>`, then open http://localhost:3000. The SSH session is the sign-in. The dashboards come from `roles/monitoring/files/dashboards/`: change them there, not in Grafana |
| Before an exam period | `ansible-playbook -i inventory/ets pre-exam.yml`: stops the automatic upgrades, pulls every pack image, then checks disk space, the judges, last night's backup, that Prometheus sees every VM, and the API |
| After an exam period | `ansible-playbook -i inventory/ets post-exam.yml`: turns the automatic upgrades back on |

The API migrates the database before it restarts. The judges restart afterwards: a job stopped halfway is taken again once its lease expires (ADR-0001).

## Testing a change

`bash tests/deploy/run.sh [UBUNTU]` (26.04 by default, the LTS of the ÉTS VMs) checks a change, from the dev container:
1. It builds the images.
2. It deploys `site.yml` twice onto four Ubuntu containers, and fails if the second run changes anything.
3. It enrolls a roster with `enroll.yml`.
4. It has a submission judged through nginx, then checks that Prometheus sees every VM and the judge, that Grafana reads the queue but not the code in it, that every dashboard query answers, and that Grafana downloaded no plugin.
5. It restores the nightly backup into a scratch database and compares its rows.
6. It fails if the `systemd-analyze security` exposure of the API or the judge gets worse.
7. It runs `drift.sh`, `pre-exam.yml` and `post-exam.yml`.

CI runs it on Ubuntu 26.04 when a change concerns it, and nightly.

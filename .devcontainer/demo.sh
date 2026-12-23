#!/usr/bin/env bash
# Starts the demo behind the page at localhost:80, with the example course published, its activities
# open, and the API and the judge running. Safe to rerun; Ctrl+C stops both.
set -euo pipefail
cd "$(dirname "$0")/.."

demo=/tmp/demo
bin=${CARGO_TARGET_DIR:-target}/debug

# The inner dockerd starts alongside this script
for _ in $(seq 30); do
  docker info >/dev/null 2>&1 && break
  sleep 1
done
# Otherwise the first job pulls its image within the judge's time limit
for pack in packs/languages/*/pack.toml; do
  image=$(sed -n 's/^image = "\(.*\)"$/\1/p' "$pack")
  docker image inspect "$image" >/dev/null 2>&1 || docker pull -q "$image" >/dev/null
done

# Offline, because the queries cannot be checked against a database the binary has yet to migrate
SQLX_OFFLINE=true cargo build -p api -p judge -p publisher
npm run build -w apps/web

rm -rf "$demo"
mkdir -p "$demo/courses/log200"
"$bin/judge" prove examples/content packs/languages "$demo/proof"
release=$("$bin/publisher" publish examples/content "$demo/courses/log200" "$demo/proof/proof.json" "$demo/proof/generated/visible")
content=$demo/content/log200/$(basename "$release")
mkdir -p "$content"
ln -s "$PWD/examples/content/exercises" "$demo/proof/generated" "$content"
"$bin/api" migrate
"$bin/api" create-offering log200-a26 log200 a26 "Structures de données et algorithmes" dev:enseignant1 >/dev/null
# DO UPDATE rather than DO NOTHING, because a row left closed would hide the activity
psql -q -v ON_ERROR_STOP=1 "$DATABASE_URL" -c "
  INSERT INTO schedules (space, activity, opens_at, closes_at)
  VALUES ('log200-a26', 'sum', now() - interval '1 hour', NULL), ('log200-a26', 'algorithms', now() - interval '1 hour', NULL)
  ON CONFLICT (space, activity, group_id, account) DO UPDATE SET opens_at = excluded.opens_at, closes_at = NULL"
# The space opens only to the accounts on its roster (ADR-0012). admin1 and Dex's etudiant3 stay off it
# for the e2e tests, and Dex's etudiant4 waits by email for a first sign-in
printf 'provider,subject,email,role\ndev,etudiant1,,student\ndev,etudiant2,,student\ndev,enseignant1,,instructor\ndex,,etudiant4@pals.local,student\n' |
  "$bin/api" enroll log200-a26 >/dev/null

# Whichever stops first takes the other with it. The traps are cleared first, or kill 0 would run them again
trap 'trap - EXIT INT TERM HUP; kill 0' EXIT INT TERM HUP
COURSES="$demo/courses" "$bin/api" &
PACKS="$PWD/packs/languages" CONTENT="$demo/content" COURSES="$demo/courses" "$bin/judge" &
echo "Démo prête : onglet Ports → 80 (etudiant1 / pals-dev)"
wait -n

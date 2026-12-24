#!/usr/bin/env bash
# Deploys the platform with infrastructure/ansible/site.yml onto four Ubuntu containers, checks
# that a second run changes nothing, enrolls a roster with enroll.yml, then has a submission
# judged through nginx and seen by the monitoring. Inside the dev container; the containers are deleted at the end.
# Usage: bash tests/deploy/run.sh [UBUNTU]    26.04 by default, the LTS of the ÉTS VMs
#        KEEP=1 leaves the containers up to look into them
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD

ubuntu=${1:-26.04}
network=pals-test
hosts=(pals-test-web pals-test-judge pals-test-db pals-test-monitoring)

cleanup() {
  docker rm --force --volumes "${hosts[@]}" >/dev/null 2>&1 || true
  docker network rm "$network" >/dev/null 2>&1 || true
  rm -rf "${work:-}"
}
cleanup
# Not /tmp, because a file the containers' root leaves there would block the next run (dev container)
work=$(mktemp -d "$HOME/pals-deploy.XXXXXX")
[ -n "${KEEP:-}" ] || trap cleanup EXIT

echo "Building the images, as images.yml does"
for app in api judge publisher web; do
  docker build -q -f "apps/$app/Dockerfile" -t "log795-$app:test" . >/dev/null
done
docker build -q --build-arg "UBUNTU=$ubuntu" -t "pals-test-vm:$ubuntu" tests/deploy >/dev/null

echo "Starting the VMs: Ubuntu $ubuntu"
docker network create "$network" >/dev/null
for host in "${hosts[@]}"; do
  # The judge's own Docker keeps its images in volumes because overlayfs cannot stack on the container's
  docker run -d --name "$host" --hostname "$host" --network "$network" \
    --privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw --tmpfs /run --tmpfs /run/lock \
    -v /var/lib/docker -v /var/lib/containerd "pals-test-vm:$ubuntu" >/dev/null
done

# The content in a subdirectory, as a course repository that holds more than PALS's content
echo "Making the course's content repository"
git init -q -b main "$work/content"
mkdir "$work/content/pals"
cp -r examples/content/. "$work/content/pals"
git -C "$work/content" add --all
git -C "$work/content" -c user.name=test -c user.email=test@example.invalid commit -q -m "LOG200 content"
export PALS_TEST_CONTENT=$work/content

cd infrastructure/ansible
ansible-galaxy collection install -r requirements.yml >/dev/null

echo "Deploying"
ansible-playbook -i inventory/local site.yml

echo "Deploying again: nothing may change"
ansible-playbook -i inventory/local site.yml | tee "$work/again.log"
if awk '/^PLAY RECAP/ {recap = 1; next} recap && NF' "$work/again.log" | grep -v ' changed=0 '; then
  echo "FAIL  the second run changed the hosts above" >&2
  exit 1
fi

offered=$(docker exec pals-test-web curl -sfk https://localhost/api/sessions/providers)
case "$offered" in
  *'"directory":{"slug":"local"'*'"openid":[{"slug":"openid"'*) echo "ok    the sign-in page offers the directory and the OpenID provider" ;;
  *)
    echo "FAIL  the API offers $offered" >&2
    exit 1
    ;;
esac
secret=$(docker exec pals-test-web stat -c '%a %U:%G' /etc/pals/secrets/oidc-openid)
[ "$secret" = "640 root:pals-api" ] || { echo "FAIL  the client secret is $secret, not 640 root:pals-api" >&2; exit 1; }

echo "Creating an offering twice, enrolling a roster, opening the exercise and a session"
for _ in 1 2; do
  ansible-playbook -i inventory/local create-offering.yml -e space=log200-a26 -e course=log200 -e term=a26 -e "title=Structures de données et algorithmes" -e owner=local:enseignant1
done
printf 'provider,subject,email,role\nlocal,etudiant1,,student\n' > "$work/roster.csv"
ansible-playbook -i inventory/local enroll.yml -e space=log200-a26 -e "roster=$work/roster.csv"
docker exec pals-test-db sudo -u postgres psql -q -v ON_ERROR_STOP=1 pals -c "
  INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200-a26', 'algorithms', now() - interval '1 hour', NULL);
  INSERT INTO sessions (token_hash, provider, subject) SELECT sha256('deploy-test'::bytea), provider, subject FROM identities WHERE subject = 'etudiant1';"

# An exercise with a generated case, so its data must have reached the judge
echo "Submitting through nginx"
api() { docker exec pals-test-web curl -sfk -H 'cookie: __Host-session=deploy-test' "$@"; }
solution=$(<"$root/examples/content/exercises/meetings/solution/python/main.py")
submission=$(python3 -c 'import json, sys; print(json.dumps({"space": "log200-a26", "activity": "algorithms", "exercise": "meetings", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": sys.argv[1]}]}}))' "$solution")
id=$(api -H 'content-type: application/json' -d "$submission" https://localhost/api/submissions | python3 -c 'import json, sys; print(json.load(sys.stdin)["id"])')
for _ in $(seq 60); do
  run=$(api "https://localhost/api/submissions/$id")
  case "$run" in *'"state":"done"'* | *'"state":"failed"'*) break ;; esac
  sleep 2
done
echo "$run"
case "$run" in
  *'"passed":true'*) echo "ok    deployed on Ubuntu $ubuntu: idempotent, and a submission was judged" ;;
  *)
    echo "FAIL  the submission was not judged as passed; the judge's log:" >&2
    docker exec pals-test-judge journalctl --unit 'pals-judge@*' --no-pager --lines 50 >&2 || true
    exit 1
    ;;
esac

echo "Proving during an open graded sitting: refused, unless forced"
# The kept proof would spare the next run from proving, so it goes
docker exec pals-test-judge sh -c 'rm -r /var/lib/pals/proofs/log200/*/proof-*'
release=$(docker exec pals-test-judge cat /srv/pals/courses/log200/current)
psql_db() { docker exec pals-test-db sudo -u postgres psql -q -v ON_ERROR_STOP=1 pals -c "$1"; }
psql_db "INSERT INTO sittings (space, activity, release) VALUES ('log200-a26', 'algorithms', '$release')"
if ansible-playbook -i inventory/local site.yml >"$work/sitting.log"; then
  echo "FAIL  site.yml proved during an open graded sitting" >&2
  exit 1
fi
grep -q 'log200-a26 algorithms space' "$work/sitting.log" || {
  echo "FAIL  the refusal did not name the open sitting:" >&2
  grep -A3 'FAILED' "$work/sitting.log" >&2
  exit 1
}
ansible-playbook -i inventory/local site.yml -e force=true >"$work/forced.log" || {
  echo "FAIL  site.yml did not prove with -e force=true:" >&2
  grep -B2 -A8 'fatal:' "$work/forced.log" >&2
  exit 1
}
psql_db "DELETE FROM sittings"
echo "ok    proving waits for the open graded sitting, and -e force=true proves during it"

# The local inventory allows a burst of 2, so nginx refuses the fourth attempt in a row
statuses=$(for _ in 1 2 3 4; do
  docker exec pals-test-web curl -sk -o /dev/null -w '%{http_code} ' -X POST https://localhost/api/sessions
done)
case "$statuses" in
  *' 429 ') echo "ok    nginx limits sign-in attempts per address: $statuses" ;;
  *)
    echo "FAIL  nginx let a burst of sign-in attempts through: $statuses" >&2
    exit 1
    ;;
esac

# Through a trusted proxy, each client it forwards has its own limit
statuses=$(for client in 1 2 3 4; do
  docker exec pals-test-web curl -sk -o /dev/null -w '%{http_code} ' -X POST \
    -H "X-Forwarded-For: 198.51.100.$client" https://localhost/api/sessions
done)
case "$statuses" in
  *429*)
    echo "FAIL  nginx counted the clients a trusted proxy forwards as one: $statuses" >&2
    exit 1
    ;;
  *) echo "ok    nginx limits each client a trusted proxy forwards: $statuses" ;;
esac

echo "Restoring the nightly backup into a scratch database"
docker exec pals-test-db systemctl start pals-backup.service
counts='SELECT (SELECT count(*) FROM jobs) || '"'"' '"'"' || (SELECT count(*) FROM job_cases) || '"'"' '"'"' || (SELECT count(*) FROM member_roles)'
docker exec pals-test-db sudo -u postgres sh -euc '
  dump=$(ls -t /var/backups/pals/*.dump | head -1)
  dropdb --if-exists pals_restore
  createdb pals_restore
  pg_restore --exit-on-error --dbname=pals_restore "$dump"' >/dev/null
live=$(docker exec pals-test-db sudo -u postgres psql -Atc "$counts" pals)
restored=$(docker exec pals-test-db sudo -u postgres psql -Atc "$counts" pals_restore)
if [ "$live" != "$restored" ] || [ "${live%% *}" = 0 ]; then
  echo "FAIL  the restored backup holds '$restored' (jobs, cases, roles), the database '$live'" >&2
  exit 1
fi
echo "ok    the nightly backup restores: $restored (jobs, cases, roles)"

# The services' sandboxing may not get weaker (ADR-0025). systemd's exposure score is out of 10,
# lower is safer. Lower a threshold when a change hardens a unit; never raise one.
security() {
  local host=$1 unit=$2 threshold=$3 score
  score=$(docker exec "$host" systemd-analyze security --no-pager "$unit" | sed -n 's/.*exposure level for .*: \([0-9.]*\).*/\1/p')
  if awk -v s="$score" -v t="$threshold" 'BEGIN { exit !(s <= t) }'; then
    echo "ok    $unit exposure $score (at most $threshold)"
  else
    echo "FAIL  $unit exposure $score, above $threshold: a change weakened its sandboxing" >&2
    exit 1
  fi
}
security pals-test-web pals-api.service 1.7
security pals-test-judge pals-judge@1.service 1.8

echo "Checking that the monitoring sees the platform"
# Prometheus scrapes every 15 s, so a fresh deployment needs a few scrapes
prometheus() {
  docker exec pals-test-monitoring curl -sf -G --data-urlencode "query=$1" http://127.0.0.1:9090/api/v1/query \
    | python3 -c 'import json, sys; r = json.load(sys.stdin)["data"]["result"]; print(r[0]["value"][1] if r else "none")'
}
for _ in $(seq 30); do
  up=$(prometheus 'sum(up)')
  judges=$(prometheus 'sum(node_systemd_unit_state{name=~"pals-judge@.+", state="active"})')
  [ "$up" = "${#hosts[@]}" ] && [ "$judges" = 1 ] && break
  sleep 2
done
if [ "$up" != "${#hosts[@]}" ] || [ "$judges" != 1 ]; then
  echo "FAIL  Prometheus sees $up of ${#hosts[@]} VMs and $judges of 1 judge" >&2
  exit 1
fi
echo "ok    Prometheus scrapes every VM and sees the judge running"

# Only the monitoring VM may scrape, so the judge's exporter must not answer a web VM
if docker exec pals-test-web curl -s -m 3 -o /dev/null http://pals-test-judge:9100/metrics; then
  echo "FAIL  a web VM reached the judge's exporter, which only the monitoring VM may" >&2
  exit 1
fi
echo "ok    the exporters answer the monitoring VM only"

# Through Grafana's own data source, whose user reads the queue's states but never the code they hold
grafana() {
  local body
  body=$(python3 -c 'import json, sys; print(json.dumps({"queries": [{"refId": "A", "datasource": {"uid": "pals-queue"}, "rawSql": sys.argv[1], "format": "table"}], "from": "now-1h", "to": "now"}))' "$1")
  docker exec pals-test-monitoring curl -s -H 'content-type: application/json' -d "$body" http://127.0.0.1:3000/api/ds/query \
    | python3 -c 'import json, sys; r = json.load(sys.stdin)["results"]["A"]; print("error" if "error" in r else r["frames"][0]["data"]["values"][0][0])'
}
done_jobs=$(grafana "SELECT count(*) FROM jobs WHERE state = 'done'")
code=$(grafana "SELECT work::text FROM jobs LIMIT 1")
if [ "$done_jobs" = error ] || [ "$done_jobs" -lt 1 ] || [ "$code" != error ]; then
  echo "FAIL  Grafana read '$done_jobs' finished jobs (at least 1 expected) and '$code' as code (error expected)" >&2
  exit 1
fi
echo "ok    Grafana reads the queue ($done_jobs finished jobs), and not the code in it"

# A broken panel shows nothing until someone opens it, maybe during an exam, so every query of
# every dashboard is sent through Grafana as the page sends it
if ! docker exec -i pals-test-monitoring python3 - <<'EOF'
import glob, json, sys, urllib.error, urllib.request
failed = 0
for path in sorted(glob.glob("/etc/grafana/dashboards/*.json")):
    for panel in json.load(open(path))["panels"]:
        for target in panel.get("targets", []):
            body = {"queries": [dict(target, intervalMs=60000, maxDataPoints=100)], "from": "now-1h", "to": "now"}
            request = urllib.request.Request("http://127.0.0.1:3000/api/ds/query", json.dumps(body).encode(), {"content-type": "application/json"})
            try:
                error = json.load(urllib.request.urlopen(request))["results"][target["refId"]].get("error")
            except urllib.error.HTTPError as e:
                error = e.read().decode()
            if error:
                print(f"FAIL  {path}, panel '{panel['title']}': {error}", file=sys.stderr)
                failed += 1
sys.exit(failed > 0)
EOF
then
  exit 1
fi
echo "ok    every dashboard query answers"

# The data sources ship with the package, so Grafana must not fetch plugins from grafana.com
downloaded=$(docker exec pals-test-monitoring find /var/lib/grafana/plugins -mindepth 1 -maxdepth 1 -printf '%f ' 2>/dev/null || true)
if [ -n "$downloaded" ]; then
  echo "FAIL  Grafana downloaded plugins at startup: $downloaded" >&2
  exit 1
fi
echo "ok    Grafana downloads no plugin"

cd "$root/infrastructure/ansible"
echo "Checking for drift, as an operator would before an exam"
bash drift.sh inventory/local

echo "Preparing an exam period, then ending it"
# is-enabled exits non-zero for a masked unit, and only its output counts
upgrades() { docker exec pals-test-judge systemctl is-enabled apt-daily-upgrade.timer || true; }
ansible-playbook -i inventory/local pre-exam.yml
[ "$(upgrades)" = masked ] || { echo "FAIL  pre-exam.yml left the automatic upgrades on" >&2; exit 1; }
ansible-playbook -i inventory/local post-exam.yml
[ "$(upgrades)" = enabled ] || { echo "FAIL  post-exam.yml did not turn the automatic upgrades back on" >&2; exit 1; }
echo "ok    pre-exam.yml and post-exam.yml"

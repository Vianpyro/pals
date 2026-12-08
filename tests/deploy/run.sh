#!/usr/bin/env bash
# Deploys the platform with infrastructure/ansible/site.yml onto three Ubuntu containers, checks
# that a second run changes nothing, enrolls a roster with enroll.yml, then has a submission
# judged through nginx. Inside the dev container; the containers are deleted at the end.
# Usage: bash tests/deploy/run.sh [UBUNTU]    26.04 by default, the LTS of the ÉTS VMs
#        KEEP=1 leaves the containers up to look into them
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD

ubuntu=${1:-26.04}
network=log791-test
hosts=(log791-test-web log791-test-judge log791-test-db)
# Not /tmp: a file the containers' root leaves there would block the next run (dev container)
work=$(mktemp -d "$HOME/log791-deploy.XXXXXX")

cleanup() {
  docker rm --force --volumes "${hosts[@]}" >/dev/null 2>&1 || true
  docker network rm "$network" >/dev/null 2>&1 || true
  rm -rf "$work"
}
cleanup
[ -n "${KEEP:-}" ] || trap cleanup EXIT

echo "Building the images, as images.yml does"
for app in api judge publisher web; do
  docker build -q -f "apps/$app/Dockerfile" -t "log795-$app:test" . >/dev/null
done
docker build -q --build-arg "UBUNTU=$ubuntu" -t "log791-test-vm:$ubuntu" tests/deploy >/dev/null

echo "Starting the VMs: Ubuntu $ubuntu"
docker network create "$network" >/dev/null
for host in "${hosts[@]}"; do
  # The judge's own Docker keeps its images in volumes: overlayfs cannot stack on the container's
  docker run -d --name "$host" --hostname "$host" --network "$network" \
    --privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw --tmpfs /run --tmpfs /run/lock \
    -v /var/lib/docker -v /var/lib/containerd "log791-test-vm:$ubuntu" >/dev/null
done

echo "Making the course's content repository"
git init -q -b main "$work/content"
cp -r examples/content/. "$work/content"
git -C "$work/content" add --all
git -C "$work/content" -c user.name=test -c user.email=test@example.invalid commit -q -m "LOG200 content"
export LOG791_TEST_CONTENT=$work/content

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

echo "Creating an offering twice, enrolling a roster, opening the exercise and a session"
for _ in 1 2; do
  ansible-playbook -i inventory/local create-offering.yml -e space=log200-a26 -e course=log200 -e term=a26 -e owner=enseignant1
done
printf 'account,role\netudiant1,student\n' > "$work/roster.csv"
ansible-playbook -i inventory/local enroll.yml -e space=log200-a26 -e "roster=$work/roster.csv"
docker exec log791-test-db sudo -u postgres psql -q -v ON_ERROR_STOP=1 log791 -c "
  INSERT INTO schedules (space, activity, opens_at, closes_at) VALUES ('log200-a26', 'sum', now() - interval '1 hour', NULL);
  INSERT INTO sessions (token_hash, account) SELECT sha256('deploy-test'::bytea), account FROM identities WHERE subject = 'etudiant1';"

echo "Submitting through nginx"
api() { docker exec log791-test-web curl -sfk -H 'cookie: __Host-session=deploy-test' "$@"; }
solution=$(<"$root/packs/languages/python/conformance/passed/sum.py")
submission=$(python3 -c 'import json, sys; print(json.dumps({"space": "log200-a26", "activity": "sum", "exercise": "sum", "work": {"type": "code", "language_pack": "python", "files": [{"path": "main.py", "source": sys.argv[1]}]}}))' "$solution")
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
    docker exec log791-test-judge journalctl --unit 'log791-judge@*' --no-pager --lines 50 >&2 || true
    exit 1
    ;;
esac

# A backup nobody restored is not a backup: tonight's dump, restored apart, holds the same rows
echo "Restoring the nightly backup into a scratch database"
docker exec log791-test-db systemctl start log791-backup.service
counts='SELECT (SELECT count(*) FROM jobs) || '"'"' '"'"' || (SELECT count(*) FROM job_cases) || '"'"' '"'"' || (SELECT count(*) FROM member_roles)'
docker exec log791-test-db sudo -u postgres sh -euc '
  dump=$(ls -t /var/backups/log791/*.dump | head -1)
  dropdb --if-exists log791_restore
  createdb log791_restore
  pg_restore --exit-on-error --dbname=log791_restore "$dump"' >/dev/null
live=$(docker exec log791-test-db sudo -u postgres psql -Atc "$counts" log791)
restored=$(docker exec log791-test-db sudo -u postgres psql -Atc "$counts" log791_restore)
if [ "$live" != "$restored" ] || [ "${live%% *}" = 0 ]; then
  echo "FAIL  the restored backup holds '$restored' (jobs, cases, roles), the database '$live'" >&2
  exit 1
fi
echo "ok    the nightly backup restores: $restored (jobs, cases, roles)"

# The services' sandboxing may not get weaker than it is (ADR-0025): systemd's exposure score, out
# of 10, lower is safer. Lower a threshold when a change hardens a unit; never raise one.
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
security log791-test-web log791-api.service 1.7
security log791-test-judge log791-judge@1.service 1.8

cd "$root/infrastructure/ansible"
echo "Checking for drift, as an operator would before an exam"
bash drift.sh inventory/local

echo "Preparing an exam period, then ending it"
# is-enabled exits non-zero for a masked unit: its answer is what counts
upgrades() { docker exec log791-test-judge systemctl is-enabled apt-daily-upgrade.timer || true; }
ansible-playbook -i inventory/local pre-exam.yml
[ "$(upgrades)" = masked ] || { echo "FAIL  pre-exam.yml left the automatic upgrades on" >&2; exit 1; }
ansible-playbook -i inventory/local post-exam.yml
[ "$(upgrades)" = enabled ] || { echo "FAIL  post-exam.yml did not turn the automatic upgrades back on" >&2; exit 1; }
echo "ok    pre-exam.yml and post-exam.yml"

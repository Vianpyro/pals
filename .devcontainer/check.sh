#!/usr/bin/env bash
# Checks that every local service and tool answers. Runs on every container start and is
# safe to rerun by hand: bash .devcontainer/check.sh
set -u

failed=0

# retry SECONDS COMMAND..., since the services and the inner dockerd start alongside this script
retry() {
  local tries=$1
  shift
  for _ in $(seq "$tries"); do
    "$@" >/dev/null 2>&1 && return 0
    sleep 1
  done
  return 1
}

check() {
  local name=$1
  shift
  if retry "$@"; then
    echo "ok    $name"
  else
    echo "FAIL  $name"
    failed=1
  fi
}

# LDAPS only, and only the pinned CA, as the API does (ADR-0017)
ldap_finds_student() {
  bash /workspaces/PALS/.devcontainer/ldap-search.sh etudiant1 | grep -q "^uid: etudiant1"
}

runsc_registered() {
  docker info --format '{{json .Runtimes}}' | grep -q runsc
}

check "postgres" 30 pg_isready -h postgres -U pals
# More than a check, because the query! macros compile against this schema. Not `api migrate`,
# which itself needs the schema to compile.
check "postgres: migrations" 1 sqlx migrate run --source db/migrations
check "ldap: test accounts" 60 ldap_finds_student
check "dex: discovery" 30 curl -sf --cacert /tls/ldap-ca.crt -o /dev/null https://dex:5556/dex/.well-known/openid-configuration
check "docker: inner daemon" 30 docker info
check "docker: runsc registered" 5 runsc_registered
check "gvisor: hello-world" 1 docker run --rm --runtime=runsc hello-world
# Pulls the packs' pinned images, because the judge never pulls one (--pull never, ADR-0013)
for toml in packs/languages/*/pack.toml; do
  pack=$(basename "$(dirname "$toml")")
  check "gvisor: $pack" 1 docker run --rm --runtime=runsc "$(sed -n 's/^image = "\(.*\)"$/\1/p' "$toml")" true
done
check "typst" 1 typst --version
check "ansible" 1 ansible --version
check "ansible-lint" 1 ansible-lint --version
check "cargo" 1 cargo --version
check "node" 1 node --version
# Fails when node_modules drifts from package-lock.json (npm ci runs in postCreateCommand)
check "web: dependencies" 1 npm ls --all
check "gh" 1 gh --version

if [ "$failed" -ne 0 ]; then
  cat <<'EOF'

Some checks failed; everything that passed is usable.
- ldap: see `docker logs` of the ldap-seed service from the host (Docker Desktop).
- gvisor: runsc may not start in Docker-in-Docker on WSL2. Run the gVisor spike
  on the Multipass VM instead; the rest of the container is unaffected.
EOF
  exit 1
fi

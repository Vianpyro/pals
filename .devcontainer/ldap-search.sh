#!/usr/bin/env bash
# Searches the dev directory for one user with the API's service account, read from identity.toml.
# Usage: bash .devcontainer/ldap-search.sh [user]
set -euo pipefail

config=${IDENTITY_CONFIG:-/workspaces/PALS/.devcontainer/identity.toml}
value() { sed -n "/^\[ldap\]/,/^\[/ s/^$1 = \"\(.*\)\"$/\1/p" "$config"; }

attribute=$(value user_attribute)
LDAPTLS_CACERT=$(value ca_file) ldapsearch -x -H "$(value url)" -D "$(value bind_dn)" \
  -w "$(tr -d '\n' <"$(value bind_password_file)")" -b "$(value base_dn)" "($attribute=${1:-etudiant1})" "$attribute"

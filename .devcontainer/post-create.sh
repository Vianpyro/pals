#!/usr/bin/env bash
# One-time setup of a new dev container; safe to rerun by hand: bash .devcontainer/post-create.sh
set -euo pipefail
cd "$(dirname "$0")/.."

# safe.directory because the mount is root's (Zed doesn't add it). GitHub credentials come from gh
# in any editor; '' drops the helpers set before
git config --global --add safe.directory "$PWD"
git config core.hooksPath .githooks
git config --global --replace-all credential.https://github.com.helper ''
git config --global --add credential.https://github.com.helper '!gh auth git-credential'

# node_modules is a volume, created root-owned
sudo chown -R vscode: node_modules
npm ci

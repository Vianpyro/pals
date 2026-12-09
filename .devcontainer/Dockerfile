# Development image: tools only, no application code or dependencies.
# Renovate updates the FROM lines, requirements.in with its compiled requirements.txt, the ARG and
# the tool versions below (.github/renovate.json5).

# Node for the web interface: same version as apps/web/Dockerfile, which Renovate updates with this one
FROM node:26.13.0-trixie-slim@sha256:5adad64f9a1fca2d51972caa65983634c8a774eb300d72b20f7f2a0f60368072 AS node

# Only mounted while the Rust tools below compile: the toolchain in use is the rust feature's
FROM rust:1.100.1-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS rust

FROM mcr.microsoft.com/devcontainers/python:3.15-trixie@sha256:6e261c4a01a94ab86485a6b9d08083c3e968ea51440c0c24b6efaa771c33312d

# Also read by .github/workflows/_docs.yml: the HTML export changes between versions.
ARG TYPST_VERSION=0.15.1

RUN apt-get update \
    && apt-get install -y --no-install-recommends curl gnupg ldap-utils postgresql-client xz-utils \
    && curl -fsSL https://gvisor.dev/archive.key | gpg --dearmor -o /usr/share/keyrings/gvisor-archive-keyring.gpg \
    && echo "deb [arch=$(dpkg --print-architecture) signed-by=/usr/share/keyrings/gvisor-archive-keyring.gpg] https://storage.googleapis.com/gvisor/releases release main" \
    > /etc/apt/sources.list.d/gvisor.list \
    && apt-get update \
    && apt-get install -y --no-install-recommends runsc \
    && rm -rf /var/lib/apt/lists/*

# Read by the dockerd that the docker-in-docker feature starts: the host's Docker
# Desktop cannot be given runsc, the inner daemon can.
RUN mkdir -p /etc/docker \
    && printf '{"runtimes":{"runsc":{"path":"/usr/bin/runsc"}}}\n' > /etc/docker/daemon.json

RUN curl -fsSL "https://github.com/typst/typst/releases/download/v${TYPST_VERSION}/typst-x86_64-unknown-linux-musl.tar.xz" \
    | tar -xJ --strip-components=1 -C /usr/local/bin typst-x86_64-unknown-linux-musl/typst

COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/npm
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx

COPY requirements.txt /tmp/requirements.txt
RUN pip install --no-cache-dir --require-hashes -r /tmp/requirements.txt && rm /tmp/requirements.txt

# The browsers of package.json's @playwright/test (tests/policy/pins.sh), outside any home
ENV PLAYWRIGHT_BROWSERS_PATH=/ms-playwright
RUN npx --yes --package @playwright/test@1.64.1 playwright install --with-deps chromium webkit \
    && rm -rf /root/.npm

# sqlx-cli at Cargo.lock's sqlx (tests/policy/pins.sh); the cargo tools run in ci.yml
RUN --mount=type=bind,from=rust,source=/usr/local/cargo,target=/opt/cargo \
    --mount=type=bind,from=rust,source=/usr/local/rustup,target=/opt/rustup \
    export RUSTUP_HOME=/opt/rustup CARGO_HOME=/tmp/cargo PATH=/opt/cargo/bin:$PATH \
    && cargo install --locked --root /usr/local sqlx-cli@0.9.1 --no-default-features --features postgres \
    && cargo install --locked --root /usr/local cargo-mutants@27.1.0 cargo-llvm-cov@0.9.1 cargo-crap@0.10.0 \
    && rm -rf /tmp/cargo /usr/local/.crates.toml /usr/local/.crates2.json

# GHCR refuses the push of nightly.yml for an image that names no repository
LABEL org.opencontainers.image.source=https://github.com/Vianpyro/pals

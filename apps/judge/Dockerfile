# The judge as one binary, with the language packs it was tested with (ADR-0013, ADR-0025). Nothing
# runs from this image: the Ansible judge role copies /judge and /packs onto the judge VMs, where
# systemd runs it and it starts each sandbox with Docker.
# Built and attested by .github/workflows/images.yml from the repository root.
# Bookworm's glibc (2.36) is older than Ubuntu 26.04's, the ÉTS VMs' LTS: the binary runs there.
# Same Rust as rust-toolchain.toml, copied below: if they differ, rustup fetches that one.
FROM rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS build
# The dependency list goes into the binary (cargo auditable), so the scratch image below can be
# scanned for vulnerable crates (images.yml, nightly.yml). Before COPY: rebuilt only with its version.
RUN cargo install cargo-auditable --version 0.7.7
WORKDIR /src
COPY . .
RUN SQLX_OFFLINE=true cargo auditable build --release --locked -p judge

FROM scratch
COPY --from=build /src/target/release/judge /judge
COPY packs/languages /packs

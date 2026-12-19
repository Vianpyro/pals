# The publisher as one binary (ADR-0005). Nothing runs from this image. Ansible copies /publisher
# to the operator's machine and publishes each course's content there before deploying it.
# Built and attested by .github/workflows/images.yml from the repository root.
# Bookworm because its glibc (2.36) is older than Ubuntu 24.04's (2.39), 26.04's and Debian 13's (2.41).
# Keep the Rust of rust-toolchain.toml, copied below, or rustup fetches that one.
FROM rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS build
# cargo auditable puts the dependency list in the binary so the scratch image can be scanned for
# vulnerable crates (images.yml, nightly.yml). Installed before COPY so only a version bump rebuilds it.
RUN cargo install cargo-auditable --version 0.7.7
WORKDIR /src
COPY . .
RUN cargo auditable build --release --locked -p publisher

FROM scratch
COPY --from=build /src/target/release/publisher /publisher

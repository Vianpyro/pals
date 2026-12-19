# One binary with no runtime to install on the VMs (ADR-0025). Nothing runs from this image;
# the Ansible api role copies /api onto the web VMs and systemd runs it there.
# Built and attested by .github/workflows/images.yml from the repository root.
# Bookworm's glibc (2.36) is older than that of Ubuntu 26.04 on the ÉTS VMs, so the binary runs there.
# Keep in step with rust-toolchain.toml, or rustup downloads that toolchain during the build.
FROM rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS build
# cargo auditable embeds the dependency list so scanners can audit the scratch image (images.yml,
# nightly.yml). Installed before COPY so this layer is rebuilt only when its version changes.
RUN cargo install cargo-auditable --version 0.7.7
WORKDIR /src
COPY . .
RUN SQLX_OFFLINE=true cargo auditable build --release --locked -p api

FROM scratch
COPY --from=build /src/target/release/api /api

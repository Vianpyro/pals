# Where ClusterFuzzLite builds the fuzz targets of fuzz/ (fuzz.yml), with build.sh
FROM gcr.io/oss-fuzz-base/base-builder-rust:v1@sha256:04d8f7402b077287a508306c1c16a2eddef2bcf99f12b6bb0cf7b3e00d904b23
COPY . $SRC/pals
WORKDIR $SRC/pals
# The Rust of rust-toolchain.toml rather than the image's nightly, which is older than rust-version
RUN env -u RUSTUP_TOOLCHAIN rustup toolchain install --profile minimal
COPY .clusterfuzzlite/build.sh $SRC/

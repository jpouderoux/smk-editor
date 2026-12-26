# An old system, for a program that runs on the newer ones too (glibc 2.35).
FROM ubuntu:22.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    ca-certificates curl g++ make pkg-config libasound2-dev libudev-dev python3 && rm -rf /var/lib/apt/lists/*
ARG RUST
ENV RUSTUP_HOME=/rust CARGO_HOME=/cargo PATH=/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain "$RUST" && chmod -R a+rwX /rust /cargo

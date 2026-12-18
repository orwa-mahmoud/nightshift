# The Linux image tests/ci-local.sh runs the core's tests, the Bats suite and the remote SSH check
# in: the Rust image, plus the tools GitHub's Ubuntu runner already holds.
FROM rust:1-bookworm

RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        bats jq openssh-client openssh-server procps python3 ruby shellcheck \
    && rm -rf /var/lib/apt/lists/*

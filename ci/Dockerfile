FROM rust:1.95.0-slim-bookworm@sha256:d7482085ff5b415f84dba5647ae71606650bdef00db7aeb69f4b3d170c3e4082
ARG TARGETARCH
RUN apt-get update && apt-get install -y --no-install-recommends \
    clang curl ca-certificates git libicu72 libkrb5-3 libssl3 liblttng-ust1 libunwind8 zlib1g \
    && rm -rf /var/lib/apt/lists/* && rustup component add clippy rustfmt
RUN case "$TARGETARCH" in \
    amd64) arch=x64; hash=54f810059f43463d2caf9d57fec2fc04fab8f57fd207c6d77be57ff7f07ba11f ;; \
    arm64) arch=arm64; hash=e281e58381a03c67a5f4387b0323ac57c879e24872a46e14570b1ef0690f49d0 ;; \
    *) exit 1 ;; esac && \
    curl --retry 3 -fsSL "https://github.com/actions/runner/releases/download/v2.339.1/actions-runner-linux-${arch}-2.339.1.tar.gz" -o /tmp/runner.tar.gz && \
    echo "$hash  /tmp/runner.tar.gz" | sha256sum -c - && \
    useradd -m -u 10001 runner && mkdir /home/runner/actions && \
    tar -xzf /tmp/runner.tar.gz -C /home/runner/actions && rm /tmp/runner.tar.gz && \
    chown -R runner:runner /home/runner/actions
USER runner
ENV HOME=/home/runner CARGO_HOME=/home/runner/.cargo
WORKDIR /home/runner/actions
CMD ["./run.sh"]

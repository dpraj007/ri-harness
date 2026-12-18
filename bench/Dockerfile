# Development image for running the benchmark locally: the recording image's base (Node 22 and
# the pinned Pi, as in tests/faux/Dockerfile) plus GNU time, hyperfine and the pinned Rust release
# to build ri. Native linux/amd64 or linux/arm64. Built and used by bench/docker.sh.
FROM node:22-bookworm

# Keep these in step with tests/faux/Dockerfile (Pi) and rust-toolchain.toml (Rust);
# bench/docker.sh passes RUST_TOOLCHAIN from rust-toolchain.toml.
ARG PI_PACKAGE=@earendil-works/pi-coding-agent
ARG PI_VERSION=1.10.0
ARG RUST_TOOLCHAIN=1.93.1
ARG HYPERFINE_VERSION=2.0.0
ARG HYPERFINE_SHA256_X86_64=38e59087bd65520930a13cf513d8a493b7043741e8ad62349a8a9929eb61bc5c
ARG HYPERFINE_SHA256_AARCH64=f0591c2cb8f66f2d2624d23979cf96dc99a67cb935f9925c82b9a4e3ffe5b2e1

RUN apt-get update \
 && apt-get install -y --no-install-recommends time \
 && rm -rf /var/lib/apt/lists/* \
 && python3 --version \
 && /usr/bin/time --version

# hyperfine: the upstream static (musl) release, checked against its published SHA-256.
RUN set -eu; \
    arch=$(uname -m); \
    case "$arch" in \
      x86_64) sum=$HYPERFINE_SHA256_X86_64 ;; \
      aarch64) sum=$HYPERFINE_SHA256_AARCH64 ;; \
      *) echo "unsupported architecture $arch" >&2; exit 1 ;; \
    esac; \
    name="hyperfine-v${HYPERFINE_VERSION}-${arch}-unknown-linux-musl"; \
    curl -fsSL -o /tmp/hf.tar.gz "https://github.com/sharkdp/hyperfine/releases/download/v${HYPERFINE_VERSION}/${name}.tar.gz"; \
    echo "$sum  /tmp/hf.tar.gz" | sha256sum -c -; \
    tar -xzf /tmp/hf.tar.gz -C /tmp; \
    install -m 0755 "/tmp/${name}/hyperfine" /usr/local/bin/hyperfine; \
    rm -rf /tmp/hf.tar.gz "/tmp/${name}"; \
    hyperfine --version

RUN npm install -g --ignore-scripts "${PI_PACKAGE}@${PI_VERSION}" \
 && npm cache clean --force \
 && pi --version

# The same layout as the official Rust images, so the cargo registry volume can be shared.
ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs -o /tmp/rustup-init.sh \
 && sh /tmp/rustup-init.sh -y --no-modify-path --profile minimal --default-toolchain "$RUST_TOOLCHAIN" \
      --component clippy,rustfmt \
 && rm /tmp/rustup-init.sh \
 && rustc --version

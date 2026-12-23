FROM rust:1.95-bookworm AS builder
WORKDIR /build

RUN apt-get update && apt-get install -y --no-install-recommends \
    clang \
    libclang-dev \
    cmake \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

COPY . .
RUN cargo build --release --locked --bins

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 1000 oads

COPY --from=builder \
    /build/target/release/ghostbranch \
    /build/target/release/semcache-proxy \
    /build/target/release/contractsql \
    /build/target/release/datalease \
    /build/target/release/causaltrace \
    /build/target/release/budgetsql-proxy \
    /build/target/release/shadowcut \
    /usr/local/bin/

USER oads
WORKDIR /home/oads
EXPOSE 6432 8080
CMD ["ghostbranch", "--demo"]

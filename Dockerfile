# syntax=docker/dockerfile:1
FROM rust:bookworm AS builder
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY src ./src
COPY tests ./tests
RUN cargo build --release --bins

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
COPY --from=builder /src/target/release/icld-node /usr/local/bin/icld-node
COPY --from=builder /src/target/release/icld-wallet /usr/local/bin/icld-wallet
COPY --from=builder /src/target/release/icld-faucet /usr/local/bin/icld-faucet
COPY docker/entrypoint.sh /entrypoint.sh
COPY config /etc/ironclad
RUN chmod +x /entrypoint.sh
ENV RUST_LOG=info
EXPOSE 8545 30333 8081
ENTRYPOINT ["/entrypoint.sh"]

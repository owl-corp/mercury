# Build stage
FROM rust:1.96-slim-bookworm AS builder

WORKDIR /usr/src/mercury
COPY . .

RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y libssl3 ca-certificates && rm -rf /var/lib/apt/lists/*

WORKDIR /usr/local/bin
COPY --from=builder /usr/src/mercury/target/release/mercury .

CMD ["./mercury"]

FROM rust:1.85-bookworm AS builder

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY auth_service/Cargo.toml auth_service/Cargo.toml
COPY chat_service/Cargo.toml chat_service/Cargo.toml
COPY community_service/Cargo.toml community_service/Cargo.toml
COPY shared/auth/Cargo.toml shared/auth/Cargo.toml
COPY shared/contracts/Cargo.toml shared/contracts/Cargo.toml
COPY shared/telemetry/Cargo.toml shared/telemetry/Cargo.toml

COPY community_service ./community_service
COPY shared ./shared
COPY auth_service/src ./auth_service/src
COPY chat_service/src ./chat_service/src

RUN cargo build --release -p community_service

FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/target/release/community_service /usr/local/bin/community_service

EXPOSE 8082
CMD ["community_service"]

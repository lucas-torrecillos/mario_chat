FROM rust:1.94-bookworm AS builder
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock ./
COPY auth_service ./auth_service
COPY community_service ./community_service
COPY chat_service ./chat_service
COPY shared ./shared
RUN cargo build --release --locked -p auth_service

FROM debian:bookworm-slim AS runtime
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libssl3 curl && rm -rf /var/lib/apt/lists/*
COPY --from=builder /app/target/release/auth_service /usr/local/bin/auth_service
EXPOSE 8081
CMD ["auth_service"]

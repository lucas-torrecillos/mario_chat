#Stage 1: Build the Rust application
FROM rust:1.94-bookworm AS builder

WORKDIR /app

#Install the system dependencies required for compilation
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    ca-certificates \
    protobuf-compiler \
    && rm -rf /var/lib/apt/lists/*

#Copy the workspace configuration
COPY Cargo.toml Cargo.lock ./

#Copy all workspace members
COPY auth_service ./auth_service
COPY community_service ./community_service
COPY chat_service ./chat_service

#Copy shared libraries and gRPC contracts
COPY shared ./shared
COPY proto ./proto

#Compile only the Community Service
RUN cargo build --release --locked -p community_service

#Stage 2: Create a lightweight runtime image
FROM debian:bookworm-slim AS runtime

WORKDIR /app

#Install runtime dependencies
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

#Copy the compiled executable
COPY --from=builder /app/target/release/community_service /usr/local/bin/community_service

#Document the HTTP and gRPC ports
EXPOSE 8082 50051

#Start the Community Service
CMD ["community_service"]
#Stage 1: Build the Rust application
FROM rust:1.94-bookworm AS builder

#Set the working directory inside the container
WORKDIR /app

#Install the system dependencies required for compilation
#pkg-config: Locate installed system libraries
#libssl-dev: Compile dependencies requiring OpenSSL
#ca-certificates: Verify TLS certificates
#protobuf-compiler: Generate Rust code from gRPC contracts
RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    ca-certificates \
    protobuf-compiler \
    && rm -rf /var/lib/apt/lists/*

#Copy the workspace configuration and locked dependencies
COPY Cargo.toml Cargo.lock ./

#Copy all workspace members so Cargo can resolve the workspace
COPY auth_service ./auth_service
COPY community_service ./community_service
COPY chat_service ./chat_service

#Copy the shared libraries
COPY shared ./shared

#Copy the Protobuf contracts required for gRPC
COPY proto ./proto

#Compile only the Chat Service in release mode
#--release: Enable compiler optimizations
#--locked: Use the exact dependencies defined in Cargo.lock
#-p: Select the package to compile
RUN cargo build --release --locked -p chat_service

#Stage 2: Create a lightweight runtime image
FROM debian:bookworm-slim AS runtime

#Set the working directory inside the runtime container
WORKDIR /app

#Install only the dependencies required at runtime
#ca-certificates: Verify TLS certificates
#libssl3: Provide the OpenSSL runtime library
#curl: Perform HTTP health checks
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

#Copy the compiled executable from the builder stage
COPY --from=builder /app/target/release/chat_service /usr/local/bin/chat_service

#Document the HTTP port used by the Chat Service
EXPOSE 8083

#Start the Chat Service when the container starts
CMD ["chat_service"]
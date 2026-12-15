# Chat Service

## Overview

The Chat Service manages message persistence and retrieval within Mario Chat. It communicates with the Community Service for authorization and real-time event publication.

## Features

- Message creation, retrieval and soft deletion.
- Cursor-based message history pagination.
- Per-user read states and unread message counters.
- Channel permissions and message moderation.
- Real-time message creation and deletion events.

## Technologies

- **Rust, Axum and Tokio:** asynchronous REST API.
- **PostgreSQL and SQLx:** persistence and database migrations.
- **Reqwest:** internal HTTP communication.
- **Tonic and Protocol Buffers:** gRPC communication.
- **JWT RS256:** user authentication.
- **Docker:** deployment.

## Architecture

The service follows a layered architecture:

- `api.rs`: HTTP routes and request handling.
- `service.rs`: business logic and validation.
- `repository.rs`: database operations.
- `community.rs`: channel permission verification.
- `realtime.rs`: gRPC event publication.
- `auth.rs`: user authentication.
- `config.rs`, `database.rs` and `state.rs`: application configuration and shared resources.

## API Endpoints

All messaging endpoints require a valid JWT.

| Method | Endpoint | Description |
|---|---|---|
| GET | `/health` | Health check |
| POST | `/channels/{id}/messages` | Create a message |
| GET | `/channels/{id}/messages` | Retrieve message history |
| DELETE | `/channels/{id}/messages/{message_id}` | Delete a message |
| GET | `/channels/{id}/read-state` | Retrieve read state |
| PUT | `/channels/{id}/read-state` | Update read state |
| GET | `/channels/{id}/unread-count` | Retrieve unread message count |

When accessed through Traefik, messaging endpoints are prefixed with `/api`.

## Database

The service owns the `messaging_db` PostgreSQL database, containing two main tables:

- `messages`: message identifiers, authors, channels, content and timestamps.
- `read_states`: the last read message for each user and channel.

Database migrations are automatically executed at startup.

Messages are persisted before real-time events are published. Read states are updated atomically to prevent concurrent requests from moving the read position backwards.

## Interservice Communication

- **HTTP:** the Community Service verifies channel permissions before messaging operations.
- **gRPC:** message creation and deletion events are sent to the Community Service, which distributes them through Redis Pub/Sub and WebSocket connections.

Internal requests are authenticated using a shared `INTERNAL_SERVICE_TOKEN`.

## Running the Service

From the project root, configure the `.env` file as described in the main README, then run:

```bash
docker compose up -d --build chat_service
```

The service is available at `http://localhost:8083`.

To inspect its logs:

```bash
docker compose logs -f chat_service
```

## Known Limitations

- Real-time event publication is best-effort and does not guarantee delivery.
- The current deployment uses a single PostgreSQL instance.
- Message history pagination is implemented in the API but not exposed in the frontend.

Future improvements include reliable event delivery, database replication and horizontal scaling.
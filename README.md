# Mario Chat

Mario Chat is a community messaging application inspired by Discord and the Mario universe. Users can create communities, join channels, exchange messages in real time and customize their profiles.

## Features

- User registration, authentication and profile management.
- Predefined profile avatars.
- Public and private communities.
- Community invitations and member management.
- Role-based permissions and restricted channels.
- Real-time messaging and message deletion.
- Typing indicators and member presence.
- Unread message counters and read states.

## Technology Stack

| Component | Technology |
|---|---|
| Frontend | Angular, TypeScript |
| Backend | Rust, Axum, Tokio |
| Database | PostgreSQL 16 |
| Real-time infrastructure | Redis 7, WebSocket |
| Internal communication | REST, gRPC |
| Authentication | JWT RS256, Argon2 |
| API Gateway | Traefik |
| Deployment | Docker Compose, Nginx |

## Architecture

The backend is divided into three microservices:

- **Auth Service:** authentication, token management and user profiles.
- **Community Service:** communities, channels, memberships, permissions, presence and WebSocket connections.
- **Chat Service:** message persistence, message history, deletion and read states.

Each service owns a separate logical PostgreSQL database. Redis manages temporary real-time data and event distribution. Traefik routes incoming requests to the appropriate service.

## Installation

### Prerequisites

- Git
- Docker Engine or Docker Desktop
- Docker Compose
- OpenSSL

Windows users can execute the environment setup commands using Git Bash.

### Clone the repository

```bash
git clone https://github.com/lucas-torrecillos/mario_chat.git
cd mario_chat
```

### Configure the environment

For a fresh installation only, run the following commands from the project root. Do not overwrite an existing working `.env`.

```bash
cp .env.example .env

mkdir -p secrets/jwt

openssl genpkey -algorithm RSA \
    -pkeyopt rsa_keygen_bits:2048 \
    -out secrets/jwt/private.pem

openssl rsa -in secrets/jwt/private.pem \
    -pubout -out secrets/jwt/public.pem
```

Remove the placeholder JWT keys and internal service token from the environment file, then insert the generated values:

```bash
sed -i '/^JWT_PRIVATE_KEY_PEM=/d; /^JWT_PUBLIC_KEY_PEM=/d; /^INTERNAL_SERVICE_TOKEN=/d' .env

printf '\nJWT_PRIVATE_KEY_PEM="%s"\n' "$(awk '{sub(/\r$/, ""); printf "%s\\n", $0}' secrets/jwt/private.pem)" >> .env

printf 'JWT_PUBLIC_KEY_PEM="%s"\n' "$(awk '{sub(/\r$/, ""); printf "%s\\n", $0}' secrets/jwt/public.pem)" >> .env

printf 'INTERNAL_SERVICE_TOKEN=%s\n' "$(openssl rand -hex 32)" >> .env
```

The `.env` file and generated private keys must never be committed.

The default database credentials are intended for local development only.

### Build and start the application

```bash
docker compose config --quiet

docker compose build auth_service
docker compose build community_service
docker compose build chat_service
docker compose build frontend

docker compose up -d --no-build
```

Building services separately reduces memory consumption on development machines.

Check the container status:

```bash
docker compose ps -a
```

PostgreSQL databases and SQL migrations are initialized automatically.

### Access the application

| Service | Address |
|---|---|
| Mario Chat | http://localhost:8080 |
| Traefik dashboard | http://localhost:8090 |
| Auth Service | http://localhost:8081 |
| Community Service | http://localhost:8082 |
| Chat Service | http://localhost:8083 |

### Stop the application

```bash
docker compose down
```

Database volumes are preserved when stopping the application.

## Development

To run the Angular development server while the backend is running:

```bash
cd front
npm ci
npm start
```

The development server is available at http://localhost:4200.

To build the frontend locally:

```bash
npm run build
```

To update the containerized frontend:

```bash
docker compose up -d --build --no-deps frontend
```

## Security

- Password hashing using Argon2.
- Asymmetric JWT signatures.
- Service-side authorization and role-based permissions.
- Shared authentication token for internal HTTP and gRPC communication.
- Separate database credentials for each microservice.
- Public user profiles exclude private account information.

## Consistency and Availability

Messages are persisted in PostgreSQL before real-time publication. Presence and typing indicators use ephemeral data and eventual consistency.

The current Docker Compose deployment is designed for local development and demonstration. Production deployment would require replicated infrastructure, TLS, stronger secret management, distributed observability and reliable event delivery.

## Known Limitations

- No automatic WebSocket reconnection.
- Message history pagination is available through the backend but is not exposed in the interface.
- User profiles are cached for the lifetime of the chat component.
- Redis Pub/Sub does not guarantee durable event delivery.
- The current deployment contains single points of failure.

## Version Control

The project uses Git and Conventional Commits. The frontend and backend are maintained in a single repository.
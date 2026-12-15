# `auth_service` — Identity & Authentication Service

The **`auth_service`** microservice manages user identity, authentication (registration, login, token refresh), and user profile management within the **Mario Chat** ecosystem.

Built with **Rust**, **Axum**, and **SQLx**, it acts as a centralized Identity Provider (IdP) by issuing asymmetric `RS256` JWTs that downstream microservices (`community_service`, `chat_service`) can verify statelessly without additional network round-trips.

---

## Architecture & Security

* **Dedicated Database (`identity_db`)**: An isolated PostgreSQL database containing the `users` table (credentials, password hashes, profile metadata) and `refresh_tokens` table (session tracking, rotation, and revocation).
* **Password Hashing**: Uses **Argon2id** with cryptographically random salts via the `argon2` crate.
* **JWT Authentication (`RS256`)**:
  * **Access Token**: Short-lived (15 minutes by default), signed with an RSA private key (`JWT_PRIVATE_KEY`), and passed via the `Authorization: Bearer <token>` header.
  * **Refresh Token**: Long-lived (7 days by default), stored in PostgreSQL as a **SHA-256** hash, and delivered via a secure `HttpOnly` cookie (`refresh_token`) with automatic token rotation upon every refresh.
* **Rate Limiting & CORS**: Distributed rate limiting powered by **Redis** (strictly enforced on `/login` and `/register` to mitigate brute-force attacks) alongside configurable CORS policies.
* **Observability**: Exports distributed traces and metrics via **OpenTelemetry** (`shared_telemetry`).

---

## Configuration (Environment Variables)

| Variable | Description | Example / Default |
| :--- | :--- | :--- |
| `SERVER_PORT` | HTTP listening port for the service | `8081` |
| `DATABASE_URL` | PostgreSQL connection string for `identity_db` | `postgres://user:pass@postgres:5432/identity_db` |
| `REDIS_URL` | Redis connection string (rate limiting) | `redis://redis:6379` |
| `JWT_PRIVATE_KEY` | PEM-encoded RSA private key for signing tokens | `-----BEGIN PRIVATE KEY-----...` |
| `JWT_PUBLIC_KEY` | Corresponding PEM-encoded RSA public key | `-----BEGIN PUBLIC KEY-----...` |
| `ACCESS_TOKEN_EXPIRY_SECS` | Access token lifetime in seconds | `900` (15 min) |
| `REFRESH_TOKEN_EXPIRY_DAYS` | Refresh token lifetime in days | `7` |
| `COOKIE_SECURE` | Sets the `Secure` flag on cookies (requires HTTPS) | `false` (dev) / `true` (prod) |
| `CORS_ALLOWED_ORIGINS` | Comma-separated list of allowed origins | `http://localhost:4200` |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | OpenTelemetry collector endpoint (optional) | `http://otel-collector:4317` |

---

## REST API Reference

In Docker/production environments, Traefik routes requests prefixed with `/api/auth` to this service.

### 1. Health Check
* **`GET /health`**
  * **Description**: Verifies service availability and database connectivity.
  * **Response (`200 OK`)**: `{"status": "ok"}`

### 2. Authentication

* **`POST /register`**
  * **Description**: Registers a new user account, issues an access token, and sets the `refresh_token` `HttpOnly` cookie.
  * **Request Body (JSON)**:
    ```json
    {
      "username": "mario",
      "email": "mario@mushroom.kingdom",
      "password": "SuperSecretPassword123!"
    }
    ```
  * **Response (`201 Created`)**:
    ```json
    {
      "access_token": "eyJhbGciOiJSUzI1Ni...",
      "user": {
        "id": "uuid",
        "username": "mario",
        "email": "mario@mushroom.kingdom",
        "avatar_url": null,
        "custom_status": null
      }
    }
    ```

* **`POST /login`**
  * **Description**: Authenticates an existing user using their email and password.
  * **Request Body (JSON)**:
    ```json
    {
      "email": "mario@mushroom.kingdom",
      "password": "SuperSecretPassword123!"
    }
    ```
  * **Response (`200 OK`)**: Same payload as `/register` (includes `Set-Cookie: refresh_token=...; HttpOnly; SameSite=Strict`).

* **`POST /refresh`**
  * **Description**: Exchanges a valid `refresh_token` (read from the `HttpOnly` cookie) for a new `access_token` and rotates the refresh token in the database.
  * **Response (`200 OK`)**: `{"access_token": "eyJhbGciOiJSUzI1Ni..."}`
  * **Errors**: `401 Unauthorized` if the cookie is missing, expired, or revoked.

* **`POST /logout`**
  * **Description**: Revokes the current `refresh_token` in the database and clears the client cookie.
  * **Response (`204 No Content`)**

### 3. User Profile Management

* **`GET /me`** *(Protected — requires `Bearer <token>`)*
  * **Description**: Retrieves the full profile of the currently authenticated user.
  * **Response (`200 OK`)**: User object (`id`, `username`, `email`, `avatar_url`, `custom_status`, `created_at`).

* **`PATCH /me`** *(Protected — requires `Bearer <token>`)*
  * **Description**: Updates the authenticated user's profile fields (username, avatar URL, or custom status).
  * **Request Body (JSON, all fields optional)**:
    ```json
    {
      "username": "SuperMario",
      "avatar_url": "[https://example.com/mario.png](https://example.com/mario.png)",
      "custom_status": "Saving the princess"
    }
    ```
  * **Response (`200 OK`)**: Updated user object.

* **`GET /users/{user_id}`** *(Protected — requires `Bearer <token>`)*
  * **Description**: Retrieves the profile of a specific user by their UUID.
  * **Path Parameters**: `user_id` (UUID of the target user)
  * **Response (`200 OK`)**:
    ```json
    {
      "id": "550e8400-e29b-41d4-a716-446655440000",
      "username": "mario",
      "email": "mario@mushroom.kingdom",
      "avatar_url": "[https://example.com/mario.png](https://example.com/mario.png)",
      "custom_status": "Saving the princess",
      "created_at": "2026-01-15T10:30:00Z"
    }
    ```
  * **Errors**:
    * `401 Unauthorized` if the `Bearer` token is missing or invalid.
    * `404 Not Found` if no user matches the given `user_id`.

---

## Development & Testing

### Database Migrations
SQL migrations are located in `back/auth_service/migrations/` and run automatically on service startup via `sqlx::migrate!()`.

### Running Locally
From the `back/` workspace directory:
```bash
# Generate a local RSA keypair for development if needed
openssl genpkey -algorithm RSA -out private.pem -pkeyopt rsa_keygen_bits:2048
openssl rsa -pubout -in private.pem -out public.pem

# Start the service
cargo run -p auth_service

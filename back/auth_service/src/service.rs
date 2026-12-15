use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use chrono::{Duration, Utc};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use rand::RngExt;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;


use crate::error::AuthError;
use crate::model::{PublicUser, User, UserProfile};
use crate::state::AppState;

#[derive(Debug, Serialize, Deserialize)]
pub struct AccessTokenClaims {
    pub sub: Uuid,
    pub username: String,
    pub iss: String,
    pub aud: String,
    pub exp: usize,
    pub iat: usize,
}

#[derive(Debug, Serialize)]
pub struct AuthTokensResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub user: PublicUser,
}

#[derive(Clone)]
pub struct AuthService {
    state: AppState,
}

impl AuthService {
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    pub async fn register(
        &self,
        email: &str,
        username: &str,
        password: &str,
        avatar_key: Option<&str>,
    ) -> Result<AuthTokensResponse, AuthError> {
        let email = email.trim().to_lowercase();
        let username = username.trim();

        validate_email(&email)?;
        validate_username(username)?;
        validate_password(password)?;

        let avatar = avatar_key
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("mario_default");

        let password_hash = hash_password(password)?;
        let user = self
            .state
            .repo
            .create_user(&email, username, &password_hash, avatar)
            .await?;

        self.issue_session_tokens(&user).await
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
    ) -> Result<AuthTokensResponse, AuthError> {
        let email = email.trim().to_lowercase();
        if email.is_empty() || password.is_empty() {
            return Err(AuthError::InvalidCredentials);
        }

        self.check_login_rate_limit(&email).await?;

        let user_opt = self.state.repo.find_user_by_email(&email).await?;
        let Some(user) = user_opt else {
            self.record_failed_login(&email).await;
            return Err(AuthError::InvalidCredentials);
        };

        if !verify_password(password, &user.password_hash)? {
            self.record_failed_login(&email).await;
            return Err(AuthError::InvalidCredentials);
        }

        self.clear_failed_login(&email).await;
        self.issue_session_tokens(&user).await
    }

    pub async fn refresh(&self, raw_refresh_token: &str) -> Result<AuthTokensResponse, AuthError> {
        let raw_refresh_token = raw_refresh_token.trim();
        if raw_refresh_token.is_empty() {
            return Err(AuthError::Unauthorized);
        }

        let token_hash = hash_token(raw_refresh_token);
        let stored = self
            .state
            .repo
            .find_valid_refresh_token(&token_hash)
            .await?
            .ok_or(AuthError::Unauthorized)?;

        self.state.repo.revoke_refresh_token_by_id(stored.id).await?;

        let user = self
            .state
            .repo
            .find_user_by_id(stored.user_id)
            .await?
            .ok_or(AuthError::Unauthorized)?;

        self.issue_session_tokens(&user).await
    }

    pub async fn logout(&self, raw_refresh_token: &str) -> Result<(), AuthError> {
        let raw_refresh_token = raw_refresh_token.trim();
        if raw_refresh_token.is_empty() {
            return Ok(());
        }

        let token_hash = hash_token(raw_refresh_token);
        self.state
            .repo
            .revoke_refresh_token_by_hash(&token_hash)
            .await?;
        Ok(())
    }

    pub async fn get_me(&self, user_id: Uuid) -> Result<PublicUser, AuthError> {
        let user = self
            .state
            .repo
            .find_user_by_id(user_id)
            .await?
            .ok_or(AuthError::NotFound)?;
        Ok(PublicUser::from(user))
    }

    //Retrieve a user's public profile
    pub async fn get_profile(&self, user_id: Uuid) -> Result<UserProfile, AuthError> {
        let user = self
            .state
            .repo
            .find_user_by_id(user_id)
            .await?
            .ok_or(AuthError::NotFound)?;

        Ok(UserProfile {
            id: user.id,
            username: user.username,
            avatar_key: user.avatar_key,
        })
    }

    pub async fn update_me(
        &self,
        user_id: Uuid,
        username: Option<&str>,
        avatar_key: Option<&str>,
    ) -> Result<PublicUser, AuthError> {
        let cleaned_username = match username {
            Some(u) => {
                let u = u.trim();
                validate_username(u)?;
                Some(u)
            }
            None => None,
        };

        let cleaned_avatar = match avatar_key {
            Some(a) => {
                let a = a.trim();
                if a.is_empty() || a.len() > 100 {
                    return Err(AuthError::BadRequest("invalid avatar_key".to_string()));
                }
                Some(a)
            }
            None => None,
        };

        let user = self
            .state
            .repo
            .update_user_profile(user_id, cleaned_username, cleaned_avatar)
            .await?;

        Ok(PublicUser::from(user))
    }

    async fn issue_session_tokens(&self, user: &User) -> Result<AuthTokensResponse, AuthError> {
        let now = Utc::now();
        let exp_dt = now + Duration::seconds(self.state.config.access_token_ttl_secs);

        let claims = AccessTokenClaims {
            sub: user.id,
            username: user.username.clone(),
            iss: self.state.config.jwt_issuer.clone(),
            aud: self.state.config.jwt_audience.clone(),
            iat: now.timestamp() as usize,
            exp: exp_dt.timestamp() as usize,
        };

        let encoding_key = EncodingKey::from_rsa_pem(self.state.config.jwt_private_key_pem.as_bytes())
            .or_else(|_| EncodingKey::from_ec_pem(self.state.config.jwt_private_key_pem.as_bytes()))
            .map_err(|err| {
                tracing::error!(error = ?err, "failed to parse JWT private key");
                AuthError::Internal
            })?;

        let access_token = encode(&Header::new(Algorithm::RS256), &claims, &encoding_key).map_err(|err| {
            tracing::error!(error = ?err, "failed to sign JWT access token");
            AuthError::Internal
        })?;

        let raw_refresh = generate_random_token();
        let refresh_hash = hash_token(&raw_refresh);
        let refresh_expires_at = now + Duration::days(self.state.config.refresh_token_ttl_days);

        self.state
            .repo
            .store_refresh_token(user.id, &refresh_hash, refresh_expires_at)
            .await?;

        Ok(AuthTokensResponse {
            access_token,
            refresh_token: raw_refresh,
            token_type: "Bearer",
            expires_in: self.state.config.access_token_ttl_secs,
            user: PublicUser::from(user.clone()),
        })
    }

    async fn check_login_rate_limit(&self, email: &str) -> Result<(), AuthError> {
        let mut conn = match self.state.redis.get_multiplexed_async_connection().await {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(error = ?err, "redis unavailable for login rate limit");
                return Ok(());
            }
        };

        let key = format!("auth:login_attempts:{email}");
        let attempts: Option<u32> = conn.get(&key).await.unwrap_or(None);
        if attempts.unwrap_or(0) >= self.state.config.login_max_attempts {
            return Err(AuthError::RateLimited);
        }
        Ok(())
    }

    async fn record_failed_login(&self, email: &str) {
        let Ok(mut conn) = self.state.redis.get_multiplexed_async_connection().await else {
            return;
        };
        let key = format!("auth:login_attempts:{email}");
        let count: Result<u32, _> = conn.incr(&key, 1).await;
        if let Ok(1) = count {
            let _: Result<(), _> = conn.expire(&key, self.state.config.login_window_secs as i64).await;
        }
    }

    async fn clear_failed_login(&self, email: &str) {
        let Ok(mut conn) = self.state.redis.get_multiplexed_async_connection().await else {
            return;
        };
        let key = format!("auth:login_attempts:{email}");
        let _: Result<(), _> = conn.del(&key).await;
    }
}

fn hash_password(password: &str) -> Result<String, AuthError> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|err| {
            tracing::error!(error = ?err, "argon2 hashing failed");
            AuthError::Internal
        })?
        .to_string();
    Ok(hash)
}

fn verify_password(password: &str, password_hash: &str) -> Result<bool, AuthError> {
    let parsed_hash = PasswordHash::new(password_hash).map_err(|err| {
        tracing::error!(error = ?err, "invalid stored password hash format");
        AuthError::Internal
    })?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}

fn generate_random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}


fn hash_token(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn validate_email(email: &str) -> Result<(), AuthError> {
    if email.is_empty() || email.len() > 255 || !email.contains('@') || !email.contains('.') {
        return Err(AuthError::BadRequest("invalid email".to_string()));
    }
    Ok(())
}

fn validate_username(username: &str) -> Result<(), AuthError> {
    if username.len() < 3 || username.len() > 50 {
        return Err(AuthError::BadRequest(
            "username must be between 3 and 50 characters".to_string(),
        ));
    }
    Ok(())
}

fn validate_password(password: &str) -> Result<(), AuthError> {
    if password.len() < 8 || password.len() > 128 {
        return Err(AuthError::BadRequest(
            "password must be between 8 and 128 characters".to_string(),
        ));
    }
    Ok(())
}

use std::env;
use std::error::Error;

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub jwt_public_key_pem: String,
    pub jwt_issuer: String,
    pub jwt_audience: String,
}

impl Config {
    pub fn from_env() -> Result<Self, Box<dyn Error>> {
        let host = match env::var("HOST") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "0.0.0.0".to_string(),
            Err(error) => return Err(error.into()),
        };

        let port = match env::var("PORT") {
            Ok(value) => value.parse::<u16>()?,
            Err(env::VarError::NotPresent) => 8082,
            Err(error) => return Err(error.into()),
        };

        let database_url = env::var("DATABASE_URL")?;

        let jwt_public_key_pem = env::var("JWT_PUBLIC_KEY_PEM")?;

        let jwt_issuer = match env::var("JWT_ISSUER") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "mario-chat-auth".to_string(),
            Err(error) => return Err(error.into()),
        };

        let jwt_audience = match env::var("JWT_AUDIENCE") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "mario-chat-services".to_string(),
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            host,
            port,
            database_url,
            jwt_public_key_pem,
            jwt_issuer,
            jwt_audience,
        })
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

use std::env;
use std::error::Error;

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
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

        let jwt_secret = match env::var("JWT_DEV_SECRET") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "change_me_local_dev_jwt_secret".to_string(),
            Err(error) => return Err(error.into()),
        };

        let jwt_issuer = match env::var("JWT_ISSUER") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "mario-chat-auth".to_string(),
            Err(error) => return Err(error.into()),
        };

        let jwt_audience = match env::var("JWT_AUDIENCE") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "mario-chat".to_string(),
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            host,
            port,
            database_url,
            jwt_secret,
            jwt_issuer,
            jwt_audience,
        })
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

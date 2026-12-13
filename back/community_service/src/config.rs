use std::env;
use std::error::Error;

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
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

        Ok(Self {
            host,
            port,
            database_url,
        })
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

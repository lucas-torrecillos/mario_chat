use std::env;
use std::error::Error;

pub struct Config {
    pub host: String,
    pub port: u16, //Only to save a 4-digit number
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
            Err(env::VarError::NotPresent) => 8083,
            Err(error) => return Err(error.into()),
        };

        Ok(Self { host, port })
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}
use std::env;
use std::error::Error;

pub struct Config {
    pub host: String,                  //Host address
    pub port: u16,                     //Only to save a 4-digit number
    pub database_url: String,          //Database URL
    pub otlp_endpoint: Option<String>, //Telemetry endpoint
}
/* Model for a parameter
- Ok
- Default
- Error
*/

impl Config {
    pub fn from_env() -> Result<Self, Box<dyn Error>> {
        //Host init
        let host = match env::var("HOST") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "0.0.0.0".to_string(), //Default host
            Err(error) => return Err(error.into()),
        };
        //Port init
        let port = match env::var("PORT") {
            Ok(value) => value.parse::<u16>()?,
            Err(env::VarError::NotPresent) => 8083, //Default port
            Err(error) => return Err(error.into()),
        };

        //Database URL init
        let database_url = match env::var("DATABASE_URL") {
            Ok(value) => value,
            //Without default init as it just can't work without one set
            Err(error) => return Err(error.into()),
        };

        //OpenTelemetry collector endpoint init
        let otlp_endpoint = match env::var("OTEL_EXPORTER_OTLP_ENDPOINT") {
            Ok(value) if !value.trim().is_empty() => Some(value),
            Ok(_) => None,
            Err(env::VarError::NotPresent) => None,
            Err(error) => return Err(error.into()),
        };

        Ok(Self {
            host,
            port,
            database_url,
            otlp_endpoint,
        })
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

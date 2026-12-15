use std::env;
use std::error::Error;

pub struct Config {
    pub host: String,                  //Host address
    pub port: u16,                     //Only to save a 4-digit number
    pub database_url: String,          //Database URL
    pub otlp_endpoint: Option<String>, //Telemetry endpoint

    //JWT auth
    pub jwt_public_key_pem: String,
    pub jwt_issuer: String,
    pub jwt_audience: String,
    //Community Service
    pub community_service_url: String,
    //Realtime Service
    pub realtime_service_url: String,
    pub internal_service_token: String,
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

        //JWT public key import
        let jwt_public_key_pem = env::var("JWT_PUBLIC_KEY_PEM")?;
        //JWT issuer import
        let jwt_issuer = match env::var("JWT_ISSUER") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "mario-chat-auth".to_string(),
            Err(error) => return Err(error.into()),
        };

        //JWT audience import
        let jwt_audience = match env::var("JWT_AUDIENCE") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "mario-chat-services".to_string(),
            Err(error) => return Err(error.into()),
        };

        //Community Service URL
        let community_service_url = match env::var("COMMUNITY_SERVICE_URL") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "http://127.0.0.1:8082".to_string(),
            Err(error) => return Err(error.into()),
        };

        //Realtime Service URL
        let realtime_service_url = match env::var("REALTIME_SERVICE_URL") {
            Ok(value) => value,
            Err(env::VarError::NotPresent) => "http://127.0.0.1:50051".to_string(),
            Err(error) => return Err(error.into()),
        };

        //Internal service token
        let internal_service_token = env::var("INTERNAL_SERVICE_TOKEN")?;
        if internal_service_token.trim().is_empty() {
            return Err("Internal service token cannot be empty".into());
        }

        Ok(Self {
            host,
            port,
            database_url,
            otlp_endpoint,
            jwt_public_key_pem,
            jwt_issuer,
            jwt_audience,
            community_service_url,
            realtime_service_url,
            internal_service_token,
        })
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

use shared_contracts::RealtimeEvent;
use shared_contracts::proto::realtime::v1::{PublishEventRequest, publish_event_request::Target};
use tonic::Request;
use uuid::Uuid;

use crate::state::AppState;

//Publish an event to a specific channel
pub async fn publish_event(
    state: &AppState, //gRPC Client access
    channel_id: Uuid, //Channel
    event_type: &str, //Event type
    event: RealtimeEvent,
) -> Result<(), String> {
    //Serialize the event
    let payload_json = match serde_json::to_vec(&event) {
        Ok(payload) => payload,
        Err(error) => return Err(error.to_string()),
    };
    //Create the gRPC request
    let request = PublishEventRequest {
        target: Some(Target::ChannelId(channel_id.to_string())),
        event_type: event_type.to_string(),
        payload_json,
        trace_parent: String::new(),
    };
    //Add internal authentication metadata
    let mut request = Request::new(request);
    let token = match state.internal_service_token.parse() {
        Ok(token) => token,
        Err(_) => return Err("Invalid internal service token".to_string()),
    };
    request.metadata_mut().insert("x-internal-token", token);
    //Retrieve the shared gRPC client
    let mut client = state.realtime_client.clone();
    //Publish the event
    match client.publish_event(request).await {
        Ok(response) => {
            if response.into_inner().delivered {
                Ok(())
            } else {
                Err("Event delivery failed".to_string())
            }
        }
        Err(error) => Err(error.to_string()),
    }
}

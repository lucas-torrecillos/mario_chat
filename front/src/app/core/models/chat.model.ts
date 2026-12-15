import {ChannelType, ChannelVisibility} from "./community.model";

//Message returned by the Chat Service
export interface Message {
    id: string;
    channel_id: string;
    author_id: string;
    content: string;
    created_at: string;
    deleted_at: string | null;
}

//Request to create a message
export interface CreateMessageRequest {
    content: string;
}

//Read state of a user
export interface ReadState {
    user_id: string;
    channel_id: string;
    last_read_message_id: string;
    updated_at: string;
}

//Request to update the read state
export interface UpdateReadStateRequest {
    message_id: string;
}

//Number of unread messages
export interface UnreadCountResponse {
    unread_count: number;
}

//Request to update a community
export interface UpdateCommunityRequest {
    name?: string;
    description?: string;
    icon_key?: string;
    is_public?: boolean;
}

//Request to update a channel
export interface UpdateChannelRequest {
    name?: string;
    channel_type?: ChannelType;
    visibility?: ChannelVisibility;
    position?: number;
}
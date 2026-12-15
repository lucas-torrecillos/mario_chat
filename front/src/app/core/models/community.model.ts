//Community roles
export type CommunityRole = 'owner' | 'moderator' | 'member';

//Channel configuration
export type ChannelType = 'discussion' | 'announcement';
export type ChannelVisibility = 'standard' | 'moderator_only';

//Community returned by the Community Service
export interface Community {
    id: string;
    name: string;
    description: string;
    icon_key: string;
    is_public: boolean;
    invite_code: string | null;
    owner_id: string;
    member_count: number;
    created_at: string;
    updated_at: string;
}

//Invitation code returned by the Community Service
export interface InviteCodeResponse {
    community_id: string;
    invite_code: string;
}

//Paginated community directory
export interface PaginatedCommunitiesResponse {
    items: Community[];
    next_cursor: string | null;
}

//Community channel
export interface Channel {
    id: string;
    community_id: string;
    name: string;
    channel_type: ChannelType;
    visibility: ChannelVisibility;
    position: number;
    created_at: string;
    updated_at: string;
}

//Community member
export interface Member {
    community_id: string;
    user_id: string;
    role: CommunityRole;
    joined_at: string;
}

//Request to create a community
export interface CreateCommunityRequest {
    name: string;
    description?: string;
    icon_key?: string;
    is_public?: boolean;
}

//Request to create a channel
export interface CreateChannelRequest {
    name: string;
    channel_type?: ChannelType;
    visibility?: ChannelVisibility;
    position?: number;
}

export class UpdateChannelRequest {
}

export interface MemberPresence {
    user_id: string;
    status: 'ONLINE' | 'IDLE' | 'DND' | 'OFFLINE';
    updated_at: string;
}
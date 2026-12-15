use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;


use crate::model::{
    ChannelRow, ChannelType, ChannelVisibility, CommunityRole, CommunityRow, MemberRow,
};

#[derive(Debug, Deserialize)]
pub struct CreateCommunityRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub icon_key: Option<String>,
    #[serde(default = "default_true")]
    pub is_public: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct UpdateCommunityRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub icon_key: Option<String>,
    pub is_public: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct DirectoryQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CommunityResponse {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub icon_key: String,
    pub is_public: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invite_code: Option<String>,
    pub owner_id: Uuid,
    pub member_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<CommunityRole>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<CommunityRow> for CommunityResponse {
    fn from(row: CommunityRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            description: row.description,
            icon_key: row.icon_key,
            is_public: row.is_public,
            invite_code: row.invite_code,
            owner_id: row.owner_id,
            member_count: row.member_count,
            role: None,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PaginatedCommunitiesResponse {
    pub items: Vec<CommunityResponse>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MemberResponse {
    pub community_id: Uuid,
    pub user_id: Uuid,
    pub role: CommunityRole,
    pub joined_at: DateTime<Utc>,
}

impl From<MemberRow> for MemberResponse {
    fn from(row: MemberRow) -> Self {
        Self {
            community_id: row.community_id,
            user_id: row.user_id,
            role: row.role,
            joined_at: row.joined_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct InviteCodeResponse {
    pub community_id: Uuid,
    pub invite_code: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateMemberRoleRequest {
    pub role: CommunityRole,
}

#[derive(Debug, Deserialize)]
pub struct CreateChannelRequest {
    pub name: String,
    #[serde(default = "default_channel_type")]
    pub channel_type: ChannelType,
    #[serde(default = "default_channel_visibility")]
    pub visibility: ChannelVisibility,
    pub position: Option<i32>,
}

fn default_channel_type() -> ChannelType {
    ChannelType::Discussion
}

fn default_channel_visibility() -> ChannelVisibility {
    ChannelVisibility::Standard
}

#[derive(Debug, Deserialize)]
pub struct UpdateChannelRequest {
    pub name: Option<String>,
    pub channel_type: Option<ChannelType>,
    pub visibility: Option<ChannelVisibility>,
    pub position: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct ChannelResponse {
    pub id: Uuid,
    pub community_id: Uuid,
    pub name: String,
    pub channel_type: ChannelType,
    pub visibility: ChannelVisibility,
    pub position: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<ChannelRow> for ChannelResponse {
    fn from(row: ChannelRow) -> Self {
        Self {
            id: row.id,
            community_id: row.community_id,
            name: row.name,
            channel_type: row.channel_type,
            visibility: row.visibility,
            position: row.position,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ChannelPermissionsResponse {
    pub community_id: Uuid,
    pub channel_id: Uuid,
    pub user_id: Uuid,
    pub is_member: bool,
    pub role: Option<CommunityRole>,
    pub can_read: bool,
    pub can_post: bool,
    pub can_moderate_messages: bool,
}

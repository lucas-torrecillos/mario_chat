use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::{ChannelResponse, CreateChannelRequest, UpdateChannelRequest};
use crate::error::AppError;
use crate::model::CommunityRole;
use crate::repository::{channel_repo, community_repo, member_repo};

fn validate_channel_name(raw: &str) -> Result<String, AppError> {
    let name = raw.trim().to_lowercase();
    let len = name.len();
    let valid_chars = name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');

    if !(1..=64).contains(&len)
        || !valid_chars
        || name.starts_with('-')
        || name.ends_with('-')
    {
        return Err(AppError::BadRequest(
            "Channel name must be 1..64 lowercase alphanumeric or hyphen characters".to_string(),
        ));
    }

    Ok(name)
}

async fn require_staff(
    pool: &PgPool,
    community_id: Uuid,
    actor_id: Uuid,
) -> Result<CommunityRole, AppError> {
    let member = member_repo::get_member(pool, community_id, actor_id)
        .await?
        .ok_or_else(|| AppError::Forbidden("Not a member of this community".to_string()))?;

    if member.role == CommunityRole::Member {
        return Err(AppError::Forbidden(
            "Only owners or moderators can manage channels".to_string(),
        ));
    }

    Ok(member.role)
}

pub async fn create(
    pool: &PgPool,
    community_id: Uuid,
    actor_id: Uuid,
    req: CreateChannelRequest,
) -> Result<ChannelResponse, AppError> {
    let _ = community_repo::get_by_id(pool, community_id).await?;
    require_staff(pool, community_id, actor_id).await?;

    let name = validate_channel_name(&req.name)?;
    let position = req.position.unwrap_or(0);

    let row = channel_repo::create_channel(
        pool,
        community_id,
        &name,
        req.channel_type,
        req.visibility,
        position,
    )
    .await?;

    Ok(row.into())
}

pub async fn list_for_community(
    pool: &PgPool,
    community_id: Uuid,
    actor_id: Uuid,
) -> Result<Vec<ChannelResponse>, AppError> {
    let _ = community_repo::get_by_id(pool, community_id).await?;

    let member = member_repo::get_member(pool, community_id, actor_id)
        .await?
        .ok_or_else(|| AppError::Forbidden("Not a member of this community".to_string()))?;

    let include_moderator_only = member.role != CommunityRole::Member;
    let rows = channel_repo::list_channels(pool, community_id, include_moderator_only).await?;

    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn update(
    pool: &PgPool,
    channel_id: Uuid,
    actor_id: Uuid,
    req: UpdateChannelRequest,
) -> Result<ChannelResponse, AppError> {
    let existing = channel_repo::get_by_id(pool, channel_id).await?;
    require_staff(pool, existing.community_id, actor_id).await?;

    let name = req.name.as_deref().map(validate_channel_name).transpose()?;

    let updated = channel_repo::update_channel(
        pool,
        channel_id,
        name.as_deref(),
        req.channel_type,
        req.visibility,
        req.position,
    )
    .await?;

    Ok(updated.into())
}

pub async fn delete(pool: &PgPool, channel_id: Uuid, actor_id: Uuid) -> Result<(), AppError> {
    let existing = channel_repo::get_by_id(pool, channel_id).await?;
    require_staff(pool, existing.community_id, actor_id).await?;

    channel_repo::soft_delete_channel(pool, channel_id).await
}

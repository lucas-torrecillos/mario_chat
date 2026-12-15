use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::{
    CommunityResponse, CreateCommunityRequest, DirectoryQuery, PaginatedCommunitiesResponse,
    UpdateCommunityRequest,
};
use crate::error::AppError;
use crate::model::{CommunityRole, CommunityRow};
use crate::repository::community_repo;

fn validate_name(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if !(2..=100).contains(&trimmed.chars().count()) {
        return Err(AppError::BadRequest(
            "Community name must be between 2 and 100 characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_description(description: &str) -> Result<String, AppError> {
    if description.chars().count() > 1000 {
        return Err(AppError::BadRequest(
            "Community description must be at most 1000 characters".to_string(),
        ));
    }
    Ok(description.to_string())
}

fn generate_invite_code() -> String {
    let raw = Uuid::new_v4().simple().to_string();
    raw[..8].to_uppercase()
}

fn parse_cursor(raw: &str) -> Result<(DateTime<Utc>, Uuid), AppError> {
    let (ts_part, id_part) = raw
        .split_once('|')
        .ok_or_else(|| AppError::BadRequest("Invalid pagination cursor".to_string()))?;

    let ts = DateTime::parse_from_rfc3339(ts_part)
        .map_err(|_| AppError::BadRequest("Invalid cursor timestamp".to_string()))?
        .with_timezone(&Utc);
    let id = Uuid::parse_str(id_part)
        .map_err(|_| AppError::BadRequest("Invalid cursor id".to_string()))?;

    Ok((ts, id))
}

async fn to_response(
    pool: &PgPool,
    row: CommunityRow,
    requester_id: Option<Uuid>,
    allow_invite_code: bool,
) -> Result<CommunityResponse, AppError> {
    let mut response: CommunityResponse = row.clone().into();
    response.invite_code = None;

    if allow_invite_code && !row.is_public {
        if let Some(uid) = requester_id {
            let is_privileged = if row.owner_id == uid {
                true
            } else {
                let role: Option<CommunityRole> = sqlx::query_scalar(
                    r#"
                    SELECT role
                    FROM community_members
                    WHERE community_id = $1 AND user_id = $2
                    "#,
                )
                .bind(row.id)
                .bind(uid)
                .fetch_optional(pool)
                .await?;

                matches!(role, Some(CommunityRole::Owner) | Some(CommunityRole::Moderator))
            };

            if is_privileged {
                response.invite_code = row.invite_code;
            }
        }
    }

    Ok(response)
}

pub async fn create(
    pool: &PgPool,
    owner_id: Uuid,
    req: CreateCommunityRequest,
) -> Result<CommunityResponse, AppError> {
    let name = validate_name(&req.name)?;
    let description = validate_description(&req.description)?;
    let icon_key = req.icon_key.unwrap_or_else(|| "mushroom".to_string());
    let invite_code = (!req.is_public).then(generate_invite_code);

    let row = community_repo::create_community(
        pool,
        owner_id,
        &name,
        &description,
        &icon_key,
        req.is_public,
        invite_code.as_deref(),
    )
    .await?;

    to_response(pool, row, Some(owner_id), true).await
}

pub async fn get_by_id(
    pool: &PgPool,
    community_id: Uuid,
    requester_id: Uuid,
) -> Result<CommunityResponse, AppError> {
    let row = community_repo::get_by_id_for_user(pool, community_id, Some(requester_id)).await?;
    to_response(pool, row, Some(requester_id), true).await
}

pub async fn list_user_communities(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<CommunityResponse>, AppError> {
    let rows = community_repo::list_user_communities(pool, user_id).await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(to_response(pool, row, Some(user_id), false).await?);
    }
    Ok(items)
}

pub async fn list_public_directory(
    pool: &PgPool,
    query: DirectoryQuery,
) -> Result<PaginatedCommunitiesResponse, AppError> {
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let cursor = query.cursor.as_deref().map(parse_cursor).transpose()?;

    let mut rows = community_repo::list_public_directory(pool, cursor, limit + 1).await?;
    let has_more = rows.len() as i64 > limit;
    if has_more {
        rows.truncate(limit as usize);
    }

    let next_cursor = if has_more {
        rows.last()
            .map(|last| format!("{}|{}", last.created_at.to_rfc3339(), last.id))
    } else {
        None
    };

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        items.push(to_response(pool, row, None, false).await?);
    }

    Ok(PaginatedCommunitiesResponse { items, next_cursor })
}

pub async fn update(
    pool: &PgPool,
    community_id: Uuid,
    actor_id: Uuid,
    req: UpdateCommunityRequest,
) -> Result<CommunityResponse, AppError> {
    let existing = community_repo::get_by_id(pool, community_id).await?;
    if existing.owner_id != actor_id {
        return Err(AppError::Forbidden(
            "Only the community owner can update community settings".to_string(),
        ));
    }

    let name = req.name.as_deref().map(validate_name).transpose()?;
    let description = req
        .description
        .as_deref()
        .map(validate_description)
        .transpose()?;

    let updated = community_repo::update_community(
        pool,
        community_id,
        name.as_deref(),
        description.as_deref(),
        req.icon_key.as_deref(),
        req.is_public,
    )
    .await?;

    to_response(pool, updated, Some(actor_id), true).await
}

pub async fn delete(pool: &PgPool, community_id: Uuid, actor_id: Uuid) -> Result<(), AppError> {
    let existing = community_repo::get_by_id(pool, community_id).await?;
    if existing.owner_id != actor_id {
        return Err(AppError::Forbidden(
            "Only the community owner can delete this community".to_string(),
        ));
    }

    community_repo::soft_delete_community(pool, community_id).await
}
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;
use crate::model::{ChannelRow, ChannelType, ChannelVisibility};

pub async fn create_channel(
    pool: &PgPool,
    community_id: Uuid,
    name: &str,
    channel_type: ChannelType,
    visibility: ChannelVisibility,
    position: i32,
) -> Result<ChannelRow, AppError> {
    let row = sqlx::query_as::<_, ChannelRow>(
        r#"
        INSERT INTO channels (community_id, name, channel_type, visibility, position)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id, community_id, name, channel_type, visibility, position, created_at, updated_at
        "#,
    )
    .bind(community_id)
    .bind(name)
    .bind(channel_type)
    .bind(visibility)
    .bind(position)
    .fetch_one(pool)
    .await
    .map_err(|err| match &err {
        sqlx::Error::Database(db_err) if db_err.code().as_deref() == Some("23505") => {
            AppError::Conflict("A channel with this name already exists in the community".to_string())
        }
        _ => AppError::from(err),
    })?;

    Ok(row)
}

pub async fn list_channels(
    pool: &PgPool,
    community_id: Uuid,
    include_moderator_only: bool,
) -> Result<Vec<ChannelRow>, AppError> {
    let rows = sqlx::query_as::<_, ChannelRow>(
        r#"
        SELECT id, community_id, name, channel_type, visibility, position, created_at, updated_at
        FROM channels
        WHERE community_id = $1
          AND deleted_at IS NULL
          AND ($2 OR visibility = 'standard')
        ORDER BY position ASC, created_at ASC
        "#,
    )
    .bind(community_id)
    .bind(include_moderator_only)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn get_by_id(pool: &PgPool, channel_id: Uuid) -> Result<ChannelRow, AppError> {
    sqlx::query_as::<_, ChannelRow>(
        r#"
        SELECT id, community_id, name, channel_type, visibility, position, created_at, updated_at
        FROM channels
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(channel_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Channel not found".to_string()))
}

pub async fn update_channel(
    pool: &PgPool,
    channel_id: Uuid,
    name: Option<&str>,
    channel_type: Option<ChannelType>,
    visibility: Option<ChannelVisibility>,
    position: Option<i32>,
) -> Result<ChannelRow, AppError> {
    let row = sqlx::query_as::<_, ChannelRow>(
        r#"
        UPDATE channels
        SET
            name = COALESCE($2, name),
            channel_type = COALESCE($3, channel_type),
            visibility = COALESCE($4, visibility),
            position = COALESCE($5, position),
            updated_at = now()
        WHERE id = $1 AND deleted_at IS NULL
        RETURNING id, community_id, name, channel_type, visibility, position, created_at, updated_at
        "#,
    )
    .bind(channel_id)
    .bind(name)
    .bind(channel_type)
    .bind(visibility)
    .bind(position)
    .fetch_optional(pool)
    .await
    .map_err(|err| match &err {
        sqlx::Error::Database(db_err) if db_err.code().as_deref() == Some("23505") => {
            AppError::Conflict("A channel with this name already exists in the community".to_string())
        }
        _ => AppError::from(err),
    })?
    .ok_or_else(|| AppError::NotFound("Channel not found".to_string()))?;

    Ok(row)
}

pub async fn soft_delete_channel(pool: &PgPool, channel_id: Uuid) -> Result<(), AppError> {
    let result = sqlx::query(
        r#"
        UPDATE channels
        SET deleted_at = now(), updated_at = now()
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(channel_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Channel not found".to_string()));
    }

    Ok(())
}

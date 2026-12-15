use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;
use crate::model::{CommunityRole, CommunityRow};

pub async fn create_community(
    pool: &PgPool,
    owner_id: Uuid,
    name: &str,
    description: &str,
    icon_key: &str,
    is_public: bool,
    invite_code: Option<&str>,
) -> Result<CommunityRow, AppError> {
    let mut tx = pool.begin().await?;

    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO communities (name, description, icon_key, is_public, invite_code, owner_id)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(name)
    .bind(description)
    .bind(icon_key)
    .bind(is_public)
    .bind(invite_code)
    .bind(owner_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO community_members (community_id, user_id, role)
        VALUES ($1, $2, $3)
        "#,
    )
    .bind(id)
    .bind(owner_id)
    .bind(CommunityRole::Owner)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO channels (community_id, name, channel_type, visibility, position)
        VALUES ($1, 'general', 'discussion', 'standard', 0)
        "#,
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    get_by_id(pool, id).await
}

pub async fn list_user_communities(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<CommunityRow>, AppError> {
    let rows = sqlx::query_as::<_, CommunityRow>(
        r#"
        SELECT
            c.id,
            c.name,
            c.description,
            c.icon_key,
            c.is_public,
            c.invite_code,
            c.owner_id,
            COUNT(cm_all.user_id) AS member_count,
            c.created_at,
            c.updated_at
        FROM communities c
        INNER JOIN community_members cm_user
            ON cm_user.community_id = c.id
           AND cm_user.user_id = $1
        LEFT JOIN community_members cm_all
            ON cm_all.community_id = c.id
        WHERE c.deleted_at IS NULL
        GROUP BY c.id, cm_user.joined_at
        ORDER BY cm_user.joined_at DESC, c.id DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn is_member(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
) -> Result<bool, AppError> {
    let exists: bool = sqlx::query_scalar(
        r#"
        SELECT EXISTS(
            SELECT 1
            FROM community_members
            WHERE community_id = $1 AND user_id = $2
        )
        "#,
    )
    .bind(community_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    Ok(exists)
}

pub async fn get_by_id_for_user(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Option<Uuid>,
) -> Result<CommunityRow, AppError> {
    let row = get_by_id(pool, community_id).await?;

    if !row.is_public {
        let Some(uid) = user_id else {
            return Err(AppError::Forbidden("Private community access denied".to_string()));
        };
        if row.owner_id != uid && !is_member(pool, community_id, uid).await? {
            return Err(AppError::Forbidden("Private community access denied".to_string()));
        }
    }

    Ok(row)
}

pub async fn get_by_id(pool: &PgPool, community_id: Uuid) -> Result<CommunityRow, AppError> {
    sqlx::query_as::<_, CommunityRow>(
        r#"
        SELECT
            c.id,
            c.name,
            c.description,
            c.icon_key,
            c.is_public,
            c.invite_code,
            c.owner_id,
            COUNT(cm.user_id) AS member_count,
            c.created_at,
            c.updated_at
        FROM communities c
        LEFT JOIN community_members cm ON cm.community_id = c.id
        WHERE c.id = $1 AND c.deleted_at IS NULL
        GROUP BY c.id
        "#,
    )
    .bind(community_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Community not found".to_string()))
}

pub async fn list_public_directory(
    pool: &PgPool,
    cursor: Option<(DateTime<Utc>, Uuid)>,
    limit: i64,
) -> Result<Vec<CommunityRow>, AppError> {
    let rows = match cursor {
        Some((cursor_ts, cursor_id)) => {
            sqlx::query_as::<_, CommunityRow>(
                r#"
                SELECT
                    c.id,
                    c.name,
                    c.description,
                    c.icon_key,
                    c.is_public,
                    c.invite_code,
                    c.owner_id,
                    COUNT(cm.user_id) AS member_count,
                    c.created_at,
                    c.updated_at
                FROM communities c
                LEFT JOIN community_members cm ON cm.community_id = c.id
                WHERE c.is_public = TRUE
                  AND c.deleted_at IS NULL
                  AND (c.created_at, c.id) < ($1, $2)
                GROUP BY c.id
                ORDER BY c.created_at DESC, c.id DESC
                LIMIT $3
                "#,
            )
            .bind(cursor_ts)
            .bind(cursor_id)
            .bind(limit)
            .fetch_all(pool)
            .await?
        }
        None => {
            sqlx::query_as::<_, CommunityRow>(
                r#"
                SELECT
                    c.id,
                    c.name,
                    c.description,
                    c.icon_key,
                    c.is_public,
                    c.invite_code,
                    c.owner_id,
                    COUNT(cm.user_id) AS member_count,
                    c.created_at,
                    c.updated_at
                FROM communities c
                LEFT JOIN community_members cm ON cm.community_id = c.id
                WHERE c.is_public = TRUE
                  AND c.deleted_at IS NULL
                GROUP BY c.id
                ORDER BY c.created_at DESC, c.id DESC
                LIMIT $1
                "#,
            )
            .bind(limit)
            .fetch_all(pool)
            .await?
        }
    };

    Ok(rows)
}

pub async fn update_community(
    pool: &PgPool,
    community_id: Uuid,
    name: Option<&str>,
    description: Option<&str>,
    icon_key: Option<&str>,
    is_public: Option<bool>,
) -> Result<CommunityRow, AppError> {
    sqlx::query(
        r#"
        UPDATE communities
        SET
            name = COALESCE($2, name),
            description = COALESCE($3, description),
            icon_key = COALESCE($4, icon_key),
            is_public = COALESCE($5, is_public),
            updated_at = now()
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(community_id)
    .bind(name)
    .bind(description)
    .bind(icon_key)
    .bind(is_public)
    .execute(pool)
    .await?;

    get_by_id(pool, community_id).await
}

pub async fn soft_delete_community(pool: &PgPool, community_id: Uuid) -> Result<(), AppError> {
    let result = sqlx::query(
        r#"
        UPDATE communities
        SET deleted_at = now(), updated_at = now()
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(community_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Community not found".to_string()));
    }

    Ok(())
}
pub async fn list_user_communities_with_role(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<UserCommunityRow>, AppError> {
    let rows = sqlx::query_as::<_, UserCommunityRow>(
        r#"
        SELECT
            c.id,
            c.name,
            c.description,
            c.icon_key,
            c.is_public,
            c.invite_code,
            c.owner_id,
            COUNT(cm_all.user_id) AS member_count,
            cm_user.role AS role,
            c.created_at,
            c.updated_at
        FROM communities c
        INNER JOIN community_members cm_user
            ON cm_user.community_id = c.id
           AND cm_user.user_id = $1
        LEFT JOIN community_members cm_all
            ON cm_all.community_id = c.id
        WHERE c.deleted_at IS NULL
        GROUP BY c.id, cm_user.role, cm_user.joined_at
        ORDER BY cm_user.joined_at DESC, c.id DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserCommunityRow {
    pub id: Uuid,
    pub name: String,
    pub description: String,
    pub icon_key: String,
    pub is_public: bool,
    pub invite_code: Option<String>,
    pub owner_id: Uuid,
    pub member_count: i64,
    pub role: CommunityRole,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

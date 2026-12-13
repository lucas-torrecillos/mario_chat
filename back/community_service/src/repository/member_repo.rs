use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;
use crate::model::{CommunityRole, MemberRow};

pub async fn get_member(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
) -> Result<Option<MemberRow>, AppError> {
    let row = sqlx::query_as::<_, MemberRow>(
        r#"
        SELECT community_id, user_id, role, joined_at
        FROM community_members
        WHERE community_id = $1 AND user_id = $2
        "#,
    )
    .bind(community_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(row)
}

pub async fn add_member(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
    role: CommunityRole,
) -> Result<MemberRow, AppError> {
    let row = sqlx::query_as::<_, MemberRow>(
        r#"
        INSERT INTO community_members (community_id, user_id, role)
        VALUES ($1, $2, $3)
        RETURNING community_id, user_id, role, joined_at
        "#,
    )
    .bind(community_id)
    .bind(user_id)
    .bind(role)
    .fetch_one(pool)
    .await?;

    Ok(row)
}

pub async fn remove_member(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
) -> Result<(), AppError> {
    let result = sqlx::query(
        r#"
        DELETE FROM community_members
        WHERE community_id = $1 AND user_id = $2
        "#,
    )
    .bind(community_id)
    .bind(user_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Membership not found".to_string()));
    }

    Ok(())
}

pub async fn list_members(pool: &PgPool, community_id: Uuid) -> Result<Vec<MemberRow>, AppError> {
    let rows = sqlx::query_as::<_, MemberRow>(
        r#"
        SELECT community_id, user_id, role, joined_at
        FROM community_members
        WHERE community_id = $1
        ORDER BY
            CASE role
                WHEN 'owner' THEN 0
                WHEN 'moderator' THEN 1
                ELSE 2
            END,
            joined_at ASC
        "#,
    )
    .bind(community_id)
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn find_community_id_by_invite_code(
    pool: &PgPool,
    invite_code: &str,
) -> Result<Option<Uuid>, AppError> {
    let id = sqlx::query_scalar::<_, Uuid>(
        r#"
        SELECT id
        FROM communities
        WHERE invite_code = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(invite_code)
    .fetch_optional(pool)
    .await?;

    Ok(id)
}

pub async fn update_member_role(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
    role: CommunityRole,
) -> Result<MemberRow, AppError> {
    let row = sqlx::query_as::<_, MemberRow>(
        r#"
        UPDATE community_members
        SET role = $3
        WHERE community_id = $1 AND user_id = $2
        RETURNING community_id, user_id, role, joined_at
        "#,
    )
    .bind(community_id)
    .bind(user_id)
    .bind(role)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Membership not found".to_string()))?;

    Ok(row)
}

pub async fn update_invite_code(
    pool: &PgPool,
    community_id: Uuid,
    new_code: &str,
) -> Result<(), AppError> {
    sqlx::query(
        r#"
        UPDATE communities
        SET invite_code = $2, updated_at = now()
        WHERE id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(community_id)
    .bind(new_code)
    .execute(pool)
    .await?;

    Ok(())
}

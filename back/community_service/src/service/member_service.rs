use sqlx::PgPool;
use uuid::Uuid;

use crate::dto::{InviteCodeResponse, MemberResponse};
use crate::error::AppError;
use crate::model::CommunityRole;
use crate::repository::{community_repo, member_repo};

fn generate_invite_code() -> String {
    let raw = Uuid::new_v4().simple().to_string();
    raw[..8].to_uppercase()
}

pub async fn join_public(
    pool: &PgPool,
    community_id: Uuid,
    user_id: Uuid,
) -> Result<MemberResponse, AppError> {
    let community = community_repo::get_by_id(pool, community_id).await?;
    if !community.is_public {
        return Err(AppError::Forbidden(
            "Private communities require an invitation code".to_string(),
        ));
    }

    if member_repo::get_member(pool, community_id, user_id)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(
            "User is already a member of this community".to_string(),
        ));
    }

    let member = member_repo::add_member(pool, community_id, user_id, CommunityRole::Member).await?;
    Ok(member.into())
}

pub async fn join_by_invite(
    pool: &PgPool,
    invite_code: &str,
    user_id: Uuid,
) -> Result<MemberResponse, AppError> {
    let normalized = invite_code.trim().to_uppercase();
    let community_id = member_repo::find_community_id_by_invite_code(pool, &normalized)
        .await?
        .ok_or_else(|| AppError::NotFound("Invalid invitation code".to_string()))?;

    if member_repo::get_member(pool, community_id, user_id)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict(
            "User is already a member of this community".to_string(),
        ));
    }

    let member = member_repo::add_member(pool, community_id, user_id, CommunityRole::Member).await?;
    Ok(member.into())
}

pub async fn leave(pool: &PgPool, community_id: Uuid, user_id: Uuid) -> Result<(), AppError> {
    let _ = community_repo::get_by_id(pool, community_id).await?;

    let member = member_repo::get_member(pool, community_id, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("User is not a member of this community".to_string()))?;

    if member.role == CommunityRole::Owner {
        return Err(AppError::BadRequest(
            "Community owner cannot leave without deleting the community".to_string(),
        ));
    }

    member_repo::remove_member(pool, community_id, user_id).await
}

pub async fn regenerate_invite(
    pool: &PgPool,
    community_id: Uuid,
    actor_id: Uuid,
) -> Result<InviteCodeResponse, AppError> {
    let _ = community_repo::get_by_id(pool, community_id).await?;

    let actor = member_repo::get_member(pool, community_id, actor_id)
        .await?
        .ok_or_else(|| AppError::Forbidden("Not a member of this community".to_string()))?;

    if actor.role == CommunityRole::Member {
        return Err(AppError::Forbidden(
            "Only owners or moderators can regenerate invitation codes".to_string(),
        ));
    }

    let new_code = generate_invite_code();
    member_repo::update_invite_code(pool, community_id, &new_code).await?;

    Ok(InviteCodeResponse {
        community_id,
        invite_code: new_code,
    })
}

pub async fn list_members(
    pool: &PgPool,
    community_id: Uuid,
    actor_id: Uuid,
) -> Result<Vec<MemberResponse>, AppError> {
    let _ = community_repo::get_by_id(pool, community_id).await?;

    if member_repo::get_member(pool, community_id, actor_id)
        .await?
        .is_none()
    {
        return Err(AppError::Forbidden(
            "Only community members can view the member list".to_string(),
        ));
    }

    let rows = member_repo::list_members(pool, community_id).await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn update_role(
    pool: &PgPool,
    community_id: Uuid,
    target_user_id: Uuid,
    actor_id: Uuid,
    new_role: CommunityRole,
) -> Result<MemberResponse, AppError> {
    let _ = community_repo::get_by_id(pool, community_id).await?;

    let actor = member_repo::get_member(pool, community_id, actor_id)
        .await?
        .ok_or_else(|| AppError::Forbidden("Not a member of this community".to_string()))?;

    if actor.role != CommunityRole::Owner {
        return Err(AppError::Forbidden(
            "Only the community owner can appoint or revoke moderators".to_string(),
        ));
    }

    if target_user_id == actor_id || new_role == CommunityRole::Owner {
        return Err(AppError::BadRequest(
            "Cannot assign or modify the owner role".to_string(),
        ));
    }

    let updated =
        member_repo::update_member_role(pool, community_id, target_user_id, new_role).await?;
    Ok(updated.into())
}

pub async fn kick_member(
    pool: &PgPool,
    community_id: Uuid,
    target_user_id: Uuid,
    actor_id: Uuid,
) -> Result<(), AppError> {
    let _ = community_repo::get_by_id(pool, community_id).await?;

    if target_user_id == actor_id {
        return Err(AppError::BadRequest(
            "Use the leave endpoint instead of kicking yourself".to_string(),
        ));
    }

    let actor = member_repo::get_member(pool, community_id, actor_id)
        .await?
        .ok_or_else(|| AppError::Forbidden("Not a member of this community".to_string()))?;

    let target = member_repo::get_member(pool, community_id, target_user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Target user is not a member".to_string()))?;

    match (actor.role, target.role) {
        (CommunityRole::Owner, CommunityRole::Moderator | CommunityRole::Member) => {}
        (CommunityRole::Moderator, CommunityRole::Member) => {}
        (CommunityRole::Moderator, _) => {
            return Err(AppError::Forbidden(
                "Moderators can only kick regular members".to_string(),
            ));
        }
        _ => {
            return Err(AppError::Forbidden(
                "Insufficient permissions to kick this member".to_string(),
            ));
        }
    }

    member_repo::remove_member(pool, community_id, target_user_id).await
}

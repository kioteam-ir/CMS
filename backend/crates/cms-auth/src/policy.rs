use cms_core::{Actor, CoreError, CoreResult, ExternalUserId, Permission};

/// Enforces that the caller holds a CMS administrator role.
pub fn require_admin(actor: &Actor) -> CoreResult<()> {
    if actor.is_admin {
        Ok(())
    } else {
        Err(CoreError::Forbidden(
            "administrator privileges required".into(),
        ))
    }
}

/// Enforces that the caller holds the specified CMS permission (or is an admin).
pub fn require_permission(actor: &Actor, permission: Permission) -> CoreResult<()> {
    if actor.can(permission) {
        Ok(())
    } else {
        Err(CoreError::Forbidden(format!(
            "missing required permission: {permission:?}"
        )))
    }
}

/// Enforces that the caller either owns the target resource or holds the override permission.
pub fn require_owner_or_permission(
    actor: &Actor,
    owner_id: &ExternalUserId,
    override_permission: Permission,
) -> CoreResult<()> {
    if actor.is_owner_of(owner_id) || actor.can(override_permission) {
        Ok(())
    } else {
        Err(CoreError::Forbidden(
            "you do not have permission to modify this resource".into(),
        ))
    }
}

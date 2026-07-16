//! RBAC (Role-Based Access Control) для StalkDB

use crate::error::{Result, StalkDBError};
use crate::security::UserId;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

/// ID роли
pub type RoleId = u64;

/// Роль
#[derive(Debug, Clone)]
pub struct Role {
    pub id: RoleId,
    pub name: String,
    pub permissions: HashSet<Permission>,
}

/// Разрешение
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    // Database permissions
    CreateDatabase,
    DropDatabase,
    AlterDatabase,
    
    // Table permissions
    CreateTable,
    DropTable,
    AlterTable,
    SelectTable,
    InsertTable,
    UpdateTable,
    DeleteTable,
    
    // Index permissions
    CreateIndex,
    DropIndex,
    
    // Full-text permissions
    CreateFullTextIndex,
    SearchFullTextIndex,
    
    // Key-value permissions
    GetKey,
    SetKey,
    DeleteKey,
    
    // Transaction permissions
    BeginTransaction,
    CommitTransaction,
    
    // Admin permissions
    Admin,
}

/// RBAC Manager - управляет ролями и разрешениями
pub struct RBACManager {
    roles: Arc<RwLock<HashMap<RoleId, Role>>>,
    user_roles: Arc<RwLock<HashMap<UserId, HashSet<RoleId>>>>,
    next_role_id: Arc<std::sync::atomic::AtomicU64>,
}

impl RBACManager {
    pub fn new() -> Self {
        Self {
            roles: Arc::new(RwLock::new(HashMap::new())),
            user_roles: Arc::new(RwLock::new(HashMap::new())),
            next_role_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        }
    }

    /// Создать роль
    pub fn create_role(
        &self,
        name: String,
        permissions: HashSet<Permission>,
    ) -> Result<RoleId> {
        let mut roles = self.roles.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("RBAC lock error: {}", e)
            )))?;
        
        // Проверяем что роль с таким именем не существует
        for role in roles.values() {
            if role.name == name {
                return Err(StalkDBError::InvalidArgument(
                    format!("Role '{}' already exists", name)
                ));
            }
        }
        
        let role_id = self.next_role_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let role = Role {
            id: role_id,
            name,
            permissions,
        };
        
        roles.insert(role_id, role);
        Ok(role_id)
    }

    /// Назначить роль пользователю
    pub fn assign_role(&self, user_id: UserId, role_id: RoleId) -> Result<()> {
        // Проверяем что роль существует
        let roles = self.roles.read()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("RBAC lock error: {}", e)
            )))?;
        
        if !roles.contains_key(&role_id) {
            return Err(StalkDBError::InvalidArgument(
                format!("Role {} not found", role_id)
            ));
        }
        
        drop(roles);
        
        // Добавляем роль пользователю
        let mut user_roles = self.user_roles.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("RBAC lock error: {}", e)
            )))?;
        
        user_roles.entry(user_id).or_insert_with(HashSet::new).insert(role_id);
        
        Ok(())
    }

    /// Отозвать роль у пользователя
    pub fn revoke_role(&self, user_id: UserId, role_id: RoleId) -> Result<()> {
        let mut user_roles = self.user_roles.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("RBAC lock error: {}", e)
            )))?;
        
        if let Some(roles) = user_roles.get_mut(&user_id) {
            roles.remove(&role_id);
            if roles.is_empty() {
                user_roles.remove(&user_id);
            }
        }
        
        Ok(())
    }

    /// Проверить есть ли у пользователя разрешение
    pub fn has_permission(&self, user_id: UserId, permission: Permission) -> bool {
        let user_roles = self.user_roles.read()
            .unwrap_or_else(|_| panic!("RBAC lock poisoned"));
        
        let role_ids = match user_roles.get(&user_id) {
            Some(ids) => ids,
            None => return false,
        };
        
        let roles = self.roles.read()
            .unwrap_or_else(|_| panic!("RBAC lock poisoned"));
        
        for role_id in role_ids {
            if let Some(role) = roles.get(role_id) {
                // Admin имеет все разрешения
                if role.permissions.contains(&Permission::Admin) {
                    return true;
                }
                
                if role.permissions.contains(&permission) {
                    return true;
                }
            }
        }
        
        false
    }

    /// Проверить разрешение (с ошибкой если нет)
    pub fn check_permission(&self, user_id: UserId, permission: Permission) -> Result<()> {
        if self.has_permission(user_id, permission) {
            Ok(())
        } else {
            Err(StalkDBError::Security(
                format!("User {} does not have permission {:?}", user_id, permission)
            ))
        }
    }

    /// Получить все разрешения пользователя
    pub fn get_user_permissions(&self, user_id: UserId) -> HashSet<Permission> {
        let user_roles = self.user_roles.read()
            .unwrap_or_else(|_| panic!("RBAC lock poisoned"));
        
        let role_ids = match user_roles.get(&user_id) {
            Some(ids) => ids.clone(),
            None => return HashSet::new(),
        };
        
        drop(user_roles);
        
        let roles = self.roles.read()
            .unwrap_or_else(|_| panic!("RBAC lock poisoned"));
        
        let mut permissions = HashSet::new();
        
        for role_id in role_ids {
            if let Some(role) = roles.get(&role_id) {
                if role.permissions.contains(&Permission::Admin) {
                    // Admin имеет все разрешения
                    return Permission::all();
                }
                permissions.extend(role.permissions.iter().cloned());
            }
        }
        
        permissions
    }
}

impl Permission {
    /// Получить все разрешения (для Admin)
    pub fn all() -> HashSet<Self> {
        [
            Permission::CreateDatabase,
            Permission::DropDatabase,
            Permission::AlterDatabase,
            Permission::CreateTable,
            Permission::DropTable,
            Permission::AlterTable,
            Permission::SelectTable,
            Permission::InsertTable,
            Permission::UpdateTable,
            Permission::DeleteTable,
            Permission::CreateIndex,
            Permission::DropIndex,
            Permission::CreateFullTextIndex,
            Permission::SearchFullTextIndex,
            Permission::GetKey,
            Permission::SetKey,
            Permission::DeleteKey,
            Permission::BeginTransaction,
            Permission::CommitTransaction,
            Permission::Admin,
        ].iter().cloned().collect()
    }
}

impl Default for RBACManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rbac_create_role() {
        let rbac = RBACManager::new();
        
        let mut permissions = HashSet::new();
        permissions.insert(Permission::CreateTable);
        permissions.insert(Permission::SelectTable);
        
        let role_id = rbac.create_role("developer".to_string(), permissions).unwrap();
        assert_eq!(role_id, 1);
    }

    #[test]
    fn test_rbac_assign_role() {
        let rbac = RBACManager::new();
        
        let mut permissions = HashSet::new();
        permissions.insert(Permission::CreateTable);
        
        let role_id = rbac.create_role("developer".to_string(), permissions).unwrap();
        rbac.assign_role(1, role_id).unwrap();
        
        assert!(rbac.has_permission(1, Permission::CreateTable));
        assert!(!rbac.has_permission(1, Permission::DropTable));
    }

    #[test]
    fn test_rbac_admin_permission() {
        let rbac = RBACManager::new();
        
        let mut permissions = HashSet::new();
        permissions.insert(Permission::Admin);
        
        let role_id = rbac.create_role("admin".to_string(), permissions).unwrap();
        rbac.assign_role(1, role_id).unwrap();
        
        // Admin должен иметь все разрешения
        assert!(rbac.has_permission(1, Permission::CreateTable));
        assert!(rbac.has_permission(1, Permission::DropTable));
        assert!(rbac.has_permission(1, Permission::Admin));
    }
}


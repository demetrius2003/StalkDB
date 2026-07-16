//! Security модуль для StalkDB

use crate::error::{Result, StalkDBError};
use chrono::{DateTime, Utc};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// ID пользователя
pub type UserId = u64;

/// JWT claims (HS256)
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct JwtClaims {
    /// Subject — user id
    sub: u64,
    exp: i64,
    iat: i64,
    /// Unique token id (session revocation / refresh)
    jti: String,
}

/// Пользователь
#[derive(Debug, Clone)]
pub struct User {
    pub id: UserId,
    pub username: String,
    pub password_hash: String,
    pub email: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_login: Option<DateTime<Utc>>,
    pub active: bool,
}

/// Сессия пользователя
#[derive(Debug, Clone)]
pub struct Session {
    pub token: String,
    pub user_id: UserId,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

/// Конфигурация аутентификации
#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub jwt_secret: String,
    pub jwt_expiration_seconds: i64,
    pub password_min_length: usize,
    pub require_email: bool,
    /// Стоимость (cost) для bcrypt (4-31, рекомендуется 10-12)
    pub bcrypt_cost: u32,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            jwt_secret: "default-secret-change-in-production".to_string(),
            jwt_expiration_seconds: 3600, // 1 час
            password_min_length: 8,
            require_email: false,
            bcrypt_cost: 10, // Рекомендуемое значение для баланса безопасности и производительности
        }
    }
}

/// Аутентификация пользователя
pub struct Authentication {
    users: Arc<RwLock<HashMap<String, User>>>,
    sessions: Arc<RwLock<HashMap<String, Session>>>,
    config: AuthConfig,
    next_user_id: Arc<std::sync::atomic::AtomicU64>,
}

impl Authentication {
    pub fn new(config: AuthConfig) -> Self {
        Self {
            users: Arc::new(RwLock::new(HashMap::new())),
            sessions: Arc::new(RwLock::new(HashMap::new())),
            config,
            next_user_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        }
    }

    /// Зарегистрировать нового пользователя
    pub fn register(
        &self,
        username: String,
        password: String,
        email: Option<String>,
    ) -> Result<User> {
        // Валидация
        if username.is_empty() {
            return Err(StalkDBError::InvalidArgument("Username cannot be empty".to_string()));
        }
        
        if password.len() < self.config.password_min_length {
            return Err(StalkDBError::InvalidArgument(
                format!("Password must be at least {} characters", self.config.password_min_length)
            ));
        }
        
        if self.config.require_email && email.is_none() {
            return Err(StalkDBError::InvalidArgument("Email is required".to_string()));
        }
        
        // Проверяем что пользователь не существует
        let mut users = self.users.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Auth lock error: {}", e)
            )))?;
        
        if users.contains_key(&username) {
            return Err(StalkDBError::InvalidArgument("Username already exists".to_string()));
        }
        
        // Хешируем пароль с использованием bcrypt
        let password_hash = Self::hash_password(&password, self.config.bcrypt_cost)?;
        
        // Создаём пользователя
        let user_id = self.next_user_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let user = User {
            id: user_id,
            username: username.clone(),
            password_hash,
            email,
            created_at: Utc::now(),
            last_login: None,
            active: true,
        };
        
        users.insert(username, user.clone());
        
        Ok(user)
    }

    /// Войти в систему
    pub fn login(&self, username: String, password: String) -> Result<Session> {
        let user_id = {
            let users = self.users.read()
                .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Auth lock error: {}", e)
                )))?;
            
            let user = users.get(&username)
                .ok_or_else(|| StalkDBError::Security("Invalid username or password".to_string()))?;
            
            if !user.active {
                return Err(StalkDBError::Security("User account is disabled".to_string()));
            }
            
            // Проверяем пароль
            if !Self::verify_password(&password, &user.password_hash)? {
                return Err(StalkDBError::Security("Invalid username or password".to_string()));
            }
            
            // Сохраняем user_id перед освобождением заимствования
            let user_id = user.id;
            drop(users);
            
            // Обновляем last_login
            {
                let mut users = self.users.write()
                    .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Auth lock error: {}", e)
                    )))?;
                if let Some(user) = users.get_mut(&username) {
                    user.last_login = Some(Utc::now());
                }
            }
            
            user_id
        };
        
        // Создаём сессию с JWT
        let (token, expires_at) = self.create_jwt(user_id)?;
        
        let session = Session {
            token: token.clone(),
            user_id,
            expires_at,
            created_at: Utc::now(),
        };
        
        let mut sessions = self.sessions.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Auth lock error: {}", e)
            )))?;
        
        sessions.insert(token, session.clone());
        
        Ok(session)
    }

    /// Выйти из системы
    pub fn logout(&self, token: &str) -> Result<()> {
        let mut sessions = self.sessions.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Auth lock error: {}", e)
            )))?;
        
        sessions.remove(token);
        Ok(())
    }

    /// Проверить токен (JWT + активная сессия для logout/revocation)
    pub fn verify_token(&self, token: &str) -> Result<UserId> {
        let user_id = self.validate_jwt(token)?;

        let sessions = self.sessions.read()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Auth lock error: {}", e)
            )))?;
        
        let session = sessions.get(token)
            .ok_or_else(|| StalkDBError::Security("Invalid token".to_string()))?;
        
        if session.expires_at < Utc::now() {
            return Err(StalkDBError::Security("Token expired".to_string()));
        }

        if session.user_id != user_id {
            return Err(StalkDBError::Security("Token subject mismatch".to_string()));
        }
        
        Ok(user_id)
    }

    /// Обновить токен
    pub fn refresh_token(&self, token: &str) -> Result<Session> {
        let user_id = self.verify_token(token)?;
        
        let (new_token, expires_at) = self.create_jwt(user_id)?;
        
        let session = Session {
            token: new_token.clone(),
            user_id,
            expires_at,
            created_at: Utc::now(),
        };
        
        let mut sessions = self.sessions.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Auth lock error: {}", e)
            )))?;
        
        sessions.remove(token);
        sessions.insert(new_token, session.clone());
        
        Ok(session)
    }

    /// Хешировать пароль с использованием bcrypt
    fn hash_password(password: &str, cost: u32) -> Result<String> {
        bcrypt::hash(password, cost)
            .map_err(|e| StalkDBError::Security(format!("Failed to hash password: {}", e)))
    }

    /// Проверить пароль
    fn verify_password(password: &str, hash: &str) -> Result<bool> {
        bcrypt::verify(password, hash)
            .map_err(|e| StalkDBError::Security(format!("Failed to verify password: {}", e)))
    }

    fn create_jwt(&self, user_id: UserId) -> Result<(String, DateTime<Utc>)> {
        let now = Utc::now();
        let expires_at = now + chrono::Duration::seconds(self.config.jwt_expiration_seconds);
        let claims = JwtClaims {
            sub: user_id,
            exp: expires_at.timestamp(),
            iat: now.timestamp(),
            jti: uuid::Uuid::new_v4().to_string(),
        };

        let token = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(self.config.jwt_secret.as_bytes()),
        )
        .map_err(|e| StalkDBError::Security(format!("Failed to create JWT: {e}")))?;

        Ok((token, expires_at))
    }

    fn validate_jwt(&self, token: &str) -> Result<UserId> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.validate_exp = true;

        let token_data = decode::<JwtClaims>(
            token,
            &DecodingKey::from_secret(self.config.jwt_secret.as_bytes()),
            &validation,
        )
        .map_err(|e| StalkDBError::Security(format!("Invalid JWT: {e}")))?;

        Ok(token_data.claims.sub)
    }
}

impl Default for Authentication {
    fn default() -> Self {
        Self::new(AuthConfig::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_authentication_register() {
        let auth = Authentication::new(AuthConfig::default());
        
        let user = auth.register(
            "testuser".to_string(),
            "password123".to_string(),
            Some("test@example.com".to_string()),
        ).unwrap();
        
        assert_eq!(user.username, "testuser");
        assert_eq!(user.id, 1);
    }

    #[test]
    fn test_authentication_login() {
        let auth = Authentication::new(AuthConfig::default());
        
        auth.register(
            "testuser".to_string(),
            "password123".to_string(),
            None,
        ).unwrap();
        
        let session = auth.login("testuser".to_string(), "password123".to_string()).unwrap();
        assert_eq!(session.user_id, 1);
        assert!(!session.token.is_empty());
        assert_eq!(session.token.matches('.').count(), 2, "expected JWT format");
    }

    #[test]
    fn test_authentication_verify_token() {
        let auth = Authentication::new(AuthConfig::default());
        
        auth.register(
            "testuser".to_string(),
            "password123".to_string(),
            None,
        ).unwrap();
        
        let session = auth.login("testuser".to_string(), "password123".to_string()).unwrap();
        let user_id = auth.verify_token(&session.token).unwrap();
        assert_eq!(user_id, 1);
    }

    #[test]
    fn test_jwt_rejected_after_logout() {
        let auth = Authentication::new(AuthConfig::default());
        auth.register("user".to_string(), "password123".to_string(), None).unwrap();
        let session = auth.login("user".to_string(), "password123".to_string()).unwrap();

        auth.logout(&session.token).unwrap();
        assert!(auth.verify_token(&session.token).is_err());
    }

    #[test]
    fn test_jwt_rejected_with_wrong_secret() {
        let auth = Authentication::new(AuthConfig::default());
        auth.register("user".to_string(), "password123".to_string(), None).unwrap();
        let session = auth.login("user".to_string(), "password123".to_string()).unwrap();

        let other = Authentication::new(AuthConfig {
            jwt_secret: "other-secret".to_string(),
            ..AuthConfig::default()
        });
        assert!(other.validate_jwt(&session.token).is_err());
    }

    #[test]
    fn test_jwt_claims_round_trip() {
        let auth = Authentication::new(AuthConfig::default());
        let (token, _) = auth.create_jwt(42).unwrap();
        assert_eq!(auth.validate_jwt(&token).unwrap(), 42);
    }
}

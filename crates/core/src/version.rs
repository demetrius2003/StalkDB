//! Система версионирования для StalkDB

use serde::{Serialize, Deserialize};
use std::fmt;

/// Версия StalkDB
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub pre_release: Option<String>,
    pub build_metadata: Option<String>,
}

impl Version {
    /// Создать новую версию
    pub fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
            pre_release: None,
            build_metadata: None,
        }
    }

    /// Создать версию с pre-release меткой
    pub fn with_pre_release(major: u32, minor: u32, patch: u32, pre_release: String) -> Self {
        Self {
            major,
            minor,
            patch,
            pre_release: Some(pre_release),
            build_metadata: None,
        }
    }

    /// Создать версию с build metadata
    pub fn with_build_metadata(
        major: u32,
        minor: u32,
        patch: u32,
        build_metadata: String,
    ) -> Self {
        Self {
            major,
            minor,
            patch,
            pre_release: None,
            build_metadata: Some(build_metadata),
        }
    }

    /// Парсить версию из строки (SemVer формат)
    pub fn parse(version_str: &str) -> Result<Self, VersionParseError> {
        // Формат: MAJOR.MINOR.PATCH[-PRE_RELEASE][+BUILD_METADATA]
        let parts: Vec<&str> = version_str.split('+').collect();
        let build_metadata = if parts.len() > 1 {
            Some(parts[1].to_string())
        } else {
            None
        };

        let version_part = parts[0];
        let parts: Vec<&str> = version_part.split('-').collect();
        let pre_release = if parts.len() > 1 {
            Some(parts[1].to_string())
        } else {
            None
        };

        let version_numbers: Vec<&str> = parts[0].split('.').collect();
        if version_numbers.len() != 3 {
            return Err(VersionParseError::InvalidFormat);
        }

        let major = version_numbers[0]
            .parse::<u32>()
            .map_err(|_| VersionParseError::InvalidFormat)?;
        let minor = version_numbers[1]
            .parse::<u32>()
            .map_err(|_| VersionParseError::InvalidFormat)?;
        let patch = version_numbers[2]
            .parse::<u32>()
            .map_err(|_| VersionParseError::InvalidFormat)?;

        Ok(Self {
            major,
            minor,
            patch,
            pre_release,
            build_metadata,
        })
    }

    /// Проверить, является ли версия стабильной (не pre-release)
    pub fn is_stable(&self) -> bool {
        self.pre_release.is_none()
    }

    /// Проверить совместимость версий (major версия должна совпадать)
    pub fn is_compatible_with(&self, other: &Version) -> bool {
        self.major == other.major
    }

    /// Получить следующую major версию
    pub fn next_major(&self) -> Self {
        Self::new(self.major + 1, 0, 0)
    }

    /// Получить следующую minor версию
    pub fn next_minor(&self) -> Self {
        Self::new(self.major, self.minor + 1, 0)
    }

    /// Получить следующую patch версию
    pub fn next_patch(&self) -> Self {
        Self::new(self.major, self.minor, self.patch + 1)
    }

    /// Получить версию для pre-release
    pub fn to_pre_release(&self, label: &str) -> Self {
        Self {
            major: self.major,
            minor: self.minor,
            patch: self.patch,
            pre_release: Some(label.to_string()),
            build_metadata: self.build_metadata.clone(),
        }
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if let Some(ref pre) = self.pre_release {
            write!(f, "-{}", pre)?;
        }
        if let Some(ref build) = self.build_metadata {
            write!(f, "+{}", build)?;
        }
        Ok(())
    }
}

/// Ошибка парсинга версии
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionParseError {
    InvalidFormat,
}

impl fmt::Display for VersionParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VersionParseError::InvalidFormat => {
                write!(f, "Invalid version format. Expected: MAJOR.MINOR.PATCH[-PRE][+BUILD]")
            }
        }
    }
}

impl std::error::Error for VersionParseError {}

/// Менеджер версий
pub struct VersionManager {
    current_version: Version,
}

impl VersionManager {
    /// Создать менеджер версий с текущей версией
    pub fn new(version: Version) -> Self {
        Self {
            current_version: version,
        }
    }

    /// Создать менеджер версий из строки
    pub fn parse(version_str: &str) -> Result<Self, VersionParseError> {
        Ok(Self::new(Version::parse(version_str)?))
    }

    /// Получить текущую версию
    pub fn current(&self) -> &Version {
        &self.current_version
    }

    /// Обновить версию
    pub fn update(&mut self, version: Version) {
        self.current_version = version;
    }

    /// Увеличить major версию
    pub fn bump_major(&mut self) {
        self.current_version = self.current_version.next_major();
    }

    /// Увеличить minor версию
    pub fn bump_minor(&mut self) {
        self.current_version = self.current_version.next_minor();
    }

    /// Увеличить patch версию
    pub fn bump_patch(&mut self) {
        self.current_version = self.current_version.next_patch();
    }

    /// Проверить совместимость с другой версией
    pub fn is_compatible_with(&self, other: &Version) -> bool {
        self.current_version.is_compatible_with(other)
    }
}

/// Информация о релизе
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: Version,
    pub release_date: String,
    pub release_notes: Vec<String>,
    pub breaking_changes: Vec<String>,
    pub new_features: Vec<String>,
    pub bug_fixes: Vec<String>,
    pub improvements: Vec<String>,
}

impl ReleaseInfo {
    /// Создать информацию о релизе
    pub fn new(version: Version) -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let date_str = format!("{}", now); // Упрощённый формат
        
        Self {
            version,
            release_date: date_str,
            release_notes: Vec::new(),
            breaking_changes: Vec::new(),
            new_features: Vec::new(),
            bug_fixes: Vec::new(),
            improvements: Vec::new(),
        }
    }

    /// Вывести информацию о релизе
    pub fn print(&self) {
        println!("=== Release {} ===", self.version);
        println!("Release Date: {}", self.release_date);
        println!();

        if !self.breaking_changes.is_empty() {
            println!("⚠️  BREAKING CHANGES:");
            for change in &self.breaking_changes {
                println!("  - {}", change);
            }
            println!();
        }

        if !self.new_features.is_empty() {
            println!("✨ NEW FEATURES:");
            for feature in &self.new_features {
                println!("  - {}", feature);
            }
            println!();
        }

        if !self.bug_fixes.is_empty() {
            println!("🐛 BUG FIXES:");
            for fix in &self.bug_fixes {
                println!("  - {}", fix);
            }
            println!();
        }

        if !self.improvements.is_empty() {
            println!("⚡ IMPROVEMENTS:");
            for improvement in &self.improvements {
                println!("  - {}", improvement);
            }
            println!();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_parse() {
        let v = Version::parse("1.2.3").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
        assert!(v.is_stable());
    }

    #[test]
    fn test_version_parse_with_pre_release() {
        let v = Version::parse("1.2.3-alpha").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
        assert_eq!(v.pre_release, Some("alpha".to_string()));
        assert!(!v.is_stable());
    }

    #[test]
    fn test_version_parse_with_build_metadata() {
        let v = Version::parse("1.2.3+abc123").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
        assert_eq!(v.build_metadata, Some("abc123".to_string()));
    }

    #[test]
    fn test_version_display() {
        let v = Version::new(1, 2, 3);
        assert_eq!(v.to_string(), "1.2.3");
    }

    #[test]
    fn test_version_compatibility() {
        let v1 = Version::new(1, 2, 3);
        let v2 = Version::new(1, 3, 0);
        assert!(v1.is_compatible_with(&v2));

        let v3 = Version::new(2, 0, 0);
        assert!(!v1.is_compatible_with(&v3));
    }

    #[test]
    fn test_version_bump() {
        let v = Version::new(1, 2, 3);
        assert_eq!(v.next_major(), Version::new(2, 0, 0));
        assert_eq!(v.next_minor(), Version::new(1, 3, 0));
        assert_eq!(v.next_patch(), Version::new(1, 2, 4));
    }

    #[test]
    fn test_version_manager() {
        let mut manager = VersionManager::new(Version::new(1, 2, 3));
        assert_eq!(manager.current().to_string(), "1.2.3");

        manager.bump_patch();
        assert_eq!(manager.current().to_string(), "1.2.4");

        manager.bump_minor();
        assert_eq!(manager.current().to_string(), "1.3.0");

        manager.bump_major();
        assert_eq!(manager.current().to_string(), "2.0.0");
    }
}


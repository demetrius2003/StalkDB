//! Тесты для релизных сборок StalkDB

#[cfg(test)]
mod release_tests {
    use std::process::Command;
    use std::path::Path;

    /// Проверить, что бинарник существует
    #[test]
    #[ignore] // Игнорируем в обычных тестах, запускаем только для релиза
    fn test_binary_exists() {
        let binary_path = if cfg!(target_os = "windows") {
            "release/stalkdb-server.exe"
        } else {
            "release/stalkdb-server"
        };

        assert!(
            Path::new(binary_path).exists(),
            "Binary not found: {}",
            binary_path
        );
    }

    /// Проверить версию бинарника
    #[test]
    #[ignore]
    fn test_binary_version() {
        let binary = if cfg!(target_os = "windows") {
            "release/stalkdb-server.exe"
        } else {
            "release/stalkdb-server"
        };

        if !Path::new(binary).exists() {
            return; // Пропускаем если бинарник не собран
        }

        let output = Command::new(binary)
            .arg("--version")
            .output()
            .expect("Failed to execute binary");

        assert!(
            output.status.success() || !output.stdout.is_empty(),
            "Version command failed"
        );
    }

    /// Проверить help команду
    #[test]
    #[ignore]
    fn test_binary_help() {
        let binary = if cfg!(target_os = "windows") {
            "release/stalkdb-server.exe"
        } else {
            "release/stalkdb-server"
        };

        if !Path::new(binary).exists() {
            return; // Пропускаем если бинарник не собран
        }

        let output = Command::new(binary)
            .arg("--help")
            .output()
            .expect("Failed to execute binary");

        assert!(
            output.status.success() || !output.stdout.is_empty(),
            "Help command failed"
        );
    }

    /// Проверить размер бинарника
    #[test]
    #[ignore]
    fn test_binary_size() {
        let binary = if cfg!(target_os = "windows") {
            "release/stalkdb-server.exe"
        } else {
            "release/stalkdb-server"
        };

        if !Path::new(binary).exists() {
            return; // Пропускаем если бинарник не собран
        }

        let metadata = std::fs::metadata(binary).expect("Failed to read metadata");
        let size_mb = metadata.len() / 1024 / 1024;

        // Проверяем, что бинарник не слишком большой (< 200 MB)
        assert!(
            size_mb < 200,
            "Binary is too large: {} MB",
            size_mb
        );
    }

    /// Проверить наличие документации
    #[test]
    #[ignore]
    fn test_documentation_exists() {
        let docs = vec!["release/README.md", "release/LICENSE", "release/CHANGELOG.md"];

        for doc in docs {
            assert!(
                Path::new(doc).exists(),
                "Documentation not found: {}",
                doc
            );
        }
    }

    /// Проверить содержимое README
    #[test]
    #[ignore]
    fn test_readme_content() {
        let readme_path = "release/README.md";
        
        if !Path::new(readme_path).exists() {
            return; // Пропускаем если README не найден
        }

        let content = std::fs::read_to_string(readme_path)
            .expect("Failed to read README");

        assert!(
            content.contains("StalkDB"),
            "README.md does not contain project name"
        );
    }
}


#!/bin/bash
# Скрипт для подготовки релиза StalkDB

set -e

# Цвета для вывода
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

# Функция для вывода сообщений
info() {
    echo -e "${GREEN}[INFO]${NC} $1"
}

warn() {
    echo -e "${YELLOW}[WARN]${NC} $1"
}

error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

# Проверка аргументов
if [ $# -lt 1 ]; then
    error "Usage: $0 <version> [major|minor|patch]"
    echo "Example: $0 1.2.3"
    echo "Example: $0 --bump patch"
    exit 1
fi

VERSION_TYPE=""
NEW_VERSION=""

if [ "$1" == "--bump" ]; then
    if [ $# -lt 2 ]; then
        error "Version type required: major, minor, or patch"
        exit 1
    fi
    VERSION_TYPE="$2"
else
    NEW_VERSION="$1"
fi

info "Starting release preparation for StalkDB..."

# Получить текущую версию из Cargo.toml
CURRENT_VERSION=$(grep -E '^version = ' Cargo.toml | head -1 | sed 's/version = "\(.*\)"/\1/')
info "Current version: $CURRENT_VERSION"

# Вычислить новую версию
if [ -n "$VERSION_TYPE" ]; then
    IFS='.' read -ra VERSION_PARTS <<< "$CURRENT_VERSION"
    MAJOR=${VERSION_PARTS[0]}
    MINOR=${VERSION_PARTS[1]}
    PATCH=${VERSION_PARTS[2]}

    case "$VERSION_TYPE" in
        major)
            MAJOR=$((MAJOR + 1))
            MINOR=0
            PATCH=0
            ;;
        minor)
            MINOR=$((MINOR + 1))
            PATCH=0
            ;;
        patch)
            PATCH=$((PATCH + 1))
            ;;
        *)
            error "Invalid version type: $VERSION_TYPE"
            exit 1
            ;;
    esac
    NEW_VERSION="$MAJOR.$MINOR.$PATCH"
fi

info "New version: $NEW_VERSION"

# Обновить версию в Cargo.toml
info "Updating version in Cargo.toml..."
sed -i.bak "s/^version = \".*\"/version = \"$NEW_VERSION\"/" Cargo.toml

# Обновить версию в каждом crate
for crate in crates/*/Cargo.toml; do
    if [ -f "$crate" ]; then
        info "Updating version in $crate..."
        sed -i.bak "s/^version = \".*\"/version = \"$NEW_VERSION\"/" "$crate"
    fi
done

# Запустить тесты
info "Running tests..."
cargo test --workspace || {
    error "Tests failed!"
    exit 1
}

# Проверить компиляцию
info "Building project..."
cargo build --release --workspace || {
    error "Build failed!"
    exit 1
}

# Создать CHANGELOG entry
info "Creating CHANGELOG entry..."
CHANGELOG_ENTRY="## [$NEW_VERSION] - $(date +%Y-%m-%d)

### Added
- 

### Changed
- 

### Fixed
- 

### Removed
- 
"

# Добавить в начало CHANGELOG.md
if [ -f CHANGELOG.md ]; then
    echo "$CHANGELOG_ENTRY" | cat - CHANGELOG.md > CHANGELOG.tmp && mv CHANGELOG.tmp CHANGELOG.md
else
    echo "$CHANGELOG_ENTRY" > CHANGELOG.md
fi

info "Release preparation complete!"
info "Version updated to: $NEW_VERSION"
info "Next steps:"
info "  1. Review CHANGELOG.md"
info "  2. Commit changes: git commit -am \"Release $NEW_VERSION\""
info "  3. Create tag: git tag -a v$NEW_VERSION -m \"Release $NEW_VERSION\""
info "  4. Push: git push && git push --tags"


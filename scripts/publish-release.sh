#!/bin/bash
# Скрипт для публикации релиза StalkDB

set -e

# Цвета для вывода
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

# Функции для вывода сообщений
info() {
    echo -e "${GREEN}[INFO]${NC} $1"
}

warn() {
    echo -e "${YELLOW}[WARN]${NC} $1"
}

error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

section() {
    echo -e "\n${BLUE}=== $1 ===${NC}"
}

# Проверка аргументов
if [ $# -lt 1 ]; then
    error "Usage: $0 <version> [--draft] [--prerelease]"
    echo "Example: $0 1.2.3"
    echo "Example: $0 1.2.3 --draft"
    echo "Example: $0 1.2.3-beta --prerelease"
    exit 1
fi

VERSION="$1"
DRAFT=false
PRERELEASE=false

# Парсинг аргументов
shift
while [[ $# -gt 0 ]]; do
    case $1 in
        --draft)
            DRAFT=true
            shift
            ;;
        --prerelease)
            PRERELEASE=true
            shift
            ;;
        *)
            error "Unknown option: $1"
            exit 1
            ;;
    esac
done

# Проверка наличия gh CLI
if ! command -v gh &> /dev/null; then
    error "GitHub CLI (gh) is not installed"
    error "Install it from: https://cli.github.com/"
    exit 1
fi

# Проверка авторизации
if ! gh auth status &> /dev/null; then
    error "Not authenticated with GitHub"
    error "Run: gh auth login"
    exit 1
fi

section "Release Information"
info "Version: $VERSION"
info "Draft: $DRAFT"
info "Prerelease: $PRERELEASE"

# Проверка наличия тега
TAG="v$VERSION"
if ! git rev-parse "$TAG" &> /dev/null; then
    error "Tag $TAG not found"
    error "Create tag first: git tag -a $TAG -m \"Release $VERSION\""
    exit 1
fi

info "Tag found: $TAG"

# Получить release notes из CHANGELOG
section "Extracting Release Notes"
RELEASE_NOTES=""
if [ -f "CHANGELOG.md" ]; then
    # Извлечь секцию для этой версии
    VERSION_PATTERN="## \\[$VERSION\\]"
    if grep -q "$VERSION_PATTERN" CHANGELOG.md; then
        # Извлечь от ## [version] до следующего ##
        RELEASE_NOTES=$(awk "/^## \\[$VERSION\\]/,/^## / {if (!/^## / || /^## \\[$VERSION\\]/) print}" CHANGELOG.md | sed '/^## \[/d')
        info "Release notes extracted from CHANGELOG.md"
    else
        warn "Version $VERSION not found in CHANGELOG.md"
        RELEASE_NOTES="Release $VERSION"
    fi
else
    warn "CHANGELOG.md not found"
    RELEASE_NOTES="Release $VERSION"
fi

# Проверка наличия артефактов
section "Checking Artifacts"
ARTIFACTS=()
if [ -f "release/stalkdb-linux-x86_64.tar.gz" ]; then
    ARTIFACTS+=("release/stalkdb-linux-x86_64.tar.gz")
    info "Found Linux artifact"
fi
if [ -f "release/stalkdb-windows-x86_64.zip" ]; then
    ARTIFACTS+=("release/stalkdb-windows-x86_64.zip")
    info "Found Windows artifact"
fi
if [ -f "release/stalkdb-macos-x86_64.tar.gz" ]; then
    ARTIFACTS+=("release/stalkdb-macos-x86_64.tar.gz")
    info "Found macOS artifact"
fi

if [ ${#ARTIFACTS[@]} -eq 0 ]; then
    warn "No artifacts found in release/ directory"
    warn "Artifacts will not be attached to release"
fi

# Создание GitHub Release
section "Creating GitHub Release"

GH_ARGS=(
    "release" "create" "$TAG"
    "--title" "StalkDB $VERSION"
    "--notes" "$RELEASE_NOTES"
)

if [ "$DRAFT" = true ]; then
    GH_ARGS+=("--draft")
fi

if [ "$PRERELEASE" = true ]; then
    GH_ARGS+=("--prerelease")
fi

# Добавить артефакты
for artifact in "${ARTIFACTS[@]}"; do
    GH_ARGS+=("$artifact")
done

info "Running: gh ${GH_ARGS[*]}"
gh "${GH_ARGS[@]}"

if [ $? -eq 0 ]; then
    info "✓ GitHub Release created successfully!"
    
    # Получить URL релиза
    RELEASE_URL=$(gh release view "$TAG" --json url -q .url 2>/dev/null || echo "")
    if [ -n "$RELEASE_URL" ]; then
        info "Release URL: $RELEASE_URL"
    fi
else
    error "Failed to create GitHub Release"
    exit 1
fi

# Публикация документации (если нужно)
section "Documentation"
info "Documentation is available in the repository:"
info "  - API Documentation: docs/api_documentation.md"
info "  - User Guide: docs/user_guide.md"
info "  - Architecture: docs/architecture.md"

# Итоги
section "Release Published"
info "✓ Release $VERSION has been published!"
info ""
info "Next steps:"
info "  1. Verify release at: https://github.com/your-org/StalkDB/releases/tag/$TAG"
if [ "$DRAFT" = false ]; then
    info "  2. Announce the release"
    info "  3. Update documentation if needed"
fi


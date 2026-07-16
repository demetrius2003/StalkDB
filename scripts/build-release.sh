#!/bin/bash
# Скрипт для сборки релизных версий StalkDB

set -e

# Цвета для вывода
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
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

# Проверка аргументов
TARGET="${1:-}"
if [ -z "$TARGET" ]; then
    # Определить целевую платформу автоматически
    case "$(uname -s)" in
        Linux*)
            TARGET="x86_64-unknown-linux-gnu"
            ;;
        Darwin*)
            TARGET="x86_64-apple-darwin"
            ;;
        MINGW*|MSYS*|CYGWIN*)
            TARGET="x86_64-pc-windows-msvc"
            ;;
        *)
            error "Unknown platform: $(uname -s)"
            exit 1
            ;;
    esac
    info "Auto-detected target: $TARGET"
fi

info "Building StalkDB release for target: $TARGET"

# Создать директорию для релиза
RELEASE_DIR="release"
rm -rf "$RELEASE_DIR"
mkdir -p "$RELEASE_DIR"

# Установить целевую платформу если нужно
if [ "$TARGET" != "$(rustc -vV | sed -n 's|host: ||p')" ]; then
    info "Installing target: $TARGET"
    rustup target add "$TARGET" || {
        error "Failed to install target: $TARGET"
        exit 1
    }
fi

# Собрать проект
info "Building project..."
cargo build --release --target "$TARGET" --workspace || {
    error "Build failed!"
    exit 1
}

# Копировать бинарники
info "Copying binaries..."
case "$TARGET" in
    *windows*)
        cp "target/$TARGET/release/stalkdb-server.exe" "$RELEASE_DIR/" 2>/dev/null || true
        ;;
    *)
        cp "target/$TARGET/release/stalkdb-server" "$RELEASE_DIR/" 2>/dev/null || true
        ;;
esac

# Копировать документацию
info "Copying documentation..."
cp README.md LICENSE CHANGELOG.md "$RELEASE_DIR/" 2>/dev/null || true

# Создать архив
info "Creating release package..."
case "$TARGET" in
    *windows*)
        ARCHIVE_NAME="stalkdb-${TARGET}.zip"
        cd "$RELEASE_DIR"
        zip -r "../$ARCHIVE_NAME" .
        cd ..
        ;;
    *)
        ARCHIVE_NAME="stalkdb-${TARGET}.tar.gz"
        tar -czf "$ARCHIVE_NAME" -C "$RELEASE_DIR" .
        ;;
esac

info "Release package created: $ARCHIVE_NAME"
info "Build complete!"


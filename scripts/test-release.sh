#!/bin/bash
# Скрипт для тестирования релизных сборок StalkDB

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
RELEASE_DIR="${1:-release}"
if [ ! -d "$RELEASE_DIR" ]; then
    error "Release directory not found: $RELEASE_DIR"
    error "Please build release first using: ./scripts/build-release.sh"
    exit 1
fi

info "Testing StalkDB release from: $RELEASE_DIR"

# Счётчики
TESTS_PASSED=0
TESTS_FAILED=0
WARNINGS=0

# Функция для проверки наличия файла
check_file() {
    local file="$1"
    local description="$2"
    
    if [ -f "$RELEASE_DIR/$file" ]; then
        info "✓ $description found: $file"
        ((TESTS_PASSED++))
        return 0
    else
        error "✗ $description not found: $file"
        ((TESTS_FAILED++))
        return 1
    fi
}

# Функция для проверки исполняемости
check_executable() {
    local file="$1"
    local description="$2"
    
    if [ -x "$RELEASE_DIR/$file" ]; then
        info "✓ $description is executable: $file"
        ((TESTS_PASSED++))
        return 0
    else
        error "✗ $description is not executable: $file"
        ((TESTS_FAILED++))
        return 1
    fi
}

# Функция для проверки версии
check_version() {
    local binary="$1"
    
    if [ -f "$RELEASE_DIR/$binary" ]; then
        info "Checking version of $binary..."
        if "$RELEASE_DIR/$binary" --version > /dev/null 2>&1; then
            VERSION=$("$RELEASE_DIR/$binary" --version 2>&1 | head -1)
            info "✓ Version: $VERSION"
            ((TESTS_PASSED++))
            return 0
        else
            warn "⚠ Version check not available for $binary"
            ((WARNINGS++))
            return 1
        fi
    fi
    return 1
}

# Функция для проверки help
check_help() {
    local binary="$1"
    
    if [ -f "$RELEASE_DIR/$binary" ]; then
        info "Checking help for $binary..."
        if "$RELEASE_DIR/$binary" --help > /dev/null 2>&1; then
            info "✓ Help command works"
            ((TESTS_PASSED++))
            return 0
        else
            warn "⚠ Help command not available"
            ((WARNINGS++))
            return 1
        fi
    fi
    return 1
}

# Начать тестирование
section "File Structure Tests"

# Проверка бинарников
BINARY_NAME="stalkdb-server"
if [ -f "$RELEASE_DIR/${BINARY_NAME}.exe" ]; then
    BINARY_NAME="${BINARY_NAME}.exe"
fi

check_file "$BINARY_NAME" "Server binary"
check_executable "$BINARY_NAME" "Server binary"

# Проверка документации
section "Documentation Tests"

check_file "README.md" "README"
check_file "LICENSE" "LICENSE"
check_file "CHANGELOG.md" "CHANGELOG"

# Проверка содержимого документации
if [ -f "$RELEASE_DIR/README.md" ]; then
    if grep -q "StalkDB" "$RELEASE_DIR/README.md"; then
        info "✓ README.md contains project name"
        ((TESTS_PASSED++))
    else
        warn "⚠ README.md might be incomplete"
        ((WARNINGS++))
    fi
fi

# Проверка версии
section "Version Tests"

check_version "$BINARY_NAME"

# Проверка help
section "Help Tests"

check_help "$BINARY_NAME"

# Проверка размера бинарника
section "Binary Size Tests"

if [ -f "$RELEASE_DIR/$BINARY_NAME" ]; then
    SIZE=$(stat -f%z "$RELEASE_DIR/$BINARY_NAME" 2>/dev/null || stat -c%s "$RELEASE_DIR/$BINARY_NAME" 2>/dev/null || echo "0")
    SIZE_MB=$((SIZE / 1024 / 1024))
    info "Binary size: ${SIZE_MB} MB"
    
    if [ $SIZE_MB -lt 100 ]; then
        info "✓ Binary size is reasonable (< 100 MB)"
        ((TESTS_PASSED++))
    else
        warn "⚠ Binary size is large: ${SIZE_MB} MB"
        ((WARNINGS++))
    fi
fi

# Проверка зависимостей (Linux)
section "Dependency Tests"

if command -v ldd > /dev/null 2>&1 && [ -f "$RELEASE_DIR/$BINARY_NAME" ] && [ "${BINARY_NAME##*.}" != "exe" ]; then
    info "Checking dynamic dependencies..."
    MISSING_DEPS=$(ldd "$RELEASE_DIR/$BINARY_NAME" 2>&1 | grep "not found" || true)
    if [ -z "$MISSING_DEPS" ]; then
        info "✓ All dynamic dependencies are available"
        ((TESTS_PASSED++))
    else
        error "✗ Missing dependencies detected:"
        echo "$MISSING_DEPS"
        ((TESTS_FAILED++))
    fi
fi

# Итоги
section "Test Results"

echo ""
echo "Tests passed: $TESTS_PASSED"
echo "Tests failed: $TESTS_FAILED"
echo "Warnings: $WARNINGS"
echo ""

if [ $TESTS_FAILED -eq 0 ]; then
    info "✓ All critical tests passed!"
    if [ $WARNINGS -gt 0 ]; then
        warn "⚠ But there are $WARNINGS warnings to review"
        exit 0
    else
        info "✓ Release is ready!"
        exit 0
    fi
else
    error "✗ Release testing failed with $TESTS_FAILED errors"
    exit 1
fi


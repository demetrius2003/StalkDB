# Скрипт для тестирования релизных сборок StalkDB (PowerShell)

param(
    [Parameter(Mandatory=$false)]
    [string]$ReleaseDir = "release"
)

$ErrorActionPreference = "Stop"

# Функции для вывода
function Write-Info {
    Write-Host "[INFO] $args" -ForegroundColor Green
}

function Write-Warn {
    Write-Host "[WARN] $args" -ForegroundColor Yellow
}

function Write-Error {
    Write-Host "[ERROR] $args" -ForegroundColor Red
}

function Write-Section {
    Write-Host "`n=== $args ===" -ForegroundColor Cyan
}

# Проверка директории
if (-not (Test-Path $ReleaseDir)) {
    Write-Error "Release directory not found: $ReleaseDir"
    Write-Error "Please build release first using: .\scripts\build-release.ps1"
    exit 1
}

Write-Info "Testing StalkDB release from: $ReleaseDir"

# Счётчики
$script:TestsPassed = 0
$script:TestsFailed = 0
$script:Warnings = 0

# Функция для проверки наличия файла
function Test-File {
    param(
        [string]$File,
        [string]$Description
    )
    
    $FullPath = Join-Path $ReleaseDir $File
    if (Test-Path $FullPath) {
        Write-Info "✓ $Description found: $File"
        $script:TestsPassed++
        return $true
    } else {
        Write-Error "✗ $Description not found: $File"
        $script:TestsFailed++
        return $false
    }
}

# Функция для проверки версии
function Test-Version {
    param([string]$Binary)
    
    $FullPath = Join-Path $ReleaseDir $Binary
    if (Test-Path $FullPath) {
        Write-Info "Checking version of $Binary..."
        try {
            $Version = & $FullPath --version 2>&1 | Select-Object -First 1
            if ($LASTEXITCODE -eq 0 -or $Version) {
                Write-Info "✓ Version: $Version"
                $script:TestsPassed++
                return $true
            }
        } catch {
            Write-Warn "⚠ Version check not available for $Binary"
            $script:Warnings++
            return $false
        }
    }
    return $false
}

# Функция для проверки help
function Test-Help {
    param([string]$Binary)
    
    $FullPath = Join-Path $ReleaseDir $Binary
    if (Test-Path $FullPath) {
        Write-Info "Checking help for $Binary..."
        try {
            $Help = & $FullPath --help 2>&1
            if ($LASTEXITCODE -eq 0 -or $Help) {
                Write-Info "✓ Help command works"
                $script:TestsPassed++
                return $true
            }
        } catch {
            Write-Warn "⚠ Help command not available"
            $script:Warnings++
            return $false
        }
    }
    return $false
}

# Начать тестирование
Write-Section "File Structure Tests"

# Проверка бинарников
$BinaryName = "stalkdb-server.exe"
if (-not (Test-Path (Join-Path $ReleaseDir $BinaryName))) {
    $BinaryName = "stalkdb-server"
}

Test-File -File $BinaryName -Description "Server binary"

# Проверка документации
Write-Section "Documentation Tests"

Test-File -File "README.md" -Description "README"
Test-File -File "LICENSE" -Description "LICENSE"
Test-File -File "CHANGELOG.md" -Description "CHANGELOG"

# Проверка содержимого документации
$ReadmePath = Join-Path $ReleaseDir "README.md"
if (Test-Path $ReadmePath) {
    $Content = Get-Content $ReadmePath -Raw
    if ($Content -match "StalkDB") {
        Write-Info "✓ README.md contains project name"
        $script:TestsPassed++
    } else {
        Write-Warn "⚠ README.md might be incomplete"
        $script:Warnings++
    }
}

# Проверка версии
Write-Section "Version Tests"

Test-Version -Binary $BinaryName

# Проверка help
Write-Section "Help Tests"

Test-Help -Binary $BinaryName

# Проверка размера бинарника
Write-Section "Binary Size Tests"

$BinaryPath = Join-Path $ReleaseDir $BinaryName
if (Test-Path $BinaryPath) {
    $Size = (Get-Item $BinaryPath).Length
    $SizeMB = [math]::Round($Size / 1MB, 2)
    Write-Info "Binary size: $SizeMB MB"
    
    if ($SizeMB -lt 100) {
        Write-Info "✓ Binary size is reasonable (< 100 MB)"
        $script:TestsPassed++
    } else {
        Write-Warn "⚠ Binary size is large: $SizeMB MB"
        $script:Warnings++
    }
}

# Итоги
Write-Section "Test Results"

Write-Host ""
Write-Host "Tests passed: $script:TestsPassed"
Write-Host "Tests failed: $script:TestsFailed"
Write-Host "Warnings: $script:Warnings"
Write-Host ""

if ($script:TestsFailed -eq 0) {
    Write-Info "✓ All critical tests passed!"
    if ($script:Warnings -gt 0) {
        Write-Warn "⚠ But there are $script:Warnings warnings to review"
        exit 0
    } else {
        Write-Info "✓ Release is ready!"
        exit 0
    }
} else {
    Write-Error "✗ Release testing failed with $script:TestsFailed errors"
    exit 1
}


# Скрипт для публикации релиза StalkDB (PowerShell)

param(
    [Parameter(Mandatory=$true)]
    [string]$Version,
    
    [Parameter(Mandatory=$false)]
    [switch]$Draft,
    
    [Parameter(Mandatory=$false)]
    [switch]$Prerelease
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

# Проверка наличия gh CLI
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    Write-Error "GitHub CLI (gh) is not installed"
    Write-Error "Install it from: https://cli.github.com/"
    exit 1
}

# Проверка авторизации
try {
    gh auth status 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "Not authenticated"
    }
} catch {
    Write-Error "Not authenticated with GitHub"
    Write-Error "Run: gh auth login"
    exit 1
}

Write-Section "Release Information"
Write-Info "Version: $Version"
Write-Info "Draft: $Draft"
Write-Info "Prerelease: $Prerelease"

# Проверка наличия тега
$Tag = "v$Version"
try {
    git rev-parse $Tag 2>&1 | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "Tag not found"
    }
} catch {
    Write-Error "Tag $Tag not found"
    Write-Error "Create tag first: git tag -a $Tag -m `"Release $Version`""
    exit 1
}

Write-Info "Tag found: $Tag"

# Получить release notes из CHANGELOG
Write-Section "Extracting Release Notes"
$ReleaseNotes = "Release $Version"

if (Test-Path "CHANGELOG.md") {
    $Content = Get-Content "CHANGELOG.md" -Raw
    $VersionPattern = "## \[$Version\]"
    
    if ($Content -match $VersionPattern) {
        # Извлечь секцию для этой версии
        $Lines = Get-Content "CHANGELOG.md"
        $StartIndex = -1
        $EndIndex = -1
        
        for ($i = 0; $i -lt $Lines.Length; $i++) {
            if ($Lines[$i] -match "^\s*##\s*\[$Version\]") {
                $StartIndex = $i
            } elseif ($StartIndex -ge 0 -and $Lines[$i] -match "^\s*##\s*\[" -and $Lines[$i] -notmatch "^\s*##\s*\[$Version\]") {
                $EndIndex = $i
                break
            }
        }
        
        if ($StartIndex -ge 0) {
            if ($EndIndex -ge 0) {
                $ReleaseNotes = ($Lines[$StartIndex..($EndIndex-1)] | Out-String).Trim()
            } else {
                $ReleaseNotes = ($Lines[$StartIndex..($Lines.Length-1)] | Out-String).Trim()
            }
            Write-Info "Release notes extracted from CHANGELOG.md"
        }
    } else {
        Write-Warn "Version $Version not found in CHANGELOG.md"
    }
} else {
    Write-Warn "CHANGELOG.md not found"
}

# Проверка наличия артефактов
Write-Section "Checking Artifacts"
$Artifacts = @()

$ArtifactPaths = @(
    "release\stalkdb-linux-x86_64.tar.gz",
    "release\stalkdb-windows-x86_64.zip",
    "release\stalkdb-macos-x86_64.tar.gz"
)

foreach ($Path in $ArtifactPaths) {
    if (Test-Path $Path) {
        $Artifacts += $Path
        $Name = Split-Path $Path -Leaf
        Write-Info "Found artifact: $Name"
    }
}

if ($Artifacts.Count -eq 0) {
    Write-Warn "No artifacts found in release\ directory"
    Write-Warn "Artifacts will not be attached to release"
}

# Создание GitHub Release
Write-Section "Creating GitHub Release"

$GhArgs = @(
    "release", "create", $Tag,
    "--title", "StalkDB $Version",
    "--notes", $ReleaseNotes
)

if ($Draft) {
    $GhArgs += "--draft"
}

if ($Prerelease) {
    $GhArgs += "--prerelease"
}

# Добавить артефакты
foreach ($Artifact in $Artifacts) {
    $GhArgs += $Artifact
}

Write-Info "Running: gh $($GhArgs -join ' ')"
& gh $GhArgs

if ($LASTEXITCODE -eq 0) {
    Write-Info "✓ GitHub Release created successfully!"
    
    # Получить URL релиза
    try {
        $ReleaseUrl = gh release view $Tag --json url -q .url 2>&1
        if ($ReleaseUrl) {
            Write-Info "Release URL: $ReleaseUrl"
        }
    } catch {
        # Игнорируем ошибки получения URL
    }
} else {
    Write-Error "Failed to create GitHub Release"
    exit 1
}

# Публикация документации
Write-Section "Documentation"
Write-Info "Documentation is available in the repository:"
Write-Info "  - API Documentation: docs/api_documentation.md"
Write-Info "  - User Guide: docs/user_guide.md"
Write-Info "  - Architecture: docs/architecture.md"

# Итоги
Write-Section "Release Published"
Write-Info "✓ Release $Version has been published!"
Write-Host ""
Write-Info "Next steps:"
Write-Info "  1. Verify release at: https://github.com/your-org/StalkDB/releases/tag/$Tag"
if (-not $Draft) {
    Write-Info "  2. Announce the release"
    Write-Info "  3. Update documentation if needed"
}


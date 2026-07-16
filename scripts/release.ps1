# Скрипт для подготовки релиза StalkDB (PowerShell)

param(
    [Parameter(Mandatory=$false)]
    [string]$Version = "",
    
    [Parameter(Mandatory=$false)]
    [ValidateSet("major", "minor", "patch")]
    [string]$Bump = ""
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

# Проверка аргументов
if ([string]::IsNullOrEmpty($Version) -and [string]::IsNullOrEmpty($Bump)) {
    Write-Error "Usage: .\release.ps1 -Version <version> OR .\release.ps1 -Bump <major|minor|patch>"
    Write-Host "Example: .\release.ps1 -Version 1.2.3"
    Write-Host "Example: .\release.ps1 -Bump patch"
    exit 1
}

Write-Info "Starting release preparation for StalkDB..."

# Получить текущую версию из Cargo.toml
$CargoToml = Get-Content "Cargo.toml" -Raw
$VersionMatch = [regex]::Match($CargoToml, 'version = "([^"]+)"')
if (-not $VersionMatch.Success) {
    Write-Error "Could not find version in Cargo.toml"
    exit 1
}

$CurrentVersion = $VersionMatch.Groups[1].Value
Write-Info "Current version: $CurrentVersion"

# Вычислить новую версию
if (-not [string]::IsNullOrEmpty($Bump)) {
    $VersionParts = $CurrentVersion.Split('.')
    $Major = [int]$VersionParts[0]
    $Minor = [int]$VersionParts[1]
    $Patch = [int]$VersionParts[2]
    
    switch ($Bump) {
        "major" {
            $Major++
            $Minor = 0
            $Patch = 0
        }
        "minor" {
            $Minor++
            $Patch = 0
        }
        "patch" {
            $Patch++
        }
    }
    
    $NewVersion = "$Major.$Minor.$Patch"
} else {
    $NewVersion = $Version
}

Write-Info "New version: $NewVersion"

# Обновить версию в Cargo.toml
Write-Info "Updating version in Cargo.toml..."
$CargoToml = $CargoToml -replace 'version = "[^"]+"', "version = `"$NewVersion`""
Set-Content "Cargo.toml" -Value $CargoToml -NoNewline

# Обновить версию в каждом crate
Get-ChildItem -Path "crates" -Directory | ForEach-Object {
    $CrateToml = Join-Path $_.FullName "Cargo.toml"
    if (Test-Path $CrateToml) {
        Write-Info "Updating version in $CrateToml..."
        $Content = Get-Content $CrateToml -Raw
        $Content = $Content -replace 'version = "[^"]+"', "version = `"$NewVersion`""
        Set-Content $CrateToml -Value $Content -NoNewline
    }
}

# Запустить тесты
Write-Info "Running tests..."
cargo test --workspace
if ($LASTEXITCODE -ne 0) {
    Write-Error "Tests failed!"
    exit 1
}

# Проверить компиляцию
Write-Info "Building project..."
cargo build --release --workspace
if ($LASTEXITCODE -ne 0) {
    Write-Error "Build failed!"
    exit 1
}

# Создать CHANGELOG entry
Write-Info "Creating CHANGELOG entry..."
$Date = Get-Date -Format "yyyy-MM-dd"
$ChangelogEntry = @"
## [$NewVersion] - $Date

### Added
- 

### Changed
- 

### Fixed
- 

### Removed
- 

"@

# Добавить в начало CHANGELOG.md
if (Test-Path "CHANGELOG.md") {
    $ExistingContent = Get-Content "CHANGELOG.md" -Raw
    $NewContent = $ChangelogEntry + $ExistingContent
    Set-Content "CHANGELOG.md" -Value $NewContent -NoNewline
} else {
    Set-Content "CHANGELOG.md" -Value $ChangelogEntry -NoNewline
}

Write-Info "Release preparation complete!"
Write-Info "Version updated to: $NewVersion"
Write-Info "Next steps:"
Write-Info "  1. Review CHANGELOG.md"
Write-Info "  2. Commit changes: git commit -am `"Release $NewVersion`""
Write-Info "  3. Create tag: git tag -a v$NewVersion -m `"Release $NewVersion`""
Write-Info "  4. Push: git push && git push --tags"


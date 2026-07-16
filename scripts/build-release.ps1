# Скрипт для сборки релизных версий StalkDB (PowerShell)

param(
    [Parameter(Mandatory=$false)]
    [string]$Target = ""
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

# Определить целевую платформу если не указана
if ([string]::IsNullOrEmpty($Target)) {
    $OS = (Get-CimInstance Win32_OperatingSystem).Caption
    if ($OS -like "*Windows*") {
        $Target = "x86_64-pc-windows-msvc"
    } else {
        Write-Error "Unknown platform. Please specify -Target"
        exit 1
    }
    Write-Info "Auto-detected target: $Target"
}

Write-Info "Building StalkDB release for target: $Target"

# Создать директорию для релиза
$ReleaseDir = "release"
if (Test-Path $ReleaseDir) {
    Remove-Item -Recurse -Force $ReleaseDir
}
New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null

# Установить целевую платформу если нужно
$CurrentTarget = rustc -vV | Select-String "host:" | ForEach-Object { $_.Line -replace ".*host: ", "" }
if ($Target -ne $CurrentTarget) {
    Write-Info "Installing target: $Target"
    rustup target add $Target
    if ($LASTEXITCODE -ne 0) {
        Write-Error "Failed to install target: $Target"
        exit 1
    }
}

# Собрать проект
Write-Info "Building project..."
cargo build --release --target $Target --workspace
if ($LASTEXITCODE -ne 0) {
    Write-Error "Build failed!"
    exit 1
}

# Копировать бинарники
Write-Info "Copying binaries..."
if ($Target -like "*windows*") {
    $BinaryPath = "target\$Target\release\stalkdb-server.exe"
    if (Test-Path $BinaryPath) {
        Copy-Item $BinaryPath "$ReleaseDir\"
    }
} else {
    $BinaryPath = "target\$Target\release\stalkdb-server"
    if (Test-Path $BinaryPath) {
        Copy-Item $BinaryPath "$ReleaseDir\"
    }
}

# Копировать документацию
Write-Info "Copying documentation..."
$Docs = @("README.md", "LICENSE", "CHANGELOG.md")
foreach ($Doc in $Docs) {
    if (Test-Path $Doc) {
        Copy-Item $Doc "$ReleaseDir\"
    }
}

# Создать архив
Write-Info "Creating release package..."
$ArchiveName = "stalkdb-$Target.zip"
Compress-Archive -Path "$ReleaseDir\*" -DestinationPath $ArchiveName -Force

Write-Info "Release package created: $ArchiveName"
Write-Info "Build complete!"


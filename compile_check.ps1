# Скрипт для проверки компиляции проекта
Set-Location $PSScriptRoot
Write-Host "Проверка компиляции проекта StalkDB..."
cargo check 2>&1 | Tee-Object -FilePath "compile_output.txt"
if ($LASTEXITCODE -eq 0) {
    Write-Host "✓ Проект компилируется успешно!"
} else {
    Write-Host "✗ Ошибки компиляции найдены. См. compile_output.txt"
}


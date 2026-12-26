# Retire tout ce que l'essai a installe : programme et certificat.
$ErrorActionPreference = 'Stop'
Get-Process zogmate-essai-overlay -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 1
Get-ChildItem Cert:\LocalMachine\Root |
    Where-Object Subject -eq 'CN=Zogmate essai overlay (temporaire)' | Remove-Item
$dir = Join-Path $env:ProgramFiles 'Zogmate essai overlay'
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
Write-Host 'Essai retire.'

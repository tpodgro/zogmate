# Lance Zogmate comme sur un vieux PC. Les machines de GitHub n'ont pas de carte
# graphique, et Windows n'y a qu'un OpenGL de 1996 : la fenêtre doit quand même
# s'ouvrir, en passant par DirectX.
param([Parameter(Mandatory)] [string] $Exe, [string] $Out = "essai")
$ErrorActionPreference = "Stop"
$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path

# Les textes d'un programme sont en clair : ceux des DLL qu'il demande aussi.
$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($Exe))
foreach ($dll in "VCRUNTIME140", "MSVCP140") {
    if ($text -match "$dll(_1)?\.dll") { throw "zogmate.exe demande $dll.dll, absente d'un Windows neuf" }
}

$env:ZOGMATE_HOME = Join-Path $Out "compte"
New-Item -ItemType Directory -Force $env:ZOGMATE_HOME | Out-Null
Start-Process $Exe -RedirectStandardOutput "$Out/sortie.txt" -RedirectStandardError "$Out/erreurs.txt"
$name = [IO.Path]::GetFileNameWithoutExtension($Exe)
$log = Join-Path $env:ZOGMATE_HOME "zogmate.log"
$shown = $false
foreach ($i in 1..60) {
    Start-Sleep 1
    $shown = (Test-Path $log) -and (Select-String -Path $log -Pattern "affichage : " -SimpleMatch -Quiet)
    if ($shown) { break }
}
# Le temps de quelques images : une fenêtre ouverte mais vide ne suffit pas.
Start-Sleep 15
$alive = Get-Process $name -ErrorAction SilentlyContinue | Where-Object MainWindowTitle -eq "Zogmate"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$area = [Windows.Forms.SystemInformation]::VirtualScreen
$image = New-Object Drawing.Bitmap $area.Width, $area.Height
[Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
$image.Save("$Out/ecran.png")
(New-Object Drawing.Bitmap $image, 1024, 768).Save("$Out/petit.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
Get-Process $name -ErrorAction SilentlyContinue | Stop-Process -Force
Get-ChildItem $env:ZOGMATE_HOME | Out-String | Write-Host
if (Test-Path $log) { Get-Content $log | Write-Host }
Get-Content "$Out/erreurs.txt", "$Out/sortie.txt" | Write-Host
if (-not $shown -or -not $alive) { throw "la fenêtre de Zogmate ne s'est pas ouverte" }
Write-Host "La fenêtre s'est ouverte."

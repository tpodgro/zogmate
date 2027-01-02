# Fabrique le paquet MSIX de Zogmate pour le Microsoft Store.
#
#   installer/msix/build.ps1 -Version 0.10.0 -Bin target/release -Out dist/Zogmate.msix
#
# L'identité du paquet est celle que Partner Center a attribuée à Zogmate
# (Identité du produit). Un autre éditeur la remplace par les variables
# d'environnement MSIX_IDENTITY_NAME, MSIX_PUBLISHER et
# MSIX_PUBLISHER_DISPLAY_NAME.
#
# Le paquet n'est pas signé ici : le Microsoft Store le signe après validation.
param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Bin = "target/release",
    [string]$Out = "dist/Zogmate.msix"
)
$ErrorActionPreference = "Stop"
$root = Resolve-Path (Join-Path $PSScriptRoot "../..")

function Value($name, $default) {
    $v = [Environment]::GetEnvironmentVariable($name)
    if ([string]::IsNullOrWhiteSpace($v)) { $default } else { $v }
}
$identity = Value "MSIX_IDENTITY_NAME" "TOMAZKI.Zogmate"
$publisher = Value "MSIX_PUBLISHER" "CN=683599A3-0189-4C97-92C8-4F14962DC73A"
$display = Value "MSIX_PUBLISHER_DISPLAY_NAME" "TOMAZKI"

# Outils du SDK Windows (version la plus récente installée).
$kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
$sdk = Get-ChildItem $kits -Directory | Where-Object { Test-Path "$($_.FullName)\x64\makeappx.exe" } |
    Sort-Object Name -Descending | Select-Object -First 1
if (-not $sdk) { throw "SDK Windows introuvable (makeappx.exe)" }
$makeappx = "$($sdk.FullName)\x64\makeappx.exe"
$makepri = "$($sdk.FullName)\x64\makepri.exe"

$work = Join-Path $root "target/msix"
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
New-Item -ItemType Directory -Force "$work/Assets" | Out-Null

Copy-Item (Join-Path $PSScriptRoot "Assets/*.png") "$work/Assets"

# Le Store exige une version à quatre nombres dont le dernier vaut 0.
$manifest = Get-Content (Join-Path $PSScriptRoot "AppxManifest.xml") -Raw -Encoding UTF8
$manifest = $manifest.Replace("@IDENTITY_NAME@", $identity).Replace("@PUBLISHER@", $publisher)
$manifest = $manifest.Replace("@PUBLISHER_DISPLAY_NAME@", $display).Replace("@VERSION@", "$Version.0")
[IO.File]::WriteAllText("$work/AppxManifest.xml", $manifest, (New-Object Text.UTF8Encoding $false))

# Index des icônes par taille (resources.pri).
Push-Location $work
try {
    & $makepri createconfig /cf priconfig.xml /dq en-US /pv 10.0.0 /o
    if ($LASTEXITCODE -ne 0) { throw "makepri createconfig a échoué" }
    & $makepri new /pr . /cf priconfig.xml /mn AppxManifest.xml /of resources.pri /o
    if ($LASTEXITCODE -ne 0) { throw "makepri new a échoué" }
    Remove-Item priconfig.xml
} finally { Pop-Location }

# Après l'index seulement : si zogmate.ico y est, Windows le cherche par là pour
# le raccourci du bureau, et montre une page blanche.
Copy-Item (Join-Path $root "$Bin/zogmate.exe") $work
# Pour les PC dont le pilote n'a pas OpenGL (voir installer/angle.sh).
Copy-Item (Join-Path $root "$Bin/av_libglesv2.dll"), (Join-Path $root "$Bin/LICENCE-ANGLE.txt") $work
Copy-Item (Join-Path $root "LICENSE") $work
Copy-Item (Join-Path $root "assets/zogmate.ico") $work

$outPath = Join-Path $root $Out
New-Item -ItemType Directory -Force (Split-Path $outPath) | Out-Null
& $makeappx pack /d $work /p $outPath /o
if ($LASTEXITCODE -ne 0) { throw "makeappx pack a échoué" }
Write-Host "Paquet : $outPath ($identity, $Version.0)"

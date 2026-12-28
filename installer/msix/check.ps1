# Installe le paquet MSIX comme le ferait le Microsoft Store, vérifie que le
# raccourci du bureau apparaît, puis qu'il part avec l'application.
#
#   installer/msix/check.ps1 -Package dist/Zogmate-Store.msix
#
# Le paquet du Store n'est pas signé : on en signe une copie avec un certificat
# d'essai, ajouté puis retiré des certificats de la machine. Demande Windows 11
# (ou Server 2025) et les droits d'administrateur.
param([Parameter(Mandatory = $true)][string]$Package)
$ErrorActionPreference = "Stop"
Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue

function WaitFor([scriptblock]$test) {
    foreach ($i in 1..60) {
        if (& $test) { return $true }
        Start-Sleep -Milliseconds 500
    }
    $false
}

$kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
$signtool = Get-ChildItem "$kits\*\x64\signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1
if (-not $signtool) { throw "SDK Windows introuvable (signtool.exe)" }

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $Package).Path)
try {
    $reader = New-Object IO.StreamReader ($zip.GetEntry("AppxManifest.xml").Open())
    $identity = ([xml]$reader.ReadToEnd()).Package.Identity
} finally { $zip.Dispose() }

$signed = Join-Path ([IO.Path]::GetTempPath()) "zogmate-essai.msix"
$cer = Join-Path ([IO.Path]::GetTempPath()) "zogmate-essai.cer"
$lnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "Zogmate.lnk"
if (Test-Path $lnk) { throw "Un raccourci existe déjà : $lnk" }
if (Get-AppxPackage -Name $identity.Name) { throw "$($identity.Name) est déjà installé" }

$cert = New-SelfSignedCertificate -Type Custom -Subject $identity.Publisher -KeyUsage DigitalSignature `
    -CertStoreLocation "Cert:\CurrentUser\My" `
    -TextExtension @("2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}")
try {
    Export-Certificate -Cert $cert -FilePath $cer | Out-Null
    Import-Certificate -FilePath $cer -CertStoreLocation "Cert:\LocalMachine\TrustedPeople" | Out-Null
    Copy-Item $Package $signed -Force
    & $signtool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $signed
    if ($LASTEXITCODE -ne 0) { throw "signtool a échoué" }

    Add-AppxPackage -Path $signed
    if (-not (WaitFor { Test-Path $lnk })) { throw "Pas de raccourci sur le bureau après l'installation" }
    Write-Host "Raccourci posé : $lnk"

    Get-AppxPackage -Name $identity.Name | ForEach-Object { Remove-AppxPackage -Package $_.PackageFullName }
    if (-not (WaitFor { -not (Test-Path $lnk) })) { throw "Le raccourci reste après la désinstallation" }
    Write-Host "Raccourci retiré avec l'application"
} finally {
    Get-AppxPackage -Name $identity.Name | ForEach-Object { Remove-AppxPackage -Package $_.PackageFullName }
    Remove-Item "Cert:\LocalMachine\TrustedPeople\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
    Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
    Remove-Item $signed, $cer -ErrorAction SilentlyContinue
}

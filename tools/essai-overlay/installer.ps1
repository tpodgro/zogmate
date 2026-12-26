# Installe l'essai d'overlay. A lancer par "1 - Installer et lancer.cmd".
# Windows n'accorde "UIAccess" qu'a un programme signe, dans Program Files. Un
# certificat est cree sur ce PC, sert a signer ce seul fichier, et sa cle est
# aussitot effacee : personne ne peut rien signer d'autre avec.
$ErrorActionPreference = 'Stop'
$name = 'CN=Zogmate essai overlay (temporaire)'
$dir = Join-Path $env:ProgramFiles 'Zogmate essai overlay'
$exe = Join-Path $dir 'zogmate-essai-overlay.exe'
$cert = $null
try {
    Get-Process zogmate-essai-overlay -ErrorAction SilentlyContinue | Stop-Process -Force
    Get-ChildItem Cert:\LocalMachine\Root | Where-Object Subject -eq $name | Remove-Item
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'zogmate-essai-overlay.exe') $exe -Force
    Unblock-File $exe
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $name `
        -CertStoreLocation Cert:\LocalMachine\My -KeyExportPolicy NonExportable `
        -NotAfter (Get-Date).AddDays(30)
    $public = New-Object Security.Cryptography.X509Certificates.X509Certificate2 (,$cert.RawData)
    $store = New-Object Security.Cryptography.X509Certificates.X509Store 'Root', 'LocalMachine'
    $store.Open('ReadWrite'); $store.Add($public); $store.Close()
    $signed = Set-AuthenticodeSignature $exe $cert -HashAlgorithm SHA256
    if ($signed.Status -ne 'Valid') { throw "signature refusee : $($signed.StatusMessage)" }
} finally {
    if ($cert) { Remove-Item "Cert:\LocalMachine\My\$($cert.Thumbprint)" -DeleteKey }
}
# Par l'explorateur : l'essai tourne sans droits d'administrateur.
Start-Process explorer.exe "`"$exe`""
Write-Host 'Essai lance : une bulle orange doit apparaitre en haut de l''ecran.'

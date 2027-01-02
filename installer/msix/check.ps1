# Installe le paquet MSIX comme le ferait le Microsoft Store, vérifie que le
# raccourci du bureau apparaît avec le logo, qu'une copie épinglée à la barre des
# tâches le garde après une mise à jour, puis que tout part avec l'application.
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

# Combien de points orange dans l'icône que Windows montre pour ce fichier : aucun
# pour la page blanche, des centaines pour le logo.
Add-Type -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Runtime.InteropServices @"
using System; using System.Drawing; using System.Runtime.InteropServices;
public static class Logo {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Info {
        public IntPtr Icon; public int Index; public uint Attributes;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string Type;
    }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr SHGetFileInfo(string path, uint attributes, ref Info info, uint size, uint flags);
    public static int Orange(string path) {
        var info = new Info();
        SHGetFileInfo(path, 0, ref info, (uint)Marshal.SizeOf(info), 0x100);
        if (info.Icon == IntPtr.Zero) return 0;
        int count = 0;
        using (var icon = Icon.FromHandle(info.Icon)) using (var image = icon.ToBitmap())
            for (int y = 0; y < image.Height; y++)
                for (int x = 0; x < image.Width; x++) {
                    var c = image.GetPixel(x, y);
                    if (c.A > 200 && c.R > 200 && c.G < 130 && c.B < 90) count++;
                }
        return count;
    }
}
"@
function HasLogo($file) { [Logo]::Orange($file) -gt 200 }

$makeappx = Join-Path $signtool.DirectoryName "makeappx.exe"
$next = Join-Path ([IO.Path]::GetTempPath()) "zogmate-essai-suivant.msix"
$files = Join-Path ([IO.Path]::GetTempPath()) "zogmate-essai-fichiers"
$pin = Join-Path $env:APPDATA "Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\Zogmate-essai.lnk"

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
    if (-not (WaitFor { HasLogo $lnk })) { throw "Le raccourci du bureau n'a pas le logo" }
    Write-Host "Le raccourci a le logo"

    # Épinglé, le raccourci est copié. Windows supprime le dossier de l'ancienne
    # version : c'est Zogmate, en s'ouvrant, qui rend son icône à la copie.
    New-Item -ItemType Directory -Force (Split-Path $pin) | Out-Null
    Copy-Item $lnk $pin
    & $makeappx unpack /p $Package /d $files /o | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "makeappx unpack a échoué" }
    $v = [version]$identity.Version
    $manifest = [IO.File]::ReadAllText("$files\AppxManifest.xml")
    $manifest = $manifest.Replace("Version=`"$v`"", "Version=`"$($v.Major).$($v.Minor).$($v.Build + 1).0`"")
    [IO.File]::WriteAllText("$files\AppxManifest.xml", $manifest)
    & $makeappx pack /d $files /p $next /o | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "makeappx pack a échoué" }
    & $signtool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $next
    if ($LASTEXITCODE -ne 0) { throw "signtool a échoué" }
    Add-AppxPackage -Path $next
    Write-Host "Après la mise à jour, logo sur la copie épinglée : $(HasLogo $pin)"
    $family = (Get-AppxPackage -Name $identity.Name).PackageFamilyName
    Start-Process explorer.exe "shell:AppsFolder\$family!Zogmate"
    $mended = WaitFor { HasLogo $pin }
    Get-Process zogmate -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -like "*\WindowsApps\$($identity.Name)_*" } | Stop-Process -Force
    if (-not $mended) { throw "La copie épinglée n'a pas retrouvé le logo" }
    if (-not (HasLogo $lnk)) { throw "Le raccourci du bureau a perdu le logo" }
    Write-Host "La copie épinglée a retrouvé le logo"

    Get-AppxPackage -Name $identity.Name | ForEach-Object { Remove-AppxPackage -Package $_.PackageFullName }
    if (-not (WaitFor { -not (Test-Path $lnk) })) { throw "Le raccourci reste après la désinstallation" }
    Write-Host "Raccourci retiré avec l'application"
} finally {
    Get-AppxPackage -Name $identity.Name | ForEach-Object { Remove-AppxPackage -Package $_.PackageFullName }
    Remove-Item "Cert:\LocalMachine\TrustedPeople\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
    Remove-Item "Cert:\CurrentUser\My\$($cert.Thumbprint)" -ErrorAction SilentlyContinue
    Remove-Item $signed, $next, $cer, $pin -ErrorAction SilentlyContinue
    Remove-Item $files -Recurse -Force -ErrorAction SilentlyContinue
}

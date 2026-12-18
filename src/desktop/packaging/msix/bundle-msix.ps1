# Bundles the x64 and arm64 MSIX packages in -PackageDir into the one .msixbundle the
# Store takes (#6724).
#
#   bundle-msix.ps1 -PackageDir <dir of .msix> -Version X.Y.Z -OutFile <Maple.msixbundle>
param(
    [Parameter(Mandatory)] [string] $PackageDir,
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $OutFile
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\sdk-tool.ps1"

$packages = @(Get-ChildItem "$PackageDir\*.msix")
if ($packages.Count -ne 2) { throw "Expected the x64 and arm64 packages in $PackageDir, found $($packages.Count)." }
New-Item -ItemType Directory -Force (Split-Path -Parent $OutFile) | Out-Null
& (Get-SdkTool 'makeappx.exe') bundle /d $PackageDir /p $OutFile /bv (ConvertTo-PackageVersion $Version) /o
if ($LASTEXITCODE -ne 0) { throw "makeappx bundle failed ($LASTEXITCODE)" }

# Packs Maple.exe into one architecture's MSIX for the Microsoft Store (#6724).
#
#   build-msix.ps1 -Exe <Maple.exe> -Architecture x64|arm64 -Version X.Y.Z `
#     -IdentityName <name> -Publisher <CN=...> -PublisherDisplayName <name> -OutFile <x.msix>
#
# The identity values are the ones Partner Center shows under Product identity. The
# package is unsigned: the Store signs what it publishes.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [ValidateSet('x64', 'arm64')] [string] $Architecture,
    [Parameter(Mandatory)] [string] $Version,
    [Parameter(Mandatory)] [string] $IdentityName,
    [Parameter(Mandatory)] [string] $Publisher,
    [Parameter(Mandatory)] [string] $PublisherDisplayName,
    [Parameter(Mandatory)] [string] $OutFile
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\sdk-tool.ps1"

$packageVersion = ConvertTo-PackageVersion $Version
$layout = Join-Path ([IO.Path]::GetTempPath()) "maple-msix-$Architecture-$([guid]::NewGuid())"
New-Item -ItemType Directory "$layout\Assets" | Out-Null
try {
    Copy-Item $Exe "$layout\Maple.exe"
    Copy-Item "$PSScriptRoot\Assets\*.png" "$layout\Assets\"

    $tokens = @{
        '@IdentityName@'         = [Security.SecurityElement]::Escape($IdentityName)
        '@Publisher@'            = [Security.SecurityElement]::Escape($Publisher)
        '@PublisherDisplayName@' = [Security.SecurityElement]::Escape($PublisherDisplayName)
        '@Version@'              = $packageVersion
        '@Architecture@'         = $Architecture
    }
    $manifest = Get-Content -Raw "$PSScriptRoot\AppxManifest.xml"
    foreach ($token in $tokens.Keys) { $manifest = $manifest.Replace($token, $tokens[$token]) }
    if ($manifest -match '@\w+@') { throw "AppxManifest.xml still has the token $($Matches[0])." }
    [IO.File]::WriteAllText("$layout\AppxManifest.xml", $manifest, [Text.UTF8Encoding]::new($false))

    # The resource index lets the shell pick the unplated taskbar and Start icons by size.
    $makepri = Get-SdkTool 'makepri.exe'
    $priConfig = Join-Path ([IO.Path]::GetTempPath()) "maple-priconfig-$([guid]::NewGuid()).xml"
    & $makepri createconfig /cf $priConfig /dq en-US /pv 10.0.0 /o
    if ($LASTEXITCODE -ne 0) { throw "makepri createconfig failed ($LASTEXITCODE)" }
    & $makepri new /pr $layout /cf $priConfig /mn "$layout\AppxManifest.xml" /of "$layout\resources.pri" /o
    if ($LASTEXITCODE -ne 0) { throw "makepri new failed ($LASTEXITCODE)" }
    Remove-Item $priConfig

    New-Item -ItemType Directory -Force (Split-Path -Parent $OutFile) | Out-Null
    & (Get-SdkTool 'makeappx.exe') pack /d $layout /p $OutFile /o
    if ($LASTEXITCODE -ne 0) { throw "makeappx pack failed ($LASTEXITCODE)" }
}
finally {
    Remove-Item -Recurse -Force $layout
}

# Path of a Windows SDK tool (makeappx.exe, makepri.exe) from the newest SDK on the machine.
function Get-SdkTool([string] $Name) {
    $hostArch = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'arm64' } else { 'x64' }
    $tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\$hostArch\$Name" -ErrorAction SilentlyContinue |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
        Select-Object -First 1
    if (-not $tool) { throw "$Name not found: the Windows 10/11 SDK is not installed." }
    $tool.FullName
}

# A Store package version: the product's X.Y.Z with the revision the Store requires to be 0.
function ConvertTo-PackageVersion([string] $Version) {
    if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)$') { throw "Package version must be X.Y.Z, got '$Version'." }
    foreach ($part in $Version.Split('.')) {
        if ([int]$part -gt 65535) { throw "Package version part $part is above 65535." }
    }
    "$Version.0"
}

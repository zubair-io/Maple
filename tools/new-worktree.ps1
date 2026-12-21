<#
.SYNOPSIS
  Creates a lean git worktree: optional sparse checkout, fixtures linked from one
  shared folder, and a check that Rust builds go through sccache.
  Usage and rationale: docs/worktrees.md. macOS/Linux twin: tools/new-worktree.sh.

.EXAMPLE
  tools\new-worktree.ps1 fix/grid-scroll -Only src/desktop,src/raw-pipeline

.EXAMPLE
  tools\new-worktree.ps1 -Remove ..\Maple-worktrees\fix-grid-scroll
#>
[CmdletBinding(DefaultParameterSetName = 'Create')]
param(
  [Parameter(ParameterSetName = 'Create', Position = 0, Mandatory = $true)]
  [string]$Branch,
  [Parameter(ParameterSetName = 'Create')]
  [string]$Path,
  [Parameter(ParameterSetName = 'Create')]
  [string]$Base = 'origin/main',
  [Parameter(ParameterSetName = 'Create')]
  [string[]]$Only = @(),
  [Parameter(ParameterSetName = 'Create')]
  [string]$Fixtures = $env:MAPLE_FIXTURES_DIR,
  [Parameter(ParameterSetName = 'Remove', Mandatory = $true)]
  [string]$Remove
)

$ErrorActionPreference = 'Stop'
# pwsh -File passes "a,b" as one string, so commas are split here too.
$Only = @($Only | ForEach-Object { $_ -split ',' } | Where-Object { $_ })

function Invoke-Git {
  # Windows PowerShell 5.1 turns git's stderr progress into a terminating error under
  # 'Stop' when output is redirected, so failure is judged by the exit code alone.
  $ErrorActionPreference = 'Continue'
  & git @args
  if ($LASTEXITCODE -ne 0) { throw "git $($args -join ' ') failed with exit code $LASTEXITCODE" }
}

function Test-LinkItem([System.IO.FileSystemInfo]$Item) {
  return [bool]($Item.Attributes -band [System.IO.FileAttributes]::ReparsePoint)
}

# Junctions are unlinked before git deletes the tree, so the shared fixtures are never
# followed. The walk never descends into a link (Windows PowerShell's -Recurse would).
function Remove-FixtureJunctions([System.IO.DirectoryInfo]$Dir) {
  foreach ($item in @(Get-ChildItem -LiteralPath $Dir.FullName -Force -Directory)) {
    if (Test-LinkItem $item) {
      [System.IO.Directory]::Delete($item.FullName, $false)
    } else {
      Remove-FixtureJunctions $item
    }
  }
}

$porcelain = & git worktree list --porcelain
if ($LASTEXITCODE -ne 0) { throw 'Run this from inside a Maple checkout.' }
$mainCheckout = ($porcelain | Select-Object -First 1) -replace '^worktree ', ''

if ($PSCmdlet.ParameterSetName -eq 'Remove') {
  $worktree = (Resolve-Path -LiteralPath $Remove).Path
  $fixtureDir = Join-Path $worktree 'test-fixtures'
  if (Test-Path -LiteralPath $fixtureDir) { Remove-FixtureJunctions (Get-Item -LiteralPath $fixtureDir) }
  Invoke-Git -C $mainCheckout worktree remove $worktree
  Write-Host "Removed $worktree"
  return
}

if (-not $Path) {
  $Path = "$mainCheckout-worktrees/$($Branch -replace '/', '-')"
}
$Path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
if (-not $Fixtures) {
  $Fixtures = Join-Path $mainCheckout 'test-fixtures'
}
if (Test-Path -LiteralPath $Path) { throw "$Path already exists" }

$checkoutFlag = @()
if ($Only.Count -gt 0) { $checkoutFlag = @('--no-checkout') }

& git -C $mainCheckout show-ref --verify --quiet "refs/heads/$Branch"
$localExists = $LASTEXITCODE -eq 0
& git -C $mainCheckout ls-remote --exit-code origin "refs/heads/$Branch" *> $null
$remoteExists = $LASTEXITCODE -eq 0

if ($localExists) {
  Invoke-Git -C $mainCheckout worktree add @checkoutFlag $Path $Branch
} elseif ($remoteExists) {
  Invoke-Git -C $mainCheckout fetch origin $Branch
  Invoke-Git -C $mainCheckout worktree add @checkoutFlag --track -b $Branch $Path "origin/$Branch"
} else {
  if ($Base -like 'origin/*') { Invoke-Git -C $mainCheckout fetch origin ($Base -replace '^origin/', '') }
  Invoke-Git -C $mainCheckout worktree add @checkoutFlag --no-track -b $Branch $Path $Base
}
if ($Only.Count -gt 0) {
  # tools/ is always included: the lefthook pre-commit and commit-msg hooks run scripts from it.
  Invoke-Git -C $Path sparse-checkout set --cone tools @Only
  Invoke-Git -C $Path checkout --quiet
}

# Links each gitignored entry under $Relative and recurses into directories git tracks,
# so a folder like references/ keeps its committed files.
function Add-FixtureLinks([string]$Relative) {
  $sourceDir = Join-Path $Fixtures $Relative
  $targetDir = Join-Path (Join-Path $Path 'test-fixtures') $Relative
  New-Item -ItemType Directory -Force -Path $targetDir | Out-Null
  $count = 0
  foreach ($source in Get-ChildItem -LiteralPath $sourceDir -Force) {
    $entry = "$Relative$($source.Name)"
    $target = Join-Path $targetDir $source.Name
    & git -C $Path check-ignore --quiet "test-fixtures/$entry"
    if ($LASTEXITCODE -eq 0) {
      if (Test-Path -LiteralPath $target) { continue }
      if ($source -is [System.IO.DirectoryInfo]) {
        # A junction needs neither admin rights nor Developer Mode.
        New-Item -ItemType Junction -Path $target -Target $source.FullName | Out-Null
      } else {
        New-Item -ItemType HardLink -Path $target -Target $source.FullName | Out-Null
      }
      $count++
    } elseif ($source -is [System.IO.DirectoryInfo] -and -not (Test-LinkItem $source)) {
      $count += Add-FixtureLinks "$entry/"
    }
  }
  return $count
}

$linked = 0
if (Test-Path -LiteralPath $Fixtures -PathType Container) {
  $Fixtures = (Resolve-Path -LiteralPath $Fixtures).Path
  $linked = Add-FixtureLinks ''
} else {
  Write-Warning "No fixtures folder at $Fixtures, skipping links"
}

$wrapper = $env:RUSTC_WRAPPER
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
$cargoConfig = Join-Path $cargoHome 'config.toml'
if (-not $wrapper -and (Test-Path -LiteralPath $cargoConfig)) {
  $match = Select-String -LiteralPath $cargoConfig -Pattern '^\s*rustc-wrapper\s*=\s*"([^"]*)"' | Select-Object -First 1
  if ($match) { $wrapper = $match.Matches[0].Groups[1].Value }
}

Write-Host ''
Write-Host "Worktree:  $Path"
Write-Host "Branch:    $Branch"
if ($Only.Count -gt 0) {
  Write-Host "Checkout:  sparse (tools $($Only -join ' ')); widen with: git sparse-checkout add <path>"
} else {
  Write-Host 'Checkout:  full'
}
Write-Host "Fixtures:  $linked linked from $Fixtures"
if ($wrapper -like '*sccache*') {
  Write-Host "Rust:      sccache ($wrapper) shares compiled crates across worktrees"
} else {
  Write-Warning 'sccache is not set up, so this worktree rebuilds every crate. See docs/worktrees.md'
}
Write-Host "Remove with: tools\new-worktree.ps1 -Remove $Path"

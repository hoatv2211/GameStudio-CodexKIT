[CmdletBinding()]
param(
    [string]$ReleaseRoot,
    [string]$ExecutablePath,
    [string[]]$NsisPath,
    [string[]]$MsiPath,
    [datetime]$NotBeforeUtc,
    [ValidateRange(3, 64)]
    [int]$MaximumArtifacts = 16
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Resolve-AbsolutePath {
    param(
        [Parameter(Mandatory)]
        [string]$Path,
        [switch]$AllowMissing
    )

    $candidate = if ([System.IO.Path]::IsPathRooted($Path)) {
        $Path
    } else {
        Join-Path (Get-Location).Path $Path
    }

    if ($AllowMissing) {
        return [System.IO.Path]::GetFullPath($candidate)
    }
    return (Resolve-Path -LiteralPath $candidate -ErrorAction Stop).Path
}

function Get-DefaultStaleCutoff {
    param([Parameter(Mandatory)][string]$RepositoryRoot)

    $inputs = @(
        (Join-Path $RepositoryRoot 'Cargo.toml'),
        (Join-Path $RepositoryRoot 'Cargo.lock'),
        (Join-Path $RepositoryRoot 'agents'),
        (Join-Path $RepositoryRoot 'skills'),
        (Join-Path $RepositoryRoot 'registry/capabilities.yaml'),
        (Join-Path $RepositoryRoot 'registry/agent-roles.yaml'),
        (Join-Path $RepositoryRoot 'app/package.json'),
        (Join-Path $RepositoryRoot 'app/package-lock.json'),
        (Join-Path $RepositoryRoot 'app/index.html'),
        (Join-Path $RepositoryRoot 'app/vite.config.ts'),
        (Join-Path $RepositoryRoot 'app/tsconfig.json'),
        (Join-Path $RepositoryRoot 'app/tsconfig.node.json'),
        (Join-Path $RepositoryRoot 'app/src'),
        (Join-Path $RepositoryRoot 'app/src-tauri/src'),
        (Join-Path $RepositoryRoot 'app/src-tauri/build.rs'),
        (Join-Path $RepositoryRoot 'app/src-tauri/icons'),
        (Join-Path $RepositoryRoot 'app/src-tauri/Cargo.toml'),
        (Join-Path $RepositoryRoot 'app/src-tauri/tauri.conf.json'),
        (Join-Path $RepositoryRoot 'backend/src'),
        (Join-Path $RepositoryRoot 'backend/Cargo.toml')
    )

    $boundedFiles = @(
        & {
            foreach ($inputPath in $inputs) {
                if (Test-Path -LiteralPath $inputPath -PathType Leaf) {
                    Get-Item -LiteralPath $inputPath
                } elseif (Test-Path -LiteralPath $inputPath -PathType Container) {
                    Get-ChildItem -LiteralPath $inputPath -File -Recurse
                }
            }
        } | Select-Object -First 10001
    )
    if ($boundedFiles.Count -gt 10000) {
        throw "Source freshness scan exceeded the 10000-file safety limit. Supply -NotBeforeUtc and a narrower source checkout."
    }
    if ($boundedFiles.Count -eq 0) {
        throw "No source inputs were found under repository root: $RepositoryRoot"
    }
    return ($boundedFiles | Measure-Object -Property LastWriteTimeUtc -Maximum).Maximum
}

function Resolve-ArtifactSet {
    param(
        [string[]]$ExplicitPaths,
        [Parameter(Mandatory)][string]$DefaultDirectory,
        [Parameter(Mandatory)][string]$Filter,
        [Parameter(Mandatory)][string]$Label,
        [Parameter(Mandatory)][int]$MaximumMatches
    )

    if ($ExplicitPaths -and $ExplicitPaths.Count -gt 0) {
        if ($ExplicitPaths.Count -gt $MaximumMatches) {
            throw "$Label artifact count exceeds the remaining limit of $MaximumMatches."
        }
        return @($ExplicitPaths | ForEach-Object { Resolve-AbsolutePath -Path $_ -AllowMissing })
    }
    Assert-NoReparsePathComponents -Path $DefaultDirectory -DirectoryPath
    if (-not (Test-Path -LiteralPath $DefaultDirectory -PathType Container)) {
        throw "$Label artifact directory is missing: $DefaultDirectory"
    }
    $matches = @(
        Get-ChildItem -LiteralPath $DefaultDirectory -File -Filter $Filter |
            Select-Object -First ($MaximumMatches + 1) |
            Select-Object -ExpandProperty FullName
    )
    if ($matches.Count -eq 0) {
        throw "$Label artifact is missing under: $DefaultDirectory"
    }
    if ($matches.Count -gt $MaximumMatches) {
        throw "$Label artifact count exceeds the remaining limit of $MaximumMatches; enumeration stopped after observing $($matches.Count)."
    }
    return $matches
}

function Assert-NoReparsePathComponents {
    param(
        [Parameter(Mandatory)][string]$Path,
        [switch]$DirectoryPath
    )

    $fullPath = [System.IO.Path]::GetFullPath($Path)
    $cursor = if ($DirectoryPath) {
        [System.IO.DirectoryInfo]::new($fullPath)
    } else {
        [System.IO.FileInfo]::new($fullPath).Directory
    }

    while ($null -ne $cursor) {
        if ($cursor.Exists) {
            $item = Get-Item -LiteralPath $cursor.FullName -Force
            if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "Reparse points are not allowed in artifact path ancestry: $($item.FullName)"
            }
        }
        $cursor = $cursor.Parent
    }
}

function Inspect-Artifact {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][string]$Kind,
        [Parameter(Mandatory)][datetime]$StaleCutoffUtc
    )

    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "$Kind artifact is missing: $Path"
    }
    $item = Get-Item -LiteralPath $Path
    $expectedExtension = if ($Kind -eq 'msi') { '.msi' } else { '.exe' }
    if (-not $item.Extension.Equals($expectedExtension, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "$Kind artifact must use the $expectedExtension extension: $Path"
    }
    if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw "$Kind artifact must not be a reparse point: $Path"
    }
    if ($item.Length -le 0) {
        throw "$Kind artifact is empty: $Path"
    }
    if ($item.LastWriteTimeUtc -lt $StaleCutoffUtc) {
        throw "$Kind artifact is stale ($($item.LastWriteTimeUtc.ToString('o')) < $($StaleCutoffUtc.ToString('o'))): $Path"
    }

    $hash = Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256
    [pscustomobject]@{
        kind = $Kind
        path = $item.FullName
        sizeBytes = $item.Length
        sha256 = $hash.Hash.ToLowerInvariant()
        createdUtc = $item.CreationTimeUtc.ToString('o')
        modifiedUtc = $item.LastWriteTimeUtc.ToString('o')
    }
}

function Assert-ArtifactUnderReleaseRoot {
    param(
        [Parameter(Mandatory)][string]$Path,
        [Parameter(Mandatory)][string]$Root
    )

    $rootPrefix = $Root.TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar) + [System.IO.Path]::DirectorySeparatorChar
    if (-not $Path.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Artifact path escapes the release root: $Path"
    }
}

function Assert-MsiBundledResources {
    param([Parameter(Mandatory)][string]$Path)

    # Read the MSI database through the native Windows Installer API. This does
    # not launch or install the package.
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = $installer.GetType().InvokeMember(
        'OpenDatabase', 'InvokeMethod', $null, $installer, @($Path, 0)
    )
    $view = $database.GetType().InvokeMember(
        'OpenView', 'InvokeMethod', $null, $database, @('SELECT `FileName` FROM `File`')
    )
    $view.GetType().InvokeMember('Execute', 'InvokeMethod', $null, $view, $null) | Out-Null
    $fileNames = @()
    while ($true) {
        $record = $view.GetType().InvokeMember('Fetch', 'InvokeMethod', $null, $view, $null)
        if ($null -eq $record) { break }
        $fileNames += $record.GetType().InvokeMember(
            'StringData', 'GetProperty', $null, $record, @(1)
        )
    }
    $view.GetType().InvokeMember('Close', 'InvokeMethod', $null, $view, $null) | Out-Null

    foreach ($requiredPattern in @('*capabilities.yaml', '*agent-roles.yaml', '*SKILL.md', '*.toml')) {
        if (-not ($fileNames | Where-Object { $_ -like $requiredPattern })) {
            throw "MSI does not contain required bundled resource pattern '$requiredPattern': $Path"
        }
    }
}

$repositoryRoot = Resolve-AbsolutePath -Path (Join-Path $PSScriptRoot '../../..')
if (-not $ReleaseRoot) {
    $ReleaseRoot = Join-Path $repositoryRoot 'target/release'
}
$ReleaseRoot = Resolve-AbsolutePath -Path $ReleaseRoot -AllowMissing
Assert-NoReparsePathComponents -Path $ReleaseRoot -DirectoryPath

if (-not $ExecutablePath) {
    $ExecutablePath = Join-Path $ReleaseRoot 'game-studio-desktop.exe'
}
$ExecutablePath = Resolve-AbsolutePath -Path $ExecutablePath -AllowMissing

$nsisArtifacts = Resolve-ArtifactSet -ExplicitPaths $NsisPath -DefaultDirectory (Join-Path $ReleaseRoot 'bundle/nsis') -Filter '*.exe' -Label 'NSIS' -MaximumMatches ($MaximumArtifacts - 2)
$msiArtifacts = Resolve-ArtifactSet -ExplicitPaths $MsiPath -DefaultDirectory (Join-Path $ReleaseRoot 'bundle/msi') -Filter '*.msi' -Label 'MSI' -MaximumMatches ($MaximumArtifacts - 1 - @($nsisArtifacts).Count)
$allArtifacts = @($ExecutablePath) + @($nsisArtifacts) + @($msiArtifacts)
$allArtifacts = @($allArtifacts | Select-Object -Unique)

if ($allArtifacts.Count -gt $MaximumArtifacts) {
    throw "Artifact count $($allArtifacts.Count) exceeds the configured limit of $MaximumArtifacts."
}
foreach ($path in $allArtifacts) {
    Assert-ArtifactUnderReleaseRoot -Path $path -Root $ReleaseRoot
    Assert-NoReparsePathComponents -Path $path
}

$sourceCutoffUtc = Get-DefaultStaleCutoff -RepositoryRoot $repositoryRoot
$staleCutoffUtc = $sourceCutoffUtc
if ($PSBoundParameters.ContainsKey('NotBeforeUtc')) {
    $requestedCutoffUtc = $NotBeforeUtc.ToUniversalTime()
    if ($requestedCutoffUtc -gt $staleCutoffUtc) {
        $staleCutoffUtc = $requestedCutoffUtc
    }
}

$reports = @()
$reports += Inspect-Artifact -Path $ExecutablePath -Kind 'executable' -StaleCutoffUtc $staleCutoffUtc
foreach ($path in $nsisArtifacts) {
    $reports += Inspect-Artifact -Path $path -Kind 'nsis' -StaleCutoffUtc $staleCutoffUtc
}
foreach ($path in $msiArtifacts) {
    $reports += Inspect-Artifact -Path $path -Kind 'msi' -StaleCutoffUtc $staleCutoffUtc
    Assert-MsiBundledResources -Path $path
}

[pscustomobject]@{
    status = 'PASS'
    behavior = 'read-only; no artifact was executed or installed'
    releaseRoot = $ReleaseRoot
    staleCutoffUtc = $staleCutoffUtc.ToString('o')
    artifactCount = $reports.Count
    artifacts = $reports
} | ConvertTo-Json -Depth 5

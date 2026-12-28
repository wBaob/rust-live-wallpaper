[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('x86_64-pc-windows-msvc', 'x86_64-pc-windows-gnu')]
    [string]$Target,
    [Parameter(Mandatory = $true)]
    [string]$OutputPath
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$destination = [IO.Path]::GetFullPath($OutputPath)
if ([IO.File]::Exists($destination)) { throw "Output already exists: $destination" }
$parent = [IO.Path]::GetDirectoryName($destination)
[IO.Directory]::CreateDirectory($parent) | Out-Null

Push-Location $repo
$previousEncoded = [Environment]::GetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS', 'Process')
try {
    $sysroot = (& rustc --print sysroot).Trim()
    if ($LASTEXITCODE -ne 0) { throw "Cannot find Rust sysroot ($LASTEXITCODE)." }
    if (-not $previousEncoded -and [Environment]::GetEnvironmentVariable('RUSTFLAGS', 'Process')) {
        throw 'Set custom compiler options through CARGO_ENCODED_RUSTFLAGS before packaging.'
    }
    $paths = @([Environment]::GetFolderPath('UserProfile'), $sysroot, $repo)
    $cargoHome = [Environment]::GetEnvironmentVariable('CARGO_HOME', 'Process')
    if ($cargoHome) { $paths += [IO.Path]::GetFullPath($cargoHome) }
    $paths = @($paths | Where-Object { $_ } | Select-Object -Unique)
    $flags = @()
    if ($previousEncoded) { $flags += $previousEncoded }
    foreach ($path in $paths) { $flags += "--remap-path-prefix=$path=/build" }
    [Environment]::SetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS', ($flags -join [char]31), 'Process')
    & cargo build --locked --release --target $Target --bin wallpaper-control --bin video-experiment
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed ($LASTEXITCODE)." }
    $metadataText = & cargo metadata --locked --format-version 1
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed ($LASTEXITCODE)." }
    $metadata = $metadataText | ConvertFrom-Json
    $rustNotices = Join-Path $sysroot 'share/doc/rust/COPYRIGHT-library.html'
    if (-not [IO.File]::Exists($rustNotices)) {
        throw 'Rust standard library notices are missing. Install the rust-docs component for this toolchain.'
    }
    $release = Join-Path $metadata.target_directory "$Target/release"
    $entries = [ordered]@{
        'wallpaper-control.exe' = [IO.File]::ReadAllBytes((Join-Path $release 'wallpaper-control.exe'))
        'video-experiment.exe' = [IO.File]::ReadAllBytes((Join-Path $release 'video-experiment.exe'))
        'START-HERE.txt' = [IO.File]::ReadAllBytes((Join-Path $repo 'docs/START-HERE.txt'))
        'licenses/Rust-standard-library.html' = [IO.File]::ReadAllBytes($rustNotices)
    }
    foreach ($name in @('wallpaper-control.exe', 'video-experiment.exe')) {
        $binary = [Text.Encoding]::Latin1.GetString($entries[$name]).ToLowerInvariant()
        foreach ($path in $paths) {
            foreach ($variant in @($path, $path.Replace('\', '/'))) {
                foreach ($encoding in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
                    $needle = [Text.Encoding]::Latin1.GetString($encoding.GetBytes($variant)).ToLowerInvariant()
                    if ($needle.Length -gt 0 -and $binary.Contains($needle)) {
                        throw 'An executable contains a local build path; packaging stopped.'
                    }
                }
            }
        }
    }
    $notice = [Text.StringBuilder]::new()
    [void]$notice.AppendLine('Third-party Rust crate notices (MIT selected where offered)')
    foreach ($package in @($metadata.packages | Where-Object { $_.source -like 'registry+*' } | Sort-Object name,version)) {
        $allowedLicenses = @('MIT', 'MIT OR Apache-2.0', 'Unlicense OR MIT', '(MIT OR Apache-2.0) AND Unicode-3.0')
        if ($package.license -notin $allowedLicenses) { throw "Review the license for $($package.name) $($package.version)." }
        $directory = Split-Path -Parent $package.manifest_path
        $license = @(Get-ChildItem -LiteralPath $directory -File | Where-Object { $_.Name -ieq 'LICENSE-MIT' })
        if ($license.Count -eq 0 -and $package.license -eq 'MIT') {
            $candidate = Join-Path $directory 'LICENSE'
            if ([IO.File]::Exists($candidate) -and [IO.File]::ReadAllText($candidate).StartsWith('MIT License')) {
                $license = @(Get-Item -LiteralPath $candidate)
            }
        }
        if ($license.Count -ne 1) { throw "MIT license file missing for $($package.name) $($package.version)." }
        [void]$notice.AppendLine()
        [void]$notice.AppendLine("--- $($package.name) $($package.version) ---")
        $authors = @($package.authors | ForEach-Object { ($_ -replace '\s*<[^>]*>', '').Trim() })
        [void]$notice.AppendLine("Authors: $($authors -join ', ')")
        [void]$notice.AppendLine([IO.File]::ReadAllText($license[0].FullName))
        if ($package.license -eq '(MIT OR Apache-2.0) AND Unicode-3.0') {
            $unicode = Join-Path $directory 'LICENSE-UNICODE'
            if (-not [IO.File]::Exists($unicode)) { throw "Unicode license file missing for $($package.name)." }
            [void]$notice.AppendLine([IO.File]::ReadAllText($unicode))
        }
    }
    $utf8 = [Text.UTF8Encoding]::new($false)
    $entries['licenses/crates-notices.txt'] = $utf8.GetBytes($notice.ToString().Replace("`r`n", "`n"))
    $manifest = [Text.StringBuilder]::new()
    foreach ($entry in $entries.GetEnumerator()) {
        $hash = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($entry.Value)).ToLowerInvariant()
        [void]$manifest.Append("$hash  $($entry.Key)`n")
    }
    $entries['SHA256SUMS.txt'] = $utf8.GetBytes($manifest.ToString())
    $temporary = Join-Path $parent ('.wallpaper-package-' + [Guid]::NewGuid().ToString('N') + '.tmp')
    try {
        $stream = [IO.File]::Open($temporary, [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
        try {
            $archive = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $true)
            try {
                foreach ($entry in $entries.GetEnumerator()) {
                    $item = $archive.CreateEntry($entry.Key, [IO.Compression.CompressionLevel]::Optimal)
                    $item.LastWriteTime = [DateTimeOffset]::new(2020, 1, 1, 0, 0, 0, [TimeSpan]::Zero)
                    $out = $item.Open()
                    try { $out.Write($entry.Value, 0, $entry.Value.Length) } finally { $out.Dispose() }
                }
            } finally { $archive.Dispose() }
        } finally { $stream.Dispose() }
        $archive = [IO.Compression.ZipFile]::OpenRead($temporary)
        try {
            if ($archive.Entries.Count -ne $entries.Count) { throw 'Archive has an unexpected number of files.' }
            foreach ($entry in $entries.GetEnumerator()) {
                $item = $archive.GetEntry($entry.Key)
                if ($null -eq $item) { throw "Missing archive entry: $($entry.Key)" }
                $input = $item.Open()
                try { $actual = [Security.Cryptography.SHA256]::HashData($input) } finally { $input.Dispose() }
                $expected = [Security.Cryptography.SHA256]::HashData($entry.Value)
                if (-not [Security.Cryptography.CryptographicOperations]::FixedTimeEquals($actual, $expected)) {
                    throw "Archive verification failed: $($entry.Key)"
                }
            }
        } finally { $archive.Dispose() }
        [IO.File]::Move($temporary, $destination, $false)
    } finally {
        if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
    }
    Write-Output "Created and verified: $destination"
    Write-Output "SHA-256: $((Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant())"
} finally {
    [Environment]::SetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS', $previousEncoded, 'Process')
    Pop-Location
}

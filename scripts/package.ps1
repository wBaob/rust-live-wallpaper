[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('x86_64-pc-windows-msvc', 'x86_64-pc-windows-gnu')]
    [string]$Target,
    [Parameter(Mandatory = $true)]
    [string]$OutputPath,
    [string]$WebViewSdkArchive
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
$previousGnuLinker = [Environment]::GetEnvironmentVariable('CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER', 'Process')
$temporarySpecs = $null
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
    $webLinkArgs = @()
    if ($Target -eq 'x86_64-pc-windows-gnu') {
        # Preserve the compiler's endfile options while omitting its automatically
        # injected manifest; the web host supplies the combined manifest itself.
        $gnuLinker = if ($previousGnuLinker) { $previousGnuLinker } else { 'gcc' }
        $linkerCommand = Get-Command $gnuLinker -CommandType Application -ErrorAction Stop
        $gnuLinker = $linkerCommand.Source
        [Environment]::SetEnvironmentVariable('CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER', $gnuLinker, 'Process')
        $specs = (& $gnuLinker -dumpspecs | Out-String)
        if ($LASTEXITCODE -ne 0) { throw 'The GNU linker driver could not report its GCC specs.' }
        $endfile = [regex]::Match($specs, '(?m)^\*endfile:\s*\r?\n([^\r\n]+)')
        if (-not $endfile.Success) { throw 'Could not find the GCC endfile spec.' }
        $original = $endfile.Groups[1].Value
        $defaultManifest = '%{!shared:%:if-exists(default-manifest.o%s)}'
        if ($original.Contains($defaultManifest)) {
            $temporarySpecs = Join-Path $parent ('.wallpaper-gcc-specs-' + [Guid]::NewGuid().ToString('N') + '.tmp')
            $modified = $original.Replace($defaultManifest, '')
            [IO.File]::WriteAllText($temporarySpecs, "*endfile:`n$modified`n", [Text.Encoding]::ASCII)
            $webLinkArgs = @('-C', "link-arg=-specs=$temporarySpecs")
        } elseif ($original.Contains('default-manifest.o')) {
            throw 'Unrecognized GCC default-manifest rule; cannot safely build the web host.'
        }
    }
    & cargo rustc --locked --release --target $Target --features web-experiment --bin web-experiment -- @webLinkArgs
    if ($LASTEXITCODE -ne 0) { throw "Web host build failed ($LASTEXITCODE)." }
    $metadataText = & cargo metadata --locked --format-version 1 --features web-experiment
    if ($LASTEXITCODE -ne 0) { throw "Cargo metadata failed ($LASTEXITCODE)." }
    $metadata = $metadataText | ConvertFrom-Json
    $rustNotices = Join-Path $sysroot 'share/doc/rust/COPYRIGHT-library.html'
    if (-not [IO.File]::Exists($rustNotices)) {
        throw 'Rust standard library notices are missing. Install the rust-docs component for this toolchain.'
    }
    $release = Join-Path $metadata.target_directory "$Target/release"
    # Inspect resources without executing the program. Some MinGW distributions
    # inject a default manifest even when the application supplies its own.
    if (-not ('WallpaperPackage.ManifestCheck' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
namespace WallpaperPackage {
    public static class ManifestCheck {
        private delegate bool ResourceNameCallback(IntPtr module, IntPtr type, IntPtr name, IntPtr parameter);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr LoadLibraryExW(string path, IntPtr file, uint flags);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern bool EnumResourceNamesW(IntPtr module, IntPtr type, ResourceNameCallback callback, IntPtr parameter);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern IntPtr FindResourceW(IntPtr module, IntPtr name, IntPtr type);
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern uint SizeofResource(IntPtr module, IntPtr resource);
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr LoadResource(IntPtr module, IntPtr resource);
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern IntPtr LockResource(IntPtr resource);
        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool FreeLibrary(IntPtr module);
        public static int CountApplicationManifests(string path) {
            IntPtr module = LoadLibraryExW(path, IntPtr.Zero, 2); // LOAD_LIBRARY_AS_DATAFILE
            if (module == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            try {
                int count = 0;
                ResourceNameCallback callback = (handle, type, name, parameter) => {
                    if (name == new IntPtr(1)) count++;
                    return true;
                };
                if (!EnumResourceNamesW(module, new IntPtr(24), callback, IntPtr.Zero)) {
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                }
                return count;
            } finally { FreeLibrary(module); }
        }
        public static byte[] ReadApplicationManifest(string path) {
            IntPtr module = LoadLibraryExW(path, IntPtr.Zero, 2);
            if (module == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
            try {
                IntPtr resource = FindResourceW(module, new IntPtr(1), new IntPtr(24));
                if (resource == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
                uint size = SizeofResource(module, resource);
                if (size == 0 || size > 65536) throw new InvalidOperationException("Invalid manifest size.");
                IntPtr loaded = LoadResource(module, resource);
                IntPtr data = LockResource(loaded);
                if (loaded == IntPtr.Zero || data == IntPtr.Zero) throw new InvalidOperationException("Could not read manifest.");
                byte[] bytes = new byte[(int)size];
                Marshal.Copy(data, bytes, 0, bytes.Length);
                return bytes;
            } finally { FreeLibrary(module); }
        }
    }
}
'@
    }
    $webExecutable = Join-Path $release 'web-experiment.exe'
    $manifestCount = [WallpaperPackage.ManifestCheck]::CountApplicationManifests($webExecutable)
    if ($manifestCount -ne 1) {
        throw "Web host has $manifestCount application manifests; expected one. Check the linker and its default manifest."
    }
    $manifestBytes = [WallpaperPackage.ManifestCheck]::ReadApplicationManifest($webExecutable)
    $manifestStream = [IO.MemoryStream]::new($manifestBytes)
    try {
        $manifestXml = [Xml.XmlDocument]::new()
        $manifestXml.XmlResolver = $null
        $manifestXml.Load($manifestStream)
    } finally { $manifestStream.Dispose() }
    if (-not $manifestXml.SelectSingleNode("//*[local-name()='supportedOS' and @Id='{4a2f28e3-53b9-4441-ba9c-d69d4a4a6e38}']") -or
        -not $manifestXml.SelectSingleNode("//*[local-name()='supportedOS' and @Id='{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}']") -or
        -not $manifestXml.SelectSingleNode("//*[local-name()='longPathAware' and text()='true']") -or
        -not $manifestXml.SelectSingleNode("//*[local-name()='requestedExecutionLevel' and @level='asInvoker' and @uiAccess='false']")) {
        throw 'Web host manifest is missing required compatibility, long-path, or execution settings.'
    }
    $entries = [ordered]@{
        'wallpaper-control.exe' = [IO.File]::ReadAllBytes((Join-Path $release 'wallpaper-control.exe'))
        'video-experiment.exe' = [IO.File]::ReadAllBytes((Join-Path $release 'video-experiment.exe'))
        'web-experiment.exe' = [IO.File]::ReadAllBytes($webExecutable)
        'START-HERE.txt' = [IO.File]::ReadAllBytes((Join-Path $repo 'docs/START-HERE.txt'))
        'licenses/Rust-standard-library.html' = [IO.File]::ReadAllBytes($rustNotices)
    }
    $temporarySdk = $null
    try {
        if ($WebViewSdkArchive) {
            $sdk = [IO.Path]::GetFullPath($WebViewSdkArchive)
        } else {
            $temporarySdk = Join-Path $parent ('.webview-sdk-' + [Guid]::NewGuid().ToString('N') + '.tmp')
            $sdk = $temporarySdk
            Invoke-WebRequest -Uri 'https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.4443.33/microsoft.web.webview2.1.0.4443.33.nupkg' -OutFile $sdk -TimeoutSec 120
        }
        if ((Get-FileHash -LiteralPath $sdk -Algorithm SHA256).Hash -ne 'A570CB0767DB31C525040C4F889AA32CEDBD71FF92D5FC2E0E98B85F9530D44B') {
            throw 'WebView2 SDK archive did not match its pinned SHA-256.'
        }
        $sdkZip = [IO.Compression.ZipFile]::OpenRead($sdk)
        try {
            $sdkEntries = [ordered]@{
                'WebView2Loader.dll' = 'runtimes/win-x64/native/WebView2Loader.dll'
                'licenses/WebView2-SDK-LICENSE.txt' = 'LICENSE.txt'
                'licenses/WebView2-SDK-NOTICE.txt' = 'NOTICE.txt'
            }
            foreach ($pair in $sdkEntries.GetEnumerator()) {
                $item = $sdkZip.GetEntry($pair.Value)
                if ($null -eq $item -or $item.Length -le 0 -or $item.Length -gt 10MB) {
                    throw "Missing or invalid SDK entry: $($pair.Value)"
                }
                $input = $item.Open()
                $memory = [IO.MemoryStream]::new()
                try { $input.CopyTo($memory); $entries[$pair.Key] = $memory.ToArray() }
                finally { $input.Dispose(); $memory.Dispose() }
            }
        } finally { $sdkZip.Dispose() }
    } finally {
        if ($temporarySdk -and [IO.File]::Exists($temporarySdk)) { [IO.File]::Delete($temporarySdk) }
    }
    foreach ($name in @('wallpaper-control.exe', 'video-experiment.exe', 'web-experiment.exe')) {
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
        $allowedLicenses = @('MIT', 'MIT OR Apache-2.0', 'Apache-2.0 OR MIT', 'Unlicense OR MIT',
            '0BSD OR MIT OR Apache-2.0', 'Zlib OR Apache-2.0 OR MIT', 'MIT OR Zlib OR Apache-2.0',
            '(MIT OR Apache-2.0) AND Unicode-3.0', 'BSD-3-Clause OR Apache-2.0', 'Zlib')
        if ($package.license -notin $allowedLicenses) { throw "Review the license for $($package.name) $($package.version)." }
        $directory = Split-Path -Parent $package.manifest_path
        $names = if ($package.license -eq 'BSD-3-Clause OR Apache-2.0') { @('LICENSE.md') }
            elseif ($package.license -eq 'Zlib') { @('LICENSE') }
            elseif ($package.license -eq 'MIT') { @('LICENSE-MIT', 'LICENSE', 'LICENSE.md') }
            else { @('LICENSE-MIT', 'LICENSE-MIT.md') }
        $license = $null
        foreach ($name in $names) {
            $candidate = Join-Path $directory $name
            if ([IO.File]::Exists($candidate)) { $license = $candidate; break }
        }
        if (-not $license) { throw "License file missing for $($package.name) $($package.version)." }
        if ($package.license -eq 'MIT' -and [IO.Path]::GetFileName($license) -in @('LICENSE', 'LICENSE.md') -and
            -not [IO.File]::ReadAllText($license).StartsWith('MIT License')) {
            throw "Unexpected MIT license file for $($package.name) $($package.version)."
        }
        [void]$notice.AppendLine()
        [void]$notice.AppendLine("--- $($package.name) $($package.version) ---")
        $authors = @($package.authors | ForEach-Object { ($_ -replace '\s*<[^>]*>', '').Trim() })
        [void]$notice.AppendLine("Authors: $($authors -join ', ')")
        [void]$notice.AppendLine([IO.File]::ReadAllText($license))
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
    if ($temporarySpecs -and [IO.File]::Exists($temporarySpecs)) { [IO.File]::Delete($temporarySpecs) }
    [Environment]::SetEnvironmentVariable('CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER', $previousGnuLinker, 'Process')
    [Environment]::SetEnvironmentVariable('CARGO_ENCODED_RUSTFLAGS', $previousEncoded, 'Process')
    Pop-Location
}

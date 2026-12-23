<#
.SYNOPSIS
    Cross-compiles `crates/sync-ffi` for Android (`arm64-v8a`, `x86_64`) via `cargo-ndk`
    and generates Kotlin UniFFI bindings idempotently.

.DESCRIPTION
    Builds `libsync_ffi.so` into the Android `jniLibs` directory and generates Kotlin
    bindings using `uniffi-bindgen generate --library ... --language kotlin --out-dir ...`.
    Safe to run repeatedly on Windows PowerShell 5.1+ and PowerShell 7+.
#>
[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')]
    [string]$Profile = 'release',

    [int]$AndroidPlatform = 29,

    [string]$JniLibsOut,

    [string]$KotlinOut,

    [switch]$Offline,

    [switch]$NoFormat
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Assert-Tool {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Name,
        [Parameter(Mandatory = $true)]
        [string]$InstallHint
    )

    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if (-not $cmd) {
        throw "Required tool '$Name' was not found on PATH. $InstallHint"
    }
    return $cmd
}

function Resolve-AndroidNdk {
    $candidates = @(
        @($env:ANDROID_NDK_HOME, $env:NDK_HOME) |
            Where-Object { $_ -and (Test-Path -LiteralPath $_) }
    )

    if ($candidates.Count -gt 0) {
        return $candidates[0]
    }

    $sdkRoots = @(
        @(
            $env:ANDROID_HOME,
            $env:ANDROID_SDK_ROOT,
            (Join-Path $env:LOCALAPPDATA 'Android\Sdk')
        ) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
    )

    foreach ($sdk in $sdkRoots) {
        $ndkRoot = Join-Path $sdk 'ndk'
        if (Test-Path -LiteralPath $ndkRoot) {
            $versions = @(
                Get-ChildItem -LiteralPath $ndkRoot -Directory -ErrorAction SilentlyContinue |
                    Sort-Object Name -Descending
            )
            foreach ($dir in $versions) {
                $sourceProps = Join-Path $dir.FullName 'source.properties'
                if (Test-Path -LiteralPath $sourceProps) {
                    return $dir.FullName
                }
            }
        }
    }

    return $null
}

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not $JniLibsOut) {
    $androidMain = Join-Path (Join-Path (Join-Path $RepoRoot 'apps') 'android') 'app\src\main'
    $JniLibsOut = Join-Path $androidMain 'jniLibs'
}
if (-not $KotlinOut) {
    $androidMain = Join-Path (Join-Path (Join-Path $RepoRoot 'apps') 'android') 'app\src\main'
    $KotlinOut = Join-Path $androidMain 'java'
}

$null = Assert-Tool -Name 'rustup' -InstallHint 'Install Rust via https://rustup.rs/.'
$null = Assert-Tool -Name 'cargo' -InstallHint 'Install Rust toolchain via rustup.'
$null = Assert-Tool -Name 'cargo-ndk' -InstallHint 'Install via: cargo install cargo-ndk'
$uniffiBindgen = Assert-Tool -Name 'uniffi-bindgen' -InstallHint 'Install via: cargo install uniffi_bindgen --version 0.33.0 (or uniffi --features cli).'

if (-not $env:ANDROID_NDK_HOME -or -not (Test-Path -LiteralPath $env:ANDROID_NDK_HOME)) {
    $discoveredNdk = Resolve-AndroidNdk
    if (-not $discoveredNdk) {
        throw "Android NDK not found. Set ANDROID_NDK_HOME or install the NDK under `$env:ANDROID_HOME\ndk or `$env:LOCALAPPDATA\Android\Sdk\ndk via Android Studio SDK Manager."
    }
    $env:ANDROID_NDK_HOME = $discoveredNdk
}
Write-Host "Using ANDROID_NDK_HOME=$env:ANDROID_NDK_HOME"

# Idempotently ensure Android Rust targets are installed.
$installedTargets = @(& rustup target list --installed)
if ($LASTEXITCODE -ne 0) {
    throw "rustup target list --installed failed with exit code $LASTEXITCODE"
}

$requiredTargets = @('aarch64-linux-android', 'x86_64-linux-android')
foreach ($target in $requiredTargets) {
    if ($installedTargets -notcontains $target) {
        if ($Offline) {
            throw "Rust target '$target' is not installed and -Offline was specified."
        }
        Write-Host "Installing Rust target $target..."
        & rustup target add $target
        if ($LASTEXITCODE -ne 0) {
            throw "rustup target add $target failed with exit code $LASTEXITCODE"
        }
    }
}

# Idempotently create output directories.
$null = New-Item -ItemType Directory -Force -Path $JniLibsOut
$null = New-Item -ItemType Directory -Force -Path $KotlinOut

Push-Location $RepoRoot
try {
    $ndkArgs = @(
        'ndk',
        '-t', 'arm64-v8a',
        '-t', 'x86_64',
        '--platform', $AndroidPlatform.ToString(),
        '-o', $JniLibsOut,
        'build',
        '-p', 'sync-ffi'
    )
    if ($Profile -eq 'release') {
        $ndkArgs += '--release'
    }
    if ($Offline) {
        $ndkArgs += '--offline'
    }

    Write-Host "Running: cargo $($ndkArgs -join ' ')"
    & cargo @ndkArgs
    if ($LASTEXITCODE -ne 0) {
        throw "cargo ndk build failed with exit code $LASTEXITCODE"
    }

    $arm64So = Join-Path (Join-Path $JniLibsOut 'arm64-v8a') 'libsync_ffi.so'
    $x86_64So = Join-Path (Join-Path $JniLibsOut 'x86_64') 'libsync_ffi.so'

    foreach ($soPath in @($arm64So, $x86_64So)) {
        if (-not (Test-Path -LiteralPath $soPath)) {
            throw "Expected compiled shared library missing: $soPath"
        }
    }

    $bindgenArgs = @(
        'generate',
        '--library', $arm64So,
        '--language', 'kotlin',
        '--out-dir', $KotlinOut
    )
    if ($NoFormat) {
        $bindgenArgs += '--no-format'
    }

    Write-Host "Running: $($uniffiBindgen.Name) $($bindgenArgs -join ' ')"
    & $uniffiBindgen.Source @bindgenArgs
    if ($LASTEXITCODE -ne 0) {
        throw "uniffi-bindgen generate failed with exit code $LASTEXITCODE"
    }

    Write-Host "NDK build and Kotlin bindings generation succeeded:"
    Write-Host "  JNI libs: $JniLibsOut"
    Write-Host "  Kotlin:   $KotlinOut"
}
finally {
    Pop-Location
}

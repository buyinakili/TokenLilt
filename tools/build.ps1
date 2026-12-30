[CmdletBinding()]
param(
    [string]$OutDir = (Join-Path (Split-Path -Parent $PSScriptRoot) 'dist')
)
$ErrorActionPreference = 'Stop'
$src = Split-Path -Parent $PSScriptRoot
$OutDir = [IO.Path]::GetFullPath($OutDir)
$savedFlags = $env:CARGO_ENCODED_RUSTFLAGS
$savedCc = $env:CC
$savedAr = $env:AR
Push-Location -LiteralPath $src
try {
    $hostTriple = (& rustc -vV | Where-Object { $_ -like 'host: *' }) -replace '^host: ', ''
    if ($hostTriple -notin @('x86_64-pc-windows-gnu','x86_64-pc-windows-msvc')) {
        throw 'Use a Windows x64 Rust toolchain.'
    }
    $flags = @()
    if ($hostTriple -eq 'x86_64-pc-windows-gnu') {
        $null = Get-Command clang.exe,llvm-ar.exe,windres.exe -ErrorAction Stop
        $env:CC = 'clang'
        $env:AR = 'llvm-ar'
        $flags += @('-C','link-self-contained=yes','-C','link-arg=-fuse-ld=lld')
    }
    # Keep the builder's username and local directory layout out of Rust panic locations.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $flags += @("--remap-path-prefix=$cargoHome=/cargo","--remap-path-prefix=$src=/tokenlilt")
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    & cargo build --release --locked --bins
    if ($LASTEXITCODE) { throw 'Cargo build failed.' }
    $meta = & cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Cargo metadata failed.' }
    $version = $meta.packages[0].version
    $built = Join-Path $meta.target_directory 'release'
    [IO.Directory]::CreateDirectory($OutDir) | Out-Null
    $stage = Join-Path $OutDir ('staging-' + [guid]::NewGuid().ToString('N'))
    $package = Join-Path $stage 'TokenLilt'
    [IO.Directory]::CreateDirectory($package) | Out-Null
    foreach ($file in 'TokenLilt.exe','TokenLiltLink.exe') {
        Copy-Item -LiteralPath (Join-Path $built $file) -Destination $package
    }
    # Explicit allowlist. Never include even a single runtime profile, index or log.
    foreach ($file in 'AGENTS.md','install.ps1','install.cmd','LICENSE','THIRD-PARTY.txt','README.md',
            'README.en.md','ui\index.html','ui\app.js','ui\style.css','vendor\LICENSE.txt','vendor\NOTICE.txt',
            'docs\mini.png','docs\stats.png','docs\light.png','docs\calls.png') {
        $output = Join-Path $package $file
        [IO.Directory]::CreateDirectory((Split-Path -Parent $output)) | Out-Null
        Copy-Item -LiteralPath (Join-Path $src $file) -Destination $output
    }
    Copy-Item -LiteralPath "$src\vendor\WebView2Loader.dll" -Destination $package
    & "$package\install.ps1" -CheckOnly
    $zip = Join-Path $OutDir "TokenLilt-$version-windows-x64.zip"
    Compress-Archive -LiteralPath $package -DestinationPath $zip -Force
    $sha = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText("$zip.sha256", "$sha  " + [IO.Path]::GetFileName($zip) + [Environment]::NewLine)
    Write-Host "Verified package: $zip"
    Write-Host "SHA-256: $sha"
} finally {
    Pop-Location
    $env:CARGO_ENCODED_RUSTFLAGS = $savedFlags
    $env:CC = $savedCc
    $env:AR = $savedAr
}

param(
	[string]$Version = "",
	[switch]$SkipBuild,
	[switch]$Installer,
	[switch]$NoArchive
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

& node (Join-Path $root "scripts\product-config\generate.mjs")
if ($LASTEXITCODE -ne 0) { throw "product config generation failed (exit $LASTEXITCODE)" }

if (-not $Version) {
	$Version = (Get-Content package.json -Raw | ConvertFrom-Json).version
}

$stageRoot = Join-Path $root ".dev\package"
$stage = Join-Path $stageRoot "xboct-log-$Version-win-x64"
$dist = Join-Path $root "dist"
$productConfig = Get-Content -Raw (Join-Path $root "product.config.json") | ConvertFrom-Json

Write-Host "packaging xboct-log $Version for win-x64"

$cargoVersion = (Select-String -Path Cargo.toml -Pattern '^version = "([^"]+)"$').Matches[0].Groups[1].Value
if ($cargoVersion -ne $Version) {
	throw "Cargo.toml has $cargoVersion, expected $Version"
}

if (-not $SkipBuild) {
	pnpm build
	if ($LASTEXITCODE -ne 0) { throw "pnpm build failed (exit $LASTEXITCODE)" }

	cargo build --release --locked -p xboct-log-cli
	if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }
}

$targetDir = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
$binary = Join-Path $targetDir "release\xboct-log.exe"
if (-not (Test-Path $binary)) { throw "the rust binary is missing: $binary" }

$web = Join-Path $root "build"
$webManifest = Join-Path $web "xboct-log-web.json"
if (-not (Test-Path (Join-Path $web "index.html"))) {
	throw "build\index.html is missing; run pnpm build"
}
if (-not (Test-Path $webManifest)) {
	throw "build\xboct-log-web.json is missing; run pnpm build"
}
$manifest = Get-Content -Raw $webManifest | ConvertFrom-Json
if ($manifest.app -ne "xboct-log" -or $manifest.version -ne $Version) {
	throw "build\xboct-log-web.json does not match xboct-log $Version; run pnpm build"
}

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage, $dist | Out-Null

Copy-Item $binary (Join-Path $stage "xboct-log.exe")
Copy-Item $web (Join-Path $stage "web") -Recurse

$portable = @(
	'@echo off',
	'setlocal',
	"`"%~dp0xboct-log.exe`" --data `"%~dp0data`" --port $($productConfig.productPort) %*"
) -join "`r`n"
Set-Content (Join-Path $stage "xboct-log-portable.cmd") ($portable + "`r`n") -Encoding ascii

$readme = @(
	'Xboct Log',
	'',
	'Start: double-click xboct-log-portable.cmd',
	'Your data stays in the data folder next to this file.',
	"The app listens on port $($productConfig.productPort); pass another port as the first argument if it is taken.",
	'',
	'Backups, media and the database live in the data folder, and are kept when the app is updated.'
) -join "`r`n"
Set-Content (Join-Path $stage "README.txt") ($readme + "`r`n") -Encoding utf8

$zip = Join-Path $dist "xboct-log-$Version-win-x64.zip"
if (-not $NoArchive) {
	if (Test-Path $zip) { Remove-Item -Force $zip }
	Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
	Write-Host "archive: $zip"
}

if ($Installer) {
	$iscc = Get-Command iscc -ErrorAction SilentlyContinue
	if (-not $iscc) {
		throw "iscc not found. Install Inno Setup 6 and rerun with -Installer."
	}
	& $iscc.Source "/DAppVersion=$Version" "/DStageDir=$stage" "/DOutputDir=$dist" (Join-Path $root "installer\xboct-log.iss")
	if ($LASTEXITCODE -ne 0) { throw "iscc failed" }
	Write-Host "installer: $dist"
}

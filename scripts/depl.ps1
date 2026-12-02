$ErrorActionPreference = "Stop"

. (Join-Path $PSScriptRoot "instance-config.ps1")
. (Join-Path $PSScriptRoot "nssm-service.ps1")

if (-not (Get-Command nssm -ErrorAction SilentlyContinue)) { throw "nssm is not on PATH" }

$instances = @("pet", "work")
$Repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$targets = @()

foreach ($instance in $instances) {
	$cfg = Read-InstanceConfig -Instance $instance
	$service = Resolve-ServiceName (Get-InstanceValue $cfg "SERVICE" "")

	$application = Get-ServiceValue $service "Application"
	if ((Split-Path $application -Leaf) -ne "xboct-log.exe") {
		throw "${instance}: service '$service' runs '$application'; it must run xboct-log.exe directly"
	}

	$appDir = Split-Path $application -Parent
	$port = 0
	$parameters = (Get-ServiceValue $service "AppParameters") -split '\s+'
	for ($i = 0; $i -lt $parameters.Count - 1; $i++) {
		if ($parameters[$i] -eq "--port") { $port = [int]$parameters[$i + 1] }
	}
	if ($port -le 0) { throw "${instance}: service '$service' has no --port in its arguments" }

	$status = (Invoke-Nssm @("status", $service)).Text
	if ($status -eq "") { throw "${instance}: service '$service' does not exist" }

	$targets += [pscustomobject]@{
		Instance  = $instance
		Service   = $service
		AppDir    = $appDir
		Port      = $port
	}
}

foreach ($target in $targets) {
	try {
		$backup = Invoke-RestMethod -Uri "http://127.0.0.1:$($target.Port)/api/backup" -Method Post `
			-ContentType "application/json" -Body "{}" -TimeoutSec 30
	}
	catch {
		throw "$($target.Instance): the database backup failed: $($_.Exception.Message)"
	}
	if ($backup.ok -ne $true) {
		throw "$($target.Instance): the database backup failed: $($backup.error)"
	}
	Write-Host "$($target.Instance) database backup: $($backup.path)"
}

Write-Host "building the spa"
Push-Location $Repo
try {
	pnpm build
	if ($LASTEXITCODE -ne 0) { throw "pnpm build failed (exit $LASTEXITCODE)" }

	Write-Host "building the rust binary"
	cargo build --release --locked -p xboct-log-cli
	if ($LASTEXITCODE -ne 0) { throw "cargo build failed (exit $LASTEXITCODE)" }
}
finally {
	Pop-Location
}

$targetDir = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
$binary = Join-Path $targetDir "release\xboct-log.exe"
if (-not (Test-Path $binary)) { throw "the rust binary is missing: $binary" }

$web = Join-Path $Repo "build"
if (-not (Test-Path (Join-Path $web "index.html"))) {
	throw "build\index.html is missing; run pnpm build"
}

$index = Get-Item (Join-Path $web "index.html")
$newest = @(
	Get-ChildItem (Join-Path $Repo "src") -Recurse -File
	if (Test-Path (Join-Path $Repo "static")) { Get-ChildItem (Join-Path $Repo "static") -Recurse -File }
	Get-Item (Join-Path $Repo "vite.config.ts"), (Join-Path $Repo "package.json")
) | Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
if ($null -ne $newest -and $newest.LastWriteTimeUtc -gt $index.LastWriteTimeUtc) {
	throw "build\index.html is older than $($newest.FullName); rebuild with pnpm build"
}

$head = (git -C $Repo rev-parse HEAD).Trim()
$manifest = @()
foreach ($target in $targets) {
	New-Item -ItemType Directory -Force $target.AppDir, (Join-Path $target.AppDir "logs"), (Join-Path $target.AppDir "web") | Out-Null
	$manifest += [ordered]@{
		Instance  = $target.Instance
		Service   = $target.Service
		AppDir    = $target.AppDir
		Port      = $target.Port
		SourceExe = $binary
		SourceWeb = $web
		Version   = $head
	}
}
$manifestPath = Join-Path $env:TEMP "xboct-log-depl-manifest.json"
ConvertTo-Json -InputObject $manifest -Depth 4 | Set-Content $manifestPath -Encoding UTF8

$apply = Join-Path $PSScriptRoot "depl-apply.ps1"
$log = Join-Path $env:TEMP "xboct-log-depl.log"
$applyArgs = @(
	"-NoProfile", "-ExecutionPolicy", "Bypass", "-File", $apply,
	"-Manifest", $manifestPath,
	"-Log", $log
)
$commandLine = ($applyArgs | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join " "

Write-Host "the next step stops the services, so Windows asks for administrator rights"
Remove-Item $log -ErrorAction SilentlyContinue
try {
	$child = Start-Process powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList $commandLine
}
catch {
	throw "the deploy was cancelled: it needs administrator rights to stop and start the services"
}

if (Test-Path $log) { Get-Content $log | ForEach-Object { Write-Host $_ } }
exit $child.ExitCode

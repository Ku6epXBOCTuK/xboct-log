param(
	[Parameter(Mandatory)][string]$Manifest,
	[string]$Log = ""
)

$ErrorActionPreference = "Stop"

. (Join-Path $PSScriptRoot "nssm-service.ps1")

Assert-Elevated

if ($Log) { Start-Transcript -Path $Log -Force | Out-Null }

$targets = Get-Content $Manifest -Raw -Encoding UTF8 | ConvertFrom-Json

function Read-Status([string]$Service) {
	return (Invoke-Nssm @("status", $Service)).Text
}

function Wait-Status([string]$Service, [string]$Expected, [int]$Seconds = 30) {
	$deadline = (Get-Date).AddSeconds($Seconds)
	while ((Get-Date) -lt $deadline) {
		if ((Read-Status $Service) -eq $Expected) { return $true }
		Start-Sleep -Milliseconds 500
	}
	return $false
}

function Wait-Health([int]$Port, [int]$Seconds = 40) {
	$health = "http://127.0.0.1:$Port/api/health"
	$deadline = (Get-Date).AddSeconds($Seconds)
	while ((Get-Date) -lt $deadline) {
		try {
			$answer = Invoke-RestMethod -Uri $health -TimeoutSec 3
			if ($answer.ok -eq $true) { return $answer }
		}
		catch {
			# NOTE: the service needs a moment after nssm reports it running.
		}
		Start-Sleep -Milliseconds 500
	}
	return $null
}

function Stop-App([string]$Service) {
	if ((Read-Status $Service) -eq "SERVICE_STOPPED") { return }
	$result = Invoke-Nssm @("stop", $Service)
	if (Wait-Status $Service "SERVICE_STOPPED" 15) { return }

	$wrapper = (Get-CimInstance Win32_Service -Filter "Name='$Service'").ProcessId
	foreach ($childId in @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$wrapper" | Select-Object -ExpandProperty ProcessId)) {
		Stop-Process -Id $childId -Force -ErrorAction SilentlyContinue
	}
	if (Wait-Status $Service "SERVICE_STOPPED" 15) { return }

	throw "service '$Service' did not stop: status $(Read-Status $Service), nssm said '$($result.Text)'"
}

function Start-App([string]$Service) {
	$null = Invoke-Nssm @("start", $Service)
	if (-not (Wait-Status $Service "SERVICE_RUNNING" 20)) {
		throw "service '$Service' did not start: status $(Read-Status $Service)"
	}
}

# NOTE: nssm reports stopped while the old process still holds its image file
function Copy-Binary([string]$Source, [string]$Target) {
	$deadline = (Get-Date).AddSeconds(15)
	while ($true) {
		try {
			Copy-Item $Source $Target -Force
			return
		}
		catch {
			if ((Get-Date) -ge $deadline) { throw }
			Start-Sleep -Milliseconds 500
		}
	}
}

foreach ($target in $targets) {
	$service = $target.Service
	$appDir = $target.AppDir
	Write-Host "$($target.Instance): stopping the service to replace the binary"
	Stop-App $service
	try {
		Copy-Binary $target.SourceExe (Join-Path $appDir "xboct-log.exe")
		$null = robocopy $target.SourceWeb (Join-Path $appDir "web") /MIR /NFL /NDL /NJH /NJS
		if ($LASTEXITCODE -ge 8) { throw "robocopy failed (exit $LASTEXITCODE)" }
		"$($target.Version)  $(Get-Date -Format o)" | Set-Content (Join-Path $appDir "version.txt")
	}
	catch {
		Start-App $service
		throw "$($target.Instance): $($_.Exception.Message)"
	}

	Start-App $service

	$answer = Wait-Health $target.Port
	if ($null -eq $answer) {
		throw "$($target.Instance): the rust binary did not answer http://127.0.0.1:$($target.Port)/api/health; check the service log in $(Join-Path $appDir 'logs')"
	}

	Write-Host "$($target.Instance): deployed $($target.Version) to $appDir"
	Write-Host "$($target.Instance): health: $($answer | ConvertTo-Json -Compress)"
}

Write-Host "deployed $($targets.Count) instances"

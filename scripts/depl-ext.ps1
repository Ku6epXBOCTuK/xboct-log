$ErrorActionPreference = "Stop"

$instanceDir = $env:XBOCT_LOG_INSTANCE_DIR
if (-not $instanceDir) {
	$instanceDir = [Environment]::GetEnvironmentVariable("XBOCT_LOG_INSTANCE_DIR", "User")
}
if (-not $instanceDir) {
	throw "set XBOCT_LOG_INSTANCE_DIR to the folder with pet.env, work.env and vscode.env"
}

$config = Join-Path $instanceDir "vscode.env"
if (-not (Test-Path $config)) {
	throw "extension config not found: $config; copy scripts/vscode.example there and fill both commands"
}

$values = @{}
foreach ($line in Get-Content $config) {
	$text = $line.Trim()
	if (-not $text -or $text.StartsWith("#")) { continue }
	$eq = $text.IndexOf("=")
	if ($eq -lt 1) { continue }
	$key = $text.Substring(0, $eq).Trim()
	$value = $text.Substring($eq + 1).Trim()
	if ($value.Length -ge 2) {
		$quote = $value.Substring(0, 1)
		if (($quote -eq '"' -or $quote -eq "'") -and $value.EndsWith($quote)) {
			$value = $value.Substring(1, $value.Length - 2)
		}
	}
	$values[$key] = $value
}

$commands = @("INSTALLED_CODE_CMD", "PORTABLE_CODE_CMD")
foreach ($key in $commands) {
	if (-not $values.ContainsKey($key) -or -not $values[$key]) {
		throw "$key is missing in $config; both installed and portable VS Code are required"
	}
}

$Repo = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Write-Host "building the vsix"
Push-Location $Repo
try {
	pnpm build:ext
	if ($LASTEXITCODE -ne 0) { throw "pnpm build:ext failed (exit $LASTEXITCODE)" }
}
finally {
	Pop-Location
}

$vsix = @(Get-ChildItem (Join-Path $Repo "vscode-extension") -File -Filter "*.vsix" |
	Where-Object { $_.Name -notmatch "debug" } |
	Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1)
if (-not $vsix) { throw "no vsix found in $(Join-Path $Repo 'vscode-extension')" }
Write-Host "vsix: $($vsix[0].FullName)"

foreach ($key in $commands) {
	$code = $values[$key]
	Write-Host "${key}: installing the extension"
	& $code "--install-extension" $vsix[0].FullName --force
	if ($LASTEXITCODE -ne 0) { throw "${key}: extension install failed (exit $LASTEXITCODE)" }
}

Write-Host "the extension is installed in both VS Code instances"

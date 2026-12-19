# Debugs a small program through a real VS Code (own user-data and extensions folders)
# with each target and prints the checks. Needs:
#   emulator\build-web-dap.cmd and "npm run build" (webview target),
#   cargo build -p dap1802 -p asm1802 in emulator\ (standalone target, and the fixture).
#   powershell -File test\e2e\run.ps1 [-Targets webview,standalone]
param([string]$Targets = "standalone,webview")
$ext = Resolve-Path (Join-Path $PSScriptRoot "..\..")
$repo = Resolve-Path (Join-Path $ext "..\..")
$bin = Join-Path $repo "emulator\target\debug"
$code = Join-Path $env:LOCALAPPDATA "Programs\Microsoft VS Code\Code.exe"
$t = Join-Path $env:TEMP "rca1802-e2e"
Remove-Item -Recurse -Force $t -ErrorAction SilentlyContinue
$fixture = Join-Path $t "fixture"
New-Item -ItemType Directory -Force $fixture, (Join-Path $t "ud\User") | Out-Null
Copy-Item (Join-Path $PSScriptRoot "fixture\prog.asm") $fixture
Push-Location $fixture
& (Join-Path $bin "asm1802.exe") prog.asm -l | Out-Null
Pop-Location
if (-not (Test-Path (Join-Path $fixture "prog.hex"))) { throw "the fixture did not assemble" }

# Settings: where the standalone adapter is, and no noise.
@{
    "rca1802.adapterPath" = (Join-Path $bin "dap1802.exe")
    "workbench.startupEditor" = "none"
    "telemetry.telemetryLevel" = "off"
    "update.mode" = "none"
} | ConvertTo-Json | Set-Content (Join-Path $t "ud\User\settings.json")

$env:FIXTURE = $fixture
$env:REPO = $repo
$env:RESULT_FILE = Join-Path $t "result.json"
$env:TARGETS = $Targets
$p = Start-Process $code -PassThru -RedirectStandardOutput (Join-Path $t "out.txt") -RedirectStandardError (Join-Path $t "err.txt") -ArgumentList @(
    "--user-data-dir", (Join-Path $t "ud"), "--extensions-dir", (Join-Path $t "ext"),
    "--extensionDevelopmentPath", $ext, "--extensionTestsPath", (Join-Path $ext "test\e2e\index.js"),
    "--disable-workspace-trust", "--new-window", $fixture)
if (-not $p.WaitForExit(240000)) { $p.Kill($true); "TIMEOUT" }
if (Test-Path $env:RESULT_FILE) {
    $r = Get-Content $env:RESULT_FILE -Raw | ConvertFrom-Json
    foreach ($c in $r.results) { "{0}  {1}  {2}" -f $(if ($c.ok) { "PASS" } else { "FAIL" }), $c.name, $(if (-not $c.ok) { $c.detail }) }
    if ($r.error) { "ERROR: " + $r.error }
    if (($r.results | Where-Object { -not $_.ok }).Count -gt 0) { exit 1 }
} else {
    "no result file; VS Code output:"
    Get-Content (Join-Path $t "err.txt") -ErrorAction SilentlyContinue | Select-Object -Last 20
    exit 1
}

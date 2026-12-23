# Installs silently on the runner, and checks that the service runs and that
# uninstalling takes it away.
$ErrorActionPreference = "Stop"

$setup = Get-ChildItem target/release/bundle/nsis/*-setup.exe | Select-Object -First 1
Start-Process -FilePath $setup.FullName -ArgumentList "/S" -Wait
Start-Sleep -Seconds 3
if ((Get-Service LastgigHelper).Status -ne "Running") { throw "The helper is not running" }

# "_?=" makes the uninstaller finish before returning. It must come last,
# without quotes.
$dir = Join-Path $env:ProgramFiles "Lastgig"
Start-Process -FilePath (Join-Path $dir "uninstall.exe") -ArgumentList "/S _?=$dir" -Wait
if (Get-Service LastgigHelper -ErrorAction SilentlyContinue) { throw "The helper is still there" }
if (Test-Path (Join-Path $dir "helper\lastgig-helper.exe")) { throw "The helper's file is still there" }

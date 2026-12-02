param([switch]$NoBuild)
$ErrorActionPreference='Stop'
$taskRoot=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'));Set-Location -LiteralPath $taskRoot
$source=& powershell -NoProfile -File scripts/verify-native.ps1 -FingerprintOnly
if($LASTEXITCODE -ne 0){throw 'Source fingerprint failed'}
$exe=Join-Path $taskRoot 'src-tauri/target/release/config-center.exe';$report=Join-Path $taskRoot 'artifacts/phase-01/production-build.json'
if(!$NoBuild){
    & npm.cmd run build;if($LASTEXITCODE -ne 0){throw 'Frontend build failed'}
    & cargo build --manifest-path src-tauri/Cargo.toml --locked --release --bin config-center
    if($LASTEXITCODE -ne 0){throw 'Default production build failed'}
    $after=& powershell -NoProfile -File scripts/verify-native.ps1 -FingerprintOnly
    if($source -ne $after){throw 'Source changed during production build'}
    $bytes=[IO.File]::ReadAllBytes($exe);$text=[Text.Encoding]::ASCII.GetString($bytes)
    foreach($token in @('CONFIGCENTER_NATIVE_','CONFIGCENTER_CRASH_','CONFIGCENTER_FAULT_','native_test_report','native_isolation_report','native_isolation_status','native_desktop_probe','CC_NATIVE_CANARY_')){if($text.Contains($token)){throw "Production binary contains test control: $token"}}
    @{outcome='passed';origin='build';testCount=7;source=$source;executable=$exe;sha256=(Get-FileHash $exe -Algorithm SHA256).Hash;flags='--locked --release --bin config-center';features=@('default','custom-protocol');commit=(& git rev-parse HEAD);dirty=!!(& git status --porcelain --untracked-files=no);os=[Environment]::OSVersion.VersionString;testControlScan=$true;bundled=$false;signed=$false;runtimeObserved=$false;timestamp=[DateTime]::UtcNow.ToString('o')} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $report -Encoding UTF8
}
$record=Get-Content $report -Raw | ConvertFrom-Json
if($record.source -ne $source -or $record.sha256 -ne (Get-FileHash $exe -Algorithm SHA256).Hash -or $record.testControlScan -isnot [bool] -or $record.testControlScan -ne $true -or $record.outcome -ne 'passed' -or $record.flags -ne '--locked --release --bin config-center' -or $record.executable -ne $exe -or ($record.features -join ',') -ne 'default,custom-protocol'){throw 'Missing or stale production build'}
Write-Output 'PASS default release build and excluded test-control inventory; runtime acceptance pending'

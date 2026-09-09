param([ValidateSet('tracer','editor','conflict','outcomes')][string]$Scenario='tracer',[switch]$NoBuild)
$ErrorActionPreference='Stop'
$taskRoot=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Set-Location -LiteralPath $taskRoot
$artifactRoot=Join-Path $taskRoot 'artifacts/phase-01'
New-Item -ItemType Directory -Path $artifactRoot -Force | Out-Null
$exe=Join-Path $taskRoot 'src-tauri/target/debug/configcenter.exe'
$receipt=Join-Path $artifactRoot 'native-build.json'
function Get-SourceFingerprint {
    $paths=@('package.json','package-lock.json','rust-toolchain.toml','vite.config.ts','tsconfig.json','index.html')
    $paths+=Get-ChildItem -LiteralPath (Join-Path $taskRoot 'src') -Recurse -File | ForEach-Object { $_.FullName.Substring($taskRoot.Length+1) }
    foreach($folder in @('src-tauri/src','src-tauri/migrations','src-tauri/capabilities','src-tauri/permissions','scripts')) {
        if(Test-Path -LiteralPath (Join-Path $taskRoot $folder)) { $paths+=Get-ChildItem -LiteralPath (Join-Path $taskRoot $folder) -Recurse -File | ForEach-Object { $_.FullName.Substring($taskRoot.Length+1) } }
    }
    $paths+=@('src-tauri/Cargo.toml','src-tauri/Cargo.lock','src-tauri/build.rs','src-tauri/tauri.conf.json','src-tauri/icons/icon.ico','src-tauri/icons/icon.png')
    $lines=$paths | Sort-Object -Unique | ForEach-Object { $p=Join-Path $taskRoot $_; if(!(Test-Path -LiteralPath $p)){throw "Missing build source: $_"}; "$_`t$((Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash)" }
    $bytes=[Text.Encoding]::UTF8.GetBytes(($lines -join "`n"))
    $sha=[Security.Cryptography.SHA256]::Create()
    try { return ([BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-','') } finally { $sha.Dispose() }
}
if(!$NoBuild) {
    & npm.cmd --prefix . run build
    if($LASTEXITCODE -ne 0){throw 'Frontend build failed'}
    & cargo build --manifest-path src-tauri/Cargo.toml --locked --features native-test --bin configcenter
    if($LASTEXITCODE -ne 0){throw 'Native build failed'}
    @{source=Get-SourceFingerprint;flags='--locked --features native-test --bin configcenter';executable=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash;builtAt=[DateTime]::UtcNow.ToString('o')} | ConvertTo-Json | Set-Content -LiteralPath $receipt -Encoding UTF8
}
if(!(Test-Path -LiteralPath $receipt) -or !(Test-Path -LiteralPath $exe)){throw 'Missing native-test build receipt or executable'}
$build=Get-Content -LiteralPath $receipt -Raw | ConvertFrom-Json
if($build.source -ne (Get-SourceFingerprint) -or $build.executable -ne (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -or $build.flags -ne '--locked --features native-test --bin configcenter'){throw 'Stale source/build fingerprint or feature mismatch'}
$runRoot=Join-Path $artifactRoot ([Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $runRoot | Out-Null
$dataset=Join-Path $runRoot 'store.sqlite'
function Invoke-OwnedNative([string]$Step) {
    $output=Join-Path $runRoot "$Step.json"
    $env:CONFIGCENTER_NATIVE_DATASET=$dataset
    $env:CONFIGCENTER_NATIVE_REPORT=$output
    $env:CONFIGCENTER_NATIVE_SCENARIO=$Step
    $child=$null
    try {
        $child=Start-Process -FilePath $exe -PassThru -WindowStyle Hidden
        if(!$child.WaitForExit(45000)){throw "Native scenario timed out: $Step"}
        if($child.ExitCode -ne 0){throw "Native process failed: $Step"}
        if(!(Test-Path -LiteralPath $output)){throw "Native process omitted evidence: $Step"}
        $result=Get-Content -LiteralPath $output -Raw | ConvertFrom-Json
        if(!$result.passed -or $result.pid -ne $child.Id){throw "Native assertion failed: $Step"}
        $result | Add-Member -NotePropertyName processTerminated -NotePropertyValue $true
        return $result
    } finally {
        if($child -and !$child.HasExited){Stop-Process -Id $child.Id -ErrorAction SilentlyContinue}
        Remove-Item Env:CONFIGCENTER_NATIVE_DATASET,Env:CONFIGCENTER_NATIVE_REPORT,Env:CONFIGCENTER_NATIVE_SCENARIO -ErrorAction SilentlyContinue
    }
}
$first=Invoke-OwnedNative 'tracer-create'
$second=Invoke-OwnedNative 'tracer-reopen'
if($first.uiSaveActions -ne 1 -or $first.pid -eq $second.pid -or $first.configId -ne $second.configId -or $first.revisionId -ne $second.revisionId -or $first.bodyHash -ne $second.bodyHash){throw 'UI save/reopen identity mismatch'}
$runs=@($first,$second)
if($Scenario -eq 'outcomes'){
    foreach($step in @('outcomes-before','outcomes-after')){
        $outcome=Invoke-OwnedNative $step
        foreach($assertion in @('unknown-blocks-write','unknown-preserves-submitted-draft')){
            if($outcome.uiAssertions -notcontains $assertion){throw "Missing outcome assertion: $assertion"}
        }
        $required=if($step -eq 'outcomes-before'){'before-commit-response-loss-remains-unknown'}else{'after-commit-response-loss-reconciled'}
        if($outcome.uiAssertions -notcontains $required){throw "Missing outcome assertion: $required"}
        $runs+=$outcome
    }
}
if($Scenario -eq 'conflict'){
    $conflict=Invoke-OwnedNative 'conflict'
    foreach($assertion in @('two-owned-ui-callers','single-winner','losing-draft-and-base-preserved','conflict-read-confirmation')){
        if($conflict.uiAssertions -notcontains $assertion){throw "Missing conflict assertion: $assertion"}
    }
    if($conflict.nativeWriteCallers -ne 2){throw 'Conflict did not exercise both owned IPC callers'}
    $runs+=$conflict
}
if($Scenario -eq 'editor'){
    $editorResult=Invoke-OwnedNative 'editor'
    foreach($assertion in @('incomplete-read-blocks-save','injected-read-failure-retry','same-object-reload-resets-model')) {
        if($editorResult.uiAssertions -notcontains $assertion){throw "Missing editor assertion: $assertion"}
    }
    foreach($assertion in @('dirty-cancel-safe-focus','dirty-cancel-preserves-draft','invalid-json-blocks-save','diagnostic-focuses-editor','valid-json-recovers','dirty-discard-closes-new','unchanged-shortcut-suppressed','one-item-list','duplicate-name-preserves-draft','many-item-list','keyboard-save','escape-dirty-guard')) {
        if($editorResult.uiAssertions -notcontains $assertion){throw "Missing editor assertion: $assertion"}
    }
    $runs+=$editorResult
}
@{scenario=$Scenario;passed=$true;build=$build;runs=$runs;timestamp=[DateTime]::UtcNow.ToString('o')} | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $artifactRoot "$Scenario.json") -Encoding UTF8
Write-Output "PASS native $Scenario ($($runs.Count) owned processes)"

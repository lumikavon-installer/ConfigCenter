param([ValidateSet('tracer','editor','conflict','outcomes','crash','secrets','secret-states')][string]$Scenario='tracer',[switch]$NoBuild)
$ErrorActionPreference='Stop'
$taskRoot=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Set-Location -LiteralPath $taskRoot
$artifactRoot=Join-Path $taskRoot 'artifacts/phase-01'
New-Item -ItemType Directory -Path $artifactRoot -Force | Out-Null
$exe=Join-Path $taskRoot 'src-tauri/target/debug/configcenter.exe'
$receipt=Join-Path $artifactRoot 'native-build.json'
function Get-SourceFingerprint {
    $paths=@('package.json','package-lock.json','rust-toolchain.toml','vite.config.ts','tsconfig.json','index.html','secret-entry.html')
    $paths+=Get-ChildItem -LiteralPath (Join-Path $taskRoot 'src') -Recurse -File | ForEach-Object { $_.FullName.Substring($taskRoot.Length+1) }
    foreach($folder in @('src-tauri/src','src-tauri/tests','src-tauri/migrations','src-tauri/capabilities','src-tauri/permissions','scripts')) {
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
    $crashTest=$null
    if($Scenario -eq 'crash'){
        $messages=& cargo test --manifest-path src-tauri/Cargo.toml --locked --features native-test --test crash_atomicity --no-run --message-format=json
        if($LASTEXITCODE -ne 0){throw 'Crash fixture build failed'}
        foreach($line in $messages){
            if($line.StartsWith('{')){$artifact=$line | ConvertFrom-Json;if($artifact.reason -eq 'compiler-artifact' -and $artifact.target.name -eq 'crash_atomicity' -and $artifact.executable){$crashTest=$artifact.executable}}
        }
        if(!$crashTest){throw 'Missing compiled crash test executable'}
    }
    $buildRecord=@{source=Get-SourceFingerprint;flags='--locked --features native-test --bin configcenter';executable=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash;builtAt=[DateTime]::UtcNow.ToString('o')}
    if($crashTest){$buildRecord.crashTest=$crashTest;$buildRecord.crashTestHash=(Get-FileHash -LiteralPath $crashTest -Algorithm SHA256).Hash;$buildRecord.fixtureHash=(Get-FileHash -LiteralPath (Join-Path $taskRoot 'src-tauri/target/debug/crash_fixture.exe') -Algorithm SHA256).Hash}
    $buildRecord | ConvertTo-Json | Set-Content -LiteralPath $receipt -Encoding UTF8
}
if(!(Test-Path -LiteralPath $receipt) -or !(Test-Path -LiteralPath $exe)){throw 'Missing native-test build receipt or executable'}
$build=Get-Content -LiteralPath $receipt -Raw | ConvertFrom-Json
if($build.source -ne (Get-SourceFingerprint) -or $build.executable -ne (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -or $build.flags -ne '--locked --features native-test --bin configcenter'){throw 'Stale source/build fingerprint or feature mismatch'}
if($Scenario -eq 'crash'){
    if(!$build.crashTest -or !(Test-Path -LiteralPath $build.crashTest)){throw 'Missing crash build receipt; run -Scenario crash without -NoBuild first'}
    if($build.crashTestHash -ne (Get-FileHash -LiteralPath $build.crashTest -Algorithm SHA256).Hash -or $build.fixtureHash -ne (Get-FileHash -LiteralPath (Join-Path $taskRoot 'src-tauri/target/debug/crash_fixture.exe') -Algorithm SHA256).Hash){throw 'Stale crash test or child fixture executable'}
    $output=& $build.crashTest --nocapture --test-threads=1
    if($LASTEXITCODE -ne 0){throw 'Crash test failed'}
    $evidence=@($output | Where-Object { $_.Contains('CRASH_EVIDENCE:') } | ForEach-Object { $_.Substring($_.IndexOf('CRASH_EVIDENCE:')+15) | ConvertFrom-Json })
    if($evidence.Count -ne 4 -or ($evidence | Where-Object kind -eq 'boundaries').cases -ne 28 -or ($evidence | Where-Object kind -eq 'secret-boundaries').cases -ne 44 -or ($evidence | Where-Object kind -eq 'cancellation').cases -ne 4 -or ($evidence | Where-Object kind -eq 'busy').cases -ne 1){throw 'Missing crash coverage evidence'}
    @{scenario='crash';passed=$true;build=$build;evidence=$evidence;powerLossProof=$false;timestamp=[DateTime]::UtcNow.ToString('o')} | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $artifactRoot 'crash.json') -Encoding UTF8
    Write-Output 'PASS native crash (28 ordinary + 44 secret boundary cases, 4 cancellation cases, 1 real busy lock)'
    return
}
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
if($Scenario -in @('secrets','secret-states')){
    if($Scenario -eq 'secret-states'){
        foreach($failure in @('locked','denied','unavailable','cancelled')){
            $fault=Invoke-OwnedNative "secret-failure-$failure"
            if($fault.vaultProvenance -ne 'port-injection' -or !$fault.canaryScan){throw 'Missing explicit fault provenance or canary evidence'}
            foreach($assertion in @('safe-vault-error-copy','failure-retains-nonsecret-draft','fresh-entry-required','ordinary-dom-no-canary')){if($fault.uiAssertions -notcontains $assertion){throw "Missing vault state assertion: $assertion"}}
            $runs+=$fault
        }
    }
    $saved=Invoke-OwnedNative $Scenario
    $required=if($Scenario -eq 'secrets'){@('main-cannot-claim-submit-cancel','metadata-begin-allowed','trusted-save-committed','ordinary-dom-no-canary')}else{@('zero-fields-no-window','one-field-cancel-retains-draft','many-fields-atomic-save','masked-empty-focus-scroll-keyboard')}
    foreach($assertion in $required){if($saved.uiAssertions -notcontains $assertion){throw "Missing secret assertion: $assertion"}}
    if(!$saved.trustedSubmit -or !$saved.canaryScan){throw 'Missing native secret submission/canary proof'}
    $reopened=Invoke-OwnedNative 'secrets-reopen'
    if(!$reopened.authenticated -or $saved.pid -eq $reopened.pid -or $saved.revisionId -ne $reopened.revisionId -or $saved.bodyHash -ne $reopened.bodyHash){throw 'Missing native authenticated reopen'}
    $runs+=@($saved,$reopened)
}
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

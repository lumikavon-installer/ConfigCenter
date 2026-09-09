param()
$ErrorActionPreference='Stop'
$taskRoot=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'));Set-Location -LiteralPath $taskRoot
$artifactRoot=Join-Path $taskRoot 'artifacts/phase-01'
$source=& powershell -NoProfile -File scripts/verify-native.ps1 -FingerprintOnly
if($LASTEXITCODE -ne 0){throw 'Source fingerprint failed'}
$cases=@(
    @{name='rust-default';arguments='test --manifest-path src-tauri/Cargo.toml --locked --lib --tests';minimum=25;origin='integration'},
    @{name='vault';arguments='test --manifest-path src-tauri/Cargo.toml --locked --test windows_vault -- --ignored --test-threads=1';minimum=2;origin='native'}
)
foreach($case in $cases){
    $stdout=Join-Path $artifactRoot ($case.name+'.stdout');$stderr=Join-Path $artifactRoot ($case.name+'.stderr')
    $child=Start-Process -FilePath 'cargo' -ArgumentList $case.arguments -WindowStyle Hidden -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $null=$child.Handle
    if(!$child.WaitForExit(300000)){Stop-Process -Id $child.Id;throw 'Test process exceeded five minutes'}
    $text=[IO.File]::ReadAllText($stdout)+[IO.File]::ReadAllText($stderr)
    $passed=@([regex]::Matches($text,'(?m)^test ([^\r\n ]+) \.\.\. ok\r?$') | ForEach-Object { $_.Groups[1].Value })
    if($child.ExitCode -ne 0 -or $passed.Count -lt $case.minimum){throw "Missing positive test evidence: $($case.name); exit=$($child.ExitCode), count=$($passed.Count)"}
    $executables=@([regex]::Matches($text,'\((src-tauri[^\r\n]+\.exe)\)') | ForEach-Object { $path=Join-Path $taskRoot $_.Groups[1].Value;@{path=$_.Groups[1].Value;sha256=(Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash} })
    # Cargo lists the ignored vault test binary while collecting the default suite.
    # Its explicit ignored run follows and legitimately rewrites that executable, so its
    # identity belongs only to the vault report.
    if($case.name -eq 'rust-default'){$executables=@($executables | Where-Object {$_.path -notmatch 'windows_vault-'})}
    if(!$executables.Count){throw 'No compiled test binary identities'}
    $after=& powershell -NoProfile -File scripts/verify-native.ps1 -FingerprintOnly
    if($source -ne $after){throw 'Source changed during tests'}
    @{scenario=$case.name;outcome='passed';origin=$case.origin;testCount=$passed.Count;tests=$passed;executables=$executables;source=$source;pid=$child.Id;exitCode=$child.ExitCode;processTerminated=$true;os=[Environment]::OSVersion.VersionString;command=('cargo '+$case.arguments);timestamp=[DateTime]::UtcNow.ToString('o');stdoutHash=(Get-FileHash $stdout -Algorithm SHA256).Hash;stderrHash=(Get-FileHash $stderr -Algorithm SHA256).Hash} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $artifactRoot ($case.name+'.json')) -Encoding UTF8
    Write-Output "PASS $($case.name) ($($passed.Count) tests)"
}
$stdout=Join-Path $artifactRoot 'frontend.stdout';$stderr=Join-Path $artifactRoot 'frontend.stderr'
$child=Start-Process -FilePath 'node' -ArgumentList '--test --test-reporter=tap src/editor/save-state.test.mjs src/editor/validation-state.test.mjs' -WindowStyle Hidden -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
$null=$child.Handle
if(!$child.WaitForExit(30000)){Stop-Process -Id $child.Id;throw 'Frontend tests timed out'}
$text=[IO.File]::ReadAllText($stdout);$passed=@([regex]::Matches($text,'(?m)^ok \d+ - (.+)\r?$') | ForEach-Object { $_.Groups[1].Value.Trim() })
if($child.ExitCode -ne 0 -or $passed.Count -ne 7 -or $text -notmatch '# fail 0' -or $text -notmatch '# skipped 0' -or $text -notmatch '# todo 0' -or $text -match '(?im)^ok .+# (SKIP|TODO)'){throw 'Frontend test evidence incomplete'}
@{scenario='frontend';outcome='passed';origin='unit';testCount=$passed.Count;tests=$passed;source=$source;timestamp=[DateTime]::UtcNow.ToString('o');stdoutHash=(Get-FileHash $stdout -Algorithm SHA256).Hash;stderrHash=(Get-FileHash $stderr -Algorithm SHA256).Hash} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $artifactRoot 'frontend.json') -Encoding UTF8
Write-Output 'PASS frontend state/worker scheduling (7 tests)'

# Run on an otherwise idle Windows desktop. Never close the user's terminals.
param([string]$Bundle = "$PSScriptRoot\..\dist\browserin-cef.exe")

$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Bundle).Path
$baseline = @(Get-Process WindowsTerminal, OpenConsole -ErrorAction SilentlyContinue | ForEach-Object Id)
$log = [IO.Path]::GetTempFileName()
$watch = [Diagnostics.Stopwatch]::StartNew()
try {
    $app = Start-Process -FilePath $exe -ArgumentList '--shell-smoke' -WindowStyle Hidden -PassThru -RedirectStandardOutput $log
    do {
        $finished = $app.WaitForExit(60)
        $new = Get-Process WindowsTerminal, OpenConsole -ErrorAction SilentlyContinue |
            Where-Object { $_.Id -notin $baseline }
        if ($new -or $watch.Elapsed.TotalSeconds -gt 90) {
            if (!$app.HasExited) { $null = $app.CloseMainWindow() }
            if ($new) { throw 'A new terminal appeared during shell startup' }
            throw 'Shell startup timed out'
        }
    } until ($finished)
    $app.WaitForExit()
    if ($app.ExitCode -ne 0 -or !(Select-String -Quiet -LiteralPath $log -Pattern '^SHELL_SMOKE_OK: rendered_tabs=1 ')) {
        throw 'Missing successful shell render'
    }
    Write-Output 'Shell rendered without opening a terminal.'
} finally {
    Remove-Item -LiteralPath $log -ErrorAction SilentlyContinue
}

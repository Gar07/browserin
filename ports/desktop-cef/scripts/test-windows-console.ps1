# Run on an otherwise idle Windows desktop. Never close the user's terminals.
param([string]$Bundle = "$PSScriptRoot\..\dist\browserin-cef.exe")

$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Bundle).Path
$baseline = @(Get-Process WindowsTerminal, OpenConsole -ErrorAction SilentlyContinue | ForEach-Object Id)
$log = [IO.Path]::GetTempFileName()
$app = $null
$watch = [Diagnostics.Stopwatch]::StartNew()
try {
    $app = Start-Process -FilePath $exe -ArgumentList '--shell-smoke' -WindowStyle Hidden -PassThru -RedirectStandardOutput $log
    do {
        $finished = $app.WaitForExit(60)
        $new = Get-Process WindowsTerminal, OpenConsole -ErrorAction SilentlyContinue |
            Where-Object { $_.Id -notin $baseline }
        if ($new -or $watch.Elapsed.TotalSeconds -gt 90) {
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
    # A hidden smoke window can have no MainWindowHandle. Only clean up
    # the child we started with its throwaway profile, never a terminal.
    if ($app -and !$app.HasExited) {
        if (!$app.CloseMainWindow() -or !$app.WaitForExit(3000)) {
            $app.Kill($true)
            $null = $app.WaitForExit(5000)
        }
    }
    Get-Content -LiteralPath $log | Where-Object { $_ -match '^SHELL_SMOKE_' } | Select-Object -Last 10
    Remove-Item -LiteralPath $log -ErrorAction SilentlyContinue
}

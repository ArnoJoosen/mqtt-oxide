# Starts the finished app and checks that its window opens and stays open.
$ErrorActionPreference = "Stop"
Set-Location "$PSScriptRoot/../.."

$app = Start-Process (Get-Item "dist/MqttOxide-*-windows.exe").FullName -PassThru
try {
    $opened = $false
    foreach ($try in 1..60) {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
        if ($app.HasExited) { throw "The app stopped with code $($app.ExitCode)." }
        if ($app.MainWindowTitle -eq "MQTT Oxide") { $opened = $true; break }
    }
    if (-not $opened) { throw "No window opened. Found: '$($app.MainWindowTitle)'." }
    Start-Sleep -Seconds 5
    $app.Refresh()
    if ($app.HasExited) { throw "The app stopped after its window opened." }
    Write-Output "The Windows app opens."
} finally {
    if (-not $app.HasExited) { $app.Kill() }
}

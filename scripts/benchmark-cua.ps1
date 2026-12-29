# Read-only Windows 11 environment check and repeatable CUA benchmark template for Sage v1.5.0.
# Runs local build/test timings without clicking or typing into user windows.
param(
    [string]$OutFile = "sage-cua-benchmark.json"
)

$ErrorActionPreference = "Stop"

$sw = [System.Diagnostics.Stopwatch]::StartNew()
cargo test --workspace --locked -p sage-cua -p sage-vision | Out-Null
$sw.Stop()
$unitMs = $sw.ElapsedMilliseconds

$os = [System.Environment]::OSVersion.VersionString
$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
$displays = Get-CimInstance Win32_VideoController | Select-Object Name, CurrentHorizontalResolution, CurrentVerticalResolution

$result = [ordered]@{
    sageVersion = (Get-Content -Raw VERSION).Trim()
    measuredAtUtc = [DateTime]::UtcNow.ToString("o")
    os = $os
    cpu = $cpu
    displays = $displays
    automatedTestWallMs = $unitMs
    manualScenarios = @(
        [ordered]@{ name = "open_and_focus_notepad"; latencyMs = $null; completed = $null; misclicks = $null; notes = "Measure via Connections -> Observe windows + Live cua_controls/cua_steps" },
        [ordered]@{ name = "settings_navigation"; latencyMs = $null; completed = $null; misclicks = $null; notes = "Navigate to Display settings via UIA control names" },
        [ordered]@{ name = "browser_search_page_scope"; latencyMs = $null; completed = $null; misclicks = $null; notes = "Use cua_controls(page=true) then cua_steps with expect" },
        [ordered]@{ name = "form_fill_with_verify"; latencyMs = $null; completed = $null; misclicks = $null; notes = "Fill editable text field, verify value pattern or expect" },
        [ordered]@{ name = "mouse_takeover_interrupt"; latencyMs = $null; completed = $null; misclicks = $null; notes = "Move physical mouse during Guided move; confirm immediate abort" },
        [ordered]@{ name = "voice_interrupt_cancels_batch"; latencyMs = $null; completed = $null; misclicks = $null; notes = "Interrupt Gemini Live mid-sequence; verify remaining tool calls skip" },
        [ordered]@{ name = "detail_crop_small_target"; latencyMs = $null; completed = $null; misclicks = $null; notes = "Call inspect_screen with crop and click using frame coordinates" }
    )
}

$result | ConvertTo-Json -Depth 6 | Set-Content -Path $OutFile -Encoding UTF8
Write-Host "Wrote benchmark template to $OutFile (automatedTestWallMs=$unitMs)"

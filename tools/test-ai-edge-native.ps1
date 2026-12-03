param([switch]$Window)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$target = Join-Path $root 'src-tauri/target'
$previous = @{ CARGO_HOME = $env:CARGO_HOME; TEMP = $env:TEMP; TMP = $env:TMP }
Push-Location $root
try {
    $env:CARGO_HOME = Join-Path $target 'cargo-home'
    $env:TEMP = Join-Path $target 'tmp'
    $env:TMP = $env:TEMP
    New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
    $artifacts = & cargo test --manifest-path src-tauri/Cargo.toml --lib --no-run --offline --locked --message-format=json
    if ($LASTEXITCODE -ne 0) { throw 'Rust test build failed' }
    $test = $artifacts | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable } | Select-Object -Last 1
    if (-not $test) { throw 'Rust test executable was not produced' }
    $executable = [IO.Path]::GetFullPath($test.executable)
    if (-not $executable.StartsWith([IO.Path]::GetFullPath($target) + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Test executable must be inside the workspace target directory' }
    # Cargo's lib test executable does not inherit Tauri's application manifest.
    # rfd imports TaskDialogIndirect, which requires Common Controls v6 even before tests run.
    $manifest = Join-Path $env:TEMP 'ai-edge-tests.manifest'
    @'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" /></dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>
'@ | Set-Content -LiteralPath $manifest -Encoding utf8
    $mt = Get-ChildItem 'C:/Program Files (x86)/Windows Kits/10/bin/*/x64/mt.exe' | Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $mt) { throw 'Windows SDK manifest tool mt.exe was not found' }
    & $mt.FullName -nologo '-manifest' $manifest "-outputresource:$executable;#1"
    if ($LASTEXITCODE -ne 0) { throw 'Embedding the test manifest failed' }
    & $executable 'ai_' '--nocapture'
    if ($LASTEXITCODE -ne 0) { throw 'AI configuration / edge tests failed' }
    if ($Window) {
        & $executable 'ai_edge::tests::native_window_hover_focus_hide_and_disable' '--ignored' '--test-threads=1' '--nocapture'
        if ($LASTEXITCODE -ne 0) { throw 'Native window test failed' }
    }
} finally {
    $env:CARGO_HOME = $previous.CARGO_HOME
    $env:TEMP = $previous.TEMP
    $env:TMP = $previous.TMP
    Pop-Location
}

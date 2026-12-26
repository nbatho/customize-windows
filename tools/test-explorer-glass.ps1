# GL-15. Loads customize_explorer_glass.dll into one new folder window, compares the
# panes before, during and after, then takes it out again. Save your work first: a
# fault in the DLL can restart Explorer. Use -Run to open the app afterwards with the
# option unlocked for this Windows build and this session only. GL-16 then tries the
# command bar in the same window, GL-17 Home and Gallery. Their results are only
# reported, this part is optional.
param([switch]$Run)
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$dll = 'customize_explorer_glass.dll'
$root = Split-Path -Parent $PSScriptRoot
$windows = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$build = '{0}.{1}' -f $windows.CurrentBuildNumber, $windows.UBR
Write-Host "Windows $build"
if ($build -notin '26300.9974', '26300.10251') {
    throw "File Explorer glass is only cleared for 26300.9974 and 26300.10251, see explorer_supported."
}

Push-Location $root
try {
    if (!$env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $root 'target\explorer-glass' }
    cargo build --release --workspace --locked --target $target
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    $messages = cargo test --release --locked --target $target -p customize-windows --bin customize-windows --no-run --message-format=json
    if ($LASTEXITCODE -ne 0) { throw 'Test build failed' }
    $test = $messages | ForEach-Object { ConvertFrom-Json -InputObject $_ } |
        Where-Object { $_.target.name -eq 'customize-windows' -and $_.executable } |
        Select-Object -Last 1
    if (!$test) { throw 'Missing test executable' }

    # Explorer keeps the DLL open until it restarts. Run a copy, so that the next
    # build can still replace its own output.
    $output = Join-Path $env:CARGO_TARGET_DIR "$target\release"
    $stage = Join-Path $env:CARGO_TARGET_DIR ('run-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    New-Item -ItemType Directory -Path $stage | Out-Null
    foreach ($name in 'customize-windows.exe', 'customize_taskbar_xaml.dll', $dll) {
        Copy-Item -LiteralPath (Join-Path $output $name) -Destination $stage
    }
    $exe = Join-Path $stage 'glass-test.exe'
    Copy-Item -LiteralPath $test.executable -Destination $exe
}
finally { Pop-Location }

$folder = Join-Path ([IO.Path]::GetTempPath()) ('cw-glass-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $folder | Out-Null
1..40 | ForEach-Object { Set-Content -LiteralPath (Join-Path $folder "sample $_.txt") -Value 'sample' }
$shell = New-Object -ComObject Shell.Application
$known = @($shell.Windows() | ForEach-Object { $_.HWND })
$window = $null
try {
    Start-Process explorer.exe -ArgumentList "`"$folder`""
    foreach ($attempt in 1..40) {
        Start-Sleep -Milliseconds 250
        $window = $shell.Windows() | Where-Object {
            try { $_.Document.Folder.Self.Path -eq $folder } catch { $false }
        } | Select-Object -First 1
        if ($window) { break }
    }
    if (!$window) { throw 'The sample folder did not open' }
    if ($known -contains $window.HWND) {
        throw 'The sample folder opened as a tab. Close the other File Explorer windows and run this again.'
    }
    Start-Sleep -Seconds 2
    $env:CW_GLASS_TEST_HWND = [string]$window.HWND
    $env:CW_VISUAL = '1'
    & $exe glass_native_round_trip --ignored --nocapture --test-threads=1
    $result = $LASTEXITCODE
    $bar = $false
    if ($result -eq 0) {
        & $exe glass_command_bar_round_trip --ignored --nocapture --test-threads=1
        $bar = $LASTEXITCODE -eq 0
    }
    $pages = [ordered]@{
        Home    = '{F874310E-B6B7-47DC-BC84-B9E6B38F5903}'
        Gallery = '{E88865EA-0E1C-4E20-9AA6-EDCD0212C87C}'
    }
    $clear = @{}
    if ($bar) {
        foreach ($page in $pages.Keys) {
            $clear[$page] = $false
            # Only measure after Explorer itself reports the page as open.
            $path = ''
            try { $window.Navigate("shell:::$($pages[$page])") } catch { }
            foreach ($attempt in 1..40) {
                Start-Sleep -Milliseconds 250
                try { $path = [string]$window.Document.Folder.Self.Path } catch { }
                if ($path -like "*$($pages[$page])*") { break }
            }
            Write-Host "$page is at $path"
            if ($path -notlike "*$($pages[$page])*") { continue }
            Start-Sleep -Seconds 3
            $env:CW_GLASS_PAGE = $page
            & $exe glass_page_round_trip --ignored --nocapture --test-threads=1
            $clear[$page] = $LASTEXITCODE -eq 0
        }
    }
}
finally {
    Remove-Item Env:CW_GLASS_TEST_HWND, Env:CW_VISUAL, Env:CW_GLASS_PAGE -ErrorAction SilentlyContinue
    if ($window -and $known -notcontains $window.HWND) { try { $window.Quit() } catch { } }
    Start-Sleep -Milliseconds 500
    Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
}
if ($result -ne 0) { throw 'GL-15 failed. Keep the output above.' }
Write-Host "GL-15 passed on $build" -ForegroundColor Green
if ($bar) { Write-Host "GL-16 passed on $build" -ForegroundColor Green }
else { Write-Warning 'GL-16 failed. Leave the command bar option off.' }
foreach ($page in $clear.Keys) {
    if ($clear[$page]) { Write-Host "GL-17 $page passed on $build" -ForegroundColor Green }
    else { Write-Warning "GL-17 $page failed. The reason is above, run it again if it says INCONCLUSIVE." }
}
if ($Run) {
    $env:CUSTOMIZE_WINDOWS_EXPLORER_GLASS_LAB = $build
    Start-Process -FilePath (Join-Path $stage 'customize-windows.exe')
    Remove-Item Env:CUSTOMIZE_WINDOWS_EXPLORER_GLASS_LAB
}

# Exercise Start's brushes on private XAML controls, without attaching to the shell.
# Only the test copy needs a maxversiontested manifest for WindowsXamlManager.
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$mt = if ($env:RC -and (Test-Path -LiteralPath $env:RC)) {
    Join-Path (Split-Path -Parent $env:RC) 'mt.exe'
} else {
    (Get-Command mt.exe).Source
}
$messages = cargo test --release --locked --target $target -p customize-windows --lib --no-run --message-format=json
if ($LASTEXITCODE -ne 0) { throw 'Failed to build XAML tests' }
$test = $messages | ForEach-Object { ConvertFrom-Json -InputObject $_ } |
    Where-Object { $_.target.name -eq 'customize_taskbar_xaml' -and $_.executable } |
    Select-Object -Last 1
if (!$test) { throw 'Missing XAML test executable' }
$output = Split-Path -Parent $test.executable
$exe = Join-Path $output 'private-xaml-test.exe'
$manifest = Join-Path $output 'private-xaml-test.manifest'
@'
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <maxversiontested Id="10.0.19041.0"/>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
'@ | Set-Content -LiteralPath $manifest -Encoding UTF8
Copy-Item -LiteralPath $test.executable -Destination $exe
& $mt -nologo -manifest $manifest "-outputresource:$exe;#1"
if ($LASTEXITCODE -ne 0) { throw 'Test manifest could not be embedded' }
& $exe start_brush_on_private_xaml --ignored --nocapture
if ($LASTEXITCODE -ne 0) { throw 'Start brush check failed' }

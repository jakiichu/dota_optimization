param([string]$Executable)
$mt = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\mt.exe" |
  Sort-Object FullName -Descending | Select-Object -First 1
if (!$mt) { throw "Windows SDK manifest tool missing" }
& $mt.FullName -nologo "-inputresource:$Executable;#1" "-out:target/kadroskop.manifest"
if ($LASTEXITCODE) { throw "Failed to extract Kadroskop manifest" }
[xml]$manifest = Get-Content target/kadroskop.manifest -Raw
if (!$manifest.SelectSingleNode("//*[local-name()='assemblyIdentity' and @name='Microsoft.Windows.Common-Controls' and @version='6.0.0.0']")) {
  throw "Kadroskop requires Common Controls v6 for TaskDialogIndirect"
}

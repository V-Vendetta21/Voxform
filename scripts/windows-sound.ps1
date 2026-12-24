# Live sound tests on Windows. They INSTALL two virtual sound devices by VB-Audio and change the default
# microphone, so they are only meant for a throwaway machine such as a CI runner.
# Both programs are donationware: https://vb-audio.com
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This installs drivers. Set CI=1 if this computer may be changed.' }
Start-Service audiosrv
function Test($name) {
  # Both packages at once: one by one, everything would be compiled twice.
  cargo test -p voxform-audio -p voxform-app --test wasapi --test live -- --ignored --nocapture --exact $name
  if ($LASTEXITCODE) { throw "$name failed." }
}
# "Let desktop apps access your microphone" in the privacy settings.
function Microphones($value) {
  foreach ($root in 'HKLM:', 'HKCU:') {
    foreach ($sub in 'microphone', 'microphone\NonPackaged') {
      $key = "$root\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\$sub"
      if (-not (Test-Path $key)) { New-Item -Force $key | Out-Null }
      Set-ItemProperty $key Value $value
    }
  }
}
Test the_cable_can_be_set_up
Microphones Deny
Test a_blocked_microphone_is_explained
Microphones Allow

# Voicemeeter stands in for the user's own microphone and headphones.
$dir = New-Item -ItemType Directory -Force (Join-Path $env:RUNNER_TEMP 'voicemeeter')
$zip = Join-Path $dir 'setup.zip'
curl.exe -sSfo $zip https://download.vb-audio.com/Download_CABLE/VoicemeeterSetup_v1134.zip
if ((Get-FileHash $zip).Hash -ne 'ba0bc8246934ab8f057f5ab434d07ffdcbc309cfe66073af631a66f62eb1f0ad') { throw 'Another Voicemeeter than expected.' }
Expand-Archive -Force $zip $dir
$setup = Start-Process (Get-ChildItem $dir -Filter *.exe | Select-Object -First 1).FullName -ArgumentList '-i', '-h' -PassThru
if (-not $setup.WaitForExit(120000)) { throw 'The setup of Voicemeeter did not end.' }
Start-Sleep 5

Test live_path
Test programs_that_use_the_default_microphone_hear_voxform

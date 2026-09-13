param(
  [switch]$TreeChild,
  [Parameter(ValueFromRemainingArguments = $true)][string[]]$Remaining
)
$mode = $env:FAKE_CODEX_MODE
if ($TreeChild) {
  Start-Sleep -Seconds 2
  if ($env:FAKE_CODEX_TREE_MARKER) {
    [System.IO.File]::WriteAllText($env:FAKE_CODEX_TREE_MARKER, 'survived')
  }
  exit 0
}
if ($env:FAKE_CODEX_CAPTURE) {
  [System.IO.File]::WriteAllText($env:FAKE_CODEX_CAPTURE, ((Get-Location).Path + "`n" + [Console]::In.ReadToEnd()))
}
if ($env:FAKE_CODEX_ARGV) {
  [System.IO.File]::WriteAllText($env:FAKE_CODEX_ARGV, ($Remaining | ConvertTo-Json -Compress))
}
Write-Output '{"type":"thread.started","thread_id":"thread-fixture"}'
if ($mode -eq 'reentrant') {
  Start-Sleep -Milliseconds 250
}
Write-Output '{"type":"item.updated","item":{"type":"agent_message","text":"Hello"}}'
Write-Output '{"type":"item.delta","item":{"type":"agent_message","text":" world"}}'
if ($mode -eq 'file-change') {
  Write-Output '{"type":"item.completed","item":{"type":"file_change","changes":[{"path":"src/reward.py","kind":"update"},{"path":"tests/test_reward.py","kind":"add"}],"status":"completed"}}'
  Write-Output '{"type":"item.completed","item":{"type":"reasoning","text":"private chain of thought"}}'
  Write-Output '{"type":"turn.completed"}'
  exit 0
}
if ($mode -eq 'failed-exit') {
  Write-Output '{"type":"turn.failed","error":{"message":"do not expose me"}}'
  [Console]::Error.Write('private-secret-diagnostic')
  exit 7
}
if ($mode -eq 'error-exit') {
  Write-Output '{"type":"error","message":"do not expose me"}'
  exit 8
}
if ($mode -eq 'failed-zero') {
  Write-Output '{"type":"turn.failed"}'
  exit 0
}
if ($mode -eq 'sleep') {
  Start-Sleep -Seconds 5
  Write-Output '{"type":"item.completed","item":{"type":"agent_message","text":"late"}}'
  exit 0
}
if ($mode -eq 'stderr-late') {
  Start-Sleep -Milliseconds 250
  [Console]::Error.Write('private-secret-late-diagnostic')
  exit 0
}
if ($mode -eq 'sleep-tree') {
  Start-Process -FilePath powershell.exe -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $PSCommandPath, '-TreeChild') -WindowStyle Hidden
  if ($env:FAKE_CODEX_TREE_READY) {
    [System.IO.File]::WriteAllText($env:FAKE_CODEX_TREE_READY, 'ready')
  }
  Start-Sleep -Seconds 5
  exit 0
}
if ($mode -eq 'oversize') {
  [Console]::Write(('x' * 262145))
  exit 0
}
if ($mode -eq 'total-output') {
  for ($i = 0; $i -lt 300; $i++) {
    [Console]::Write((('x' * 131071) + "`n"))
  }
  exit 0
}
Write-Output '{"type":"item.completed","item":{"type":"agent_message","text":"Hello world"}}'
Write-Output '{"type":"item.started","item":{"type":"command_execution","command":"git status"}}'
Write-Output '{"type":"item.completed","item":{"type":"command_execution","command":"git status","status":"completed","exit_code":3,"artifact_path":"evidence/status.txt"}}'
[Console]::Error.Write('private-secret-diagnostic')
Write-Output 'this is malformed JSONL'
Write-Output '{"type":"turn.completed"}'

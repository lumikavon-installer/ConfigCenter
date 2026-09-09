param([Parameter(Mandatory=$true)][ValidateSet('Prepare','CheckOther','FinishOwner')][string]$Action,
  [string]$Manifest = 'artifacts/phase-01/vault-scope.json')
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ScopeCredential {
 [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct Credential {
  public uint Flags, Type; public string TargetName, Comment; public long LastWritten;
  public uint BlobSize; public IntPtr Blob; public uint Persist, AttributeCount;
  public IntPtr Attributes; public string Alias, UserName;
 }
 [DllImport("advapi32",EntryPoint="CredReadW",CharSet=CharSet.Unicode,SetLastError=true)] static extern bool Read(string target,uint type,uint flags,out IntPtr value);
 [DllImport("advapi32",EntryPoint="CredWriteW",CharSet=CharSet.Unicode,SetLastError=true)] static extern bool Write(ref Credential value,uint flags);
 [DllImport("advapi32",EntryPoint="CredDeleteW",CharSet=CharSet.Unicode,SetLastError=true)] static extern bool Delete(string target,uint type,uint flags);
 [DllImport("advapi32")] static extern void CredFree(IntPtr value);
 public static byte[] Get(string target) {
  IntPtr ptr; if(!Read(target,1,0,out ptr)) { int code=Marshal.GetLastWin32Error(); if(code==1168)return null; throw new InvalidOperationException("Credential read failed: "+code); }
  try { var value=(Credential)Marshal.PtrToStructure(ptr,typeof(Credential)); if(value.BlobSize!=32)throw new InvalidOperationException("Unexpected test credential size"); var bytes=new byte[32]; Marshal.Copy(value.Blob,bytes,0,32); return bytes; } finally { CredFree(ptr); }
 }
 public static void Put(string target,byte[] bytes) {
  IntPtr ptr=Marshal.AllocHGlobal(32); try { Marshal.Copy(bytes,0,ptr,32); var value=new Credential { Type=1,TargetName=target,BlobSize=32,Blob=ptr,Persist=2,UserName="ConfigCenter scope test" }; if(!Write(ref value,0))throw new InvalidOperationException("Credential write failed: "+Marshal.GetLastWin32Error()); } finally { for(int i=0;i<32;i++)Marshal.WriteByte(ptr,i,0); Marshal.FreeHGlobal(ptr); }
 }
 public static void Remove(string target) { if(!Delete(target,1,0))throw new InvalidOperationException("Credential cleanup failed: "+Marshal.GetLastWin32Error()); }
}
'@
$sid = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.Value
function Digest([byte[]]$Bytes) { $hash=[System.Security.Cryptography.SHA256]::Create(); try { return [BitConverter]::ToString($hash.ComputeHash($Bytes)).Replace('-','') } finally { $hash.Dispose() } }
if ($Action -eq 'Prepare') {
  if (Test-Path -LiteralPath $Manifest) { throw 'Manifest already exists; retain it and finish that test first.' }
  $target = 'xyz.131494.configcenter/test/' + [Guid]::NewGuid().ToString('N')
  $bytes = New-Object byte[] 32
  $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
  try {
    $rng.GetBytes($bytes)
    if ($null -ne [ScopeCredential]::Get($target)) { throw 'Test target already exists' }
    [ScopeCredential]::Put($target,$bytes)
    $record = [ordered]@{target=$target;ownerSid=$sid;digest=(Digest $bytes);createdAt=[DateTime]::UtcNow.ToString('o');cleaned=$false}
    try { $record | ConvertTo-Json | Set-Content -LiteralPath $Manifest -Encoding UTF8 } catch { [ScopeCredential]::Remove($target); throw }
  } finally { [Array]::Clear($bytes,0,$bytes.Length); $rng.Dispose() }
  [pscustomobject]$record | Select-Object target,ownerSid,createdAt,cleaned | ConvertTo-Json
  exit
}
$record = Get-Content -LiteralPath $Manifest -Raw | ConvertFrom-Json
if ($record.target -cnotmatch '^xyz\.131494\.configcenter/test/[a-f0-9]{32}$' -or $record.cleaned) { throw 'Invalid or already cleaned test target' }
if ($Action -eq 'CheckOther' -and $sid -eq $record.ownerSid) { throw 'Run CheckOther from a different Windows user session.' }
if ($Action -eq 'FinishOwner' -and $sid -ne $record.ownerSid) { throw 'Only the owner may finish and clean this test.' }
$bytes = [ScopeCredential]::Get($record.target)
try {
  if ($Action -eq 'CheckOther') {
    if ($null -ne $bytes) { throw 'FAIL: other user retrieved the owned credential.' }
    [ordered]@{target=$record.target;ownerSid=$record.ownerSid;otherSid=$sid;otherUserDenied=$true;observedAt=[DateTime]::UtcNow.ToString('o')} | ConvertTo-Json
  } else {
    if ($null -eq $bytes -or (Digest $bytes) -ne $record.digest) { throw 'Owner readback failed; target retained for investigation.' }
    [ScopeCredential]::Remove($record.target)
    $record.cleaned=$true
    $record | Add-Member -NotePropertyName ownerReadback -NotePropertyValue $true -Force
    $record | ConvertTo-Json | Set-Content -LiteralPath $Manifest -Encoding UTF8
    $record | Select-Object target,ownerSid,ownerReadback,cleaned | ConvertTo-Json
  }
} finally { if ($null -ne $bytes) { [Array]::Clear($bytes,0,$bytes.Length) } }

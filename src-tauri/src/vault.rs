//! The only root-key persistence adapter. Private material never implements Debug/Serialize.
use crate::domain::SafeError;
use std::sync::Arc;
use tokio::sync::Mutex;
use zeroize::Zeroizing;
#[cfg(target_os = "windows")]
use windows::{core::{PCWSTR,PWSTR},Win32::{Foundation::{ERROR_ACCESS_DENIED,ERROR_NOT_FOUND},Security::Credentials::*}};

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum VaultError { NotFound,Locked,Unavailable,Denied,Cancelled,Malformed }
impl From<VaultError> for SafeError {
    fn from(value:VaultError)->Self {Self::new(match value {
        VaultError::Locked=>"VAULT_LOCKED",VaultError::Denied=>"VAULT_DENIED",
        VaultError::Cancelled=>"VAULT_CANCELLED",_=>"VAULT_UNAVAILABLE",
    })}
}
pub struct RootKey(Zeroizing<[u8;32]>);
impl RootKey {
    pub fn bytes(&self)->&[u8;32]{&self.0}
    fn from_blob(blob:Zeroizing<Vec<u8>>)->Result<Self,VaultError>{
        if blob.len()!=32{return Err(VaultError::Malformed);}
        let mut key=Zeroizing::new([0;32]);key.copy_from_slice(&blob);Ok(Self(key))
    }
}
pub trait VaultPort:Send+Sync {
    fn read(&self,target:&str)->Result<Zeroizing<Vec<u8>>,VaultError>;
    fn write(&self,target:&str,blob:&[u8])->Result<(),VaultError>;
}
/// Production vault selection. Windows uses the OS Credential Manager; every
/// other platform has no OS root-key store and therefore fails closed.
#[cfg(target_os = "windows")]
pub struct PlatformVault;
#[cfg(target_os = "windows")]
impl VaultPort for PlatformVault {
    fn read(&self,target:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{WindowsCredentialVault.read(target)}
    fn write(&self,target:&str,blob:&[u8])->Result<(),VaultError>{WindowsCredentialVault.write(target,blob)}
}
#[cfg(not(target_os = "windows"))]
pub struct PlatformVault;
#[cfg(not(target_os = "windows"))]
impl VaultPort for PlatformVault {
    fn read(&self,_:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{Err(VaultError::Unavailable)}
    fn write(&self,_:&str,_:&[u8])->Result<(),VaultError>{Err(VaultError::Unavailable)}
}
#[cfg(target_os = "windows")]
pub struct WindowsCredentialVault;
#[cfg(feature="native-test")]
pub struct FaultVault(pub VaultError);
#[cfg(feature="native-test")]
impl VaultPort for FaultVault {
    fn read(&self,_:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{Err(self.0)}
    fn write(&self,_:&str,_:&[u8])->Result<(),VaultError>{Err(self.0)}
}
/// Explicit native-test namespace. Never included in default production builds.
#[cfg(all(feature="native-test", target_os = "windows"))]
pub struct WindowsTestVault {target:String}
#[cfg(all(feature="native-test", target_os = "windows"))]
impl WindowsTestVault {
    pub fn new(dataset:&str)->Result<Self,SafeError>{if !crate::domain::valid_id(dataset){return Err(SafeError::new("ACCESS_DENIED"));}Ok(Self{target:format!("xyz.131494.configcenter/test/{dataset}")})}
    pub fn cleanup(&self)->Result<(),VaultError>{WindowsCredentialVault.delete_owned(&self.target)}
}
#[cfg(all(feature="native-test", target_os = "windows"))]
impl VaultPort for WindowsTestVault {
    fn read(&self,_:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{WindowsCredentialVault.read(&self.target)}
    fn write(&self,_:&str,value:&[u8])->Result<(),VaultError>{WindowsCredentialVault.write(&self.target,value)}
}
#[cfg(target_os = "windows")]
fn wide(target:&str)->Result<Vec<u16>,VaultError>{
    if target.is_empty()||target.contains('\0')||target.encode_utf16().count()>256{return Err(VaultError::Malformed);}
    Ok(target.encode_utf16().chain(Some(0)).collect())
}
#[cfg(target_os = "windows")]
fn native_error(error:windows::core::Error)->VaultError {
    if error.code()==ERROR_NOT_FOUND.to_hresult(){VaultError::NotFound}
    else if error.code()==ERROR_ACCESS_DENIED.to_hresult(){VaultError::Denied}
    else{VaultError::Unavailable}
}
#[cfg(target_os = "windows")]
struct OwnedCredential(*mut CREDENTIALW);
#[cfg(target_os = "windows")]
impl Drop for OwnedCredential {fn drop(&mut self){
    // CredReadW allocates one native block; never free any interior pointer.
    unsafe {
        let credential=&*self.0;
        if credential.CredentialBlobSize<=2560&&!credential.CredentialBlob.is_null(){
            use zeroize::Zeroize;
            std::slice::from_raw_parts_mut(credential.CredentialBlob,credential.CredentialBlobSize as usize).zeroize();
        }
        CredFree(self.0.cast());
    }
}}
#[cfg(target_os = "windows")]
impl VaultPort for WindowsCredentialVault {
    fn read(&self,target:&str)->Result<Zeroizing<Vec<u8>>,VaultError>{
        let target=wide(target)?;let mut pointer=std::ptr::null_mut();
        unsafe{CredReadW(PCWSTR(target.as_ptr()),CRED_TYPE_GENERIC,None,&mut pointer)}.map_err(native_error)?;
        if pointer.is_null(){return Err(VaultError::Unavailable);}
        let owned=OwnedCredential(pointer);let credential=unsafe{&*owned.0};
        let len=credential.CredentialBlobSize as usize;
        if len>2560||(len!=0&&credential.CredentialBlob.is_null()){return Err(VaultError::Malformed);}
        let mut result=Zeroizing::new(vec![0;len]);
        if len!=0 {result.copy_from_slice(unsafe{std::slice::from_raw_parts(credential.CredentialBlob,len)});}
        Ok(result)
    }
    fn write(&self,target:&str,blob:&[u8])->Result<(),VaultError>{
        if blob.is_empty()||blob.len()>2560{return Err(VaultError::Malformed);}
        let mut target=wide(target)?;
        let credential=CREDENTIALW{Type:CRED_TYPE_GENERIC,TargetName:PWSTR(target.as_mut_ptr()),CredentialBlobSize:blob.len() as u32,CredentialBlob:blob.as_ptr().cast_mut(),Persist:CRED_PERSIST_LOCAL_MACHINE,..Default::default()};
        unsafe{CredWriteW(&credential,0)}.map_err(native_error)
    }
}
#[cfg(target_os = "windows")]
impl WindowsCredentialVault {
    // Test cleanup accepts only the explicitly owned random test namespace.
    pub fn delete_owned(&self,target:&str)->Result<(),VaultError>{
        let suffix=target.strip_prefix("xyz.131494.configcenter/test/").ok_or(VaultError::Denied)?;
        if !crate::domain::valid_id(suffix){return Err(VaultError::Denied);}
        let target=wide(target)?;
        match unsafe{CredDeleteW(PCWSTR(target.as_ptr()),CRED_TYPE_GENERIC,None)}.map_err(native_error){Err(VaultError::NotFound)=>Ok(()),other=>other}
    }
}
/// One instance is owned by the dataset's application service, across all workspaces.
/// Guard covers the entire native read/create/readback sequence, never just the write.
pub struct RootProvisioner {vault:Arc<dyn VaultPort>,target:String,gate:Mutex<()>}
impl RootProvisioner {
    pub fn new(vault:Arc<dyn VaultPort>,target:String)->Self{Self{vault,target,gate:Mutex::new(())}}
    pub async fn load(&self,referenced:bool)->Result<RootKey,SafeError>{
        let _guard=self.gate.lock().await;
        match self.vault.read(&self.target){
            Ok(blob)=>RootKey::from_blob(blob).map_err(Into::into),
            Err(VaultError::NotFound) if !referenced=>{
                let mut generated=Zeroizing::new([0u8;32]);
                getrandom::fill(generated.as_mut()).map_err(|_|SafeError::new("RNG_ERROR"))?;
                self.vault.write(&self.target,generated.as_ref())?;
                let readback=RootKey::from_blob(self.vault.read(&self.target)?)?;
                // Compare all bytes; never log values or repair a mismatched target.
                let mismatch=generated.iter().zip(readback.bytes()).fold(0u8,|acc,(a,b)|acc|(a^b));
                if mismatch!=0{return Err(SafeError::new("VAULT_UNAVAILABLE"));}Ok(readback)
            },
            Err(error)=>Err(error.into()),
        }
    }
}

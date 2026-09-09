use crate::domain::SafeError;
use aes_gcm::{Aes256Gcm,KeyInit,Nonce,aead::{Aead,Payload}};
use zeroize::{Zeroize,Zeroizing};

pub const WRAP:&str="workspace-dek-wrap";
pub const FIELD:&str="secret-field";
pub trait NonceSource:Send+Sync{fn fill(&self,nonce:&mut [u8;12])->Result<(),SafeError>;}
pub struct SystemNonceSource;
impl NonceSource for SystemNonceSource{fn fill(&self,nonce:&mut [u8;12])->Result<(),SafeError>{getrandom::fill(nonce).map_err(|_|SafeError::new("RNG_ERROR"))}}
pub struct AadContext<'a>{pub dataset:&'a str,pub workspace:&'a str,pub config:Option<&'a str>,pub path:Option<&'a str>,pub keyset:&'a str,pub generation:Option<u64>}
pub fn encode_aad(purpose:&str,context:&AadContext<'_>)->Result<Vec<u8>,SafeError>{
    if !matches!(purpose,WRAP|FIELD){return Err(SafeError::new("AUTH_FAILED"));}
    serde_json::to_vec(&(purpose,"xyz.131494.configcenter",1u8,context.dataset,context.workspace,context.config,context.path,context.keyset,context.generation)).map_err(|_|SafeError::new("AUTH_FAILED"))
}
pub struct SecretKey(pub(crate) Zeroizing<[u8;32]>);
impl SecretKey {
    pub fn generate()->Result<Self,SafeError>{let mut bytes=Zeroizing::new([0;32]);getrandom::fill(bytes.as_mut()).map_err(|_|SafeError::new("RNG_ERROR"))?;Ok(Self(bytes))}
    pub fn bytes(&self)->&[u8;32]{&self.0}
    pub fn from_authenticated(bytes:Zeroizing<Vec<u8>>)->Result<Self,SafeError>{
        if bytes.len()!=32{return Err(SafeError::new("AUTH_FAILED"));}
        let mut key=Zeroizing::new([0;32]);key.copy_from_slice(&bytes);Ok(Self(key))
    }
}
#[derive(Clone,PartialEq,Eq)]
pub struct NonceDomain {pub key:String,pub purpose:String}
/// Constructed only after the writer durably inserts a reservation. Not Clone/Copy.
pub struct ReservedNonce {pub(crate) id:String,pub(crate) domain:NonceDomain,pub(crate) bytes:[u8;12]}
pub struct AeadEnvelope {pub(crate) reservation_id:String,pub(crate) domain:NonceDomain,pub(crate) nonce:[u8;12],pub(crate) ciphertext:Vec<u8>}
impl Drop for AeadEnvelope{fn drop(&mut self){self.ciphertext.zeroize();}}
impl AeadEnvelope{pub fn nonce(&self)->&[u8;12]{&self.nonce}pub fn ciphertext(&self)->&[u8]{&self.ciphertext}}
pub fn encrypt(key:&[u8;32],reservation:ReservedNonce,aad:&[u8],plaintext:&[u8])->Result<AeadEnvelope,SafeError>{
    let cipher=Aes256Gcm::new_from_slice(key).map_err(|_|SafeError::new("AUTH_FAILED"))?;
    let ciphertext=cipher.encrypt(&Nonce::from(reservation.bytes),Payload{msg:plaintext,aad}).map_err(|_|SafeError::new("AUTH_FAILED"))?;
    Ok(AeadEnvelope{reservation_id:reservation.id,domain:reservation.domain,nonce:reservation.bytes,ciphertext})
}
pub fn authenticate(key:&[u8;32],nonce:&[u8;12],ciphertext:&[u8],aad:&[u8])->Result<Zeroizing<Vec<u8>>,SafeError>{
    let cipher=Aes256Gcm::new_from_slice(key).map_err(|_|SafeError::new("AUTH_FAILED"))?;
    cipher.decrypt(&Nonce::from(*nonce),Payload{msg:ciphertext,aad}).map(Zeroizing::new).map_err(|_|SafeError::new("AUTH_FAILED"))
}

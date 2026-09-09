use configcenter::{domain::new_id,vault::{RootProvisioner,VaultPort,WindowsCredentialVault}};
use std::sync::Arc;

// Uses only a random owned credential target. Never enumerates or modifies user credentials.
#[tokio::test]
#[ignore = "explicit native Windows Credential Manager acceptance"]
async fn native_root_reuses_orphan_and_refuses_malformed_or_missing_existing_root() {
    let target=format!("xyz.131494.configcenter/test/{}",new_id().unwrap());
    let vault=Arc::new(WindowsCredentialVault);
    struct Cleanup(String);
    impl Drop for Cleanup {fn drop(&mut self){let _=WindowsCredentialVault.delete_owned(&self.0);}}
    let _cleanup=Cleanup(target.clone());
    let provisioner=Arc::new(RootProvisioner::new(vault.clone(),target.clone()));
    let (a,b)=tokio::join!(provisioner.load(false),provisioner.load(false));
    let a=a.unwrap();let b=b.unwrap();assert!(a.bytes()==b.bytes());
    let restarted=RootProvisioner::new(vault.clone(),target.clone());
    assert!(a.bytes()==restarted.load(true).await.unwrap().bytes());
    assert!(a.bytes()==restarted.load(false).await.unwrap().bytes());
    vault.write(&target,&[7;3]).unwrap();
    assert!(restarted.load(false).await.is_err());
    assert_eq!(vault.read(&target).unwrap().len(),3,"malformed native root must not be overwritten");
    vault.delete_owned(&target).unwrap();
    assert!(restarted.load(true).await.is_err());
    assert!(vault.read(&target).is_err(),"referenced missing root must not be regenerated");
}

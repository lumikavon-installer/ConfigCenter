use configcenter::crypto::{AadContext,authenticate,encode_aad};
#[test]
fn contextual_encoding_is_unambiguous_and_malformed_envelopes_fail_closed(){
    let context=AadContext{dataset:"dataset",workspace:"空间",config:Some("config"),path:Some("/a~1b"),keyset:"keyset",generation:Some(1)};
    let aad=encode_aad("secret-field",&context).unwrap();
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&aad).unwrap(),serde_json::json!(["secret-field","xyz.131494.configcenter",1,"dataset","空间","config","/a~1b","keyset",1]));
    for length in [0,1,15,16,17,64] {
        assert!(authenticate(&[1;32],&[2;12],&vec![0;length],&aad).is_err());
    }
}

use configcenter::{application::ConfigService,crypto::{NonceDomain,NonceSource,encrypt,FIELD,WRAP},domain::{new_id,SafeError}};
use std::sync::{Arc,atomic::{AtomicUsize,Ordering}};
struct RepeatingNonce(AtomicUsize);
struct FailedNonce;
impl NonceSource for FailedNonce{fn fill(&self,_:&mut [u8;12])->Result<(),SafeError>{Err(SafeError::new("RNG_ERROR"))}}
#[tokio::test]
async fn rng_failure_creates_no_reservation_or_business_record(){
    let directory=std::env::temp_dir().join(format!("configcenter-rng-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
    let core=ConfigService::open_with_nonce_source(&path,Arc::new(FailedNonce)).await.unwrap();
    assert!(matches!(core.reserve_nonce(NonceDomain{key:format!("{}:root:1",core.dataset_id()),purpose:WRAP.into()}).await,Err(error) if error.code=="RNG_ERROR"));
    core.close().await;
    let pool=sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&path).read_only(true)).await.unwrap();
    let count:i64=sqlx::query_scalar("SELECT count(*) FROM crypto_nonce_reservations").fetch_one(&pool).await.unwrap();assert_eq!(count,0);
    pool.close().await;std::fs::remove_dir_all(directory).unwrap();
}
impl NonceSource for RepeatingNonce{fn fill(&self,nonce:&mut [u8;12])->Result<(),SafeError>{self.0.fetch_add(1,Ordering::SeqCst);*nonce=[8;12];Ok(())}}
#[tokio::test]
async fn durable_nonce_domain_collision_is_bounded_and_survives_reopen(){
    let directory=std::env::temp_dir().join(format!("configcenter-nonce-{}",new_id().unwrap()));let path=directory.join("store.sqlite");
    let source=Arc::new(RepeatingNonce(AtomicUsize::new(0)));let core=ConfigService::open_with_nonce_source(&path,source.clone()).await.unwrap();
    let root=NonceDomain{key:format!("{}:root:1",core.dataset_id()),purpose:WRAP.into()};
    let _unused=core.reserve_nonce(root.clone()).await.unwrap();
    assert!(matches!(core.reserve_nonce(root.clone()).await,Err(error) if error.code=="RNG_ERROR"));assert_eq!(source.0.load(Ordering::SeqCst),4);
    let field=NonceDomain{key:new_id().unwrap(),purpose:FIELD.into()};core.reserve_nonce(field.clone()).await.unwrap();
    let(a,b)=tokio::join!(core.reserve_nonce(field.clone()),core.reserve_nonce(field.clone()));assert!(a.is_err()&&b.is_err());
    core.close().await;let reopened=ConfigService::open_with_nonce_source(&path,source.clone()).await.unwrap();
    assert!(reopened.reserve_nonce(root).await.is_err());assert!(reopened.reserve_nonce(field).await.is_err());
    reopened.close().await;std::fs::remove_dir_all(directory).unwrap();
}
#[tokio::test]
async fn each_aad_slot_key_nonce_ciphertext_and_tag_tamper_is_rejected(){
    let directory=std::env::temp_dir().join(format!("configcenter-aead-{}",new_id().unwrap()));let core=ConfigService::open(&directory.join("store.sqlite")).await.unwrap();
    let context=AadContext{dataset:core.dataset_id(),workspace:"space",config:Some("config"),path:Some("/field"),keyset:"keyset",generation:Some(1)};
    let aad=encode_aad(FIELD,&context).unwrap();
    let reservation=core.reserve_nonce(NonceDomain{key:"keyset".into(),purpose:FIELD.into()}).await.unwrap();
    let envelope=encrypt(&[7;32],reservation,&aad,b"private test value").unwrap();
    assert_eq!(envelope.ciphertext().len(),b"private test value".len()+16);assert_eq!(envelope.nonce().len(),12);
    assert!(&*authenticate(&[7;32],envelope.nonce(),envelope.ciphertext(),&aad).unwrap()==b"private test value");
    for index in 0..9 {
        let mut changed:serde_json::Value=serde_json::from_slice(&aad).unwrap();changed[index]=serde_json::json!("changed");
        assert!(authenticate(&[7;32],envelope.nonce(),envelope.ciphertext(),&serde_json::to_vec(&changed).unwrap()).is_err());
    }
    for index in 0..envelope.ciphertext().len(){let mut bytes=envelope.ciphertext().to_vec();bytes[index]^=1;assert!(authenticate(&[7;32],envelope.nonce(),&bytes,&aad).is_err());}
    for index in 0..12{let mut nonce=*envelope.nonce();nonce[index]^=1;assert!(authenticate(&[7;32],&nonce,envelope.ciphertext(),&aad).is_err());}
    assert!(authenticate(&[9;32],envelope.nonce(),envelope.ciphertext(),&aad).is_err());
    core.close().await;std::fs::remove_dir_all(directory).unwrap();
}

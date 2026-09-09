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

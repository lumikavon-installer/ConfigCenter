use configcenter::secrets::canonical_declarations;
#[test]
fn declarations_bind_absent_object_members_and_array_append_without_plaintext_promotion(){
    assert_eq!(canonical_declarations(r#"{"a/b":{},"list":[]}"#,&["/a~1b/密~0钥".into(),"/list/-".into()]).unwrap(),vec!["/a~1b/密~0钥","/list/0"]);
    for paths in [vec![],vec![""],vec!["/a","/a/b"],vec!["/a","/a"],vec!["/list/01"],vec!["/a~2b"]] {
        assert!(canonical_declarations(r#"{"list":[]}"#,&paths.into_iter().map(String::from).collect::<Vec<_>>()).is_err());
    }
    assert!(canonical_declarations(r#"{"credential":"already exposed"}"#,&["/credential".into()]).is_err());
}

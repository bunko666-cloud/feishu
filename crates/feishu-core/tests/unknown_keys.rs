use feishu_core::model::PoolAccountInput;

#[test]
fn unknown_key_is_rejected_with_key_name() {
    let err = serde_json::from_str::<PoolAccountInput>(r#"{"account":"A","balance":100,"balanse":100}"#)
        .expect_err("balanse is a typo");
    let msg = err.to_string();
    assert!(msg.contains("unknown field `balanse`"), "{msg}");
}

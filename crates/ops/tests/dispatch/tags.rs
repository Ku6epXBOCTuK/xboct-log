use super::*;

#[tokio::test]
async fn dictionary_excludes_archived_tags() {
    let ctx = context().await;
    dispatch(&ctx, "tags_create", json!({"name": "active"}))
        .await
        .unwrap();
    dispatch(&ctx, "tags_create", json!({"name": "old"}))
        .await
        .unwrap();
    dispatch(
        &ctx,
        "tags_update",
        json!({"name": "old", "patch": {"archived": true}}),
    )
    .await
    .unwrap();

    let dictionary = dispatch(&ctx, "tags_dictionary", json!({})).await.unwrap();
    assert_eq!(dictionary["items"], json!(["active"]));
}

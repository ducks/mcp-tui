use mcp_tui::{
    browse,
    profile::{Pagination, Profile},
    render,
};
use serde_json::json;
fn profile() -> Profile {
    Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap()
}
#[test]
fn search_resets_page_and_preserves_context() {
    let p = profile();
    let v = &p.views[1];
    let args = json!({"shelf":"systems","offset":20,"limit":2});
    let result = browse::query(v, &args, "network").unwrap();
    assert_eq!(
        result,
        json!({"shelf":"systems","offset":0,"limit":2,"q":"network"})
    );
    assert!(browse::query(v, &result, "").unwrap().get("q").is_none());
}
#[test]
fn pagination_strategies_are_explicit_and_stop_at_boundaries() {
    let p = profile();
    let mut v = p.views[1].clone();
    let args = browse::initial(&v, json!({"shelf":"systems"}));
    let full = json!({"structuredContent":{"items":[{},{}]}});
    assert_eq!(browse::next(&v, &args, &full).unwrap()["offset"], 2);
    assert!(browse::next(&v, &args, &json!({"structuredContent":{"items":[{}]}})).is_err());
    assert!(browse::next(&v, &args, &json!({"isError":true})).is_err());
    v.pagination = Some(Pagination::Cursor {
        argument: "cursor".into(),
        next_cursor: "/structuredContent/next".into(),
    });
    let page = json!({"structuredContent":{"items":[],"next":"page-two"}});
    let next = browse::next(&v, &json!({}), &page).unwrap();
    assert_eq!(next, json!({"cursor":"page-two"}));
    assert!(browse::next(&v, &next, &page).is_err());
    assert!(browse::next(&v, &json!({}), &full).is_err());
    assert!(
        browse::query(&v, &next, "fresh")
            .unwrap()
            .get("cursor")
            .is_none()
    );
    v.pagination = Some(Pagination::Limit {
        argument: "limit".into(),
        step: 15,
        max: 40,
    });
    assert_eq!(
        browse::next(&v, &json!({"limit":30}), &full).unwrap()["limit"],
        40
    );
    assert!(browse::next(&v, &json!({"limit":40}), &full).is_err());
}
#[test]
fn discussion_renders_markdown_comments_and_inert_links() {
    let p = profile();
    let view = p.views.iter().find(|v| v.id == "book_detail").unwrap();
    let value = json!({"structuredContent":{"title":"A discussion","body":"# Hello\n\nA **useful** [link](https://example.com).\n\n- First\n- Second", "comments":[{"author":"Alex","body":"Try `Enter`.\n\nKeep it **simple**.","upvotes":3}]}});
    assert_eq!(
        render::display(&value, Some(view)),
        "Title\nA discussion\n\nPost\nHello\n\nA useful link (https://example.com).\n\n• First\n• Second\n\nComments\n1. Author: Alex\nComment: Try Enter.\n\nKeep it simple.\nUpvotes: 3"
    );
    let malicious = render::markdown("**Hello**\u{1b}]52;c;secret\u{7}");
    assert!(!malicious.contains('\u{1b}'));
    assert!(!malicious.contains('\u{7}'));
    assert!(
        render::markdown("![alt](https://example.com/image.png)")
            .contains("https://example.com/image.png")
    );
}

#[test]
fn form_controls_preserve_types_and_distinguish_unset_empty_and_null() {
    use mcp_tui::schema;
    let schema = json!({"type":"object","required":["name"],"properties":{
        "name":{"type":"string"},"enabled":{"type":"boolean","default":false},
        "count":{"enum":[1,2,3],"type":"integer"},"note":{"type":"string"},
        "nullable":{"type":["string","null"]}}});
    let mut fields = schema::fields(&schema, &json!({}));
    assert!(
        schema::arguments(&fields)
            .unwrap_err()
            .to_string()
            .contains("name is required")
    );
    fields
        .iter_mut()
        .find(|f| f.name == "name")
        .unwrap()
        .set(json!(""));
    let enabled = fields.iter_mut().find(|f| f.name == "enabled").unwrap();
    assert!(enabled.toggle());
    assert_eq!(enabled.current().unwrap(), Some(json!(true)));
    let count = fields.iter_mut().find(|f| f.name == "count").unwrap();
    count.set(count.choices().unwrap()[1].clone());
    fields
        .iter_mut()
        .find(|f| f.name == "note")
        .unwrap()
        .set(json!(""));
    fields
        .iter_mut()
        .find(|f| f.name == "nullable")
        .unwrap()
        .set(json!(null));
    let args = schema::arguments(&fields).unwrap();
    assert_eq!(
        args,
        json!({"name":"","enabled":true,"count":2,"note":"","nullable":null})
    );
    schema::validate(&schema, &args).unwrap();
    fields
        .iter_mut()
        .find(|f| f.name == "note")
        .unwrap()
        .unset();
    assert!(schema::arguments(&fields).unwrap().get("note").is_none());
}

#[test]
fn profile_picker_validates_files_and_permissions_do_not_transfer() {
    use mcp_tui::{config, profile::Server, security::Permissions};
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("a.toml"),
        std::fs::read_to_string("profiles/mock-library.toml").unwrap(),
    )
    .unwrap();
    std::fs::write(temp.path().join("b.toml"), "invalid config").unwrap();
    let choices = config::choices(temp.path()).unwrap();
    assert_eq!(choices.len(), 2);
    assert!(choices[0].profile.is_ok());
    assert!(choices[1].profile.is_err());
    let mut profile = profile();
    let path = temp.path().join("permissions");
    std::fs::write(&path,"version=1\n[[servers]]\nurl=\"https://one.example/mcp\"\napproved_reads=[\"one\"]\n[[servers]]\nurl=\"https://two.example/mcp\"\napproved_reads=[\"two\"]\n").unwrap();
    let grants = Permissions::load(&path).unwrap();
    profile.server = Server::http("https://two.example/mcp".into());
    let policy = config::switch_policy(&profile, true, &grants);
    assert!(policy.read_only);
    assert!(!policy.allow_stdio);
    assert!(policy.approved_reads.contains("two"));
    assert!(!policy.approved_reads.contains("one"));
    let local = choices[0].profile.as_ref().unwrap();
    let policy = config::switch_policy(local, true, &grants);
    assert!(!policy.allow_stdio);
    assert!(policy.approved_reads.is_empty());
}

#[test]
fn complex_containers_remain_raw_and_empty_arrays_are_explicit() {
    use mcp_tui::schema::container_fields;
    for schema in [
        json!({"type":"object","properties":{},"$ref":"#/$defs/x"}),
        json!({"type":"array","prefixItems":[{}],"items":{}}),
        json!({"type":["array","null"],"items":{}}),
    ] {
        assert!(container_fields(&schema, None).is_none());
    }
    let (fields, value, item) =
        container_fields(&json!({"type":"array","items":{"type":"boolean"}}), None).unwrap();
    assert!(fields.is_empty());
    assert_eq!(value, json!([]));
    assert!(item.is_some());
}

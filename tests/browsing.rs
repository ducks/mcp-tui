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

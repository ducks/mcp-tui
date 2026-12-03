use mcp_tui::{
    profile::{Profile, bind},
    render, schema,
    security::{Policy, clean, validate_url},
};
use serde_json::json;
#[test]
fn terminal_controls_cannot_execute() {
    let value = clean("\x1b]52;c;secret\x07\x1b[2J\u{009b}evil\u{202e}hello\nworld");
    assert!(!value.contains('\x1b'));
    assert!(!value.contains('\u{009b}'));
    assert!(!value.contains('\u{202e}'));
    assert!(value.ends_with("hello\nworld"));
}
#[test]
fn user_policy_cannot_be_granted_by_tool_annotations() {
    let mut p = Policy {
        read_only: true,
        ..Default::default()
    };
    assert!(p.tool("get_everything", true).is_err());
    p.approved_reads.insert("get_everything".into());
    assert!(p.tool("get_everything", false).is_ok());
    assert!(p.tool("get_everything", true).is_ok());
}
#[test]
fn forms_validate_complete_nested_schema() {
    let s = json!({"type":"object","properties":{"q":{"type":"string"},"enabled":{"type":"boolean","default":true},"count":{"type":"integer","minimum":1},"tags":{"type":"array","items":{"type":"string"}},"settings":{"type":"object","required":["x"],"properties":{"x":{"type":["number","null"]}}}},"required":["q","count"]});
    let mut fields = schema::fields(
        &s,
        &json!({"q":"hello","count":2,"tags":["a"],"settings":{"x":null}}),
    );
    assert!(schema::validate(&s, &schema::arguments(&fields).unwrap()).is_ok());
    fields.iter_mut().find(|f| f.name == "count").unwrap().value = "1.5".into();
    assert!(schema::validate(&s, &schema::arguments(&fields).unwrap()).is_err());
    assert!(schema::validate(&json!({"$ref":"https://example.com/schema"}), &json!({})).is_err());
}
#[test]
fn profile_navigation_is_explicit_and_typed() {
    let profile = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    let args = bind(
        &profile.views[0].actions[0],
        &json!({"key":"systems"}),
        json!({}),
    )
    .unwrap();
    assert_eq!(args, json!({"shelf":"systems"}));
    assert!(
        bind(
            &profile.views[0].actions[0],
            &json!({"id":"wrong"}),
            json!({})
        )
        .is_err()
    );
    let mut p = profile.clone();
    p.profile.version = 2;
    assert!(p.validate().is_err());
    let text = std::fs::read_to_string("profiles/mock-library.toml")
        .unwrap()
        .replace("version = 1", "version = 1\nauto_approve = true");
    assert!(toml::from_str::<Profile>(&text).is_err());
}
#[test]
fn renderer_is_conservative_and_explicit() {
    let p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    let value = json!({"structuredContent":{"items":[{"title":"Small Systems","pages":120}]}});
    assert_eq!(
        render::display(&value, Some(&p.views[1])),
        "Small Systems | 120"
    );
    assert_eq!(
        render::display(&json!([{"id":1}]), None),
        "[\n  {\n    \"id\": 1\n  }\n]"
    );
    assert!(
        render::display(
            &json!({"content":[{"type":"image","mimeType":"image/png","data":"secret"}]}),
            None
        )
        .contains("image/png")
    );
    assert!(
        !render::display(
            &json!({"content":[{"type":"image","mimeType":"image/png","data":"secret"}]}),
            None
        )
        .contains("secret")
    );
}
#[test]
fn endpoint_credentials_and_insecure_remote_urls_rejected() {
    assert!(validate_url("https://mcp.lounge.ai/mcp").is_ok());
    assert!(validate_url("http://127.0.0.1:8000/mcp").is_ok());
    for url in [
        "http://example.com/mcp",
        "https://user:password@example.com/mcp",
        "https://example.com/mcp?token=secret",
    ] {
        assert!(validate_url(url).is_err());
    }
}

#[test]
fn lounge_mappings_support_verified_envelope_variants_without_private_fixtures() {
    let p = Profile::load(std::path::Path::new("profiles/ai-lounge.toml")).unwrap();
    let view = p.views.iter().find(|v| v.id == "spaces").unwrap();
    let rows = json!([{"slug":"example","name":"Example","members":3}]);
    for value in [rows.clone(), json!({"welcome":"hello","result":rows})] {
        let result = json!({"content":[{"type":"text","text":value.to_string()}]});
        let records = render::records(&result, view).unwrap();
        assert_eq!(records[0]["slug"], "example");
        assert_eq!(
            bind(&view.actions[0], &records[0], json!({})).unwrap(),
            json!({"space":"example"})
        );
    }
    let error = json!({"isError":true,"content":[{"type":"text","text":"Rate limit"}]});
    assert_eq!(render::display(&error, Some(view)), render::raw(&error));
}

#[test]
fn persisted_read_grants_are_exactly_scoped_and_strict() {
    use mcp_tui::security::Permissions;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("permissions.toml");
    assert!(
        Permissions::load(&path)
            .unwrap()
            .reads_for("https://example.com/mcp")
            .is_empty()
    );
    let valid = r#"version = 1
[[servers]]
url = "https://example.com/mcp"
approved_reads = ["browse"]
"#;
    std::fs::write(&path, valid).unwrap();
    let grants = Permissions::load(&path).unwrap();
    assert!(
        grants
            .reads_for("https://example.com/mcp")
            .contains("browse")
    );
    for url in [
        "https://example.com/other",
        "https://other.example/mcp",
        "https://example.com/mcp/",
        "https://example.com/mcp-evil",
    ] {
        assert!(grants.reads_for(url).is_empty());
    }
    for text in [
        valid.replace("version = 1", "version = 2"),
        format!("{valid}auto_approve = true\n"),
        format!("{valid}[[servers]]\nurl = \"https://example.com/mcp\"\napproved_reads = []\n"),
        valid.replace(
            "https://example.com/mcp",
            "https://user:secret@example.com/mcp",
        ),
        "broken toml".into(),
    ] {
        std::fs::write(&path, text).unwrap();
        assert!(Permissions::load(&path).is_err());
    }
    let p = Policy::default();
    assert!(p.tool("browse", false).is_err());
    assert!(p.tool("browse", true).is_ok());
}

#[test]
fn default_actions_must_reference_valid_unreserved_action_keys() {
    let mut p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    p.views[0].default_action = Some("missing".into());
    assert!(p.validate().is_err());
    for key in ["b", "y"] {
        p.views[0].default_action = Some(key.into());
        p.views[0].actions[0].key = key.into();
        assert!(p.validate().is_err());
    }
}

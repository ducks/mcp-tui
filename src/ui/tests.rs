use super::*;
pub(super) fn app() -> App {
    App {
        styles: (&mcp_tui::settings::Theme::default()).into(),
        focus: PaneFocus::Navigation,
        layout: mcp_tui::settings::PaneLayout::default(),
        entries: vec![],
        selected: 0,
        tools_expanded: false,
        rediscovered: false,
        filter: String::new(),
        mode: Mode::Browse,
        fields: vec![],
        form_stack: vec![],
        item_schema: None,
        form_args: json!({}),
        field: 0,
        buffer: String::new(),
        active: None,
        result: None,
        history: vec![],
        raw: false,
        refreshing: false,
        scroll: 0,
        status: String::new(),
        destination: String::new(),
        connection: "Ready".into(),
    }
}
fn entry(schema: Value) -> Entry {
    Entry {
        title: "Browse".into(),
        description: String::new(),
        schema: schema.clone(),
        kind: Kind::Tool(
            json!({"name":"browse","inputSchema":schema,"annotations":{"readOnlyHint":true}}),
        ),
        view: None,
    }
}
#[test]
fn explicit_read_grant_and_valid_arguments_are_required_for_direct_navigation() {
    let mut app = app();
    let schema = json!({"type":"object","required":["id"],"properties":{"id":{"type":"string","minLength":1},"limit":{"type":"integer","default":10}}});
    let mut policy = Policy::default();
    app.open(entry(schema.clone()), json!({"id":"abc"}), &policy, false);
    assert!(matches!(app.mode, Mode::Form)); // Annotation alone cannot approve.
    app.prepare(json!({"id":"abc"}), &policy).unwrap();
    assert!(matches!(app.mode, Mode::Confirm(_)));
    policy.approved_reads.insert("browse".into());
    app.open(entry(schema.clone()), json!({}), &policy, false);
    assert!(matches!(app.mode, Mode::Form)); // Missing string is not invented as "".
    app.open(entry(schema.clone()), json!({"id":"abc"}), &policy, false);
    assert!(
        matches!(&app.mode,Mode::Pending{args,confirmed:false} if args==&json!({"id":"abc","limit":10}))
    );
    app.open(entry(schema), json!({"id":"abc"}), &policy, true);
    assert!(matches!(app.mode, Mode::Form)); // F2 never runs a tool.
    app.prepare(json!({"id":"abc"}), &policy).unwrap();
    assert!(matches!(
        app.mode,
        Mode::Pending {
            confirmed: false,
            ..
        }
    ));
    policy.approved_reads.clear();
    policy.read_only = true;
    assert!(app.prepare(json!({"id":"abc"}), &policy).is_err());
}
#[test]
fn direct_navigation_preserves_complex_bound_arguments() {
    let mut app = app();
    let policy = Policy {
        approved_reads: ["browse".into()].into_iter().collect(),
        ..Default::default()
    };
    let args = json!({"nested":{"array":[1,null,true]},"extra":"preserved"});
    app.open(
        entry(json!({"type":"object"})),
        args.clone(),
        &policy,
        false,
    );
    assert!(matches!(&app.mode,Mode::Pending{args:actual,..} if actual==&args));
}
#[test]
fn default_action_uses_selected_record_and_retains_permission_checks() {
    let profile = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    let mut app = app();
    app.entries = profile
        .views
        .iter()
        .map(|view| Entry {
            title: view.title.clone(),
            description: String::new(),
            schema: json!({"type":"object"}),
            kind: Kind::Tool(json!({"name":view.tool})),
            view: Some(view.clone()),
        })
        .collect();
    let page = ResultPage {
        entry: app.entries[0].clone(),
        value: json!({"structuredContent":{"items":[{"key":"systems"},{"key":"fiction"}]}}),
        args: json!({}),
        row: 1,
        filter: String::new(),
        scroll: 7,
        raw: true,
    };
    app.result = Some(page.clone());
    app.mode = Mode::Result;
    let policy = Policy {
        approved_reads: ["books".into()].into_iter().collect(),
        ..Default::default()
    };
    app.open_action(None, &policy).unwrap();
    assert!(
        matches!(&app.mode,Mode::Pending{args,confirmed:false} if args==&json!({"shelf":"fiction","offset":0,"limit":2}))
    );
    app.mode = Mode::Result;
    app.result
        .as_mut()
        .unwrap()
        .entry
        .view
        .as_mut()
        .unwrap()
        .default_action = None;
    app.open_action(None, &policy).unwrap();
    assert!(matches!(app.mode, Mode::Result)); // No guessed first action.
    app.result = Some(page.clone());
    app.open_action(None, &Policy::default()).unwrap();
    assert!(matches!(app.mode, Mode::Form)); // Default action grants no permission.
    app.history.push(page);
    app.scroll = 0;
    app.raw = false;
    app.back();
    assert_eq!(app.result.as_ref().unwrap().row, 1);
    assert_eq!(app.scroll, 7);
    assert!(app.raw);
}
#[test]
fn refresh_keeps_identity_and_history_and_retains_data_on_error() {
    let p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    let mut app = app();
    let mut e = entry(json!({"type":"object"}));
    e.view = Some(p.views[1].clone());
    let policy = Policy {
        approved_reads: ["browse".into()].into_iter().collect(),
        ..Default::default()
    };
    app.result = Some(ResultPage {
        entry: e.clone(),
        args: json!({"shelf":"systems","offset":0,"limit":2}),
        value: json!({"structuredContent":{"items":[{"book_key":"a"},{"book_key":"b"}]}}),
        row: 1,
        filter: String::new(),
        scroll: 0,
        raw: false,
    });
    app.scroll = 5;
    app.raw = true;
    assert!(app.refresh(&Policy::default()).is_err());
    app.refresh(&policy).unwrap();
    assert!(app.refreshing);
    let args = app.form_args.clone();
    app.accept_result(
        e.clone(),
        args.clone(),
        json!({"structuredContent":{"items":[{"book_key":"b"},{"book_key":"a"}]}}),
    )
    .unwrap();
    assert_eq!(app.result.as_ref().unwrap().row, 0);
    assert_eq!(app.scroll, 5);
    assert!(app.raw);
    assert!(app.history.is_empty());
    let before = app.result.as_ref().unwrap().value.clone();
    app.refresh(&policy).unwrap();
    app.accept_result(
        e,
        args,
        json!({"isError":true,"content":[{"type":"text","text":"Rate limit"}]}),
    )
    .unwrap();
    assert_eq!(app.result.as_ref().unwrap().value, before);
    assert!(matches!(app.mode, Mode::Result));
    assert!(app.history.is_empty());
}
#[test]
fn cached_tools_cannot_run_after_disappearing_on_reconnect() {
    let mut app = app();
    app.rediscovered = true;
    app.mode = Mode::Result;
    let policy = Policy {
        approved_reads: ["browse".into()].into_iter().collect(),
        ..Default::default()
    };
    app.open(entry(json!({"type":"object"})), json!({}), &policy, false);
    assert!(matches!(app.mode, Mode::Result));
    assert!(app.status.contains("no longer available"));
}
#[test]
fn local_filter_keeps_action_bindings_and_blocks_empty_selection() {
    let p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    let mut app = app();
    app.entries = p
        .views
        .iter()
        .map(|v| Entry {
            title: v.title.clone(),
            description: String::new(),
            schema: json!({"type":"object"}),
            kind: Kind::Tool(json!({"name":v.tool})),
            view: Some(v.clone()),
        })
        .collect();
    app.result = Some(ResultPage {
        entry: app.entries[0].clone(),
        args: json!({}),
        value: json!({"structuredContent":{"items":[{"key":"systems","label":"Systems"},{"key":"fiction","label":"Fiction"}]}}),
        row: 0,
        filter: String::new(),
        scroll: 0,
        raw: false,
    });
    app.buffer = "fiction".into();
    app.apply_filter().unwrap();
    assert_eq!(app.result.as_ref().unwrap().row, 1);
    let policy = Policy {
        approved_reads: ["books".into()].into_iter().collect(),
        ..Default::default()
    };
    app.open_action(None, &policy).unwrap();
    assert!(matches!(&app.mode,Mode::Pending{args,..} if args["shelf"]=="fiction"));
    app.buffer = "absent".into();
    app.apply_filter().unwrap();
    assert!(app.open_action(None, &policy).is_err());
    app.buffer.clear();
    app.apply_filter().unwrap();
    assert!(app.open_action(None, &policy).is_ok());
}
#[test]
fn nested_forms_preserve_unknown_values_and_cancel_without_creating_objects() {
    let mut app = app();
    let schema = json!({"type":"object","properties":{
        "options":{"type":"object","properties":{"public":{"type":"boolean","default":false}}},
        "tags":{"type":"array","items":{"type":"string"}}
    }});
    app.form_args = json!({"options":{"public":false,"unknown":42},"tags":["first","second"]});
    app.fields = schema::fields(&schema, &app.form_args);
    assert!(app.enter_container().unwrap());
    app.fields[0].toggle();
    app.prepare(app.arguments().unwrap(), &Policy::default())
        .unwrap();
    assert!(matches!(app.mode, Mode::Form));
    assert_eq!(
        app.arguments().unwrap()["options"],
        json!({"public":true,"unknown":42})
    );
    app.field = 1;
    assert!(app.enter_container().unwrap());
    app.fields.remove(0);
    app.fields
        .push(schema::array_field(1, &json!({"type":"string"})));
    assert!(app.arguments().is_err());
    app.fields[1].set(json!("third"));
    app.prepare(app.arguments().unwrap(), &Policy::default())
        .unwrap();
    assert_eq!(app.arguments().unwrap()["tags"], json!(["second", "third"]));
    app.field = 0;
    app.fields[0].unset();
    assert!(app.enter_container().unwrap());
    app.fields[0].toggle();
    app.leave_container(None).unwrap();
    assert!(app.arguments().unwrap().get("options").is_none());
}
#[test]
fn nested_arrays_and_raw_values_return_to_parent_without_execution() {
    let mut app = app();
    let schema = json!({"properties":{"rows":{"type":"array","items":{"type":"object","properties":{"enabled":{"type":"boolean"}}}}}});
    app.form_args = json!({"rows":[{"enabled":false,"retained":7}]});
    app.fields = schema::fields(&schema, &app.form_args);
    assert!(app.enter_container().unwrap());
    assert!(app.enter_container().unwrap());
    app.fields[0].toggle();
    app.prepare(app.arguments().unwrap(), &Policy::default())
        .unwrap();
    assert_eq!(app.form_stack.len(), 1);
    assert!(app.prepare(json!({}), &Policy::default()).is_err());
    app.prepare(app.arguments().unwrap(), &Policy::default())
        .unwrap();
    assert!(app.form_stack.is_empty());
    assert!(matches!(app.mode, Mode::Form));
    assert_eq!(
        app.arguments().unwrap(),
        json!({"rows":[{"enabled":true,"retained":7}]})
    );
}
#[test]
fn configured_theme_reaches_panes_selection_header_and_status() {
    use mcp_tui::settings::{Rgb, Settings};
    use ratatui::{Terminal, backend::TestBackend, style::Color};
    let settings: Settings = toml::from_str(include_str!("../../examples/config.toml")).unwrap();
    let mut app = app();
    app.styles = (&settings.theme).into();
    let mut item = entry(json!({}));
    item.kind = Kind::Resource("fixture://guide".into());
    app.entries.push(item);
    let mut terminal = Terminal::new(TestBackend::new(120, 32)).unwrap();
    draw(&mut terminal, &app, "Theme fixture", true).unwrap();
    let buffer = terminal.backend().buffer();
    let rgb = |Rgb(r, g, b)| Color::Rgb(r, g, b);
    assert_eq!(buffer[(0, 0)].fg, rgb(settings.theme.accent));
    assert_eq!(buffer[(0, 0)].bg, rgb(settings.theme.background));
    assert_eq!(buffer[(0, 3)].symbol(), "╭");
    assert_eq!(buffer[(0, 3)].fg, rgb(settings.theme.accent));
    assert_eq!(buffer[(1, 4)].fg, rgb(settings.theme.selection_foreground));
    assert_eq!(buffer[(1, 4)].bg, rgb(settings.theme.selection_background));
    assert_eq!(buffer[(0, 31)].fg, rgb(settings.theme.status));
}

#[test]
fn focus_navigation_preserves_cached_result_and_never_submits() {
    use crossterm::event::KeyEvent;
    let mut app = app();
    let p = Profile::load(std::path::Path::new("profiles/mock-library.toml")).unwrap();
    let mut e = entry(json!({"type":"object"}));
    e.view = Some(p.views[0].clone());
    app.entries = vec![e.clone(), e.clone()];
    app.accept_result(e,json!({}),json!({"structuredContent":{"items":[{"key":"systems","label":"Systems"},{"key":"fiction","label":"Fiction"}]}})).unwrap();
    let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
    assert_eq!(app.focus, PaneFocus::Content);
    actions::handle(&mut app, key(KeyCode::Tab), &Policy::default()).unwrap();
    actions::handle(&mut app, key(KeyCode::Char('j')), &Policy::default()).unwrap();
    assert_eq!(app.selected, 1);
    assert_eq!(app.result.as_ref().unwrap().row, 0);
    assert!(matches!(app.mode, Mode::Result));
    actions::handle(&mut app, key(KeyCode::Tab), &Policy::default()).unwrap();
    actions::handle(&mut app, key(KeyCode::Char('j')), &Policy::default()).unwrap();
    assert_eq!(app.result.as_ref().unwrap().row, 1);
    assert_eq!(app.selected, 1);
    assert!(matches!(app.mode, Mode::Result));
    app.mode = Mode::Edit;
    actions::handle(&mut app, key(KeyCode::Tab), &Policy::default()).unwrap();
    assert!(matches!(app.mode, Mode::Edit));
    assert_eq!(app.focus, PaneFocus::Content);
}

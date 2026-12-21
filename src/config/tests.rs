use super::*;

fn invalid(text: &str) -> String {
    match Config::parse(text) {
        Err(ConfigError::Invalid(msg)) => msg,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn empty_file_gives_defaults() {
    assert_eq!(Config::parse("").unwrap(), Config::default());
}

#[test]
fn packaged_config_parses_to_defaults() {
    let text = include_str!("../../packaging/config.toml");
    assert_eq!(Config::parse(text).unwrap(), Config::default());
}

#[test]
fn overrides_apply() {
    let c = Config::parse(
        r#"
        [broker]
        host = "broker.example.com"
        username = "monitor"
        password_file = "/run/secret"
        [player]
        topic = "kitchen"
        [republish]
        topic = "kitchen-monitor"
        [web]
        listen = "0.0.0.0:9000"
        base_path = ""
        "#,
    )
    .unwrap();
    assert_eq!(c.broker.host, "broker.example.com");
    assert_eq!(
        c.broker.password_file.as_deref(),
        Some(Path::new("/run/secret"))
    );
    assert_eq!(c.player.topic, "kitchen");
    assert_eq!(c.republish.topic, "kitchen-monitor");
    assert_eq!(c.web.listen.port(), 9000);
    assert_eq!(c.web.base_path, "");
}

#[test]
fn unknown_key_is_rejected() {
    assert!(matches!(
        Config::parse("[broker]\nhots = \"x\""),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn wrong_type_is_rejected() {
    assert!(matches!(
        Config::parse("[broker]\nport = \"x\""),
        Err(ConfigError::Parse { .. })
    ));
}

#[test]
fn invalid_values_are_rejected() {
    assert!(invalid("[player]\ntopic = \"a/#\"").contains("player.topic"));
    assert!(invalid("[republish]\ntopic = \"shairport/mon\"").contains("inside"));
    assert!(invalid("[republish]\ntopic = \"shairport\"").contains("inside"));
    assert!(invalid("[broker]\npassword_file = \"/x\"").contains("username"));
    assert!(invalid("[web]\nbase_path = \"airplay\"").contains("base_path"));
    assert!(invalid("[web]\nbase_path = \"/airplay/\"").contains("base_path"));
    assert!(invalid("[history]\nwindow_secs = 0").contains("window_secs"));
    assert!(invalid("[events]\nshow = 10\nkeep = 5").contains("events.show"));
    assert!(invalid("[health]\nsync_error_ms_warn = 0").contains("sync_error"));
}

#[test]
fn republish_topic_sharing_a_prefix_is_fine() {
    Config::parse("[republish]\ntopic = \"shairport-monitor\"").unwrap();
}

#[test]
fn old_layout_says_how_to_update() {
    for old in [
        "[mqtt]\nhost = \"localhost\"",
        "[player]\nstats_interval = 2.0",
    ] {
        let msg = invalid(old);
        assert!(msg.contains("0.1 layout"), "{old}: {msg}");
        assert!(msg.contains("[broker]"), "{old}: {msg}");
    }
}

#[test]
fn default_port_is_not_8088() {
    assert_eq!(Config::default().web.listen.port(), DEFAULT_PORT);
    assert_ne!(DEFAULT_PORT, 8088);
}

#[test]
fn load_reports_path() {
    let err = Config::load(Path::new("/nonexistent/config.toml")).unwrap_err();
    assert!(err.to_string().contains("/nonexistent/config.toml"));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "[broker]\nport = \"x\"").unwrap();
    let err = Config::load(&path).unwrap_err();
    assert!(err.to_string().contains(path.to_str().unwrap()));
}

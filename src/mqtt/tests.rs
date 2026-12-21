use super::*;

fn mqtt(username: Option<&str>, password_file: Option<&Path>) -> config::Broker {
    config::Broker {
        username: username.map(Into::into),
        password_file: password_file.map(Into::into),
        ..config::Broker::default()
    }
}

#[test]
fn options_follow_receiver_contract() {
    let config = Config::default();
    let opts = options(&config, None);
    assert_eq!(opts.client_id(), "shairport-sync-mqtt-client");
    assert!(!opts.clean_session());
    assert_eq!(opts.keep_alive(), KEEP_ALIVE);
    let will = opts.last_will().unwrap();
    assert_eq!(will.topic, "shairport-sync-mqtt-client/state");
    assert_eq!(&will.message[..], b"unknown");
    assert_eq!(will.qos, QoS::AtLeastOnce);
    assert!(will.retain);
    assert!(opts.credentials().is_none());
}

#[test]
fn topics_are_derived_from_config() {
    let t = Topics::new(&Config::default());
    assert_eq!(t.subscribe, "shairport/#");
    assert_eq!(t.monitor_state, "shairport-sync-mqtt-client/state");
}

#[test]
fn no_password_configured() {
    assert_eq!(resolve_password(&mqtt(None, None), None).unwrap(), None);
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        resolve_password(&mqtt(None, None), Some(dir.path())).unwrap(),
        None
    );
}

#[test]
fn password_file_is_read_and_trimmed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pw");
    std::fs::write(&file, "s3cret\n").unwrap();
    let pw = resolve_password(&mqtt(Some("u"), Some(&file)), None).unwrap();
    assert_eq!(pw.as_deref(), Some("s3cret"));
}

#[test]
fn credential_takes_precedence() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pw");
    std::fs::write(&file, "from-file").unwrap();
    let creds = dir.path().join("creds");
    std::fs::create_dir(&creds).unwrap();
    std::fs::write(creds.join(config::PASSWORD_CREDENTIAL), "from-cred\n").unwrap();
    let pw = resolve_password(&mqtt(Some("u"), Some(&file)), Some(&creds)).unwrap();
    assert_eq!(pw.as_deref(), Some("from-cred"));
}

#[test]
fn credential_without_username_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(config::PASSWORD_CREDENTIAL), "x").unwrap();
    let err = resolve_password(&mqtt(None, None), Some(dir.path())).unwrap_err();
    assert!(err.to_string().contains("broker.username"));
}

#[test]
fn missing_password_file_is_an_error_without_leaking() {
    let err =
        resolve_password(&mqtt(Some("u"), Some(Path::new("/nonexistent/pw"))), None).unwrap_err();
    assert!(err.to_string().contains("/nonexistent/pw"));
}

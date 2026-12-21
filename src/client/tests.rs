use super::*;

#[test]
fn summary_from_snapshot_json() {
    let json = r#"{"at":1797796620.0,"player":"Living room","state":"playing",
        "health":{"level":"clean","cause":"clean","reason":"Audio clean"},
        "now_playing":{"title":"Song","artist":"Artist","album":null,"client_name":"Test iPhone",
          "source_format":"AAC 48 kHz","output_format":"S32_LE 48 kHz"},
        "instance":{"start_time":1,"version":"5.8.3","backend":"alsa"},
        "figures":{"avg_sync_error_ms":0.42,"min_dac_queue_ms":116.2,"output_fps_raw":null},
        "history_faults":0,"history_window_secs":600,
        "events":[{"id":1,"ts":1797796000,"kind":"started_playing","severity":"ok","title":"Started playing","detail":"Test iPhone"}],
        "last_seen":1797796618.0}"#;
    let v: View = serde_json::from_str(json).unwrap();
    let tz = TimeZone::get("Europe/Madrid").unwrap();
    let s = summary(&v, &tz, false);
    assert!(s.contains("Player     Living room — Playing\n"), "{s}");
    assert!(s.contains("Health     Audio clean\n"));
    assert!(s.contains("Track      Song · Artist\n"));
    assert!(s.contains("Format     AAC 48 kHz to S32_LE 48 kHz\n"));
    assert!(s.contains("Figures    sync error 0.4 ms, min DAC queue 116 ms\n"));
    assert!(s.contains("Last seen  20:56 (2 s ago)\n"));
    assert!(
        s.contains("  ● 20:46      Started playing — Test iPhone\n"),
        "{s}"
    );
    assert!(!s.contains('\x1b'));
    assert!(summary(&v, &tz, true).contains("\x1b[32mPlaying\x1b[0m"));
}

#[test]
fn unreachable_service_is_an_error() {
    let err = status("http://127.0.0.1:9").unwrap_err();
    assert!(err.to_string().contains("cannot reach"));
    assert!(command("http://127.0.0.1:9", "play").is_err());
}

/// Fixtures: the examples in MQTT-RECEIVER.md.
pub mod fixtures {
    pub const INSTANCE: &str = r#"{"v":1,"instance":"9f1c2a7be04d5531","pid":1234,"start_time":1766059200,"version":"5.8.3-dev-...","backend":"alsa","stats_interval":2}"#;
    pub const SESSION_SOURCE_CLASSIC: &str = "9f1c2a7be04d5531/Classic/ALAC/44100/S16_LE/2";
    pub const SESSION_SOURCE_BUFFERED: &str = "3b8e01d4c2a97f60/Buffered/AAC/48000/F24/5.1";
    pub const SESSION_OUTPUT: &str = "9f1c2a7be04d5531/44100/S32_LE/2";
    /// MQTT-SUMMARY.md.
    pub const PLAYER_STATISTICS: &str = "-0.41/22.7/195.7/1548.5/0/0";
    pub const STATS: &str = r#"{"v":1,"session":"9f1c2a7be04d5531","seq":1530,"t_us":81234567890,
 "input":{"rx_frames":3087000,"rx_bytes":12348000,"missing_packets":2,"late_packets":0,"too_late_packets":0,"resend_requests":3,"buffer_packets":220,"ap2_buffer_bytes":null},
 "processing":{"sync_samples":8771,"sync_error_sum":-2311,"sync_window_sum_us":3508400,"frames_inserted":12,"frames_deleted":31,"resyncs":0,"late_frame_drops":0,"silence_frames":3520,"sync_error_frames":-1},
 "output":{"frames_sent":3090520,"dac_frames":3084960,"dac_raw_us":81234560012,"dac_corrected_us":81234571034,"output_breaks":0,"dac_queue_frames":5560}}"#;
}

use super::*;
use fixtures::*;

#[test]
fn instance_example_parses() {
    let i = Instance::parse(INSTANCE.as_bytes()).unwrap();
    assert_eq!(i.instance, "9f1c2a7be04d5531");
    assert_eq!(i.pid, 1234);
    assert_eq!(i.start_time, 1766059200);
    assert_eq!(i.backend, "alsa");
    assert_eq!(i.stats_interval, Some(2.0));
}

#[test]
fn instance_without_stats_interval() {
    let p = INSTANCE.replace(r#","stats_interval":2"#, "");
    assert_eq!(Instance::parse(p.as_bytes()).unwrap().stats_interval, None);
}

#[test]
fn unknown_version_is_rejected() {
    let p = INSTANCE.replace(r#""v":1"#, r#""v":2"#);
    assert_eq!(
        Instance::parse(p.as_bytes()),
        Err(PayloadError::UnsupportedVersion(2))
    );
    let p = STATS.replace(r#""v":1"#, r#""v":7"#);
    assert_eq!(
        Stats::parse(p.as_bytes()),
        Err(PayloadError::UnsupportedVersion(7))
    );
    // Reported as a version problem even if the rest no longer matches.
    assert_eq!(
        Stats::parse(br#"{"v":2}"#),
        Err(PayloadError::UnsupportedVersion(2))
    );
}

#[test]
fn malformed_json_is_an_error() {
    assert!(matches!(
        Instance::parse(b"{"),
        Err(PayloadError::Malformed(_))
    ));
    assert!(matches!(
        Stats::parse(br#"{"v":1}"#),
        Err(PayloadError::Malformed(_))
    ));
    assert!(matches!(
        Stats::parse(b"\xff"),
        Err(PayloadError::Malformed(_))
    ));
}

#[test]
fn stats_example_parses() {
    let s = Stats::parse(STATS.as_bytes()).unwrap();
    assert_eq!(s.session, "9f1c2a7be04d5531");
    assert_eq!(s.seq, 1530);
    assert_eq!(s.input.missing_packets, Some(2));
    assert_eq!(s.input.ap2_buffer_bytes, None);
    assert_eq!(s.processing.sync_error_sum, Some(-2311));
    assert_eq!(s.output.dac_queue_frames, Some(5560));
}

#[test]
fn stats_envelope_is_never_null() {
    let p = STATS.replace(r#""seq":1530"#, r#""seq":null"#);
    assert!(matches!(
        Stats::parse(p.as_bytes()),
        Err(PayloadError::Malformed(_))
    ));
}

#[test]
fn session_descriptions_parse() {
    let s = SessionSource::parse(SESSION_SOURCE_CLASSIC.as_bytes()).unwrap();
    assert_eq!(s.stream_type, StreamType::Classic);
    assert_eq!(s.rate, 44100);
    assert_eq!(s.describe(), "ALAC 44.1 kHz");
    let b = SessionSource::parse(SESSION_SOURCE_BUFFERED.as_bytes()).unwrap();
    assert_eq!(b.stream_type, StreamType::Buffered);
    assert_eq!(b.channels, "5.1");
    assert_eq!(b.describe(), "AAC 48 kHz");
    let o = SessionOutput::parse(SESSION_OUTPUT.as_bytes()).unwrap();
    assert_eq!(o.rate, 44100);
    assert_eq!(o.describe(), "S32_LE 44.1 kHz");
}

#[test]
fn malformed_session_descriptions_are_rejected() {
    for p in [
        "",
        "a/Classic/ALAC/44100/S16_LE",
        "a/Other/ALAC/44100/S16_LE/2",
        "a/Classic/ALAC/x/S16_LE/2",
        "a/Classic/ALAC/0/S16_LE/2",
        "/Classic/ALAC/44100/S16_LE/2",
    ] {
        assert!(SessionSource::parse(p.as_bytes()).is_err(), "{p}");
    }
    for p in ["", "a/44100/S32_LE", "a/x/S32_LE/2"] {
        assert!(SessionOutput::parse(p.as_bytes()).is_err(), "{p}");
    }
}

#[test]
fn khz_formatting() {
    assert_eq!(khz(44100), "44.1 kHz");
    assert_eq!(khz(48000), "48 kHz");
    assert_eq!(khz(88200), "88.2 kHz");
    assert_eq!(khz(96000), "96 kHz");
}

#[test]
fn small_payloads() {
    assert_eq!(Status::parse(b"lost"), Ok(Status::Lost));
    assert!(Status::parse(b"gone").is_err());
    assert_eq!(flag(b"1"), Ok(true));
    assert!(flag(b"yes").is_err());
    assert_eq!(DeviceState::parse(b"busy"), Ok(Some(DeviceState::Busy)));
    assert_eq!(DeviceState::parse(b""), Ok(None));
    assert_eq!(optional_text(b""), Ok(None));
    assert!(ClockStatus("ok".into()).is_ok());
    assert_eq!(ClockStatus("not_ready".into()).describe(), "not ready");
}

#[test]
fn volume() {
    let v = Volume::parse(b"-24.50,-30.00,-96.30,0.00")
        .unwrap()
        .unwrap();
    assert_eq!(v.airplay, -24.5);
    assert!(!v.is_muted());
    assert!(Volume::parse(b"-144.00,0,0,0").unwrap().unwrap().is_muted());
    assert_eq!(Volume::parse(b"").unwrap(), None);
    assert!(Volume::parse(b"x").is_err());
}

#[test]
fn player_statistics() {
    let p = PlayerStatistics::parse(PLAYER_STATISTICS.as_bytes()).unwrap();
    assert_eq!(
        p,
        PlayerStatistics {
            sync_error_ms: Some(-0.41),
            corrections_ppm: 22.7,
            dac_queue_ms: Some(195.7),
            input_buffer_ms: 1548.5,
            underruns: 0,
            resyncs: 0,
        }
    );
    let p = PlayerStatistics::parse(b"n/a/0.0/n/a/1548.5/1/2").unwrap();
    assert_eq!((p.sync_error_ms, p.dac_queue_ms), (None, None));
    assert_eq!((p.underruns, p.resyncs), (1, 2));
    for bad in [
        "",
        "--",
        "0/0/0/0/0",
        "0/0/0/0/0/0/0",
        "0/n/a/0/0/0/0",
        "0/0/0/0/-1/0",
        "NaN/0/0/0/0/0",
        "0/inf/0/0/0/0",
    ] {
        assert!(PlayerStatistics::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    assert!(ReceiverStatistics::parse(b"1/2").is_err());
    assert!(InputCount::parse(b"1/2/x").is_err());
}

#[test]
fn formats_from_raw_metadata() {
    assert_eq!(
        source_format(b"ALAC/44100/S16_LE/2"),
        Ok(Some("ALAC 44.1 kHz".into()))
    );
    assert_eq!(source_format(b"SSRC_NONE"), Ok(None));
    assert_eq!(source_format(b"ALAC/x/S16_LE/2"), Ok(None));
    assert_eq!(
        output_format(b"48000/S32_LE/2"),
        Ok(Some("S32_LE 48 kHz".into()))
    );
    assert_eq!(stream_type(b"AirPlay"), Ok(Some(StreamType::Classic)));
    assert_eq!(stream_type(b"--"), Ok(None));
}

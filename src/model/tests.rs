/// Fixtures: the examples in player-topics.md.
pub mod fixtures {
    pub const PLAYER_STATISTICS: &str = "-0.41/22.7/195.7/1548.5/0/0";
}

use super::*;
use fixtures::*;

#[test]
fn khz_formatting() {
    assert_eq!(khz(44100), "44.1 kHz");
    assert_eq!(khz(48000), "48 kHz");
    assert_eq!(khz(88200), "88.2 kHz");
    assert_eq!(khz(96000), "96 kHz");
}

#[test]
fn small_payloads() {
    assert_eq!(Status::parse(b"online"), Ok(Status::Online));
    assert_eq!(Status::parse(b"offline"), Ok(Status::Offline));
    assert!(Status::parse(b"gone").is_err());
    assert_eq!(flag(b"1"), Ok(true));
    assert!(flag(b"yes").is_err());
    assert_eq!(optional_text(b""), Ok(None));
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

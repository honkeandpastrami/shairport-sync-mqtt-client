use super::*;

#[test]
fn cover_type_is_sniffed() {
    let jpeg = Cover::new(Bytes::from_static(b"\xFF\xD8\xFF\xE0rest")).unwrap();
    assert_eq!(jpeg.content_type, "image/jpeg");
    assert_eq!(jpeg.hash.len(), 16);
    let png = Cover::new(Bytes::from_static(b"\x89PNG\r\n\x1a\nrest")).unwrap();
    assert_eq!(png.content_type, "image/png");
    assert_ne!(png.hash, jpeg.hash);
    assert!(Cover::new(Bytes::from_static(b"GIF89a")).is_none());
}

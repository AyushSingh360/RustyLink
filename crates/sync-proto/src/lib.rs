//! Protobuf wire types for RustyLink (`rustylink.sync.v1`).

pub mod v1 {
    include!(concat!(env!("OUT_DIR"), "/rustylink.sync.v1.rs"));
}

#[cfg(test)]
mod tests {
    use super::v1::{envelope, ClipboardPayload, Envelope};
    use prost::Message;

    #[test]
    fn round_trip_clipboard_envelope() {
        let original = Envelope {
            message_id: 42,
            timestamp_ms: 1_700_000_000_000,
            payload: Some(envelope::Payload::Clipboard(ClipboardPayload {
                source_device_id: "phone-1".to_string(),
                sha256: "abc123".to_string(),
                mime_type: "text/plain".to_string(),
                data: b"hello rustylink".to_vec(),
            })),
        };

        let bytes = original.encode_to_vec();
        let decoded = Envelope::decode(bytes.as_slice()).expect("decode should succeed");
        assert_eq!(original, decoded);
    }
}

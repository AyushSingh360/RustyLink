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

    #[test]
    fn round_trip_media_and_quick_action_envelopes() {
        use super::v1::{
            AppVolume, MediaAction, MediaControl, MediaState, QuickActionItem, QuickActionList,
            QuickActionRequest, QuickActionResult,
        };

        let media = Envelope {
            message_id: 100,
            timestamp_ms: 1_700_000_000_123,
            payload: Some(envelope::Payload::MediaState(MediaState {
                source_app: "Spotify".to_string(),
                title: "Track".to_string(),
                artist: "Artist".to_string(),
                album: "Album".to_string(),
                position_ms: 12_000,
                duration_ms: 180_000,
                is_playing: true,
                artwork_jpeg: vec![0xFF, 0xD8, 0xFF],
                app_volumes: vec![AppVolume {
                    app_id: "spotify.exe".to_string(),
                    display_name: "Spotify".to_string(),
                    volume_0_to_100: 75,
                    muted: false,
                }],
            })),
        };
        assert_eq!(
            Envelope::decode(media.encode_to_vec().as_slice()).expect("decode media"),
            media
        );

        let ctrl = Envelope {
            message_id: 101,
            timestamp_ms: 1_700_000_000_124,
            payload: Some(envelope::Payload::MediaControl(MediaControl {
                action: MediaAction::AutoPauseCall as i32,
                seek_ms: 0,
                app_id: String::new(),
                volume_0_to_100: 0,
                muted: false,
            })),
        };
        assert_eq!(
            Envelope::decode(ctrl.encode_to_vec().as_slice()).expect("decode ctrl"),
            ctrl
        );

        let qa_list = Envelope {
            message_id: 102,
            timestamp_ms: 1_700_000_000_125,
            payload: Some(envelope::Payload::QuickActionList(QuickActionList {
                actions: vec![QuickActionItem {
                    action_id: "lock_pc".to_string(),
                    label: "Lock PC".to_string(),
                    icon: "lock".to_string(),
                    requires_confirm: false,
                }],
            })),
        };
        assert_eq!(
            Envelope::decode(qa_list.encode_to_vec().as_slice()).expect("decode qa list"),
            qa_list
        );

        let qa_req = Envelope {
            message_id: 103,
            timestamp_ms: 1_700_000_000_126,
            payload: Some(envelope::Payload::QuickActionRequest(QuickActionRequest {
                request_id: "req-1".to_string(),
                action_id: "set_brightness".to_string(),
                int_value: Some(65),
            })),
        };
        assert_eq!(
            Envelope::decode(qa_req.encode_to_vec().as_slice()).expect("decode qa req"),
            qa_req
        );

        let qa_res = Envelope {
            message_id: 104,
            timestamp_ms: 1_700_000_000_127,
            payload: Some(envelope::Payload::QuickActionResult(QuickActionResult {
                request_id: "req-1".to_string(),
                ok: true,
                message: "Brightness set to 65%".to_string(),
            })),
        };
        assert_eq!(
            Envelope::decode(qa_res.encode_to_vec().as_slice()).expect("decode qa res"),
            qa_res
        );
    }

    #[test]
    fn round_trip_mirror_and_remote_input_envelopes() {
        use super::v1::{MirrorAction, MirrorControl, RemoteInputEvent, RemoteInputKind};

        let mirror = Envelope {
            message_id: 200,
            timestamp_ms: 1_700_000_000_200,
            payload: Some(envelope::Payload::MirrorControl(MirrorControl {
                action: MirrorAction::StartMirror as i32,
                max_width: 720,
                target_fps: 60,
                bitrate_bps: 6_000_000,
                include_audio: Some(true),
            })),
        };
        assert_eq!(
            Envelope::decode(mirror.encode_to_vec().as_slice()).expect("decode mirror"),
            mirror
        );

        let input = Envelope {
            message_id: 201,
            timestamp_ms: 1_700_000_000_201,
            payload: Some(envelope::Payload::RemoteInput(RemoteInputEvent {
                kind: RemoteInputKind::TouchMove as i32,
                x: 0.42,
                y: 0.73,
                scroll_dy: 0.0,
                pointer_id: 0,
                text: String::new(),
            })),
        };
        assert_eq!(
            Envelope::decode(input.encode_to_vec().as_slice()).expect("decode input"),
            input
        );
    }
}

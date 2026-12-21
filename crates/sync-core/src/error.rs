//! Error types for `sync-core`.

use thiserror::Error;

/// Errors returned by RustyLink transport, pairing, discovery, and plugin operations.
#[derive(Debug, Error)]
pub enum SyncError {
    /// QUIC connection or endpoint setup failure.
    #[error("transport error: {0}")]
    Transport(String),

    /// TLS configuration or certificate verification error.
    #[error("tls error: {0}")]
    Tls(String),

    /// TOFU pairing or PIN validation failure.
    #[error("pairing error: {0}")]
    Pairing(String),

    /// Protobuf encoding or decoding failure.
    #[error("protocol framing error: {0}")]
    Protocol(String),

    /// mDNS service discovery error.
    #[error("discovery error: {0}")]
    Discovery(String),

    /// File transfer chunking or SHA-256 verification error.
    #[error("file transfer error: {0}")]
    FileTransfer(String),

    /// Underlying I/O error.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization or deserialization error.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    /// Session or daemon has been shut down.
    #[error("session closed")]
    Closed,
}

impl From<prost::EncodeError> for SyncError {
    fn from(err: prost::EncodeError) -> Self {
        Self::Protocol(err.to_string())
    }
}

impl From<prost::DecodeError> for SyncError {
    fn from(err: prost::DecodeError) -> Self {
        Self::Protocol(err.to_string())
    }
}

impl From<quinn::ConnectError> for SyncError {
    fn from(err: quinn::ConnectError) -> Self {
        Self::Transport(err.to_string())
    }
}

impl From<quinn::ConnectionError> for SyncError {
    fn from(err: quinn::ConnectionError) -> Self {
        Self::Transport(err.to_string())
    }
}

impl From<quinn::WriteError> for SyncError {
    fn from(err: quinn::WriteError) -> Self {
        Self::Transport(err.to_string())
    }
}

impl From<quinn::ReadExactError> for SyncError {
    fn from(err: quinn::ReadExactError) -> Self {
        Self::Transport(err.to_string())
    }
}

impl From<quinn::ClosedStream> for SyncError {
    fn from(err: quinn::ClosedStream) -> Self {
        Self::Transport(err.to_string())
    }
}

impl From<rustls::Error> for SyncError {
    fn from(err: rustls::Error) -> Self {
        Self::Tls(err.to_string())
    }
}

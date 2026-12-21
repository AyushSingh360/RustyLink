//! Ed25519 identity generation, TOFU QR pairing payloads, and pinned mTLS verifiers.

use crate::error::SyncError;
use aws_lc_rs::digest::{digest, SHA256};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::crypto::verify_tls13_signature;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, RwLock};

/// Computes raw SHA-256 digest bytes.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let d = digest(&SHA256, data);
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

/// Computes lowercase hexadecimal SHA-256 digest.
pub fn sha256_hex(data: &[u8]) -> String {
    let bytes = sha256_bytes(data);
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

/// Formats a certificate's SHA-256 fingerprint as `"sha256:<hex>"`.
pub fn cert_fingerprint(cert_der: &[u8]) -> String {
    format!("sha256:{}", sha256_hex(cert_der))
}

/// JSON payload encoded into the pairing QR code (`docs/PROTOCOL.md` §4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TofuQrPayload {
    pub v: u32,
    pub device_id: String,
    pub device_name: String,
    pub lan_ip: String,
    pub port: u16,
    pub cert_fingerprint: String,
    pub one_time_pin: String,
}

impl TofuQrPayload {
    /// Serializes the pairing payload to a UTF-8 JSON string for QR encoding.
    pub fn to_qr_json(&self) -> Result<String, SyncError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Parses and validates a QR pairing JSON payload.
    pub fn from_qr_json(json: &str) -> Result<Self, SyncError> {
        let payload: Self = serde_json::from_str(json)?;
        if payload.v != 1 {
            return Err(SyncError::Pairing(format!(
                "unsupported QR payload version: {}",
                payload.v
            )));
        }
        if payload.device_id.is_empty() || payload.cert_fingerprint.is_empty() {
            return Err(SyncError::Pairing(
                "QR payload missing device_id or cert_fingerprint".to_string(),
            ));
        }
        Ok(payload)
    }

    /// Resolves `lan_ip` and `port` into a [`SocketAddr`].
    pub fn socket_addr(&self) -> Result<SocketAddr, SyncError> {
        let ip: IpAddr = self.lan_ip.parse().map_err(|err| {
            SyncError::Pairing(format!("invalid lan_ip '{}': {err}", self.lan_ip))
        })?;
        Ok(SocketAddr::new(ip, self.port))
    }
}

/// Local Ed25519 device identity and self-signed X.509 v3 certificate for mTLS.
#[derive(Debug)]
pub struct DeviceIdentity {
    pub device_id: String,
    pub device_name: String,
    pub cert_der: CertificateDer<'static>,
    pub key_der: PrivateKeyDer<'static>,
    pub fingerprint: String,
}

impl Clone for DeviceIdentity {
    fn clone(&self) -> Self {
        Self {
            device_id: self.device_id.clone(),
            device_name: self.device_name.clone(),
            cert_der: self.cert_der.clone(),
            key_der: self.key_der.clone_key(),
            fingerprint: self.fingerprint.clone(),
        }
    }
}

impl DeviceIdentity {
    /// Generates a fresh Ed25519 keypair and self-signed X.509 v3 certificate.
    pub fn generate(
        device_id: impl Into<String>,
        device_name: impl Into<String>,
    ) -> Result<Self, SyncError> {
        let device_id = device_id.into();
        let device_name = device_name.into();
        let rng = SystemRandom::new();

        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng)
            .map_err(|_| SyncError::Tls("failed to generate Ed25519 PKCS#8 keypair".to_string()))?;
        let key_pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref())
            .map_err(|_| SyncError::Tls("failed to parse generated Ed25519 keypair".to_string()))?;

        let mut serial_bytes = [0u8; 8];
        rng.fill(&mut serial_bytes)
            .map_err(|_| SyncError::Tls("failed to generate certificate serial".to_string()))?;
        serial_bytes[0] &= 0x7F; // Ensure positive ASN.1 INTEGER
        if serial_bytes == [0u8; 8] {
            serial_bytes[7] = 1;
        }

        let cert_bytes = build_ed25519_self_signed_x509(&device_id, &serial_bytes, &key_pair)?;
        let fingerprint = cert_fingerprint(&cert_bytes);

        Ok(Self {
            device_id,
            device_name,
            cert_der: CertificateDer::from(cert_bytes),
            key_der: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8.as_ref().to_vec())),
            fingerprint,
        })
    }
}

/// Thread-safe store of pinned peer certificates (`device_id -> cert_fingerprint`)
/// and active one-time pairing PINs.
#[derive(Debug, Default)]
pub struct TrustedPeers {
    fingerprints_by_device: RwLock<HashMap<String, String>>,
    allowed_fingerprints: RwLock<HashSet<String>>,
    active_pins: RwLock<HashSet<String>>,
}

impl TrustedPeers {
    /// Creates an empty trusted peer store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an active one-time PIN for TOFU pairing.
    pub fn add_one_time_pin(&self, pin: impl Into<String>) {
        if let Ok(mut pins) = self.active_pins.write() {
            pins.insert(pin.into());
        }
    }

    /// Consumes a one-time PIN if valid; returns `false` if absent.
    pub fn consume_one_time_pin(&self, pin: &str) -> bool {
        if let Ok(mut pins) = self.active_pins.write() {
            pins.remove(pin)
        } else {
            false
        }
    }

    /// Pins a peer's `device_id` and certificate SHA-256 fingerprint.
    pub fn pin_peer(&self, device_id: impl Into<String>, fingerprint: impl Into<String>) {
        let device_id = device_id.into();
        let fp = fingerprint.into();
        if let Ok(mut by_dev) = self.fingerprints_by_device.write() {
            by_dev.insert(device_id, fp.clone());
        }
        if let Ok(mut set) = self.allowed_fingerprints.write() {
            set.insert(fp);
        }
    }

    /// Checks whether a certificate fingerprint has already been pinned.
    pub fn is_fingerprint_pinned(&self, fingerprint: &str) -> bool {
        self.allowed_fingerprints
            .read()
            .map(|set| set.contains(fingerprint))
            .unwrap_or(false)
    }

    /// Checks whether a specific `device_id` is pinned with `fingerprint`.
    pub fn verify_device_pin(&self, device_id: &str, fingerprint: &str) -> bool {
        self.fingerprints_by_device
            .read()
            .map(|map| map.get(device_id).is_some_and(|fp| fp == fingerprint))
            .unwrap_or(false)
    }
}

/// Client-side TLS verifier that pins the server's certificate SHA-256 fingerprint
/// against the TOFU QR payload (or previously pinned fingerprint).
#[derive(Debug)]
pub struct PinnedServerCertVerifier {
    expected_fingerprint: String,
    algs: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl PinnedServerCertVerifier {
    /// Creates a server verifier expecting `expected_fingerprint` (`"sha256:<hex>"`).
    pub fn new(expected_fingerprint: impl Into<String>) -> Self {
        Self {
            expected_fingerprint: expected_fingerprint.into(),
            algs: default_provider().signature_verification_algorithms,
        }
    }
}

impl ServerCertVerifier for PinnedServerCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let actual = cert_fingerprint(end_entity.as_ref());
        if actual.eq_ignore_ascii_case(&self.expected_fingerprint) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(format!(
                "TOFU server certificate fingerprint mismatch: expected {}, got {actual}",
                self.expected_fingerprint
            )))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// Server-side mTLS client certificate verifier.
///
/// Accepts unpinned client certificates only when `allow_tofu_handshake` is true
/// (the control stream `Handshake` then validates the `one_time_pin` and pins the
/// client fingerprint); otherwise requires the client certificate fingerprint to be
/// present in `trusted_peers`.
#[derive(Debug)]
pub struct TofuClientCertVerifier {
    trusted_peers: Arc<TrustedPeers>,
    allow_tofu_handshake: bool,
    algs: rustls::crypto::WebPkiSupportedAlgorithms,
}

impl TofuClientCertVerifier {
    /// Creates a new mTLS client certificate verifier.
    pub fn new(trusted_peers: Arc<TrustedPeers>, allow_tofu_handshake: bool) -> Self {
        Self {
            trusted_peers,
            allow_tofu_handshake,
            algs: default_provider().signature_verification_algorithms,
        }
    }
}

impl ClientCertVerifier for TofuClientCertVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        let fp = cert_fingerprint(end_entity.as_ref());
        if self.trusted_peers.is_fingerprint_pinned(&fp) || self.allow_tofu_handshake {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::Error::General(format!(
                "client certificate {fp} is not pinned and TOFU pairing is disabled"
            )))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn offer_client_auth(&self) -> bool {
        true
    }
}

// --- Minimal RFC 5280 / RFC 8410 Ed25519 X.509 v3 DER builder ---

fn build_ed25519_self_signed_x509(
    device_id: &str,
    serial: &[u8],
    key_pair: &Ed25519KeyPair,
) -> Result<Vec<u8>, SyncError> {
    // OID 1.3.101.112 (id-Ed25519)
    let ed25519_alg = der_sequence(&der_oid(&[0x2B, 0x65, 0x70]));

    // Version v3 = 2 wrapped in [0] EXPLICIT
    let version = der_explicit(0, &der_integer(&[0x02]));
    let serial_der = der_integer(serial);

    // Subject/Issuer DN: CN=<device_id>
    let cn_attr =
        der_sequence(&[der_oid(&[0x55, 0x04, 0x03]), der_utf8_string(device_id)].concat());
    let name = der_sequence(&der_set(&cn_attr));

    // Validity: 2025-01-01 to 2049-12-31 (UTCTime)
    let validity = der_sequence(
        &[
            der_utc_time(b"250101000000Z"),
            der_utc_time(b"491231235959Z"),
        ]
        .concat(),
    );

    // SubjectPublicKeyInfo
    let spki = der_sequence(
        &[
            ed25519_alg.clone(),
            der_bit_string(key_pair.public_key().as_ref()),
        ]
        .concat(),
    );

    // Extensions: BasicConstraints, KeyUsage, ExtendedKeyUsage, SAN
    let basic_constraints = der_sequence(
        &[
            der_oid(&[0x55, 0x1D, 0x13]),
            der_bool_true(),
            der_octet_string(&der_sequence(&[])),
        ]
        .concat(),
    );
    let key_usage = der_sequence(
        &[
            der_oid(&[0x55, 0x1D, 0x0F]),
            der_bool_true(),
            der_octet_string(&[0x03, 0x02, 0x07, 0x80]), // digitalSignature
        ]
        .concat(),
    );
    let ext_key_usage = der_sequence(
        &[
            der_oid(&[0x55, 0x1D, 0x25]),
            der_octet_string(&der_sequence(
                &[
                    der_oid(&[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01]), // serverAuth
                    der_oid(&[0x2B, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x02]), // clientAuth
                ]
                .concat(),
            )),
        ]
        .concat(),
    );
    let san_dns = format!("{device_id}.rustylink.local");
    let san = der_sequence(
        &[
            der_oid(&[0x55, 0x1D, 0x11]),
            der_octet_string(&der_sequence(
                &[
                    der_tlv(0x82, b"localhost"),
                    der_tlv(0x82, san_dns.as_bytes()),
                    der_tlv(0x87, &[127, 0, 0, 1]),
                ]
                .concat(),
            )),
        ]
        .concat(),
    );
    let extensions = der_explicit(
        3,
        &der_sequence(&[basic_constraints, key_usage, ext_key_usage, san].concat()),
    );

    let tbs_cert = der_sequence(
        &[
            version,
            serial_der,
            ed25519_alg.clone(),
            name.clone(),
            validity,
            name,
            spki,
            extensions,
        ]
        .concat(),
    );

    let sig = key_pair.sign(&tbs_cert);
    Ok(der_sequence(
        &[tbs_cert, ed25519_alg, der_bit_string(sig.as_ref())].concat(),
    ))
}

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + content.len());
    out.push(tag);
    let len = content.len();
    if len < 128 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xFF) as u8);
    }
    out.extend_from_slice(content);
    out
}

fn der_sequence(content: &[u8]) -> Vec<u8> {
    der_tlv(0x30, content)
}

fn der_set(content: &[u8]) -> Vec<u8> {
    der_tlv(0x31, content)
}

fn der_integer(bytes: &[u8]) -> Vec<u8> {
    let trimmed = bytes
        .iter()
        .position(|&b| b != 0)
        .map_or(&bytes[bytes.len() - 1..], |i| &bytes[i..]);
    if trimmed[0] & 0x80 != 0 {
        let mut prefixed = Vec::with_capacity(trimmed.len() + 1);
        prefixed.push(0x00);
        prefixed.extend_from_slice(trimmed);
        der_tlv(0x02, &prefixed)
    } else {
        der_tlv(0x02, trimmed)
    }
}

fn der_oid(content: &[u8]) -> Vec<u8> {
    der_tlv(0x06, content)
}

fn der_utf8_string(s: &str) -> Vec<u8> {
    der_tlv(0x0C, s.as_bytes())
}

fn der_utc_time(s: &[u8]) -> Vec<u8> {
    der_tlv(0x17, s)
}

fn der_octet_string(content: &[u8]) -> Vec<u8> {
    der_tlv(0x04, content)
}

fn der_bit_string(content: &[u8]) -> Vec<u8> {
    let mut prefixed = Vec::with_capacity(content.len() + 1);
    prefixed.push(0x00);
    prefixed.extend_from_slice(content);
    der_tlv(0x03, &prefixed)
}

fn der_bool_true() -> Vec<u8> {
    vec![0x01, 0x01, 0xFF]
}

fn der_explicit(tag_num: u8, content: &[u8]) -> Vec<u8> {
    der_tlv(0xA0 | tag_num, content)
}

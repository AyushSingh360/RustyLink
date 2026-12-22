import type {
  ClipboardState,
  DeviceHudState,
  FileTransferItem,
  SyncNotification,
  TofuQrPayload,
} from "../types/sync";

export const FILE_CHUNK_BYTES = 64 * 1024; // 64 KB chunks (sync-core::transfer::FILE_CHUNK_SIZE)
export const CLIPBOARD_DEBOUNCE_SEC = 3; // 3s window (sync-core::clipboard::DEFAULT_CLIPBOARD_DEBOUNCE)

export const INITIAL_DEVICE_HUD: DeviceHudState = {
  connected: true,
  paused: false,
  deviceId: "9c4b1e72-7c0a-4a62-8d5c-f29d18e42a11",
  deviceName: "Pixel 9 Pro",
  batteryPercent: 84,
  isCharging: true,
  networkType: "Wi-Fi 6E · 5 GHz",
  mdnsService: "_rustylink._udp.local.",
  peerAddress: "192.168.1.88:44330",
  certFingerprint: "sha256:4a91e30b7c6d1f02a8d3c9f5e14209b6c71f8d3e4a92c107b6e3f810a24c9d7e",
  tofuVerified: true,
};

export const INITIAL_NOTIFICATIONS: SyncNotification[] = [
  {
    notification_id: "notif-101",
    app_package: "org.thoughtcrime.securesms",
    app_name: "Signal",
    title: "Maya Chen",
    body: "Did the QUIC loopback benchmark finish cleanly on Windows 11?",
    can_reply: true,
    timestampLabel: "Just now",
    monogram: "SG",
  },
  {
    notification_id: "notif-102",
    app_package: "com.Slack",
    app_name: "Slack",
    title: "#rustylink-core",
    body: "Build passed: sync-proto v1 envelope frozen for desktop & Android.",
    can_reply: true,
    timestampLabel: "4m ago",
    monogram: "SL",
  },
  {
    notification_id: "notif-103",
    app_package: "com.google.android.calendar",
    app_name: "Calendar",
    title: "Architecture Sync in 15 min",
    body: "Tier 1 MVP demo & latency review — Studio Room B",
    can_reply: false,
    timestampLabel: "11m ago",
    monogram: "CA",
  },
];

export const INITIAL_CLIPBOARD: ClipboardState = {
  source_device_id: "9c4b1e72-7c0a-4a62-8d5c-f29d18e42a11",
  sourceDeviceName: "Pixel 9 Pro",
  sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
  mime_type: "text/plain",
  text: "rustylink://pair?v=1&proto=quic&stream=0x01",
  updatedAtLabel: "12s ago",
  loopGuardActive: true,
  debounceSeconds: CLIPBOARD_DEBOUNCE_SEC,
  suppressedEchoCount: 2,
  lastEventNote: "Verified SHA-256 digest; local echo suppressed.",
};

export const INITIAL_TRANSFERS: FileTransferItem[] = [
  {
    transfer_id: "tx-8841",
    file_name: "Studio_Capture_042.dng",
    total_size: 256 * FILE_CHUNK_BYTES, // 16.0 MB (256 x 64 KB chunks)
    bytes_transferred: 164 * FILE_CHUNK_BYTES,
    chunk_size: FILE_CHUNK_BYTES,
    sha256: "7f83b1657ff1fc53b92dc18148a1d65dfc2d4b1fa3d677284addd200126d9069",
    status: "transferring",
    direction: "receive",
  },
  {
    transfer_id: "tx-8839",
    file_name: "quic-trace-bundle.zip",
    total_size: 96 * FILE_CHUNK_BYTES, // 6.0 MB (96 x 64 KB chunks)
    bytes_transferred: 48 * FILE_CHUNK_BYTES,
    chunk_size: FILE_CHUNK_BYTES,
    sha256: "2c26b46b68ffc68ff99b453c1d30413413422d706483bfa0f98a5e886266e7ae",
    status: "paused",
    direction: "send",
  },
  {
    transfer_id: "tx-8835",
    file_name: "PROTOCOL_NOTES.md",
    total_size: 4 * FILE_CHUNK_BYTES, // 256 KB (4 x 64 KB chunks)
    bytes_transferred: 4 * FILE_CHUNK_BYTES,
    chunk_size: FILE_CHUNK_BYTES,
    sha256: "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
    status: "completed",
    direction: "send",
  },
];

export const INITIAL_QR_PAYLOAD: TofuQrPayload = {
  v: 1,
  device_id: "550e8400-e29b-41d4-a716-446655440000",
  device_name: "Workstation-PC",
  lan_ip: "192.168.1.42",
  port: 44330,
  cert_fingerprint:
    "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
  one_time_pin: "849201",
};

export function generateOneTimePin(): string {
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    const buf = new Uint32Array(1);
    crypto.getRandomValues(buf);
    return String(buf[0] % 1_000_000).padStart(6, "0");
  }
  return "482915";
}

export async function computeSha256Hex(input: string): Promise<string> {
  const bytes = new TextEncoder().encode(input);
  if (typeof crypto !== "undefined" && crypto.subtle) {
    const digest = await crypto.subtle.digest("SHA-256", bytes);
    return Array.from(new Uint8Array(digest))
      .map((b) => b.toString(16).padStart(2, "0"))
      .join("");
  }
  // Fallback deterministic 64-hex preview when WebCrypto subtle is unavailable.
  let h1 = 0x811c9dc5;
  let h2 = 0x9e3779b9;
  for (let i = 0; i < bytes.length; i += 1) {
    h1 = Math.imul(h1 ^ bytes[i], 0x01000193) >>> 0;
    h2 = Math.imul(h2 ^ (bytes[i] + i), 0x85ebca6b) >>> 0;
  }
  return (
    h1.toString(16).padStart(8, "0") +
    h2.toString(16).padStart(8, "0")
  ).repeat(4);
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(kb >= 100 ? 0 : 1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function truncateDigest(digest: string, head = 12, tail = 6): string {
  if (digest.length <= head + tail + 3) return digest;
  return `${digest.slice(0, head)}...${digest.slice(-tail)}`;
}

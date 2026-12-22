export interface TofuQrPayload {
  v: 1;
  device_id: string;
  device_name: string;
  lan_ip: string;
  port: number;
  cert_fingerprint: string;
  one_time_pin: string;
}

export interface DeviceHudState {
  connected: boolean;
  deviceId: string;
  deviceName: string;
  batteryPercent: number;
  isCharging: boolean;
  networkType: string;
  mdnsService: string;
  peerAddress: string;
  certFingerprint: string;
  tofuVerified: boolean;
  rttMs: number;
}

export interface SyncNotification {
  notification_id: string;
  app_package: string;
  app_name: string;
  title: string;
  body: string;
  can_reply: boolean;
  timestampLabel: string;
  monogram: string;
  replySent?: string;
}

export interface ClipboardState {
  source_device_id: string;
  sourceDeviceName: string;
  sha256: string;
  mime_type: string;
  text: string;
  updatedAtLabel: string;
  loopGuardActive: boolean;
  debounceSeconds: number;
  suppressedEchoCount: number;
  lastEventNote: string;
}

export type TransferStatus = "transferring" | "paused" | "verifying" | "completed";

export interface FileTransferItem {
  transfer_id: string;
  file_name: string;
  total_size: number;
  bytes_transferred: number;
  chunk_size: number;
  sha256: string;
  status: TransferStatus;
  direction: "send" | "receive";
}

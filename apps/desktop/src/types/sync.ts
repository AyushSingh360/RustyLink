export interface TofuQrPayload {
  v: 1;
  device_id: string;
  device_name: string;
  lan_ip: string;
  port: number;
  cert_fingerprint: string;
  one_time_pin: string;
}

export interface PairingQrResponse {
  payload: TofuQrPayload;
  ttl_secs: number;
  expires_at_ms: number;
}

export interface PeerConnectionEvent {
  connected: boolean;
  peer_device_id: string;
  peer_device_name: string;
  peer_fingerprint: string;
}

export interface DaemonSnapshot {
  local_device_id: string;
  local_device_name: string;
  local_fingerprint: string;
  local_addr: string;
  mdns_service: string;
  paused: boolean;
  connected_peer: PeerConnectionEvent | null;
  debounce_seconds: number;
}

export interface DeviceHudState {
  connected: boolean;
  paused: boolean;
  deviceId: string;
  deviceName: string;
  batteryPercent: number;
  isCharging: boolean;
  networkType: string;
  mdnsService: string;
  peerAddress: string;
  certFingerprint: string;
  tofuVerified: boolean;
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

export type TransferStatus =
  | "transferring"
  | "paused"
  | "verifying"
  | "completed"
  | "failed"
  | "cancelled";

export interface FileTransferItem {
  transfer_id: string;
  file_name: string;
  total_size: number;
  bytes_transferred: number;
  chunk_size: number;
  sha256: string;
  status: TransferStatus;
  direction: "send" | "receive";
  saved_path?: string;
  error_message?: string;
}

export const MediaActionCode = {
  PLAY: 1,
  PAUSE: 2,
  TOGGLE: 3,
  NEXT: 4,
  PREVIOUS: 5,
  SEEK: 6,
  SET_APP_VOLUME: 7,
  AUTO_PAUSE_CALL: 8,
  AUTO_RESUME_CALL: 9,
} as const;

export interface AppVolumeItem {
  app_id: string;
  display_name: string;
  volume_0_to_100: number;
  muted: boolean;
}

export interface MediaStatePayload {
  source_app: string;
  title: string;
  artist: string;
  album: string;
  position_ms: number;
  duration_ms: number;
  is_playing: boolean;
  artwork_base64: string | null;
  app_volumes: AppVolumeItem[];
  paused_by_call: boolean;
}

export interface CustomQuickAction {
  action_id: string;
  label: string;
  program: string;
  args: string[];
  requires_confirm: boolean;
}

export interface QuickActionItemView {
  action_id: string;
  label: string;
  icon: string;
  requires_confirm: boolean;
}

export interface QuickActionsConfigSnapshot {
  actions_json_path: string;
  builtin_actions: QuickActionItemView[];
  custom_actions: CustomQuickAction[];
}

export interface QuickActionResultEvent {
  request_id: string;
  action_id: string;
  ok: boolean;
  message: string;
}

export const RemoteInputKindCode = {
  TOUCH_DOWN: 1,
  TOUCH_MOVE: 2,
  TOUCH_UP: 3,
  SCROLL: 4,
  KEY_BACK: 5,
  KEY_HOME: 6,
  KEY_RECENTS: 7,
  TEXT_COMMIT: 8,
} as const;

export interface RemoteInputPayload {
  kind: number;
  x: number;
  y: number;
  scroll_dy: number;
  pointer_id: number;
  text: string;
}

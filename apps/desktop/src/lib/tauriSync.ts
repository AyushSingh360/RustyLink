import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import type {
  CustomQuickAction,
  DaemonSnapshot,
  MediaStatePayload,
  PairingQrResponse,
  PeerConnectionEvent,
  QuickActionResultEvent,
  QuickActionsConfigSnapshot,
  RemoteInputPayload,
} from "../types/sync";

export const EVT_PEER_CONNECTION = "rustylink://peer-connection";
export const EVT_DEVICE_STATUS = "rustylink://device-status";
export const EVT_NOTIFICATION = "rustylink://notification";
export const EVT_CLIPBOARD = "rustylink://clipboard";
export const EVT_TRANSFER_PROGRESS = "rustylink://transfer-progress";
export const EVT_SYNC_PAUSED = "rustylink://sync-paused";
export const EVT_PAIRING_COMPLETED = "rustylink://pairing-completed";
export const EVT_PHONE_MEDIA_STATE = "rustylink://phone-media-state";
export const EVT_PC_MEDIA_STATE = "rustylink://pc-media-state";
export const EVT_QUICK_ACTION_RESULT = "rustylink://quick-action-result";

export interface DeviceStatusEventPayload {
  peer_device_id: string;
  battery_percent: number;
  is_charging: boolean;
  network_type: string;
}

export interface NotificationEventPayload {
  peer_device_id: string;
  notification_id: string;
  app_package: string;
  app_name: string;
  title: string;
  body: string;
  can_reply: boolean;
  timestamp_ms: number;
}

export interface ClipboardEventPayload {
  source_device_id: string;
  source_device_name: string;
  sha256: string;
  mime_type: string;
  text: string;
  direction: string;
  note: string;
}

export interface TransferProgressPayload {
  transfer_id: string;
  file_name: string;
  total_size: number;
  bytes_transferred: number;
  chunk_size: number;
  sha256: string;
  status: "transferring" | "paused" | "verifying" | "completed" | "failed" | "cancelled";
  direction: "send" | "receive";
  saved_path?: string | null;
  error_message?: string | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getDaemonSnapshot(): Promise<DaemonSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<DaemonSnapshot>("get_daemon_snapshot");
}

export async function openPairingWindow(ttlSecs = 120): Promise<PairingQrResponse | null> {
  if (!isTauriRuntime()) return null;
  return invoke<PairingQrResponse>("open_pairing_window", { ttlSecs });
}

export async function closePairingWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("close_pairing_window");
}

export async function sendNotificationReplyIpc(
  notificationId: string,
  replyText: string,
  peerId?: string
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("send_notification_reply", {
    peerId: peerId ?? null,
    notificationId,
    replyText,
  });
}

export async function sendClipboardTextIpc(text: string, peerId?: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("send_clipboard_text", {
    peerId: peerId ?? null,
    text,
  });
}

export async function sendFileIpc(filePath: string, peerId?: string): Promise<string> {
  if (!isTauriRuntime()) {
    throw new Error("Tauri runtime unavailable");
  }
  return invoke<string>("send_file", {
    peerId: peerId ?? null,
    filePath,
  });
}

export async function cancelFileTransferIpc(transferId: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("cancel_file_transfer", { transferId });
}

export async function setSyncPausedIpc(paused: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return paused;
  return invoke<boolean>("set_sync_paused", { paused });
}

export async function disconnectPeerIpc(peerId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("disconnect_peer", { peerId: peerId ?? null });
}

export async function sendPhoneMediaControlIpc(params: {
  action: number;
  peerId?: string;
  seekMs?: number;
  appId?: string;
  volume0To100?: number;
  muted?: boolean;
}): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("send_phone_media_control", {
    peerId: params.peerId ?? null,
    action: params.action,
    seekMs: params.seekMs ?? null,
    appId: params.appId ?? null,
    volume0To100: params.volume0To100 ?? null,
    muted: params.muted ?? null,
  });
}

export async function controlPcMediaIpc(params: {
  action: number;
  seekMs?: number;
  appId?: string;
  volume0To100?: number;
  muted?: boolean;
}): Promise<MediaStatePayload | null> {
  if (!isTauriRuntime()) return null;
  return invoke<MediaStatePayload>("control_pc_media", {
    action: params.action,
    seekMs: params.seekMs ?? null,
    appId: params.appId ?? null,
    volume0To100: params.volume0To100 ?? null,
    muted: params.muted ?? null,
  });
}

export async function getPcMediaStateIpc(): Promise<MediaStatePayload | null> {
  if (!isTauriRuntime()) return null;
  return invoke<MediaStatePayload>("get_pc_media_state");
}

export async function getQuickActionsIpc(): Promise<QuickActionsConfigSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<QuickActionsConfigSnapshot>("get_quick_actions");
}

export async function saveCustomActionsIpc(
  actions: CustomQuickAction[]
): Promise<QuickActionsConfigSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return invoke<QuickActionsConfigSnapshot>("save_custom_actions", { actions });
}

export async function runQuickActionLocalIpc(
  actionId: string,
  intValue?: number
): Promise<QuickActionResultEvent | null> {
  if (!isTauriRuntime()) return null;
  return invoke<QuickActionResultEvent>("run_quick_action_local", {
    actionId,
    intValue: intValue ?? null,
  });
}

export async function startMirrorStreamIpc(
  onFrame: (packet: Uint8Array) => void,
  opts?: {
    peerId?: string;
    maxWidth?: number;
    targetFps?: number;
    bitrateBps?: number;
    includeAudio?: boolean;
  }
): Promise<void> {
  if (!isTauriRuntime()) return;
  const channel = new Channel<number[] | Uint8Array | ArrayBuffer>();
  channel.onmessage = (raw) => {
    const bytes =
      raw instanceof Uint8Array
        ? raw
        : raw instanceof ArrayBuffer
          ? new Uint8Array(raw)
          : new Uint8Array(raw);
    onFrame(bytes);
  };
  await invoke("start_mirror_stream", {
    peerId: opts?.peerId ?? null,
    onFrame: channel,
    maxWidth: opts?.maxWidth ?? null,
    targetFps: opts?.targetFps ?? null,
    bitrateBps: opts?.bitrateBps ?? null,
    includeAudio: opts?.includeAudio ?? true,
  });
}

export function parseAudioPacketHeader(packet: Uint8Array): {
  codec: number;
  channels: number;
  sampleRate: number;
  ptsUs: number;
  payloadLen: number;
  payload: Uint8Array;
} | null {
  const HEADER_BYTES = 18;
  if (packet.byteLength <= HEADER_BYTES) return null;
  const view = new DataView(packet.buffer, packet.byteOffset, HEADER_BYTES);
  const codec = view.getUint8(0);
  const channels = view.getUint8(1);
  const sampleRate = view.getUint32(2, false);
  const ptsUs = Number(view.getBigUint64(6, false));
  const payloadLen = view.getUint32(14, false);
  if (payloadLen === 0 || HEADER_BYTES + payloadLen > packet.byteLength) return null;
  return {
    codec,
    channels,
    sampleRate,
    ptsUs,
    payloadLen,
    payload: packet.subarray(HEADER_BYTES, HEADER_BYTES + payloadLen),
  };
}

export async function startMirrorAudioIpc(
  onPacket: (packet: Uint8Array) => void
): Promise<void> {
  if (!isTauriRuntime()) return;
  const channel = new Channel<ArrayBuffer | Uint8Array | number[]>();
  channel.onmessage = (raw) => {
    const bytes =
      raw instanceof Uint8Array
        ? raw
        : raw instanceof ArrayBuffer
          ? new Uint8Array(raw)
          : new Uint8Array(raw);
    onPacket(bytes);
  };
  await invoke("start_mirror_audio", { onAudio: channel });
}

export async function stopMirrorAudioIpc(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("stop_mirror_audio");
}

export async function stopMirrorStreamIpc(peerId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("stop_mirror_stream", { peerId: peerId ?? null });
}

export async function sendFindMyPhoneIpc(
  action: "START_RING" | "STOP_RING",
  peerId?: string
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("send_find_my_phone", {
    peerId: peerId ?? null,
    action,
  });
}

export async function sendOpenUrlIpc(url: string, peerId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("send_open_url", { peerId: peerId ?? null, url });
}

export async function requestMirrorKeyframeIpc(peerId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("request_mirror_keyframe", { peerId: peerId ?? null });
}

export async function sendRemoteInputIpc(
  input: RemoteInputPayload,
  peerId?: string
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("send_remote_input", {
    peerId: peerId ?? null,
    input,
  });
}

export async function pickFilesNative(): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  const selected = await openFileDialog({ multiple: true, directory: false });
  if (!selected) return [];
  return Array.isArray(selected) ? selected : [selected];
}

export async function triggerDesktopToast(title: string, body: string): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    let granted = await isPermissionGranted();
    if (!granted) {
      const perm = await requestPermission();
      granted = perm === "granted";
    }
    if (granted) {
      sendNotification({ title, body });
    }
  } catch (err) {
    console.warn("Unable to show desktop notification:", err);
  }
}

export async function subscribeToSyncEvents(handlers: {
  onPeerConnection: (evt: PeerConnectionEvent) => void;
  onDeviceStatus: (evt: DeviceStatusEventPayload) => void;
  onNotification: (evt: NotificationEventPayload) => void;
  onClipboard: (evt: ClipboardEventPayload) => void;
  onTransferProgress: (evt: TransferProgressPayload) => void;
  onSyncPaused: (paused: boolean) => void;
  onPairingCompleted: (evt: PeerConnectionEvent) => void;
  onPhoneMediaState?: (evt: MediaStatePayload) => void;
  onPcMediaState?: (evt: MediaStatePayload) => void;
  onQuickActionResult?: (evt: QuickActionResultEvent) => void;
}): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  const unlisteners = await Promise.all([
    listen<PeerConnectionEvent>(EVT_PEER_CONNECTION, (e) => handlers.onPeerConnection(e.payload)),
    listen<DeviceStatusEventPayload>(EVT_DEVICE_STATUS, (e) => handlers.onDeviceStatus(e.payload)),
    listen<NotificationEventPayload>(EVT_NOTIFICATION, (e) => handlers.onNotification(e.payload)),
    listen<ClipboardEventPayload>(EVT_CLIPBOARD, (e) => handlers.onClipboard(e.payload)),
    listen<TransferProgressPayload>(EVT_TRANSFER_PROGRESS, (e) =>
      handlers.onTransferProgress(e.payload)
    ),
    listen<boolean>(EVT_SYNC_PAUSED, (e) => handlers.onSyncPaused(e.payload)),
    listen<PeerConnectionEvent>(EVT_PAIRING_COMPLETED, (e) =>
      handlers.onPairingCompleted(e.payload)
    ),
    listen<MediaStatePayload>(EVT_PHONE_MEDIA_STATE, (e) =>
      handlers.onPhoneMediaState?.(e.payload)
    ),
    listen<MediaStatePayload>(EVT_PC_MEDIA_STATE, (e) => handlers.onPcMediaState?.(e.payload)),
    listen<QuickActionResultEvent>(EVT_QUICK_ACTION_RESULT, (e) =>
      handlers.onQuickActionResult?.(e.payload)
    ),
  ]);
  return () => {
    for (const unlisten of unlisteners) {
      unlisten();
    }
  };
}

export async function subscribeToNativeFileDrop(
  onHoverChange: (hovering: boolean) => void,
  onPathsDropped: (paths: string[]) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "enter" || event.payload.type === "over") {
      onHoverChange(true);
    } else if (event.payload.type === "drop") {
      onHoverChange(false);
      if (event.payload.paths.length > 0) {
        onPathsDropped(event.payload.paths);
      }
    } else {
      onHoverChange(false);
    }
  });
}

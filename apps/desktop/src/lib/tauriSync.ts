import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import type { DaemonSnapshot, PairingQrResponse, PeerConnectionEvent } from "../types/sync";

export const EVT_PEER_CONNECTION = "rustylink://peer-connection";
export const EVT_DEVICE_STATUS = "rustylink://device-status";
export const EVT_NOTIFICATION = "rustylink://notification";
export const EVT_CLIPBOARD = "rustylink://clipboard";
export const EVT_TRANSFER_PROGRESS = "rustylink://transfer-progress";
export const EVT_SYNC_PAUSED = "rustylink://sync-paused";
export const EVT_PAIRING_COMPLETED = "rustylink://pairing-completed";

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

import { useCallback, useEffect, useState } from "react";
import { ClipboardPanel } from "./components/ClipboardPanel";
import { DeviceHud } from "./components/DeviceHud";
import { FileDropZone } from "./components/FileDropZone";
import { MediaCard } from "./components/MediaCard";
import { MirrorModal } from "./components/MirrorModal";
import { NotificationsPanel } from "./components/NotificationsPanel";
import { QrPairingModal } from "./components/QrPairingModal";
import { QuickActionsPanel } from "./components/QuickActionsPanel";
import { Titlebar } from "./components/Titlebar";
import {
  cancelFileTransferIpc,
  closePairingWindow,
  controlPcMediaIpc,
  disconnectPeerIpc,
  getDaemonSnapshot,
  getPcMediaStateIpc,
  getQuickActionsIpc,
  openPairingWindow,
  pickFilesNative,
  runQuickActionLocalIpc,
  saveCustomActionsIpc,
  sendClipboardTextIpc,
  sendFileIpc,
  sendNotificationReplyIpc,
  sendPhoneMediaControlIpc,
  setSyncPausedIpc,
  subscribeToNativeFileDrop,
  subscribeToSyncEvents,
  triggerDesktopToast,
} from "./lib/tauriSync";
import {
  closeAppWindow,
  minimizeAppWindow,
  queryIsMaximized,
  subscribeToWindowResized,
  toggleMaximizeAppWindow,
} from "./lib/tauriWindow";
import type {
  ClipboardState,
  CustomQuickAction,
  DeviceHudState,
  FileTransferItem,
  MediaStatePayload,
  PairingQrResponse,
  QuickActionResultEvent,
  QuickActionsConfigSnapshot,
  SyncNotification,
} from "./types/sync";

const REDUCED_TRANSPARENCY_KEY = "rustylink:reduced-transparency";

function monogramFor(appName: string): string {
  const letters = appName
    .trim()
    .split(/\s+/)
    .map((w) => w[0]?.toUpperCase() ?? "")
    .join("");
  return (letters || "RL").slice(0, 2);
}

export function App() {
  const [reducedTransparency, setReducedTransparency] = useState<boolean>(() => {
    try {
      return localStorage.getItem(REDUCED_TRANSPARENCY_KEY) === "true";
    } catch {
      return false;
    }
  });
  const [isMaximized, setIsMaximized] = useState(false);
  const [isDraggingFiles, setIsDraggingFiles] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const [qrModalOpen, setQrModalOpen] = useState(false);
  const [mirrorModalOpen, setMirrorModalOpen] = useState(false);
  const [qrLoading, setQrLoading] = useState(false);
  const [qrError, setQrError] = useState<string | null>(null);
  const [qrResponse, setQrResponse] = useState<PairingQrResponse | null>(null);

  const [device, setDevice] = useState<DeviceHudState>({
    connected: false,
    paused: false,
    deviceId: "",
    deviceName: "No Phone Paired",
    batteryPercent: 0,
    isCharging: false,
    networkType: "LAN",
    mdnsService: "_rustylink._udp.local.",
    peerAddress: "0.0.0.0:44330",
    certFingerprint: "sha256:pending",
    tofuVerified: false,
  });

  const [notifications, setNotifications] = useState<SyncNotification[]>([]);
  const [clipboard, setClipboard] = useState<ClipboardState>({
    source_device_id: "",
    sourceDeviceName: "Local PC",
    sha256: "",
    mime_type: "text/plain",
    text: "",
    updatedAtLabel: "Idle",
    loopGuardActive: true,
    debounceSeconds: 3,
    suppressedEchoCount: 0,
    lastEventNote: "arboard watcher active",
  });
  const [transfers, setTransfers] = useState<FileTransferItem[]>([]);
  const [phoneMedia, setPhoneMedia] = useState<MediaStatePayload | null>(null);
  const [pcMedia, setPcMedia] = useState<MediaStatePayload | null>(null);
  const [quickActionsConfig, setQuickActionsConfig] =
    useState<QuickActionsConfigSnapshot | null>(null);
  const [lastQuickActionResult, setLastQuickActionResult] =
    useState<QuickActionResultEvent | null>(null);

  useEffect(() => {
    const root = document.documentElement;
    root.dataset.reducedTransparency = reducedTransparency ? "true" : "false";
    root.classList.toggle("reduced-transparency", reducedTransparency);
    try {
      localStorage.setItem(
        REDUCED_TRANSPARENCY_KEY,
        reducedTransparency ? "true" : "false"
      );
    } catch {
      // Ignore storage errors
    }
  }, [reducedTransparency]);

  const refreshSnapshot = useCallback(async () => {
    try {
      const snap = await getDaemonSnapshot();
      if (!snap) return;
      setDevice((prev) => ({
        ...prev,
        paused: snap.paused,
        mdnsService: snap.mdns_service,
        peerAddress: snap.local_addr,
        certFingerprint: snap.connected_peer
          ? snap.connected_peer.peer_fingerprint
          : snap.local_fingerprint,
        connected: Boolean(snap.connected_peer?.connected),
        deviceId: snap.connected_peer?.peer_device_id ?? "",
        deviceName: snap.connected_peer?.peer_device_name ?? "No Phone Paired",
        tofuVerified: Boolean(snap.connected_peer?.connected),
      }));
      setClipboard((prev) => ({
        ...prev,
        debounceSeconds: snap.debounce_seconds,
      }));
    } catch (err) {
      setErrorBanner(String(err));
    }
  }, []);

  useEffect(() => {
    if (!errorBanner) return;
    const timer = window.setTimeout(() => setErrorBanner(null), 8000);
    return () => window.clearTimeout(timer);
  }, [errorBanner]);

  useEffect(() => {
    let unlistenResize: (() => void) | undefined;
    void queryIsMaximized().then(setIsMaximized);
    void subscribeToWindowResized(setIsMaximized).then((unlisten) => {
      unlistenResize = unlisten;
    });
    void refreshSnapshot();
    void getPcMediaStateIpc().then((m) => {
      if (m) setPcMedia(m);
    });
    void getQuickActionsIpc().then((cfg) => {
      if (cfg) setQuickActionsConfig(cfg);
    });
    return () => {
      unlistenResize?.();
    };
  }, [refreshSnapshot]);

  const handleQueueFiles = useCallback(
    async (paths: string[]) => {
      setErrorBanner(null);
      for (const path of paths) {
        try {
          await sendFileIpc(path, device.deviceId || undefined);
        } catch (err) {
          setErrorBanner(String(err));
        }
      }
    },
    [device.deviceId]
  );

  useEffect(() => {
    let cleanupEvents: (() => void) | undefined;
    let cleanupDrop: (() => void) | undefined;

    void subscribeToSyncEvents({
      onPeerConnection: (evt) => {
        setDevice((prev) => ({
          ...prev,
          connected: evt.connected,
          deviceId: evt.connected ? evt.peer_device_id : "",
          deviceName: evt.connected ? evt.peer_device_name : "No Phone Paired",
          certFingerprint: evt.connected ? evt.peer_fingerprint : prev.certFingerprint,
          tofuVerified: evt.connected,
        }));
        if (evt.connected) {
          setQrModalOpen(false);
          setQrResponse(null);
          void refreshSnapshot();
        }
      },
      onDeviceStatus: (evt) => {
        setDevice((prev) => ({
          ...prev,
          batteryPercent: evt.battery_percent,
          isCharging: evt.is_charging,
          networkType: evt.network_type || prev.networkType,
        }));
      },
      onNotification: (evt) => {
        const item: SyncNotification = {
          notification_id: evt.notification_id,
          app_package: evt.app_package,
          app_name: evt.app_name || evt.app_package,
          title: evt.title,
          body: evt.body,
          can_reply: evt.can_reply,
          timestampLabel: "Just now",
          monogram: monogramFor(evt.app_name || evt.app_package),
        };
        setNotifications((prev) => [item, ...prev]);
        void triggerDesktopToast(`${item.app_name}: ${item.title}`, item.body);
      },
      onClipboard: (evt) => {
        setClipboard((prev) => ({
          ...prev,
          source_device_id: evt.source_device_id,
          sourceDeviceName: evt.source_device_name,
          sha256: evt.sha256,
          mime_type: evt.mime_type,
          text: evt.text,
          updatedAtLabel: "Just now",
          lastEventNote: evt.note,
        }));
      },
      onTransferProgress: (evt) => {
        setTransfers((prev) => {
          const idx = prev.findIndex((t) => t.transfer_id === evt.transfer_id);
          const nextItem: FileTransferItem = {
            transfer_id: evt.transfer_id,
            file_name: evt.file_name || (idx >= 0 ? prev[idx].file_name : evt.transfer_id),
            total_size: evt.total_size || (idx >= 0 ? prev[idx].total_size : 0),
            bytes_transferred: evt.bytes_transferred,
            chunk_size: evt.chunk_size,
            sha256: evt.sha256 || (idx >= 0 ? prev[idx].sha256 : ""),
            status: evt.status,
            direction: evt.direction,
            saved_path: evt.saved_path ?? undefined,
            error_message: evt.error_message ?? undefined,
          };
          if (idx >= 0) {
            const copy = [...prev];
            copy[idx] = nextItem;
            return copy;
          }
          return [nextItem, ...prev];
        });
      },
      onSyncPaused: (paused) => {
        setDevice((prev) => ({ ...prev, paused }));
      },
      onPairingCompleted: () => {
        // Pairing window already auto-closed in sync-core; close QR modal and refresh snapshot.
        setQrModalOpen(false);
        setQrResponse(null);
        void refreshSnapshot();
      },
      onPhoneMediaState: (media) => {
        setPhoneMedia(media);
      },
      onPcMediaState: (media) => {
        setPcMedia(media);
      },
      onQuickActionResult: (res) => {
        setLastQuickActionResult(res);
      },
    })
      .then((unlisten) => {
        cleanupEvents = unlisten;
      })
      .catch((err) => {
        console.warn("Unable to subscribe to sync events:", err);
      });

    void subscribeToNativeFileDrop(
      (hovering) => setIsDraggingFiles(hovering),
      (paths) => void handleQueueFiles(paths)
    )
      .then((unlisten) => {
        cleanupDrop = unlisten;
      })
      .catch((err) => {
        console.warn("Unable to subscribe to file drop events:", err);
      });

    return () => {
      cleanupEvents?.();
      cleanupDrop?.();
    };
  }, [handleQueueFiles, refreshSnapshot]);

  const handleOpenQrModal = async () => {
    setQrModalOpen(true);
    setQrLoading(true);
    setQrError(null);
    try {
      const res = await openPairingWindow(120);
      setQrResponse(res);
    } catch (err) {
      setQrError(String(err));
    } finally {
      setQrLoading(false);
    }
  };

  const handleCloseQrModal = () => {
    setQrModalOpen(false);
    setQrResponse(null);
    void closePairingWindow();
  };

  const handleToggleMaximize = async () => {
    const next = await toggleMaximizeAppWindow();
    setIsMaximized(next);
  };

  const handleSendReply = async (notificationId: string, replyText: string) => {
    setErrorBanner(null);
    try {
      await sendNotificationReplyIpc(
        notificationId,
        replyText,
        device.deviceId || undefined
      );
      setNotifications((prev) =>
        prev.map((item) =>
          item.notification_id === notificationId
            ? { ...item, replySent: replyText }
            : item
        )
      );
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleDismissNotification = (notificationId: string) => {
    setNotifications((prev) =>
      prev.filter((item) => item.notification_id !== notificationId)
    );
  };

  const handleSendClipboardText = async (text: string) => {
    setErrorBanner(null);
    try {
      await sendClipboardTextIpc(text, device.deviceId || undefined);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleBrowseFiles = async () => {
    const paths = await pickFilesNative();
    if (paths.length > 0) {
      await handleQueueFiles(paths);
    }
  };

  const handleCancelTransfer = async (transferId: string) => {
    try {
      await cancelFileTransferIpc(transferId);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleClearCompletedTransfers = () => {
    setTransfers((prev) =>
      prev.filter(
        (tx) =>
          tx.status !== "completed" &&
          tx.status !== "failed" &&
          tx.status !== "cancelled"
      )
    );
  };

  const handleTogglePauseSync = async () => {
    try {
      const next = await setSyncPausedIpc(!device.paused);
      setDevice((prev) => ({ ...prev, paused: next }));
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleDisconnect = async () => {
    try {
      await disconnectPeerIpc(device.deviceId || undefined);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleControlPhoneMedia = async (action: number, opts?: { seekMs?: number }) => {
    try {
      await sendPhoneMediaControlIpc({
        action,
        peerId: device.deviceId || undefined,
        seekMs: opts?.seekMs,
      });
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleControlPcMedia = async (
    action: number,
    opts?: { seekMs?: number; appId?: string; volume0To100?: number; muted?: boolean }
  ) => {
    try {
      const updated = await controlPcMediaIpc({
        action,
        seekMs: opts?.seekMs,
        appId: opts?.appId,
        volume0To100: opts?.volume0To100,
        muted: opts?.muted,
      });
      if (updated) setPcMedia(updated);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleRunQuickAction = async (actionId: string, intValue?: number) => {
    try {
      const res = await runQuickActionLocalIpc(actionId, intValue);
      if (res) setLastQuickActionResult(res);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleSaveCustomActions = async (actions: CustomQuickAction[]) => {
    try {
      const updated = await saveCustomActionsIpc(actions);
      if (updated) setQuickActionsConfig(updated);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  return (
    <div
      className={`glass-shell flex h-screen w-full flex-col overflow-hidden ${
        isMaximized ? "rounded-none border-0" : ""
      }`}
    >
      {/* Subtle SVG fractal noise overlay preventing gradient banding */}
      <div className="glass-noise-overlay" aria-hidden="true" />

      <Titlebar
        peerName={device.deviceName}
        connected={device.connected}
        isMaximized={isMaximized}
        reducedTransparency={reducedTransparency}
        onToggleReducedTransparency={() => setReducedTransparency((v) => !v)}
        onOpenQrModal={() => void handleOpenQrModal()}
        onMinimize={() => void minimizeAppWindow()}
        onToggleMaximize={() => void handleToggleMaximize()}
        onClose={() => void closeAppWindow()}
      />

      <main className="glass-scroll relative z-10 min-h-0 w-full flex-1 overflow-y-auto overflow-x-hidden">
        <div className="mx-auto w-full max-w-[1360px] space-y-4 px-5 py-4">
          {errorBanner && (
            <div className="flex w-full min-w-0 items-start justify-between gap-3 rounded-xl border border-accent-rose/40 bg-accent-rose/15 px-3 py-2 text-xs text-accent-rose">
              <span className="max-h-20 min-w-0 flex-1 overflow-y-auto whitespace-normal break-words">
                {errorBanner}
              </span>
              <button
                type="button"
                onClick={() => setErrorBanner(null)}
                className="shrink-0 underline"
              >
                Dismiss
              </button>
            </div>
          )}

          <div className="grid grid-cols-1 items-stretch gap-4 lg:grid-cols-12">
            <div className="flex min-w-0 w-full flex-col overflow-hidden lg:col-span-12">
              <DeviceHud
                device={device}
                onTogglePauseSync={() => void handleTogglePauseSync()}
                onDisconnect={() => void handleDisconnect()}
                onOpenQrModal={() => void handleOpenQrModal()}
                onOpenMirrorModal={() => setMirrorModalOpen(true)}
                onError={(message) => setErrorBanner(message)}
              />
            </div>

            <div className="flex min-w-0 w-full flex-col overflow-hidden lg:col-span-7">
              <NotificationsPanel
                notifications={notifications}
                onSendReply={(id, text) => void handleSendReply(id, text)}
                onDismiss={handleDismissNotification}
              />
            </div>

            <div className="flex min-w-0 w-full flex-col overflow-hidden lg:col-span-5">
              <ClipboardPanel
                clipboard={clipboard}
                connected={device.connected}
                paused={device.paused}
                onSendText={(text) => void handleSendClipboardText(text)}
              />
            </div>

            <div className="flex min-w-0 w-full flex-col overflow-hidden lg:col-span-6">
              <MediaCard
                connected={device.connected}
                phoneMedia={phoneMedia}
                pcMedia={pcMedia}
                onControlPhone={(action, opts) => void handleControlPhoneMedia(action, opts)}
                onControlPc={(action, opts) => void handleControlPcMedia(action, opts)}
              />
            </div>

            <div className="flex min-w-0 w-full flex-col overflow-hidden lg:col-span-6">
              <QuickActionsPanel
                config={quickActionsConfig}
                lastResult={lastQuickActionResult}
                onRunAction={(id, val) => void handleRunQuickAction(id, val)}
                onSaveCustomActions={handleSaveCustomActions}
              />
            </div>

            <div className="flex min-w-0 w-full flex-col overflow-hidden lg:col-span-12">
              <FileDropZone
                transfers={transfers}
                peerName={device.deviceName}
                connected={device.connected}
                isDragging={isDraggingFiles}
                onBrowseFiles={() => void handleBrowseFiles()}
                onCancelTransfer={(id) => void handleCancelTransfer(id)}
                onClearCompleted={handleClearCompletedTransfers}
              />
            </div>
          </div>
        </div>
      </main>

      <QrPairingModal
        open={qrModalOpen}
        payload={qrResponse?.payload ?? null}
        expiresAtMs={qrResponse?.expires_at_ms ?? null}
        loading={qrLoading}
        error={qrError}
        onClose={handleCloseQrModal}
        onRegeneratePin={() => void handleOpenQrModal()}
      />

      <MirrorModal
        open={mirrorModalOpen}
        peerId={device.deviceId}
        peerName={device.deviceName}
        connected={device.connected}
        onClose={() => setMirrorModalOpen(false)}
      />
    </div>
  );
}

export default App;

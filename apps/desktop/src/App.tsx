import { useEffect, useState } from "react";
import { ClipboardPanel } from "./components/ClipboardPanel";
import { DeviceHud } from "./components/DeviceHud";
import { FileDropZone } from "./components/FileDropZone";
import { NotificationsPanel } from "./components/NotificationsPanel";
import { QrPairingModal } from "./components/QrPairingModal";
import { Titlebar } from "./components/Titlebar";
import {
  computeSha256Hex,
  FILE_CHUNK_BYTES,
  generateOneTimePin,
  INITIAL_CLIPBOARD,
  INITIAL_DEVICE_HUD,
  INITIAL_NOTIFICATIONS,
  INITIAL_QR_PAYLOAD,
  INITIAL_TRANSFERS,
} from "./data/mockState";
import {
  closeAppWindow,
  minimizeAppWindow,
  queryIsMaximized,
  toggleMaximizeAppWindow,
} from "./lib/tauriWindow";
import type {
  ClipboardState,
  DeviceHudState,
  FileTransferItem,
  SyncNotification,
  TofuQrPayload,
} from "./types/sync";

const REDUCED_TRANSPARENCY_KEY = "rustylink:reduced-transparency";

export function App() {
  const [reducedTransparency, setReducedTransparency] = useState<boolean>(() => {
    try {
      return localStorage.getItem(REDUCED_TRANSPARENCY_KEY) === "true";
    } catch {
      return false;
    }
  });
  const [isMaximized, setIsMaximized] = useState(false);
  const [qrModalOpen, setQrModalOpen] = useState(false);

  const [device, setDevice] = useState<DeviceHudState>(INITIAL_DEVICE_HUD);
  const [notifications, setNotifications] =
    useState<SyncNotification[]>(INITIAL_NOTIFICATIONS);
  const [clipboard, setClipboard] = useState<ClipboardState>(INITIAL_CLIPBOARD);
  const [transfers, setTransfers] = useState<FileTransferItem[]>(INITIAL_TRANSFERS);
  const [qrPayload, setQrPayload] = useState<TofuQrPayload>(INITIAL_QR_PAYLOAD);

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
      // Ignore storage errors in restricted contexts
    }
  }, [reducedTransparency]);

  useEffect(() => {
    void queryIsMaximized().then(setIsMaximized);
  }, []);

  // Mock 64 KB chunk progression for active transfers
  useEffect(() => {
    const timer = window.setInterval(() => {
      setTransfers((prev) =>
        prev.map((tx) => {
          if (tx.status !== "transferring") return tx;
          const nextBytes = Math.min(tx.total_size, tx.bytes_transferred + tx.chunk_size * 4);
          return {
            ...tx,
            bytes_transferred: nextBytes,
            status: nextBytes >= tx.total_size ? "completed" : "transferring",
          };
        })
      );
    }, 650);
    return () => window.clearInterval(timer);
  }, []);

  const handleToggleMaximize = async () => {
    const next = await toggleMaximizeAppWindow();
    setIsMaximized(next);
  };

  const handleSendReply = (notificationId: string, replyText: string) => {
    setNotifications((prev) =>
      prev.map((item) =>
        item.notification_id === notificationId
          ? { ...item, replySent: replyText }
          : item
      )
    );
  };

  const handleDismissNotification = (notificationId: string) => {
    setNotifications((prev) =>
      prev.filter((item) => item.notification_id !== notificationId)
    );
  };

  const handleSimulateIncomingNotification = () => {
    const id = `notif-${Date.now()}`;
    const incoming: SyncNotification = {
      notification_id: id,
      app_package: "com.whatsapp",
      app_name: "WhatsApp",
      title: "Alex Rivera",
      body: "Can you drop the desktop build onto the shared folder?",
      can_reply: true,
      timestampLabel: "Just now",
      monogram: "WA",
    };
    setNotifications((prev) => [incoming, ...prev]);
  };

  const handleSyncNewClipboardText = async (
    text: string,
    source: "local" | "remote"
  ) => {
    const sha256 = await computeSha256Hex(text);
    setClipboard((prev) => {
      if (sha256 === prev.sha256) {
        return {
          ...prev,
          suppressedEchoCount: prev.suppressedEchoCount + 1,
          lastEventNote: "Duplicate SHA-256 hash blocked within 3s debounce window.",
        };
      }
      return {
        ...prev,
        source_device_id:
          source === "local" ? qrPayload.device_id : device.deviceId,
        sourceDeviceName:
          source === "local" ? qrPayload.device_name : device.deviceName,
        sha256,
        text,
        updatedAtLabel: "Just now",
        lastEventNote:
          source === "local"
            ? "Broadcasted to peer with SHA-256 loop tag."
            : "Applied remote clipboard & armed 3s echo suppression.",
      };
    });
  };

  const handleTestEchoLoop = () => {
    setClipboard((prev) => ({
      ...prev,
      suppressedEchoCount: prev.suppressedEchoCount + 1,
      lastEventNote: `Echo suppressed for sha256:${prev.sha256.slice(0, 12)}...`,
    }));
  };

  const handleFilesDropped = async (files: File[]) => {
    const newItems: FileTransferItem[] = await Promise.all(
      files.map(async (file, index) => {
        const digest = await computeSha256Hex(`${file.name}:${file.size}:${Date.now()}`);
        const totalSize = Math.max(FILE_CHUNK_BYTES, file.size);
        return {
          transfer_id: `tx-${Date.now()}-${index}`,
          file_name: file.name,
          total_size: totalSize,
          bytes_transferred: 0,
          chunk_size: FILE_CHUNK_BYTES,
          sha256: digest,
          status: "transferring",
          direction: "send",
        };
      })
    );
    setTransfers((prev) => [...newItems, ...prev]);
  };

  const handleTogglePauseTransfer = (transferId: string) => {
    setTransfers((prev) =>
      prev.map((tx) => {
        if (tx.transfer_id !== transferId || tx.status === "completed") return tx;
        return {
          ...tx,
          status: tx.status === "paused" ? "transferring" : "paused",
        };
      })
    );
  };

  const handleClearCompletedTransfers = () => {
    setTransfers((prev) => prev.filter((tx) => tx.status !== "completed"));
  };

  const handleRegeneratePin = () => {
    setQrPayload((prev) => ({
      ...prev,
      one_time_pin: generateOneTimePin(),
    }));
  };

  return (
    <div className="glass-shell flex h-full w-full flex-col">
      {/* Subtle SVG fractal noise overlay preventing gradient banding */}
      <div className="glass-noise-overlay" aria-hidden="true" />

      <Titlebar
        peerName={device.deviceName}
        connected={device.connected}
        isMaximized={isMaximized}
        reducedTransparency={reducedTransparency}
        onToggleReducedTransparency={() => setReducedTransparency((v) => !v)}
        onOpenQrModal={() => setQrModalOpen(true)}
        onMinimize={() => void minimizeAppWindow()}
        onToggleMaximize={() => void handleToggleMaximize()}
        onClose={() => void closeAppWindow()}
      />

      <main className="relative z-10 flex min-h-0 flex-1 flex-col gap-3.5 p-4">
        <DeviceHud
          device={device}
          onToggleConnection={() =>
            setDevice((prev) => ({ ...prev, connected: !prev.connected }))
          }
          onToggleCharging={() =>
            setDevice((prev) => ({ ...prev, isCharging: !prev.isCharging }))
          }
          onOpenQrModal={() => setQrModalOpen(true)}
        />

        <div className="grid min-h-0 flex-1 grid-cols-1 gap-3.5 lg:grid-cols-[1.15fr_1fr]">
          <NotificationsPanel
            notifications={notifications}
            onSendReply={handleSendReply}
            onDismiss={handleDismissNotification}
            onSimulateIncoming={handleSimulateIncomingNotification}
          />

          <div className="flex min-h-0 flex-col gap-3.5">
            <ClipboardPanel
              clipboard={clipboard}
              onSyncNewText={(text, source) => void handleSyncNewClipboardText(text, source)}
              onTestEchoLoop={handleTestEchoLoop}
            />

            <FileDropZone
              transfers={transfers}
              onFilesDropped={(files) => void handleFilesDropped(files)}
              onTogglePause={handleTogglePauseTransfer}
              onClearCompleted={handleClearCompletedTransfers}
            />
          </div>
        </div>
      </main>

      <QrPairingModal
        open={qrModalOpen}
        payload={qrPayload}
        onClose={() => setQrModalOpen(false)}
        onRegeneratePin={handleRegeneratePin}
      />
    </div>
  );
}

export default App;

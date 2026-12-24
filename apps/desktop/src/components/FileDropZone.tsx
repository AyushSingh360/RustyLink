import {
  AlertCircle,
  ArrowDownLeft,
  ArrowUpRight,
  CheckCircle2,
  FileUp,
  FolderOpen,
  Trash2,
  X,
} from "lucide-react";
import { formatBytes } from "../data/mockState";
import type { FileTransferItem } from "../types/sync";

interface FileDropZoneProps {
  transfers: FileTransferItem[];
  peerName: string;
  connected: boolean;
  isDragging: boolean;
  onBrowseFiles: () => void;
  onCancelTransfer: (transferId: string) => void;
  onClearCompleted: () => void;
}

export function FileDropZone({
  transfers,
  peerName,
  connected,
  isDragging,
  onBrowseFiles,
  onCancelTransfer,
  onClearCompleted,
}: FileDropZoneProps) {
  const hasClearable = transfers.some(
    (t) => t.status === "completed" || t.status === "failed" || t.status === "cancelled"
  );

  return (
    <section
      aria-label="Resumable File Drop"
      className="glass-panel relative z-10 flex min-h-0 w-full min-w-0 flex-1 flex-col gap-3 overflow-hidden p-4"
    >
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <FileUp className="h-4 w-4 shrink-0 text-accent-primary" />
          <h2 className="truncate text-sm font-semibold text-ink-primary">File Drop</h2>
          <span className="glass-pill rounded-full px-2 py-0.5 font-mono text-[10px] text-ink-secondary">
            64 KB chunks · Stream 0x02
          </span>
        </div>

        {hasClearable && (
          <button
            type="button"
            onClick={onClearCompleted}
            className="glass-pill inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] text-ink-secondary hover:text-ink-primary"
          >
            <Trash2 className="h-3 w-3" />
            <span>Clear Done</span>
          </button>
        )}
      </div>

      {/* Native Tauri Drag-and-Drop & File Picker Target */}
      <div
        className={`glass-drop-zone flex flex-col items-center justify-center gap-2 px-4 py-4 text-center ${
          isDragging ? "glass-drop-zone-active" : ""
        }`}
      >
        <p className="text-xs font-medium text-ink-primary">
          {isDragging
            ? "Release to stream over QUIC (64 KB chunks)"
            : connected
              ? `Drop files anywhere on window to send to ${peerName}`
              : "Pair a phone to enable QUIC 0x02 file transfers"}
        </p>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onBrowseFiles}
            disabled={!connected}
            className="glass-pill-active inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-[11px] font-medium text-ink-primary disabled:opacity-50"
          >
            <FolderOpen className="h-3.5 w-3.5 text-accent-primary" />
            <span>Browse Files</span>
          </button>
          <span className="text-[11px] text-ink-muted">
            Disk-backed streaming · SHA-256 verified
          </span>
        </div>
      </div>

      {/* Transfer List (no nested backdrop-filter inside scrolling list) */}
      <div className="glass-scroll flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-1">
        {transfers.length === 0 ? (
          <div className="glass-item flex flex-1 flex-col items-center justify-center p-4 text-center">
            <p className="text-xs text-ink-muted">
              No active or recent file transfers.
            </p>
          </div>
        ) : (
          transfers.map((tx) => {
            const totalChunks = Math.max(1, Math.ceil(tx.total_size / tx.chunk_size));
            const doneChunks = Math.min(
              totalChunks,
              Math.floor(tx.bytes_transferred / tx.chunk_size)
            );
            const percent =
              tx.total_size === 0
                ? tx.status === "completed"
                  ? 100
                  : 0
                : Math.min(100, Math.round((tx.bytes_transferred / tx.total_size) * 100));

            return (
              <div key={tx.transfer_id} className="glass-item flex flex-col gap-1.5 p-2.5">
                <div className="flex items-center justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-1.5">
                    {tx.direction === "send" ? (
                      <ArrowUpRight className="h-3.5 w-3.5 shrink-0 text-accent-primary" />
                    ) : (
                      <ArrowDownLeft className="h-3.5 w-3.5 shrink-0 text-accent-emerald" />
                    )}
                    <span className="truncate text-xs font-medium text-ink-primary">
                      {tx.file_name || tx.transfer_id}
                    </span>
                  </div>

                  <div className="flex shrink-0 items-center gap-1.5">
                    <span className="font-mono text-[11px] text-ink-secondary">
                      {percent}%
                    </span>
                    {tx.status === "completed" ? (
                      <CheckCircle2 className="h-3.5 w-3.5 text-accent-emerald" />
                    ) : tx.status === "failed" || tx.status === "cancelled" ? (
                      <AlertCircle className="h-3.5 w-3.5 text-accent-rose" />
                    ) : (
                      <button
                        type="button"
                        onClick={() => onCancelTransfer(tx.transfer_id)}
                        aria-label={`Cancel ${tx.file_name}`}
                        title="Cancel transfer"
                        className="glass-pill flex h-6 w-6 items-center justify-center rounded-md text-ink-secondary hover:text-accent-rose"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                </div>

                <div className="h-1.5 w-full overflow-hidden rounded-full bg-glass-subtle">
                  <div
                    className={`h-full rounded-full transition-all duration-150 ${
                      tx.status === "completed"
                        ? "bg-accent-emerald"
                        : tx.status === "failed" || tx.status === "cancelled"
                          ? "bg-accent-rose"
                          : "bg-accent-primary"
                    }`}
                    style={{ width: `${percent}%` }}
                  />
                </div>

                <div className="flex min-w-0 flex-wrap items-center justify-between gap-2 font-mono text-[10px] text-ink-muted">
                  <span className="min-w-0">
                    {doneChunks} / {totalChunks} chunks (64 KB) ·{" "}
                    {formatBytes(tx.bytes_transferred)} / {formatBytes(tx.total_size)}
                  </span>
                  <span className="min-w-0 break-all">
                    {tx.status === "completed"
                      ? tx.saved_path
                        ? `Saved: ${tx.saved_path}`
                        : `SHA-256: ${tx.sha256.slice(0, 12)}...`
                      : tx.status === "failed" || tx.status === "cancelled"
                        ? tx.error_message ?? tx.status
                        : "Streaming..."}
                  </span>
                </div>
              </div>
            );
          })
        )}
      </div>
    </section>
  );
}

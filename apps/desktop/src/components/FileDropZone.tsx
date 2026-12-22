import {
  ArrowDownLeft,
  ArrowUpRight,
  CheckCircle2,
  FileUp,
  FolderOpen,
  Pause,
  Play,
  Trash2,
} from "lucide-react";
import { useRef, useState, type ChangeEvent, type DragEvent } from "react";
import { formatBytes } from "../data/mockState";
import type { FileTransferItem } from "../types/sync";

interface FileDropZoneProps {
  transfers: FileTransferItem[];
  onFilesDropped: (files: File[]) => void;
  onTogglePause: (transferId: string) => void;
  onClearCompleted: () => void;
}

export function FileDropZone({
  transfers,
  onFilesDropped,
  onTogglePause,
  onClearCompleted,
}: FileDropZoneProps) {
  const [isDragging, setIsDragging] = useState(false);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const handleDragOver = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.stopPropagation();
    if (!isDragging) setIsDragging(true);
  };

  const handleDragLeave = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.stopPropagation();
    setIsDragging(false);
  };

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.stopPropagation();
    setIsDragging(false);
    const files = Array.from(event.dataTransfer.files);
    if (files.length > 0) {
      onFilesDropped(files);
    }
  };

  const handleInputChange = (event: ChangeEvent<HTMLInputElement>) => {
    const files = event.target.files ? Array.from(event.target.files) : [];
    if (files.length > 0) {
      onFilesDropped(files);
    }
    event.target.value = "";
  };

  const hasCompleted = transfers.some((t) => t.status === "completed");

  return (
    <section
      aria-label="Resumable File Drop"
      className="glass-panel relative z-10 flex min-h-0 flex-1 flex-col gap-3 p-4"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <FileUp className="h-4 w-4 text-accent-primary" />
          <h2 className="text-sm font-semibold text-ink-primary">File Drop</h2>
          <span className="glass-pill rounded-full px-2 py-0.5 font-mono text-[10px] text-ink-secondary">
            64 KB chunks · Stream 0x02
          </span>
        </div>

        {hasCompleted && (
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

      {/* Drop Target */}
      <div
        onDragOver={handleDragOver}
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
        className={`glass-drop-zone flex flex-col items-center justify-center gap-2 px-4 py-4 text-center ${
          isDragging ? "glass-drop-zone-active" : ""
        }`}
      >
        <input
          ref={fileInputRef}
          type="file"
          multiple
          onChange={handleInputChange}
          className="hidden"
        />
        <p className="text-xs font-medium text-ink-primary">
          {isDragging
            ? "Release to stream over QUIC (64 KB chunks)"
            : "Drop files here to send to Pixel 9 Pro"}
        </p>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            className="glass-pill-active inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-[11px] font-medium text-ink-primary"
          >
            <FolderOpen className="h-3.5 w-3.5 text-accent-primary" />
            <span>Browse Files</span>
          </button>
          <span className="text-[11px] text-ink-muted">
            Resumable offset + SHA-256 check
          </span>
        </div>
      </div>

      {/* Transfer List (no nested backdrop-filter inside scrolling list) */}
      <div className="glass-scroll flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-1">
        {transfers.map((tx) => {
          const totalChunks = Math.max(1, Math.ceil(tx.total_size / tx.chunk_size));
          const doneChunks = Math.min(
            totalChunks,
            Math.floor(tx.bytes_transferred / tx.chunk_size)
          );
          const percent =
            tx.total_size === 0
              ? 100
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
                    {tx.file_name}
                  </span>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <span className="font-mono text-[11px] text-ink-secondary">
                    {percent}%
                  </span>
                  {tx.status === "completed" ? (
                    <CheckCircle2 className="h-3.5 w-3.5 text-accent-emerald" />
                  ) : (
                    <button
                      type="button"
                      onClick={() => onTogglePause(tx.transfer_id)}
                      aria-label={
                        tx.status === "paused"
                          ? `Resume ${tx.file_name}`
                          : `Pause ${tx.file_name}`
                      }
                      className="glass-pill flex h-6 w-6 items-center justify-center rounded-md text-ink-secondary hover:text-ink-primary"
                    >
                      {tx.status === "paused" ? (
                        <Play className="h-3 w-3 text-accent-primary" />
                      ) : (
                        <Pause className="h-3 w-3 text-accent-amber" />
                      )}
                    </button>
                  )}
                </div>
              </div>

              <div className="h-1.5 w-full overflow-hidden rounded-full bg-glass-subtle">
                <div
                  className={`h-full rounded-full transition-all duration-200 ${
                    tx.status === "completed"
                      ? "bg-accent-emerald"
                      : tx.status === "paused"
                        ? "bg-accent-amber"
                        : "bg-accent-primary"
                  }`}
                  style={{ width: `${percent}%` }}
                />
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10px] text-ink-muted">
                <span>
                  {doneChunks} / {totalChunks} chunks (64 KB) ·{" "}
                  {formatBytes(tx.bytes_transferred)} / {formatBytes(tx.total_size)}
                </span>
                <span>
                  {tx.status === "paused"
                    ? `Paused @ offset ${tx.bytes_transferred}`
                    : tx.status === "completed"
                      ? "SHA-256 verified"
                      : "Streaming..."}
                </span>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}

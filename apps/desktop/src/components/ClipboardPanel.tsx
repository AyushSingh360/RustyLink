import { Check, Clipboard, Copy, ShieldCheck } from "lucide-react";
import { useState, type FormEvent } from "react";
import { truncateDigest } from "../data/mockState";
import type { ClipboardState } from "../types/sync";

interface ClipboardPanelProps {
  clipboard: ClipboardState;
  connected: boolean;
  paused: boolean;
  onSendText: (text: string) => void;
}

export function ClipboardPanel({
  clipboard,
  connected,
  paused,
  onSendText,
}: ClipboardPanelProps) {
  const [draft, setDraft] = useState("");
  const [copied, setCopied] = useState(false);

  const handleCopyLocal = async () => {
    if (!clipboard.text) return;
    try {
      await navigator.clipboard.writeText(clipboard.text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    }
  };

  const handlePushSubmit = (event: FormEvent) => {
    event.preventDefault();
    const next = draft.trim();
    if (!next) return;
    onSendText(next);
    setDraft("");
  };

  return (
    <section
      aria-label="Clipboard Sync"
      className="glass-panel relative z-10 flex min-h-0 w-full min-w-0 flex-1 flex-col gap-3 overflow-hidden p-4"
    >
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <Clipboard className="h-4 w-4 shrink-0 text-accent-primary" />
          <h2 className="truncate text-sm font-semibold text-ink-primary">Clipboard</h2>
        </div>

        {/* SHA-256 Loop-Guard Badge */}
        <span
          title="Prevents infinite PC-Phone clipboard echo loops via SHA-256 deduplication"
          className="glass-pill-emerald inline-flex max-w-full min-w-0 items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-medium text-accent-emerald"
        >
          <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
          <span className="truncate">
            {paused
              ? "Sync Paused"
              : `SHA-256 Loop Guard · ${clipboard.debounceSeconds}s`}
          </span>
        </span>
      </div>

      {/* Synced Payload Card */}
      <div className="glass-item flex min-w-0 flex-1 flex-col gap-2 p-3">
        <div className="flex min-w-0 flex-wrap items-center justify-between gap-2 text-[11px] text-ink-muted">
          <span className="min-w-0 truncate">
            From <strong className="font-medium text-ink-secondary">{clipboard.sourceDeviceName}</strong> ·{" "}
            {clipboard.mime_type} · {clipboard.updatedAtLabel}
          </span>
          <button
            type="button"
            onClick={handleCopyLocal}
            disabled={!clipboard.text}
            className="glass-pill inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] text-ink-secondary hover:text-ink-primary disabled:opacity-50"
          >
            {copied ? (
              <>
                <Check className="h-3 w-3 text-accent-emerald" />
                <span className="text-accent-emerald">Copied</span>
              </>
            ) : (
              <>
                <Copy className="h-3 w-3" />
                <span>Copy</span>
              </>
            )}
          </button>
        </div>

        <p className="select-text break-all font-mono text-xs text-ink-primary">
          {clipboard.text || "Copy text on desktop or phone to sync automatically."}
        </p>

        <div className="flex min-w-0 flex-wrap items-center justify-between gap-2 border-t border-glass-subtle pt-2 text-[11px]">
          <span className="min-w-0 truncate font-mono text-ink-muted">
            {clipboard.sha256
              ? `sha256:${truncateDigest(clipboard.sha256, 14, 8)}`
              : "sha256:—"}
          </span>
          <span className="min-w-0 truncate text-ink-muted">{clipboard.lastEventNote}</span>
        </div>
      </div>

      <form onSubmit={handlePushSubmit} className="flex items-center gap-2">
        <input
          type="text"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          disabled={!connected || paused}
          placeholder={
            paused
              ? "Resume sync to send clipboard payloads..."
              : connected
                ? "Push text payload to phone clipboard..."
                : "Connect a device to sync clipboard..."
          }
          className="glass-input min-w-0 flex-1 rounded-lg px-2.5 py-1.5 text-xs placeholder:text-ink-muted disabled:opacity-60"
        />
        <button
          type="submit"
          disabled={!connected || paused}
          className="glass-pill-active rounded-lg px-2.5 py-1.5 text-xs font-medium text-ink-primary disabled:opacity-50"
        >
          Send
        </button>
      </form>
    </section>
  );
}

import { Check, Clipboard, Copy, RefreshCw, ShieldCheck, Sparkles } from "lucide-react";
import { useState, type FormEvent } from "react";
import { truncateDigest } from "../data/mockState";
import type { ClipboardState } from "../types/sync";

interface ClipboardPanelProps {
  clipboard: ClipboardState;
  onSyncNewText: (text: string, source: "local" | "remote") => void;
  onTestEchoLoop: () => void;
}

export function ClipboardPanel({
  clipboard,
  onSyncNewText,
  onTestEchoLoop,
}: ClipboardPanelProps) {
  const [draft, setDraft] = useState("");
  const [copied, setCopied] = useState(false);

  const handleCopyLocal = async () => {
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
    onSyncNewText(next, "local");
    setDraft("");
  };

  return (
    <section aria-label="Clipboard Sync" className="glass-panel relative z-10 flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Clipboard className="h-4 w-4 text-accent-primary" />
          <h2 className="text-sm font-semibold text-ink-primary">Clipboard</h2>
        </div>

        {/* SHA-256 Loop-Guard Badge */}
        <span
          title="Prevents infinite PC-Phone clipboard echo loops via SHA-256 deduplication"
          className="glass-pill-emerald inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-medium text-accent-emerald"
        >
          <ShieldCheck className="h-3.5 w-3.5" />
          <span>
            SHA-256 Loop Guard · {clipboard.debounceSeconds}s
          </span>
        </span>
      </div>

      {/* Synced Payload Card */}
      <div className="glass-item flex flex-col gap-2 p-3">
        <div className="flex items-center justify-between gap-2 text-[11px] text-ink-muted">
          <span>
            From <strong className="font-medium text-ink-secondary">{clipboard.sourceDeviceName}</strong> ·{" "}
            {clipboard.mime_type} · {clipboard.updatedAtLabel}
          </span>
          <button
            type="button"
            onClick={handleCopyLocal}
            className="glass-pill inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] text-ink-secondary hover:text-ink-primary"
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
          {clipboard.text}
        </p>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-glass-subtle pt-2 text-[11px]">
          <span className="font-mono text-ink-muted">
            sha256:{truncateDigest(clipboard.sha256, 14, 8)}
          </span>
          <span className="text-ink-secondary">
            Echoes blocked: <strong className="text-accent-emerald">{clipboard.suppressedEchoCount}</strong>
          </span>
        </div>
      </div>

      {/* Interactive Mock Actions */}
      <form onSubmit={handlePushSubmit} className="flex items-center gap-2">
        <input
          type="text"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          placeholder="Push text payload to phone clipboard..."
          className="glass-input min-w-0 flex-1 rounded-lg px-2.5 py-1.5 text-xs placeholder:text-ink-muted"
        />
        <button
          type="submit"
          className="glass-pill-active rounded-lg px-2.5 py-1.5 text-xs font-medium text-ink-primary"
        >
          Send
        </button>
      </form>

      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
        <span className="truncate text-ink-muted">{clipboard.lastEventNote}</span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() =>
              onSyncNewText(
                `Meeting code: RL-${Math.floor(1000 + Math.random() * 9000)}`,
                "remote"
              )
            }
            className="glass-pill inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] text-ink-secondary hover:text-ink-primary"
          >
            <Sparkles className="h-3 w-3 text-accent-primary" />
            <span>Phone Copy</span>
          </button>
          <button
            type="button"
            onClick={onTestEchoLoop}
            className="glass-pill inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] text-ink-secondary hover:text-ink-primary"
          >
            <RefreshCw className="h-3 w-3 text-accent-emerald" />
            <span>Test Loop Guard</span>
          </button>
        </div>
      </div>
    </section>
  );
}

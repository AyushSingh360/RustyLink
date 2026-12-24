import { Check, Clock, Copy, Eye, EyeOff, KeyRound, RefreshCw, ShieldCheck, X } from "lucide-react";
import { QRCodeSVG } from "qrcode.react";
import { useEffect, useMemo, useState } from "react";
import { isTauriRuntime } from "../lib/tauriSync";
import type { TofuQrPayload } from "../types/sync";

interface QrPairingModalProps {
  open: boolean;
  payload: TofuQrPayload | null;
  expiresAtMs: number | null;
  loading?: boolean;
  error?: string | null;
  onClose: () => void;
  onRegeneratePin: () => void;
}

function formatRemaining(ms: number): string {
  const totalSecs = Math.max(0, Math.ceil(ms / 1000));
  const mins = Math.floor(totalSecs / 60);
  const secs = totalSecs % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function QrPairingModal({
  open,
  payload,
  expiresAtMs,
  loading = false,
  error = null,
  onClose,
  onRegeneratePin,
}: QrPairingModalProps) {
  const [copiedJson, setCopiedJson] = useState(false);
  const [showPin, setShowPin] = useState(false);
  const [nowMs, setNowMs] = useState(() => Date.now());

  // Reset PIN reveal state whenever the modal opens, closes, or the payload changes.
  useEffect(() => {
    setShowPin(false);
  }, [open, payload]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  useEffect(() => {
    if (!open || !expiresAtMs) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => {
      setNowMs(Date.now());
    }, 500);
    return () => window.clearInterval(timer);
  }, [open, expiresAtMs]);

  const compactJson = useMemo(() => (payload ? JSON.stringify(payload) : ""), [payload]);
  const jsonPreview = useMemo(
    () => (payload ? JSON.stringify(payload, null, 2) : ""),
    [payload]
  );

  if (!open) return null;

  const remainingMs = expiresAtMs ? Math.max(0, expiresAtMs - nowMs) : 0;
  const expired = Boolean(expiresAtMs && remainingMs <= 0);

  const handleCopyJson = async () => {
    if (!jsonPreview) return;
    try {
      await navigator.clipboard.writeText(jsonPreview);
    } catch {
      // Clipboard fallback ignored when permission is denied
    }
    setCopiedJson(true);
    setTimeout(() => setCopiedJson(false), 1500);
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="qr-pairing-title"
      onClick={onClose}
      className="glass-modal-backdrop fixed inset-0 z-50 flex items-center justify-center p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="glass-modal w-full max-w-2xl p-5"
      >
        <div className="mb-4 flex items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <ShieldCheck className="h-5 w-5 text-accent-emerald" />
            <div>
              <h2 id="qr-pairing-title" className="text-sm font-semibold text-ink-primary">
                Ed25519 TOFU QR Pairing
              </h2>
              <p className="text-[11px] text-ink-muted">
                Pairing window stays open only while this modal is active
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={onClose}
            aria-label="Close QR pairing modal"
            className="glass-pill glass-close-btn flex h-7 w-7 items-center justify-center rounded-lg text-ink-secondary hover:text-ink-primary"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {!isTauriRuntime() && (
          <div className="mb-3 rounded-lg border border-accent-amber/40 bg-accent-amber/10 px-3 py-2 text-xs text-accent-amber">
            Open the RustyLink desktop window from <code>npm run tauri dev</code> to generate a live pairing QR.
          </div>
        )}

        {error && (
          <div className="mb-3 rounded-lg border border-accent-rose/40 bg-accent-rose/10 px-3 py-2 text-xs text-accent-rose">
            {error}
          </div>
        )}

        <div className="grid gap-4 md:grid-cols-[220px_1fr]">
          {/* Scannable QR Code */}
          <div className="glass-item flex flex-col items-center justify-center gap-3 p-4">
            <div className="rounded-xl bg-white p-2.5 shadow-sm">
              {loading || !payload ? (
                <div className="flex h-40 w-40 items-center justify-center text-xs text-slate-600">
                  Generating QR...
                </div>
              ) : (
                <QRCodeSVG
                  value={compactJson}
                  size={160}
                  level="M"
                  bgColor="#ffffff"
                  fgColor="#0f172a"
                />
              )}
            </div>

            <div className="flex items-center gap-1.5 rounded-full px-3 py-1 glass-pill-active">
              <KeyRound className="h-3.5 w-3.5 text-accent-primary" />
              <span className="font-mono text-xs font-semibold tracking-widest text-ink-primary">
                PIN {payload ? (showPin ? payload.one_time_pin : "\u2022\u2022\u2022\u2022\u2022\u2022") : "------"}
              </span>
              <button
                type="button"
                onClick={() => setShowPin((v) => !v)}
                disabled={!payload}
                aria-label={showPin ? "Hide pairing PIN" : "Show pairing PIN"}
                title={showPin ? "Hide PIN" : "Show PIN"}
                className="text-ink-secondary hover:text-ink-primary disabled:opacity-40"
              >
                {showPin ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
              </button>
            </div>

            <div className="flex items-center gap-2 text-[11px]">
              <span
                className={`inline-flex items-center gap-1 font-mono ${
                  expired ? "text-accent-rose" : "text-accent-emerald"
                }`}
              >
                <Clock className="h-3 w-3" />
                {expired ? "Expired" : formatRemaining(remainingMs)}
              </span>

              <button
                type="button"
                onClick={onRegeneratePin}
                disabled={loading}
                className="glass-pill inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[11px] font-medium text-ink-secondary hover:text-ink-primary"
              >
                <RefreshCw className="h-3 w-3 text-accent-primary" />
                <span>Regenerate</span>
              </button>
            </div>
          </div>

          {/* TofuQrPayload JSON Contract */}
          <div className="flex min-w-0 flex-col gap-2.5">
            <div className="flex items-center justify-between">
              <span className="font-mono text-[11px] text-ink-secondary">
                {payload
                  ? `TofuQrPayload (v${payload.v} · ${payload.lan_ip}:${payload.port})`
                  : "Waiting for pairing payload..."}
              </span>
              <button
                type="button"
                onClick={handleCopyJson}
                disabled={!payload}
                className="glass-pill inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] text-ink-secondary hover:text-ink-primary"
              >
                {copiedJson ? (
                  <>
                    <Check className="h-3 w-3 text-accent-emerald" />
                    <span className="text-accent-emerald">Copied JSON</span>
                  </>
                ) : (
                  <>
                    <Copy className="h-3 w-3" />
                    <span>Copy JSON</span>
                  </>
                )}
              </button>
            </div>

            <pre className="glass-input glass-scroll max-h-48 overflow-auto rounded-xl p-3 font-mono text-[11px] leading-relaxed text-ink-primary">
              {jsonPreview || "{}"}
            </pre>

            <ol className="glass-item space-y-1 p-3 text-[11px] text-ink-secondary">
              <li>
                1. Phone scans QR and connects over QUIC to{" "}
                {payload ? `${payload.lan_ip}:${payload.port}` : "LAN endpoint"}.
              </li>
              <li>
                2. Client verifies server TLS SHA-256 matches{" "}
                <span className="font-mono text-ink-primary">cert_fingerprint</span>.
              </li>
              <li>
                3. Desktop validates <span className="font-mono text-ink-primary">one_time_pin</span>,
                pins client cert, and auto-closes the pairing window.
              </li>
            </ol>
          </div>
        </div>
      </div>
    </div>
  );
}

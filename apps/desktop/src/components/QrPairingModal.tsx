import { Check, Copy, KeyRound, RefreshCw, ShieldCheck, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { TofuQrPayload } from "../types/sync";

interface QrPairingModalProps {
  open: boolean;
  payload: TofuQrPayload;
  onClose: () => void;
  onRegeneratePin: () => void;
}

const MATRIX_SIZE = 25;

function isFinderCell(row: number, col: number): boolean | null {
  const corners = [
    [0, 0],
    [0, MATRIX_SIZE - 7],
    [MATRIX_SIZE - 7, 0],
  ];
  for (const [top, left] of corners) {
    const dr = row - top;
    const dc = col - left;
    if (dr >= 0 && dr < 7 && dc >= 0 && dc < 7) {
      if (dr === 0 || dr === 6 || dc === 0 || dc === 6) return true;
      if (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4) return true;
      return false;
    }
    // 1-cell quiet separator around finder pattern
    if (dr >= -1 && dr <= 7 && dc >= -1 && dc <= 7) {
      return false;
    }
  }
  return null;
}

function buildQrPreviewMatrix(seedInput: string): boolean[][] {
  let hash = 2166136261;
  for (let i = 0; i < seedInput.length; i += 1) {
    hash ^= seedInput.charCodeAt(i);
    hash = Math.imul(hash, 16777619) >>> 0;
  }

  const grid: boolean[][] = [];
  for (let r = 0; r < MATRIX_SIZE; r += 1) {
    const row: boolean[] = [];
    for (let c = 0; c < MATRIX_SIZE; c += 1) {
      const finder = isFinderCell(r, c);
      if (finder !== null) {
        row.push(finder);
        continue;
      }
      if (r === 6 || c === 6) {
        row.push((r + c) % 2 === 0);
        continue;
      }
      const charCode = seedInput.charCodeAt((r * MATRIX_SIZE + c) % seedInput.length);
      hash = (Math.imul(hash ^ (charCode + r * 31 + c * 17), 0x45d9f3b) + 1013904223) >>> 0;
      row.push((hash & 1) === 1);
    }
    grid.push(row);
  }
  return grid;
}

export function QrPairingModal({
  open,
  payload,
  onClose,
  onRegeneratePin,
}: QrPairingModalProps) {
  const [copiedJson, setCopiedJson] = useState(false);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const jsonPreview = useMemo(() => JSON.stringify(payload, null, 2), [payload]);
  const qrMatrix = useMemo(() => buildQrPreviewMatrix(JSON.stringify(payload)), [payload]);

  if (!open) return null;

  const handleCopyJson = async () => {
    try {
      await navigator.clipboard.writeText(jsonPreview);
    } catch {
      // Clipboard fallback ignored when browser denies permission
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
                Scan with Android CameraX to pin certificate &amp; exchange mTLS handshake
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

        <div className="grid gap-4 md:grid-cols-[220px_1fr]">
          {/* QR Matrix Preview */}
          <div className="glass-item flex flex-col items-center justify-center gap-3 p-4">
            <div className="rounded-xl bg-white p-2.5 shadow-sm">
              <svg
                viewBox={`0 0 ${MATRIX_SIZE} ${MATRIX_SIZE}`}
                className="h-40 w-40"
                role="img"
                aria-label="TofuQrPayload preview QR matrix"
              >
                {qrMatrix.map((row, r) =>
                  row.map((filled, c) =>
                    filled ? (
                      <rect
                        key={`${r}-${c}`}
                        x={c}
                        y={r}
                        width={1}
                        height={1}
                        fill="#0f172a"
                      />
                    ) : null
                  )
                )}
              </svg>
            </div>

            <div className="flex items-center gap-1.5 rounded-full px-3 py-1 glass-pill-active">
              <KeyRound className="h-3.5 w-3.5 text-accent-primary" />
              <span className="font-mono text-xs font-semibold tracking-widest text-ink-primary">
                PIN {payload.one_time_pin}
              </span>
            </div>

            <button
              type="button"
              onClick={onRegeneratePin}
              className="glass-pill inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11px] font-medium text-ink-secondary hover:text-ink-primary"
            >
              <RefreshCw className="h-3 w-3 text-accent-primary" />
              <span>Rotate PIN</span>
            </button>
          </div>

          {/* TofuQrPayload JSON Contract Preview */}
          <div className="flex min-w-0 flex-col gap-2.5">
            <div className="flex items-center justify-between">
              <span className="font-mono text-[11px] text-ink-secondary">
                TofuQrPayload (v{payload.v} · {payload.lan_ip}:{payload.port})
              </span>
              <button
                type="button"
                onClick={handleCopyJson}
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
              {jsonPreview}
            </pre>

            <ol className="glass-item space-y-1 p-3 text-[11px] text-ink-secondary">
              <li>1. Phone scans QR and connects over QUIC to {payload.lan_ip}:{payload.port}.</li>
              <li>2. Client verifies server TLS SHA-256 matches <span className="font-mono text-ink-primary">cert_fingerprint</span>.</li>
              <li>3. Desktop validates <span className="font-mono text-ink-primary">one_time_pin</span> and pins client certificate.</li>
            </ol>
          </div>
        </div>
      </div>
    </div>
  );
}

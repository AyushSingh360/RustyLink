import { CopyCheck, Eye, EyeOff, Minus, QrCode, Square, X } from "lucide-react";
import rustyLogo from "../assets/logo.png";

interface TitlebarProps {
  peerName: string;
  connected: boolean;
  isMaximized: boolean;
  reducedTransparency: boolean;
  onToggleReducedTransparency: () => void;
  onOpenQrModal: () => void;
  onMinimize: () => void;
  onToggleMaximize: () => void;
  onClose: () => void;
}

export function Titlebar({
  peerName,
  connected,
  isMaximized,
  reducedTransparency,
  onToggleReducedTransparency,
  onOpenQrModal,
  onMinimize,
  onToggleMaximize,
  onClose,
}: TitlebarProps) {
  return (
    <header
      data-tauri-drag-region
      className="glass-titlebar drag-region relative z-20 flex h-11 shrink-0 items-center justify-between px-3.5"
    >
      {/* Brand + Peer Presence (pointer-events-none keeps drag region seamless) */}
      <div className="pointer-events-none flex items-center gap-2.5">
        <div className="glass-pill flex h-6 w-6 items-center justify-center overflow-hidden rounded-lg bg-white/90 p-0.5">
          <img
            src={rustyLogo}
            alt="RustyLink"
            className="h-full w-full object-contain"
          />
        </div>
        <span className="text-xs font-semibold tracking-wide text-ink-primary">
          RustyLink
        </span>
        <span className="glass-pill flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[11px] text-ink-secondary">
          <span
            className={`h-1.5 w-1.5 rounded-full ${
              connected ? "bg-accent-emerald" : "bg-accent-amber"
            }`}
          />
          <span>{connected ? peerName : "Searching LAN..."}</span>
        </span>
      </div>

      {/* Interactive Controls (explicitly no-drag) */}
      <div className="no-drag flex items-center gap-1.5">
        <button
          type="button"
          onClick={onToggleReducedTransparency}
          aria-pressed={reducedTransparency}
          title="Toggle Reduced Transparency accessibility mode"
          className={`no-drag flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11px] font-medium text-ink-secondary transition-colors ${
            reducedTransparency ? "glass-pill-active text-ink-primary" : "glass-pill"
          }`}
        >
          {reducedTransparency ? (
            <EyeOff className="h-3.5 w-3.5 text-accent-primary" />
          ) : (
            <Eye className="h-3.5 w-3.5 text-ink-secondary" />
          )}
          <span>Reduced Transparency</span>
        </button>

        <button
          type="button"
          onClick={onOpenQrModal}
          className="no-drag glass-pill flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11px] font-medium text-ink-primary"
        >
          <QrCode className="h-3.5 w-3.5 text-accent-primary" />
          <span>Pair QR</span>
        </button>

        <div className="no-drag ml-1 flex items-center gap-0.5">
          <button
            type="button"
            onClick={onMinimize}
            aria-label="Minimize window"
            className="no-drag glass-pill flex h-7 w-7 items-center justify-center rounded-md text-ink-secondary hover:text-ink-primary"
          >
            <Minus className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onToggleMaximize}
            aria-label={isMaximized ? "Restore window" : "Maximize window"}
            className="no-drag glass-pill flex h-7 w-7 items-center justify-center rounded-md text-ink-secondary hover:text-ink-primary"
          >
            {isMaximized ? (
              <CopyCheck className="h-3 w-3" />
            ) : (
              <Square className="h-3 w-3" />
            )}
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close window"
            className="no-drag glass-pill glass-close-btn flex h-7 w-7 items-center justify-center rounded-md text-ink-secondary hover:text-ink-primary"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </header>
  );
}

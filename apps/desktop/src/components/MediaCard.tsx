import {
  Disc3,
  Monitor,
  Pause,
  PhoneCall,
  Play,
  SkipBack,
  SkipForward,
  Smartphone,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useState } from "react";
import { MediaActionCode, type MediaStatePayload } from "../types/sync";

interface MediaCardProps {
  connected: boolean;
  phoneMedia: MediaStatePayload | null;
  pcMedia: MediaStatePayload | null;
  onControlPhone: (action: number, opts?: { seekMs?: number }) => void;
  onControlPc: (
    action: number,
    opts?: { seekMs?: number; appId?: string; volume0To100?: number; muted?: boolean }
  ) => void;
}

function formatMs(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

export function MediaCard({
  connected,
  phoneMedia,
  pcMedia,
  onControlPhone,
  onControlPc,
}: MediaCardProps) {
  const [target, setTarget] = useState<"phone" | "pc">("phone");

  const active = target === "phone" ? phoneMedia : pcMedia;
  const hasTrack = Boolean(active?.title);
  const durationMs = active?.duration_ms ?? 0;
  const positionMs = active?.position_ms ?? 0;
  const canControl = target === "pc" || connected;

  const handleAction = (action: number, seekMs?: number) => {
    if (!canControl) return;
    if (target === "phone") {
      onControlPhone(action, seekMs !== undefined ? { seekMs } : undefined);
    } else {
      onControlPc(action, seekMs !== undefined ? { seekMs } : undefined);
    }
  };

  return (
    <section
      aria-label="Media Sync"
      className="glass-panel relative z-10 flex min-h-0 w-full min-w-0 flex-1 flex-col gap-3 overflow-hidden p-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Disc3 className="h-4 w-4 text-accent-primary" />
          <h2 className="text-sm font-semibold text-ink-primary">Media</h2>
          {pcMedia?.paused_by_call && (
            <span className="glass-pill-amber inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-[11px] font-medium text-accent-amber">
              <PhoneCall className="h-3 w-3" />
              <span>Paused by Call</span>
            </span>
          )}
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setTarget("phone")}
            className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
              target === "phone" ? "glass-pill-active text-accent-primary" : "glass-pill text-ink-secondary"
            }`}
          >
            <Smartphone className="h-3 w-3" />
            <span>Phone</span>
          </button>
          <button
            type="button"
            onClick={() => setTarget("pc")}
            className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
              target === "pc" ? "glass-pill-active text-accent-primary" : "glass-pill text-ink-secondary"
            }`}
          >
            <Monitor className="h-3 w-3" />
            <span>PC Mirror</span>
          </button>
        </div>
      </div>

      {/* Track Metadata + Artwork */}
      <div className="glass-item flex items-center gap-3 p-3">
        {active?.artwork_base64 ? (
          <img
            src={`data:image/jpeg;base64,${active.artwork_base64}`}
            alt={active.album || active.title}
            className="h-12 w-12 shrink-0 rounded-lg object-cover"
          />
        ) : (
          <div className="glass-pill flex h-12 w-12 shrink-0 items-center justify-center rounded-lg text-ink-muted">
            <Disc3 className="h-5 w-5" />
          </div>
        )}

        <div className="min-w-0 flex-1">
          <p className="truncate text-xs font-semibold text-ink-primary">
            {hasTrack
              ? active?.title
              : target === "phone"
                ? connected
                  ? "No active phone media"
                  : "Connect phone to control media"
                : "No active PC media session"}
          </p>
          <p className="truncate text-[11px] text-ink-secondary">
            {hasTrack
              ? [active?.artist, active?.source_app].filter(Boolean).join(" · ")
              : target === "phone"
                ? "Phone MediaSession"
                : "Windows SMTC"}
          </p>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            title="Previous"
            disabled={!canControl}
            onClick={() => handleAction(MediaActionCode.PREVIOUS)}
            className="glass-pill flex h-7 w-7 items-center justify-center rounded-full text-ink-secondary hover:text-ink-primary disabled:opacity-40"
          >
            <SkipBack className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            title={active?.is_playing ? "Pause" : "Play"}
            disabled={!canControl}
            onClick={() =>
              handleAction(active?.is_playing ? MediaActionCode.PAUSE : MediaActionCode.PLAY)
            }
            className="glass-pill-active flex h-8 w-8 items-center justify-center rounded-full text-accent-primary disabled:opacity-40"
          >
            {active?.is_playing ? <Pause className="h-4 w-4" /> : <Play className="h-4 w-4" />}
          </button>
          <button
            type="button"
            title="Next"
            disabled={!canControl}
            onClick={() => handleAction(MediaActionCode.NEXT)}
            className="glass-pill flex h-7 w-7 items-center justify-center rounded-full text-ink-secondary hover:text-ink-primary disabled:opacity-40"
          >
            <SkipForward className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Seek Scrubber */}
      {durationMs > 0 && (
        <div className="flex min-w-0 items-center gap-2 text-[11px] text-ink-muted">
          <span className="w-9 shrink-0 font-mono">{formatMs(positionMs)}</span>
          <input
            type="range"
            min={0}
            max={durationMs}
            value={Math.min(positionMs, durationMs)}
            disabled={!canControl}
            onChange={(e) => handleAction(MediaActionCode.SEEK, Number(e.target.value))}
            className="h-1 min-w-0 flex-1 cursor-pointer accent-sky-400 disabled:opacity-40"
          />
          <span className="w-9 shrink-0 text-right font-mono">{formatMs(durationMs)}</span>
        </div>
      )}

      {/* Per-App WASAPI Volume Mixer (PC Mirror) */}
      {target === "pc" && pcMedia && pcMedia.app_volumes.length > 0 && (
        <div className="glass-scroll flex max-h-28 min-w-0 flex-col gap-1.5 overflow-y-auto pr-1">
          {pcMedia.app_volumes.map((appVol) => (
            <div key={appVol.app_id} className="flex min-w-0 items-center gap-2 text-[11px]">
              <button
                type="button"
                onClick={() =>
                  onControlPc(MediaActionCode.SET_APP_VOLUME, {
                    appId: appVol.app_id,
                    volume0To100: appVol.volume_0_to_100,
                    muted: !appVol.muted,
                  })
                }
                className="glass-pill flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-ink-secondary"
                title={appVol.muted ? "Unmute" : "Mute"}
              >
                {appVol.muted ? (
                  <VolumeX className="h-3 w-3 text-accent-rose" />
                ) : (
                  <Volume2 className="h-3 w-3 text-accent-primary" />
                )}
              </button>
              <span className="w-24 shrink-0 truncate text-ink-secondary">
                {appVol.display_name}
              </span>
              <input
                type="range"
                min={0}
                max={100}
                value={appVol.volume_0_to_100}
                onChange={(e) =>
                  onControlPc(MediaActionCode.SET_APP_VOLUME, {
                    appId: appVol.app_id,
                    volume0To100: Number(e.target.value),
                    muted: appVol.muted,
                  })
                }
                className="h-1 min-w-0 flex-1 cursor-pointer accent-sky-400"
              />
              <span className="w-8 shrink-0 text-right font-mono text-ink-muted">
                {appVol.volume_0_to_100}%
              </span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

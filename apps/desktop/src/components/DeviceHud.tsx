import {
  BatteryCharging,
  BatteryMedium,
  BellRing,
  Eye,
  EyeOff,
  MonitorSmartphone,
  Pause,
  Play,
  Radio,
  ShieldCheck,
  Smartphone,
  Wifi,
  X,
} from "lucide-react";
import { useState } from "react";
import { sendFindMyPhoneIpc } from "../lib/tauriSync";
import type { DeviceHudState } from "../types/sync";

const MASK = "\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022";

interface DeviceHudProps {
  device: DeviceHudState;
  onTogglePauseSync: () => void;
  onDisconnect: () => void;
  onOpenQrModal: () => void;
  onOpenMirrorModal: () => void;
  onError?: (message: string) => void;
}

export function DeviceHud({
  device,
  onTogglePauseSync,
  onDisconnect,
  onOpenQrModal,
  onOpenMirrorModal,
  onError,
}: DeviceHudProps) {
  const batteryBarWidth = `${Math.max(4, Math.min(100, device.batteryPercent))}%`;
  const [detailsOpen, setDetailsOpen] = useState(false);
  const [revealed, setRevealed] = useState(false);
  const [ringing, setRinging] = useState(false);
  const [ringBusy, setRingBusy] = useState(false);

  const closeDetails = () => {
    setDetailsOpen(false);
    setRevealed(false);
  };

  const handleToggleRing = async () => {
    if (!device.connected || ringBusy) return;
    const nextAction = ringing ? "STOP_RING" : "START_RING";
    setRingBusy(true);
    try {
      await sendFindMyPhoneIpc(nextAction, device.deviceId || undefined);
      setRinging(!ringing);
    } catch (err) {
      onError?.(String(err));
    } finally {
      setRingBusy(false);
    }
  };

  const maskedOr = (value: string) => (revealed ? value || "\u2014" : MASK);

  return (
    <section
      aria-label="Device HUD"
      className="glass-panel relative z-10 flex w-full min-w-0 flex-wrap items-center justify-between gap-3 overflow-hidden p-4"
    >
      {/* Device Identity & Battery Telemetry */}
      <div className="flex min-w-0 flex-wrap items-center gap-4">
        <div className="glass-item flex h-12 w-12 shrink-0 items-center justify-center">
          <Smartphone className="h-6 w-6 text-accent-primary" />
        </div>

        <div className="flex min-w-0 flex-col gap-1">
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <h1 className="min-w-0 truncate text-base font-semibold tracking-tight text-ink-primary">
              {device.deviceName}
            </h1>
            <span
              className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                device.paused
                  ? "glass-pill-amber text-accent-amber"
                  : device.connected
                    ? "glass-pill-emerald text-accent-emerald"
                    : "glass-pill-amber text-accent-amber"
              }`}
            >
              {device.paused
                ? "Sync Paused"
                : device.connected
                  ? "QUIC Connected"
                  : "Awaiting Pair"}
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-3 text-xs text-ink-secondary">
            <span className="inline-flex items-center gap-1.5">
              {device.isCharging ? (
                <BatteryCharging className="h-3.5 w-3.5 text-accent-emerald" />
              ) : (
                <BatteryMedium className="h-3.5 w-3.5 text-accent-primary" />
              )}
              <span className="font-medium text-ink-primary">
                {device.connected ? `${device.batteryPercent}%` : "—"}
              </span>
              <span>
                {device.connected
                  ? device.isCharging
                    ? "Charging"
                    : "On Battery"
                  : "Not paired"}
              </span>
            </span>

            <span className="h-1 w-14 overflow-hidden rounded-full bg-glass-subtle">
              <span
                className={`block h-full rounded-full transition-all duration-300 ${
                  device.isCharging ? "bg-accent-emerald" : "bg-accent-primary"
                }`}
                style={{ width: device.connected ? batteryBarWidth : "0%" }}
              />
            </span>

            <span className="inline-flex items-center gap-1 text-ink-secondary">
              <Wifi className="h-3.5 w-3.5 text-accent-primary" />
              <span>{device.networkType}</span>
            </span>
          </div>
        </div>
      </div>

      {/* Actions & masked Connection Details */}
      <div className="relative flex min-w-0 flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={onTogglePauseSync}
            className="glass-pill flex items-center gap-1 rounded-lg px-2.5 py-2 text-xs text-ink-secondary hover:text-ink-primary"
          >
            {device.paused ? (
              <>
                <Play className="h-3.5 w-3.5 text-accent-emerald" />
                <span>Resume Sync</span>
              </>
            ) : (
              <>
                <Pause className="h-3.5 w-3.5 text-accent-amber" />
                <span>Pause Sync</span>
              </>
            )}
          </button>

          {device.connected && (
            <button
              type="button"
              onClick={onOpenMirrorModal}
              className="glass-pill-active flex items-center gap-1.5 rounded-lg px-2.5 py-2 text-xs font-medium text-ink-primary"
            >
              <MonitorSmartphone className="h-3.5 w-3.5 text-accent-primary" />
              <span>Mirror Screen</span>
            </button>
          )}

          {device.connected && (
            <button
              type="button"
              onClick={() => void handleToggleRing()}
              disabled={ringBusy}
              className="glass-pill flex items-center gap-1 rounded-lg px-2.5 py-2 text-xs text-ink-secondary hover:text-ink-primary disabled:opacity-50"
            >
              <BellRing className={ringing ? "h-3.5 w-3.5 text-accent-rose" : "h-3.5 w-3.5 text-accent-primary"} />
              <span>{ringing ? "Stop Ringing" : "Ring Phone"}</span>
            </button>
          )}

          {device.connected && (
            <button
              type="button"
              onClick={onDisconnect}
              className="glass-pill rounded-lg px-2.5 py-2 text-xs text-ink-secondary hover:text-ink-primary"
            >
              Disconnect
            </button>
          )}

          <button
            type="button"
            onClick={onOpenQrModal}
            className="glass-pill-active rounded-lg px-3 py-2 text-xs font-medium text-ink-primary"
          >
            TOFU QR
          </button>

          <button
            type="button"
            onClick={() => (detailsOpen ? closeDetails() : setDetailsOpen(true))}
            aria-expanded={detailsOpen}
            className="glass-pill flex items-center gap-1 rounded-lg px-2.5 py-2 text-xs text-ink-secondary hover:text-ink-primary"
          >
            {detailsOpen ? <X className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5 text-accent-primary" />}
            <span>Connection Details</span>
          </button>
        </div>

        {detailsOpen && (
          <div className="glass-panel absolute right-0 top-full z-30 mt-2 w-full max-w-sm p-3">
            <div className="mb-2 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-xs font-semibold text-ink-primary">
                <ShieldCheck className="h-3.5 w-3.5 text-accent-emerald" />
                <span>Connection Details</span>
              </div>
              <button
                type="button"
                onClick={() => setRevealed((v) => !v)}
                aria-label={revealed ? "Hide connection details" : "Reveal connection details"}
                title={revealed ? "Hide details" : "Reveal details"}
                className="glass-close-btn glass-pill flex h-7 w-7 items-center justify-center rounded-lg text-ink-secondary hover:text-ink-primary"
              >
                {revealed ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
              </button>
            </div>
            <dl className="space-y-1.5 text-[11px]">
              <div>
                <dt className="flex items-center gap-1 text-ink-muted">
                  <Radio className="h-3 w-3 text-accent-primary" />
                  <span>Discovery ID</span>
                </dt>
                <dd className="truncate font-mono text-ink-primary">{maskedOr(device.deviceId)}</dd>
              </div>
              <div>
                <dt className="flex items-center gap-1 text-ink-muted">
                  <Wifi className="h-3 w-3 text-accent-primary" />
                  <span>mDNS &amp; Address</span>
                </dt>
                <dd className="truncate font-mono text-ink-primary">
                  {maskedOr(`${device.mdnsService} · ${device.peerAddress}`)}
                </dd>
              </div>
              <div>
                <dt className="flex items-center gap-1 text-ink-muted">
                  <ShieldCheck className="h-3 w-3 text-accent-emerald" />
                  <span>Ed25519 TOFU Fingerprint</span>
                </dt>
                <dd className="break-all font-mono text-ink-primary">
                  {maskedOr(device.certFingerprint)}
                </dd>
              </div>
            </dl>
          </div>
        )}
      </div>
    </section>
  );
}

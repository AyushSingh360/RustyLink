import {
  BatteryCharging,
  BatteryMedium,
  MonitorSmartphone,
  Pause,
  Play,
  Radio,
  ShieldCheck,
  Smartphone,
  Wifi,
} from "lucide-react";
import { truncateDigest } from "../data/mockState";
import type { DeviceHudState } from "../types/sync";

interface DeviceHudProps {
  device: DeviceHudState;
  onTogglePauseSync: () => void;
  onDisconnect: () => void;
  onOpenQrModal: () => void;
  onOpenMirrorModal: () => void;
}

export function DeviceHud({
  device,
  onTogglePauseSync,
  onDisconnect,
  onOpenQrModal,
  onOpenMirrorModal,
}: DeviceHudProps) {
  const batteryBarWidth = `${Math.max(4, Math.min(100, device.batteryPercent))}%`;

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

      {/* mDNS & Ed25519 TOFU Verification Status */}
      <div className="flex min-w-0 flex-wrap items-center justify-between gap-3">
        <div className="glass-item flex min-w-0 max-w-full flex-col gap-0.5 px-3 py-2">
          <div className="flex items-center gap-1.5 text-[11px] text-ink-muted">
            <Radio className="h-3 w-3 shrink-0 text-accent-primary" />
            <span>mDNS Discovery</span>
          </div>
          <div className="truncate font-mono text-[11px] text-ink-primary">
            {device.mdnsService} ({device.peerAddress})
          </div>
        </div>

        <div className="glass-item flex min-w-0 max-w-full flex-col gap-0.5 px-3 py-2">
          <div className="flex items-center gap-1.5 text-[11px] text-ink-muted">
            <ShieldCheck className="h-3 w-3 shrink-0 text-accent-emerald" />
            <span>Ed25519 TOFU Pin</span>
          </div>
          <div className="truncate font-mono text-[11px] text-ink-primary">
            {device.tofuVerified ? "Pinned · " : "Local · "}
            {truncateDigest(device.certFingerprint, 14, 6)}
          </div>
        </div>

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
        </div>
      </div>
    </section>
  );
}

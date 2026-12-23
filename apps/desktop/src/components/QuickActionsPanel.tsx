import {
  CheckCircle2,
  Lock,
  Moon,
  Plus,
  Settings2,
  ShieldAlert,
  Sun,
  Terminal,
  Trash2,
  Volume2,
  VolumeX,
  Zap,
} from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import type {
  CustomQuickAction,
  QuickActionResultEvent,
  QuickActionsConfigSnapshot,
} from "../types/sync";

interface QuickActionsPanelProps {
  config: QuickActionsConfigSnapshot | null;
  lastResult: QuickActionResultEvent | null;
  onRunAction: (actionId: string, intValue?: number) => void;
  onSaveCustomActions: (actions: CustomQuickAction[]) => Promise<void>;
}

function iconFor(iconName: string) {
  switch (iconName) {
    case "lock":
      return <Lock className="h-3.5 w-3.5" />;
    case "moon":
      return <Moon className="h-3.5 w-3.5" />;
    case "volume_off":
      return <VolumeX className="h-3.5 w-3.5" />;
    case "volume_up":
      return <Volume2 className="h-3.5 w-3.5" />;
    case "sun":
      return <Sun className="h-3.5 w-3.5" />;
    default:
      return <Terminal className="h-3.5 w-3.5" />;
  }
}

export function QuickActionsPanel({
  config,
  lastResult,
  onRunAction,
  onSaveCustomActions,
}: QuickActionsPanelProps) {
  const [editorOpen, setEditorOpen] = useState(false);
  const [volumeLevel, setVolumeLevel] = useState(65);
  const [brightnessLevel, setBrightnessLevel] = useState(75);
  const [saving, setSaving] = useState(false);
  const brightnessTimerRef = useRef<number | null>(null);
  const lastSentBrightnessRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (brightnessTimerRef.current !== null) {
        window.clearTimeout(brightnessTimerRef.current);
      }
    };
  }, []);

  const flushBrightness = (val: number) => {
    if (brightnessTimerRef.current !== null) {
      window.clearTimeout(brightnessTimerRef.current);
      brightnessTimerRef.current = null;
    }
    if (lastSentBrightnessRef.current === val) return;
    lastSentBrightnessRef.current = val;
    onRunAction("set_brightness", val);
  };

  const scheduleBrightness = (val: number) => {
    if (brightnessTimerRef.current !== null) {
      window.clearTimeout(brightnessTimerRef.current);
    }
    brightnessTimerRef.current = window.setTimeout(() => {
      flushBrightness(val);
    }, 150);
  };

  const [newId, setNewId] = useState("");
  const [newLabel, setNewLabel] = useState("");
  const [newProgram, setNewProgram] = useState("");
  const [newArgs, setNewArgs] = useState("");
  const [newConfirm, setNewConfirm] = useState(false);

  const customActions = config?.custom_actions ?? [];

  const handleAddCustom = async (e: FormEvent) => {
    e.preventDefault();
    const id = newId.trim();
    const program = newProgram.trim();
    if (!id || !program) return;

    const next: CustomQuickAction[] = [
      ...customActions.filter((a) => a.action_id !== id),
      {
        action_id: id,
        label: newLabel.trim() || id,
        program,
        args: newArgs
          .split(" ")
          .map((s) => s.trim())
          .filter(Boolean),
        requires_confirm: newConfirm,
      },
    ];
    setSaving(true);
    try {
      await onSaveCustomActions(next);
      setNewId("");
      setNewLabel("");
      setNewProgram("");
      setNewArgs("");
      setNewConfirm(false);
    } finally {
      setSaving(false);
    }
  };

  const handleDeleteCustom = async (actionId: string) => {
    setSaving(true);
    try {
      await onSaveCustomActions(customActions.filter((a) => a.action_id !== actionId));
    } finally {
      setSaving(false);
    }
  };

  return (
    <section
      aria-label="PC Quick Actions"
      className="glass-panel relative z-10 flex min-h-0 w-full min-w-0 flex-1 flex-col gap-3 overflow-hidden p-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Zap className="h-4 w-4 text-accent-primary" />
          <h2 className="text-sm font-semibold text-ink-primary">Quick Actions</h2>
        </div>

        <button
          type="button"
          onClick={() => setEditorOpen((v) => !v)}
          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
            editorOpen ? "glass-pill-active text-accent-primary" : "glass-pill text-ink-secondary"
          }`}
        >
          <Settings2 className="h-3 w-3" />
          <span>{editorOpen ? "Hide Allowlist" : "Allowlist Config"}</span>
        </button>
      </div>

      {/* Built-in & Custom Allowlisted Action Tiles */}
      <div className="flex flex-wrap gap-1.5">
        {(config?.builtin_actions ?? [])
          .filter((a) => a.action_id !== "set_volume" && a.action_id !== "set_brightness")
          .map((item) => (
            <button
              key={item.action_id}
              type="button"
              onClick={() => onRunAction(item.action_id)}
              className="glass-pill inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs text-ink-primary"
            >
              {iconFor(item.icon)}
              <span>{item.label}</span>
            </button>
          ))}

        {customActions.map((item) => (
          <button
            key={item.action_id}
            type="button"
            onClick={() => onRunAction(item.action_id)}
            className="glass-pill inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs text-ink-primary"
            title={`${item.program} ${item.args.join(" ")}`.trim()}
          >
            <Terminal className="h-3.5 w-3.5 text-accent-emerald" />
            <span>{item.label}</span>
          </button>
        ))}
      </div>

      {/* Master Volume & Brightness Sliders */}
      <div className="grid w-full min-w-0 grid-cols-1 gap-2 sm:grid-cols-2">
        <div className="glass-item flex w-full min-w-0 items-center gap-2 px-2.5 py-1.5 text-[11px]">
          <Volume2 className="h-3.5 w-3.5 shrink-0 text-accent-primary" />
          <input
            type="range"
            min={0}
            max={100}
            value={volumeLevel}
            aria-label="Master Volume"
            onChange={(e) => {
              const val = Number(e.target.value);
              setVolumeLevel(val);
              onRunAction("set_volume", val);
            }}
            className="h-1.5 w-full min-w-0 flex-1 cursor-pointer accent-sky-400"
          />
          <span className="w-9 shrink-0 text-right font-mono text-ink-muted">
            {volumeLevel}%
          </span>
        </div>

        <div className="glass-item flex w-full min-w-0 items-center gap-2 px-2.5 py-1.5 text-[11px]">
          <Sun className="h-3.5 w-3.5 shrink-0 text-accent-amber" />
          <input
            type="range"
            min={0}
            max={100}
            value={brightnessLevel}
            aria-label="Display Brightness"
            onChange={(e) => {
              const val = Number(e.target.value);
              setBrightnessLevel(val);
              scheduleBrightness(val);
            }}
            onPointerUp={() => flushBrightness(brightnessLevel)}
            onMouseUp={() => flushBrightness(brightnessLevel)}
            onKeyUp={() => flushBrightness(brightnessLevel)}
            className="h-1.5 w-full min-w-0 flex-1 cursor-pointer accent-amber-400"
          />
          <span className="w-9 shrink-0 text-right font-mono text-ink-muted">
            {brightnessLevel}%
          </span>
        </div>
      </div>

      {/* Last Execution Status */}
      {lastResult && (
        <div
          className={`flex w-full min-w-0 items-start gap-1.5 rounded-lg px-2.5 py-1.5 text-[11px] ${
            lastResult.ok
              ? "glass-pill-emerald text-accent-emerald"
              : "glass-pill-amber text-accent-amber"
          }`}
        >
          {lastResult.ok ? (
            <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          ) : (
            <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          )}
          <span className="min-w-0 flex-1 whitespace-normal break-words">
            <strong>{lastResult.action_id}:</strong> {lastResult.message}
          </span>
        </div>
      )}

      {/* Allowlist Editor (%APPDATA%\RustyLink\actions.json) */}
      {editorOpen && (
        <div className="glass-item flex flex-col gap-2 p-3">
          <div className="flex items-center justify-between text-[11px] text-ink-muted">
            <span className="truncate font-mono" title={config?.actions_json_path}>
              {config?.actions_json_path ?? "%APPDATA%\\RustyLink\\actions.json"}
            </span>
          </div>

          {customActions.length > 0 && (
            <div className="flex flex-col gap-1">
              {customActions.map((act) => (
                <div
                  key={act.action_id}
                  className="flex items-center justify-between gap-2 rounded-md border border-glass-subtle px-2 py-1 text-[11px]"
                >
                  <div className="min-w-0 flex-1">
                    <span className="font-semibold text-ink-primary">{act.label}</span>{" "}
                    <span className="font-mono text-ink-muted">({act.action_id})</span>
                    <div className="truncate font-mono text-[10px] text-ink-muted">
                      {act.program} {act.args.join(" ")}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={saving}
                    onClick={() => void handleDeleteCustom(act.action_id)}
                    className="glass-close-btn rounded p-1 text-ink-muted hover:text-accent-rose"
                    title="Remove action"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              ))}
            </div>
          )}

          <form onSubmit={handleAddCustom} className="grid grid-cols-1 gap-1.5 text-xs sm:grid-cols-2">
            <input
              type="text"
              value={newId}
              onChange={(e) => setNewId(e.target.value)}
              placeholder="action_id (e.g. open_code)"
              className="glass-input min-w-0 w-full rounded-md px-2 py-1 text-[11px]"
            />
            <input
              type="text"
              value={newLabel}
              onChange={(e) => setNewLabel(e.target.value)}
              placeholder="Label (e.g. Open VS Code)"
              className="glass-input min-w-0 w-full rounded-md px-2 py-1 text-[11px]"
            />
            <input
              type="text"
              value={newProgram}
              onChange={(e) => setNewProgram(e.target.value)}
              placeholder="Program path (e.g. code.cmd)"
              className="glass-input min-w-0 w-full rounded-md px-2 py-1 text-[11px]"
            />
            <input
              type="text"
              value={newArgs}
              onChange={(e) => setNewArgs(e.target.value)}
              placeholder="Args (space-separated)"
              className="glass-input min-w-0 w-full rounded-md px-2 py-1 text-[11px]"
            />
            <label className="col-span-1 flex items-center gap-1.5 text-[11px] text-ink-secondary">
              <input
                type="checkbox"
                checked={newConfirm}
                onChange={(e) => setNewConfirm(e.target.checked)}
              />
              <span>Require confirm</span>
            </label>
            <button
              type="submit"
              disabled={saving || !newId.trim() || !newProgram.trim()}
              className="glass-pill-active inline-flex items-center justify-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-accent-primary disabled:opacity-50"
            >
              <Plus className="h-3 w-3" />
              <span>Add to Allowlist</span>
            </button>
          </form>
        </div>
      )}
    </section>
  );
}

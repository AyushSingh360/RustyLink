import {
  ArrowLeft,
  Circle,
  MonitorSmartphone,
  RefreshCw,
  Send,
  Square,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  parseAudioPacketHeader,
  requestMirrorKeyframeIpc,
  sendRemoteInputIpc,
  startMirrorAudioIpc,
  startMirrorStreamIpc,
  stopMirrorAudioIpc,
  stopMirrorStreamIpc,
} from "../lib/tauriSync";
import { RemoteInputKindCode } from "../types/sync";

const VIDEO_HEADER_BYTES = 20;
const VIDEO_FLAG_CONFIG = 0x01;
const VIDEO_FLAG_KEYFRAME = 0x02;
const MOVE_THROTTLE_MS = 16;
const AUDIO_CODEC_OPUS = 1;
const AUDIO_CODEC_PCM_I16_LE = 2;
const AUDIO_JITTER_CLAMP_SEC = 0.12;

interface MirrorModalProps {
  open: boolean;
  peerId: string;
  peerName: string;
  connected: boolean;
  onClose: () => void;
}

export function MirrorModal({
  open,
  peerId,
  peerName,
  connected,
  onClose,
}: MirrorModalProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const decoderRef = useRef<VideoDecoder | null>(null);
  const cachedConfigRef = useRef<Uint8Array | null>(null);
  const awaitingKeyframeRef = useRef(true);
  const isDraggingRef = useRef(false);
  const lastMoveTsRef = useRef(0);

  const audioContextRef = useRef<AudioContext | null>(null);
  const audioGainRef = useRef<GainNode | null>(null);
  const audioDecoderRef = useRef<AudioDecoder | null>(null);
  const audioDecoderKeyRef = useRef<string>("");
  const nextPlayTimeRef = useRef(0);
  const lastAudioPtsRef = useRef(0);
  const audioMutedRef = useRef(false);
  const audioVolumeRef = useRef(0.85);
  const audioUnsupportedRef = useRef(false);

  const [streamStatus, setStreamStatus] = useState<string>("Initializing...");
  const [audioStatus, setAudioStatus] = useState<string>("Audio: idle");
  const [audioMuted, setAudioMuted] = useState(false);
  const [audioVolume, setAudioVolume] = useState(0.85);
  const [resolutionLabel, setResolutionLabel] = useState<string>("—");
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [textInput, setTextInput] = useState("");

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  // Keep the WebAudio gain node in sync with mute/volume controls.
  useEffect(() => {
    audioMutedRef.current = audioMuted;
    audioVolumeRef.current = audioVolume;
    const ctx = audioContextRef.current;
    const gain = audioGainRef.current;
    if (ctx && gain) {
      gain.gain.setTargetAtTime(audioMuted ? 0 : audioVolume, ctx.currentTime, 0.01);
    }
  }, [audioMuted, audioVolume]);

  const sendInput = useCallback(
    (
      kind: number,
      opts?: { x?: number; y?: number; scrollDy?: number; pointerId?: number; text?: string }
    ) => {
      if (!connected) return;
      void sendRemoteInputIpc(
        {
          kind,
          x: opts?.x ?? 0,
          y: opts?.y ?? 0,
          scroll_dy: opts?.scrollDy ?? 0,
          pointer_id: opts?.pointerId ?? 0,
          text: opts?.text ?? "",
        },
        peerId || undefined
      ).catch((err) => {
        setErrorMsg(String(err));
      });
    },
    [connected, peerId]
  );

  useEffect(() => {
    if (!open || !connected) return;

    let cancelled = false;
    cachedConfigRef.current = null;
    awaitingKeyframeRef.current = true;
    audioUnsupportedRef.current = false;
    setErrorMsg(null);
    setStreamStatus("Requesting stream...");
    setResolutionLabel("—");
    setAudioStatus("Audio: waiting for frames...");

    const ensureAudioContext = (): AudioContext | null => {
      if (audioContextRef.current) return audioContextRef.current;
      const Ctor =
        window.AudioContext ??
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctor) return null;
      try {
        const ctx = new Ctor();
        const gain = ctx.createGain();
        gain.gain.value = audioMutedRef.current ? 0 : audioVolumeRef.current;
        gain.connect(ctx.destination);
        audioContextRef.current = ctx;
        audioGainRef.current = gain;
        return ctx;
      } catch {
        return null;
      }
    };

    const scheduleAudioBuffer = (
      channels: Float32Array[],
      sampleRate: number,
      ptsUs: number
    ) => {
      if (cancelled || channels.length === 0) return;
      const frames = channels[0]?.length ?? 0;
      if (frames === 0 || sampleRate < 8000 || sampleRate > 192000) return;
      const ctx = ensureAudioContext();
      if (!ctx) {
        setAudioStatus("Audio: WebAudio unavailable");
        return;
      }
      // Drop stale/out-of-order frames when PTS goes backwards.
      if (ptsUs > 0 && lastAudioPtsRef.current > 0 && ptsUs + 20_000 < lastAudioPtsRef.current) {
        return;
      }
      if (ptsUs > lastAudioPtsRef.current) {
        lastAudioPtsRef.current = ptsUs;
      }
      const now = ctx.currentTime;
      let startAt = nextPlayTimeRef.current;
      if (startAt < now + 0.01) startAt = now + 0.02;
      // Jitter clamp: never schedule more than 120 ms ahead; reset schedule on drift.
      if (startAt > now + AUDIO_JITTER_CLAMP_SEC) {
        startAt = now + 0.02;
      }
      try {
        const buffer = ctx.createBuffer(channels.length, frames, sampleRate);
        channels.forEach((channel, idx) => {
          buffer.getChannelData(idx).set(channel);
        });
        const source = ctx.createBufferSource();
        source.buffer = buffer;
        source.connect(audioGainRef.current ?? ctx.destination);
        source.start(startAt);
        nextPlayTimeRef.current = startAt + buffer.duration;
      } catch {
        // Ignore scheduling failures (closed context, etc.)
      }
    };

    const decodePcmFrame = (
      payload: Uint8Array,
      channels: number,
      sampleRate: number,
      ptsUs: number
    ) => {
      const ch = Math.max(1, Math.min(channels, 2));
      const view = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
      const frames = Math.floor(payload.byteLength / 2 / ch);
      if (frames <= 0) return;
      const planes: Float32Array[] = Array.from({ length: ch }, () => new Float32Array(frames));
      for (let i = 0; i < frames; i++) {
        for (let c = 0; c < ch; c++) {
          const sample = view.getInt16((i * ch + c) * 2, true);
          planes[c][i] = sample / 32768;
        }
      }
      scheduleAudioBuffer(planes, sampleRate, ptsUs);
    };

    const handleAudioPacket = (packet: Uint8Array) => {
      if (cancelled) return;
      const header = parseAudioPacketHeader(packet);
      if (!header) return;
      const { codec, channels, sampleRate, ptsUs, payload } = header;

      if (codec === AUDIO_CODEC_PCM_I16_LE) {
        decodePcmFrame(payload, channels, sampleRate, ptsUs);
        setAudioStatus("Audio: live (PCM)");
        return;
      }

      if (codec === AUDIO_CODEC_OPUS) {
        if (typeof AudioDecoder === "undefined") {
          if (!audioUnsupportedRef.current) {
            audioUnsupportedRef.current = true;
            setAudioStatus("Audio: Opus decode unsupported in this WebView");
          }
          return;
        }
        const outChannels = Math.max(1, Math.min(channels, 2));
        const key = `${outChannels}:${sampleRate}`;
        if (audioDecoderRef.current && audioDecoderKeyRef.current !== key) {
          try {
            audioDecoderRef.current.close();
          } catch {
            // Ignore close errors
          }
          audioDecoderRef.current = null;
        }
        if (!audioDecoderRef.current) {
          try {
            const decoder = new AudioDecoder({
              output: (audioData) => {
                try {
                  const planes: Float32Array[] = [];
                  const count = Math.min(audioData.numberOfChannels, 2);
                  for (let c = 0; c < count; c++) {
                    const plane = new Float32Array(audioData.numberOfFrames);
                    audioData.copyTo(plane, { planeIndex: c, format: "f32-planar" });
                    planes.push(plane);
                  }
                  scheduleAudioBuffer(planes, audioData.sampleRate, lastAudioPtsRef.current);
                } catch {
                  // Ignore malformed decoded audio
                } finally {
                  audioData.close();
                }
              },
              error: () => {
                if (!cancelled) setAudioStatus("Audio: decode error");
              },
            });
            decoder.configure({
              codec: "opus",
              sampleRate,
              numberOfChannels: outChannels,
            });
            audioDecoderRef.current = decoder;
            audioDecoderKeyRef.current = key;
          } catch {
            audioUnsupportedRef.current = true;
            setAudioStatus("Audio: Opus decoder unavailable");
            return;
          }
        }
        if (ptsUs > lastAudioPtsRef.current) lastAudioPtsRef.current = ptsUs;
        try {
          audioDecoderRef.current.decode(
            new EncodedAudioChunk({
              type: "key",
              timestamp: ptsUs,
              data: payload,
            })
          );
          setAudioStatus("Audio: live (Opus)");
        } catch {
          setAudioStatus("Audio: decode failed");
        }
      }
    };

    void ensureAudioContext();
    void startMirrorAudioIpc(handleAudioPacket).catch((err) => {
      if (!cancelled) {
        setAudioStatus("Audio: channel error");
        console.warn("Unable to start mirror audio:", err);
      }
    });

    const cleanupAudio = () => {
      void stopMirrorAudioIpc();
      if (audioDecoderRef.current) {
        try {
          if (audioDecoderRef.current.state !== "closed") audioDecoderRef.current.close();
        } catch {
          // Ignore
        }
        audioDecoderRef.current = null;
      }
      audioDecoderKeyRef.current = "";
      if (audioContextRef.current) {
        try {
          void audioContextRef.current.close();
        } catch {
          // Ignore
        }
        audioContextRef.current = null;
      }
      audioGainRef.current = null;
      nextPlayTimeRef.current = 0;
      lastAudioPtsRef.current = 0;
    };

    if (typeof VideoDecoder === "undefined") {
      setErrorMsg("WebCodecs VideoDecoder is not supported in this WebView.");
      setStreamStatus("Unsupported");
      return () => {
        cancelled = true;
        cleanupAudio();
      };
    }

    const decoder = new VideoDecoder({
      output: (frame) => {
        try {
          const canvas = canvasRef.current;
          if (canvas) {
            if (
              canvas.width !== frame.displayWidth ||
              canvas.height !== frame.displayHeight
            ) {
              canvas.width = frame.displayWidth;
              canvas.height = frame.displayHeight;
              setResolutionLabel(`${frame.displayWidth}×${frame.displayHeight}`);
            }
            const ctx = canvas.getContext("2d");
            if (ctx) {
              ctx.drawImage(frame, 0, 0, canvas.width, canvas.height);
            }
          }
          setStreamStatus("Live");
        } finally {
          frame.close();
        }
      },
      error: (err) => {
        if (!cancelled) {
          setErrorMsg(`Decoder error: ${err.message}`);
          awaitingKeyframeRef.current = true;
        }
      },
    });

    try {
      decoder.configure({
        codec: "avc1.42E01E",
        hardwareAcceleration: "prefer-hardware",
        optimizeForLatency: true,
      });
    } catch (err) {
      setErrorMsg(`Failed to configure VideoDecoder: ${String(err)}`);
      decoder.close();
      return () => {
        cancelled = true;
        cleanupAudio();
      };
    }

    decoderRef.current = decoder;

    const handlePacket = (packet: Uint8Array) => {
      if (cancelled || packet.byteLength <= VIDEO_HEADER_BYTES) return;
      const activeDecoder = decoderRef.current;
      if (!activeDecoder || activeDecoder.state !== "configured") return;

      const view = new DataView(packet.buffer, packet.byteOffset, VIDEO_HEADER_BYTES);
      const flags = view.getUint8(1);
      const ptsUs = Number(view.getBigUint64(8, false));
      const payloadLen = view.getUint32(16, false);

      if (VIDEO_HEADER_BYTES + payloadLen > packet.byteLength || payloadLen === 0) {
        return;
      }

      const payload = packet.subarray(VIDEO_HEADER_BYTES, VIDEO_HEADER_BYTES + payloadLen);
      const isConfig = (flags & VIDEO_FLAG_CONFIG) !== 0;
      const isKeyframe = (flags & VIDEO_FLAG_KEYFRAME) !== 0;

      if (isConfig) {
        cachedConfigRef.current = new Uint8Array(payload);
        if (!isKeyframe) {
          return;
        }
      }

      if (isKeyframe) {
        let chunkData = payload;
        if (!isConfig && cachedConfigRef.current) {
          const combined = new Uint8Array(
            cachedConfigRef.current.byteLength + payload.byteLength
          );
          combined.set(cachedConfigRef.current, 0);
          combined.set(payload, cachedConfigRef.current.byteLength);
          chunkData = combined;
        }
        awaitingKeyframeRef.current = false;
        try {
          activeDecoder.decode(
            new EncodedVideoChunk({
              type: "key",
              timestamp: ptsUs,
              data: chunkData,
            })
          );
        } catch (err) {
          setErrorMsg(`Keyframe decode failed: ${String(err)}`);
          awaitingKeyframeRef.current = true;
        }
        return;
      }

      if (awaitingKeyframeRef.current) {
        return;
      }

      try {
        activeDecoder.decode(
          new EncodedVideoChunk({
            type: "delta",
            timestamp: ptsUs,
            data: payload,
          })
        );
      } catch (err) {
        setErrorMsg(`Delta decode failed: ${String(err)}`);
        awaitingKeyframeRef.current = true;
      }
    };

    void startMirrorStreamIpc(handlePacket, {
      peerId: peerId || undefined,
      maxWidth: 1080,
      targetFps: 30,
      bitrateBps: 4_000_000,
      includeAudio: true,
    }).catch((err) => {
      if (!cancelled) {
        setErrorMsg(String(err));
        setStreamStatus("Error");
      }
    });

    return () => {
      cancelled = true;
      cachedConfigRef.current = null;
      awaitingKeyframeRef.current = true;
      void stopMirrorStreamIpc(peerId || undefined);
      if (decoderRef.current && decoderRef.current.state !== "closed") {
        decoderRef.current.close();
      }
      decoderRef.current = null;
      cleanupAudio();
    };
  }, [open, connected, peerId]);

  if (!open) return null;

  const normalizeCoords = (clientX: number, clientY: number) => {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0 };
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return { x: 0, y: 0 };
    const x = Math.min(1, Math.max(0, (clientX - rect.left) / rect.width));
    const y = Math.min(1, Math.max(0, (clientY - rect.top) / rect.height));
    return { x, y };
  };

  const handleToggleMute = () => {
    const ctx = audioContextRef.current;
    if (ctx && ctx.state === "suspended") {
      void ctx.resume();
    }
    setAudioMuted((v) => !v);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    isDraggingRef.current = true;
    const { x, y } = normalizeCoords(e.clientX, e.clientY);
    sendInput(RemoteInputKindCode.TOUCH_DOWN, { x, y, pointerId: e.pointerId });
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!isDraggingRef.current) return;
    const now = performance.now();
    if (now - lastMoveTsRef.current < MOVE_THROTTLE_MS) return;
    lastMoveTsRef.current = now;
    const { x, y } = normalizeCoords(e.clientX, e.clientY);
    sendInput(RemoteInputKindCode.TOUCH_MOVE, { x, y, pointerId: e.pointerId });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!isDraggingRef.current) return;
    isDraggingRef.current = false;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const { x, y } = normalizeCoords(e.clientX, e.clientY);
    sendInput(RemoteInputKindCode.TOUCH_UP, { x, y, pointerId: e.pointerId });
  };

  const handleWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    const { x, y } = normalizeCoords(e.clientX, e.clientY);
    const scrollDy = -e.deltaY / 100;
    sendInput(RemoteInputKindCode.SCROLL, { x, y, scrollDy });
  };

  const handleSendText = (e: React.FormEvent) => {
    e.preventDefault();
    if (!textInput) return;
    sendInput(RemoteInputKindCode.TEXT_COMMIT, { text: textInput });
    setTextInput("");
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="mirror-modal-title"
      onClick={onClose}
      className="glass-modal-backdrop fixed inset-0 z-50 flex items-center justify-center p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="glass-modal flex max-h-[92vh] w-full max-w-3xl flex-col gap-3 p-4"
      >
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <MonitorSmartphone className="h-5 w-5 text-accent-primary" />
            <div>
              <h2 id="mirror-modal-title" className="text-sm font-semibold text-ink-primary">
                Screen Mirror — {peerName}
              </h2>
              <p className="text-[11px] text-ink-muted">
                {streamStatus} · {resolutionLabel} · H.264 Hardware WebCodecs · {audioStatus}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void requestMirrorKeyframeIpc(peerId || undefined)}
              className="glass-pill flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-xs text-ink-secondary hover:text-ink-primary"
              title="Request Keyframe"
            >
              <RefreshCw className="h-3.5 w-3.5 text-accent-primary" />
              <span>Keyframe</span>
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label="Close Mirror"
              className="glass-close-btn glass-pill flex h-8 w-8 items-center justify-center rounded-lg text-ink-secondary hover:text-ink-primary"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {errorMsg && (
          <div className="glass-panel border-accent-rose/40 px-3 py-2 text-xs text-accent-rose">
            {errorMsg}
          </div>
        )}

        <div className="glass-panel flex min-h-0 flex-1 items-center justify-center overflow-hidden p-2">
          <canvas
            ref={canvasRef}
            onPointerDown={handlePointerDown}
            onPointerMove={handlePointerMove}
            onPointerUp={handlePointerUp}
            onPointerCancel={handlePointerUp}
            onWheel={handleWheel}
            className="max-h-[62vh] max-w-full cursor-crosshair touch-none rounded-lg"
          />
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => sendInput(RemoteInputKindCode.KEY_BACK)}
              className="glass-pill flex items-center gap-1 rounded-lg px-3 py-1.5 text-xs text-ink-secondary hover:text-ink-primary"
            >
              <ArrowLeft className="h-3.5 w-3.5" />
              <span>Back</span>
            </button>
            <button
              type="button"
              onClick={() => sendInput(RemoteInputKindCode.KEY_HOME)}
              className="glass-pill flex items-center gap-1 rounded-lg px-3 py-1.5 text-xs text-ink-secondary hover:text-ink-primary"
            >
              <Circle className="h-3 w-3" />
              <span>Home</span>
            </button>
            <button
              type="button"
              onClick={() => sendInput(RemoteInputKindCode.KEY_RECENTS)}
              className="glass-pill flex items-center gap-1 rounded-lg px-3 py-1.5 text-xs text-ink-secondary hover:text-ink-primary"
            >
              <Square className="h-3 w-3" />
              <span>Recents</span>
            </button>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handleToggleMute}
              aria-label={audioMuted ? "Unmute audio" : "Mute audio"}
              title={audioMuted ? "Unmute audio" : "Mute audio"}
              className="glass-pill flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs text-ink-secondary hover:text-ink-primary"
            >
              {audioMuted ? (
                <VolumeX className="h-3.5 w-3.5 text-accent-rose" />
              ) : (
                <Volume2 className="h-3.5 w-3.5 text-accent-emerald" />
              )}
              <span>{audioMuted ? "Muted" : "Audio"}</span>
            </button>
            <input
              type="range"
              min={0}
              max={1}
              step={0.01}
              value={audioVolume}
              onChange={(e) => {
                const value = Number(e.target.value);
                setAudioVolume(value);
                if (audioMuted && value > 0) setAudioMuted(false);
              }}
              aria-label="Audio volume"
              className="h-1 w-20 cursor-pointer accent-sky-400"
            />
          </div>

          <form onSubmit={handleSendText} className="flex min-w-[220px] flex-1 items-center gap-1.5">
            <input
              type="text"
              value={textInput}
              onChange={(e) => setTextInput(e.target.value)}
              placeholder="Send text to phone..."
              className="glass-input min-w-0 flex-1 rounded-lg px-3 py-1.5 text-xs placeholder:text-ink-muted"
            />
            <button
              type="submit"
              disabled={!textInput}
              className="glass-pill-active flex items-center gap-1 rounded-lg px-3 py-1.5 text-xs font-medium text-ink-primary disabled:opacity-45"
            >
              <Send className="h-3.5 w-3.5 text-accent-primary" />
              <span>Send</span>
            </button>
          </form>
        </div>
      </div>
    </div>
  );
}

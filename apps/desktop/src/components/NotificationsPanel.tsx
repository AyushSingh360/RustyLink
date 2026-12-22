import { Bell, CheckCircle2, CornerDownLeft, Send, X } from "lucide-react";
import { useState, type FormEvent } from "react";
import type { SyncNotification } from "../types/sync";

interface NotificationsPanelProps {
  notifications: SyncNotification[];
  onSendReply: (notificationId: string, replyText: string) => void;
  onDismiss: (notificationId: string) => void;
  onSimulateIncoming: () => void;
}

export function NotificationsPanel({
  notifications,
  onSendReply,
  onDismiss,
  onSimulateIncoming,
}: NotificationsPanelProps) {
  const [replyOpenId, setReplyOpenId] = useState<string | null>(null);
  const [draftById, setDraftById] = useState<Record<string, string>>({});

  const handleSubmit = (event: FormEvent, notificationId: string) => {
    event.preventDefault();
    const text = (draftById[notificationId] ?? "").trim();
    if (!text) return;
    onSendReply(notificationId, text);
    setDraftById((prev) => ({ ...prev, [notificationId]: "" }));
    setReplyOpenId(null);
  };

  return (
    <section
      aria-label="Phone Notifications"
      className="glass-panel relative z-10 flex min-h-0 flex-1 flex-col p-4"
    >
      <div className="mb-3 flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Bell className="h-4 w-4 text-accent-primary" />
          <h2 className="text-sm font-semibold text-ink-primary">Notifications</h2>
          <span className="glass-pill rounded-full px-2 py-0.5 text-[11px] text-ink-secondary">
            {notifications.length}
          </span>
        </div>

        <button
          type="button"
          onClick={onSimulateIncoming}
          className="glass-pill rounded-lg px-2.5 py-1 text-[11px] font-medium text-ink-secondary hover:text-ink-primary"
        >
          + Mock Alert
        </button>
      </div>

      {/* Scroll list intentionally uses .glass-item without nested backdrop-filter */}
      <div className="glass-scroll flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto pr-1">
        {notifications.length === 0 ? (
          <div className="glass-item flex flex-1 flex-col items-center justify-center p-6 text-center">
            <Bell className="mb-2 h-5 w-5 text-ink-muted" />
            <p className="text-xs font-medium text-ink-secondary">
              No unread phone notifications
            </p>
            <p className="mt-1 text-[11px] text-ink-muted">
              Incoming RemoteInput alerts over QUIC stream 0x01 appear here.
            </p>
          </div>
        ) : (
          notifications.map((item) => {
            const isReplying = replyOpenId === item.notification_id;
            const draft = draftById[item.notification_id] ?? "";

            return (
              <article key={item.notification_id} className="glass-item p-3">
                <div className="flex items-start justify-between gap-2.5">
                  <div className="flex min-w-0 items-start gap-2.5">
                    <div className="glass-pill flex h-8 w-8 shrink-0 items-center justify-center rounded-lg font-mono text-[11px] font-semibold text-accent-primary">
                      {item.monogram}
                    </div>
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs font-semibold text-ink-primary">
                          {item.title}
                        </span>
                        <span className="text-[11px] text-ink-muted">
                          {item.app_name} · {item.timestampLabel}
                        </span>
                      </div>
                      <p className="mt-1 text-xs leading-relaxed text-ink-secondary">
                        {item.body}
                      </p>
                    </div>
                  </div>

                  <button
                    type="button"
                    onClick={() => onDismiss(item.notification_id)}
                    aria-label={`Dismiss notification from ${item.title}`}
                    className="rounded-md p-1 text-ink-muted transition-colors hover:text-ink-primary"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>

                {item.replySent && (
                  <div className="mt-2.5 flex items-center gap-1.5 text-[11px] text-accent-emerald">
                    <CheckCircle2 className="h-3.5 w-3.5 shrink-0" />
                    <span className="truncate">
                      Sent RemoteInput reply: &ldquo;{item.replySent}&rdquo;
                    </span>
                  </div>
                )}

                {item.can_reply && !item.replySent && (
                  <div className="mt-2.5">
                    {!isReplying ? (
                      <button
                        type="button"
                        onClick={() => setReplyOpenId(item.notification_id)}
                        className="glass-pill inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11px] font-medium text-ink-secondary hover:text-ink-primary"
                      >
                        <CornerDownLeft className="h-3 w-3 text-accent-primary" />
                        <span>Inline Reply</span>
                      </button>
                    ) : (
                      <form
                        onSubmit={(e) => handleSubmit(e, item.notification_id)}
                        className="flex items-center gap-2"
                      >
                        <input
                          type="text"
                          value={draft}
                          onChange={(e) =>
                            setDraftById((prev) => ({
                              ...prev,
                              [item.notification_id]: e.target.value,
                            }))
                          }
                          placeholder={`Reply to ${item.title}...`}
                          autoFocus
                          className="glass-input min-w-0 flex-1 rounded-lg px-2.5 py-1.5 text-xs placeholder:text-ink-muted"
                        />
                        <button
                          type="submit"
                          className="glass-pill-active inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs font-medium text-ink-primary"
                        >
                          <Send className="h-3 w-3" />
                          <span>Send</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => setReplyOpenId(null)}
                          className="glass-pill rounded-lg px-2 py-1.5 text-xs text-ink-secondary"
                        >
                          Cancel
                        </button>
                      </form>
                    )}
                  </div>
                )}
              </article>
            );
          })
        )}
      </div>
    </section>
  );
}

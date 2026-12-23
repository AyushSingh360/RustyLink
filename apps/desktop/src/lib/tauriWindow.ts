import { getCurrentWindow } from "@tauri-apps/api/window";

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function minimizeAppWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await getCurrentWindow().minimize();
  } catch (err) {
    console.warn("Unable to minimize window:", err);
  }
}

export async function toggleMaximizeAppWindow(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    const appWindow = getCurrentWindow();
    await appWindow.toggleMaximize();
    return await appWindow.isMaximized();
  } catch (err) {
    console.warn("Unable to toggle maximize:", err);
    return false;
  }
}

export async function queryIsMaximized(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    return await getCurrentWindow().isMaximized();
  } catch {
    return false;
  }
}

export async function subscribeToWindowResized(
  onResized: (isMaximized: boolean) => void
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  try {
    const appWindow = getCurrentWindow();
    const unlisten = await appWindow.onResized(() => {
      void appWindow
        .isMaximized()
        .then(onResized)
        .catch(() => {});
    });
    return unlisten;
  } catch {
    return () => {};
  }
}

export async function closeAppWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await getCurrentWindow().close();
  } catch (err) {
    console.warn("Unable to close window:", err);
  }
}

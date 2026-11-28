// Pictures handed to the app by something other than its own buttons. They open
// at once if nothing would be lost; otherwise the user is asked first.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

const panel = document.getElementById('incoming') as HTMLElement;
const text = document.getElementById('incoming-text') as HTMLElement;
const open = document.getElementById('incoming-open') as HTMLButtonElement;
const ignore = document.getElementById('incoming-ignore') as HTMLButtonElement;
const overlay = document.getElementById('drop') as HTMLElement;

export interface Host {
  /** Whether a job or a dialog is in the way. */
  busy: () => boolean;
  /** Whether opening something else would throw work away. */
  unsaved: () => boolean;
  /** Opens what is waiting. */
  open: () => Promise<void>;
  fail: (error: unknown) => void;
}

/** Returns what to call whenever the app may have become less busy. */
export function watchIncoming(host: Host): () => void {
  let asking = false;

  /** Opens or asks about what is waiting. `arrived` is set for a new delivery. */
  async function look(arrived = false) {
    try {
      const count = await invoke<number>('waiting');
      if (count === 0) {
        panel.hidden = true;
        asking = false;
        return;
      }
      // Once asked, only the user's answer opens it.
      asking ||= arrived && (host.busy() || host.unsaved());
      if (!asking && !host.busy() && !host.unsaved()) {
        panel.hidden = true;
        await host.open();
        return;
      }
      asking = true;
      text.textContent = `Something new is waiting to be opened.${
        host.unsaved() ? ' Opening it discards the result you have not saved.' : ''
      }`;
      open.disabled = host.busy();
      panel.hidden = false;
    } catch (error) {
      host.fail(error);
    }
  }

  open.addEventListener('click', async () => {
    asking = false;
    panel.hidden = true;
    await host.open();
  });
  ignore.addEventListener('click', async () => {
    asking = false;
    panel.hidden = true;
    await invoke('dismiss_incoming').catch(host.fail);
  });

  void listen('incoming', () => look(true));
  // Android: collect what other apps shared, when told of it, on coming back
  // to the app, and at the start.
  const collect = () => invoke('collect_shared').catch(host.fail);
  window.addEventListener('eyerobot-shared', collect);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void collect();
  });
  void collect();
  // Closing a dialog may leave the app free.
  window.addEventListener('popstate', () => setTimeout(look));
  // The desktop reports files being dragged over the window.
  void listen('tauri://drag-enter', () => (overlay.hidden = false));
  void listen('tauri://drag-leave', () => (overlay.hidden = true));
  void listen('tauri://drag-drop', () => (overlay.hidden = true));
  // Some may have been waiting since before the page was ready.
  void look();

  return () => void look();
}

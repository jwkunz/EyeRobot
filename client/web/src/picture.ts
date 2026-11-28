// A picture on the page that shows its edits live, zooms when tapped and shows
// the unedited version while pressed.
import { invoke } from '@tauri-apps/api/core';

import { Editor, type Edits } from './editor';
import { openViewer } from './viewer';

/** How long a press lasts before it means "compare". */
const HOLD = 350;

export class Picture {
  readonly editor: Editor;
  private readonly image: HTMLImageElement;
  /** The unedited preview, and the one with the current edits. */
  private plain = '';
  private edited = '';
  private wanted = 0;
  private drawing = false;

  constructor(
    private readonly stage: 'before' | 'after',
    image: HTMLImageElement,
    editorParent: HTMLElement,
    title: string,
    private readonly caption: string,
    changed: () => void,
    private readonly fail: (error: unknown) => void,
  ) {
    this.image = image;
    this.editor = new Editor(
      editorParent,
      title,
      () => {
        changed();
        void this.draw();
      },
      (edits) => this.render(edits, false),
    );
    this.listen(image.parentElement!);
  }

  /** A new unedited picture. The editor keeps its settings. */
  set(plain: string) {
    this.plain = this.edited = plain;
    this.image.src = plain;
    if (this.editor.active) void this.draw();
  }

  private render(edits: Edits, large: boolean): Promise<string> {
    return invoke<string>('preview', { stage: this.stage, edits, large });
  }

  /** Redraws with the latest edits; changes made meanwhile are drawn next. */
  private async draw() {
    this.wanted += 1;
    if (this.drawing) return;
    this.drawing = true;
    try {
      for (let drawn = 0; drawn !== this.wanted; ) {
        drawn = this.wanted;
        this.edited = this.editor.active
          ? await this.render({ ...this.editor.edits }, false)
          : this.plain;
        this.image.src = this.edited;
      }
    } catch (error) {
      this.fail(error);
    }
    this.drawing = false;
  }

  private listen(target: HTMLElement) {
    let timer = 0;
    let held = false;
    const release = () => {
      clearTimeout(timer);
      if (held) this.image.src = this.edited;
    };
    target.addEventListener('pointerdown', () => {
      held = false;
      if (!this.editor.active) return;
      timer = window.setTimeout(() => {
        held = true;
        this.image.src = this.plain;
      }, HOLD);
    });
    target.addEventListener('pointerup', release);
    target.addEventListener('pointercancel', release);
    target.addEventListener('pointerleave', release);
    target.addEventListener('contextmenu', (event) => event.preventDefault());
    target.addEventListener('click', async () => {
      if (held) return;
      try {
        // Always ask for the large version, which also carries the edits.
        const large = await this.render({ ...this.editor.edits }, true);
        await openViewer(large, this.caption);
      } catch (error) {
        this.fail(error);
      }
    });
  }
}

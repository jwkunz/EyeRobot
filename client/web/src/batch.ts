// The list of a batch: what is waiting, and how each picture went.
export interface News {
  index: number;
  state: 'working' | 'saved' | 'failed' | 'cancelled';
  detail: string;
}

export interface Summary {
  saved: number;
  failed: number;
  cancelled: number;
}

const panel = document.getElementById('batch') as HTMLDivElement;
const list = document.getElementById('batch-list') as HTMLOListElement;
const heading = document.getElementById('batch-summary') as HTMLElement;

const SAYS = { working: 'Working…', saved: 'Saved ✓', failed: 'Failed', cancelled: 'Not done' };

/** A path as shown to the user: Android's storage folder says nothing. */
export const place = (path: string) => path.split('/storage/emulated/0/').join('');

export class Batch {
  private current = 0;

  constructor(readonly names: string[]) {
    this.clear();
    panel.hidden = false;
  }

  /** "Picture 2 of 5", for the progress panel. */
  get position(): string {
    return `Picture ${this.current + 1} of ${this.names.length}`;
  }

  /** Everything waiting again. */
  clear() {
    heading.textContent =
      `${this.names.length} pictures. Each result is saved to Pictures/EyeRobot as it ` +
      'finishes, in the format of its original. Adjustments are not applied to a batch.';
    list.replaceChildren(
      ...this.names.map((name) => {
        const row = document.createElement('li');
        const title = document.createElement('span');
        title.textContent = name;
        row.append(title, document.createElement('small'));
        return row;
      }),
    );
  }

  tell({ index, state, detail }: News) {
    const row = list.children[index] as HTMLElement | undefined;
    if (!row) return;
    this.current = index;
    row.dataset.state = state;
    row.querySelector('small')!.textContent = detail
      ? `${SAYS[state]}: ${place(detail)}`
      : SAYS[state];
    if (state === 'working') row.scrollIntoView({ block: 'nearest' });
  }

  finish({ saved, failed, cancelled }: Summary) {
    heading.textContent = [
      `${saved} saved to Pictures/EyeRobot`,
      ...(failed ? [`${failed} failed`] : []),
      ...(cancelled ? [`${cancelled} not done`] : []),
    ].join(', ');
  }

  static hide() {
    panel.hidden = true;
  }
}

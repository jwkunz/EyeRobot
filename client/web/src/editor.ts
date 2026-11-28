// The adjustment tools, used once before enhancing and once after. They only
// collect a recipe; the engine applies it, to a small copy for the screen and to
// the full picture when saving.
import { cropPicture } from './crop';

export interface Crop {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface Edits {
  rotate: number;
  flip_h: boolean;
  flip_v: boolean;
  crop: Crop | null;
  exposure: number;
  contrast: number;
  saturation: number;
  warmth: number;
  filter: string;
  strength: number;
  sharpen: number;
  noise: number;
}

export function noEdits(): Edits {
  return {
    rotate: 0,
    flip_h: false,
    flip_v: false,
    crop: null,
    exposure: 0,
    contrast: 0,
    saturation: 0,
    warmth: 0,
    filter: 'none',
    strength: 1,
    sharpen: 0,
    noise: 0,
  };
}

type Slider = 'exposure' | 'contrast' | 'saturation' | 'warmth' | 'strength' | 'sharpen' | 'noise';

const FILTERS: [string, string][] = [
  ['none', 'None'],
  ['mono', 'B&W'],
  ['noir', 'Noir'],
  ['sepia', 'Sepia'],
  ['vintage', 'Vintage'],
  ['vivid', 'Vivid'],
  ['fade', 'Fade'],
  ['warm', 'Warm'],
  ['cool', 'Cool'],
  ['vignette', 'Vignette'],
];

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = '',
  text = '',
): HTMLElementTagNameMap[K] {
  const made = document.createElement(tag);
  made.className = className;
  made.textContent = text;
  return made;
}

function button(text: string, action: () => void, className = ''): HTMLButtonElement {
  const made = element('button', className, text);
  made.type = 'button';
  made.addEventListener('click', action);
  return made;
}

export class Editor {
  edits = noEdits();
  private readonly sliders = new Map<Slider, { input: HTMLInputElement; value: HTMLElement }>();
  private readonly chips = new Map<string, HTMLButtonElement>();
  private readonly box = element('details', 'editor');
  private readonly body = element('fieldset');
  private readonly badge = element('span', 'badge', 'on');
  private cropButton!: HTMLButtonElement;

  /**
   * `changed` runs after every adjustment. `uncropped` returns the picture with
   * the given edits for choosing a crop on.
   */
  constructor(
    parent: HTMLElement,
    title: string,
    private readonly changed: () => void,
    private readonly uncropped: (edits: Edits) => Promise<string>,
  ) {
    const heading = element('summary', '', title);
    heading.append(this.badge);
    const tabs = element('div', 'tabs');
    const pages: HTMLElement[] = [];
    const page = (name: string, ...content: HTMLElement[]) => {
      const sheet = element('div', 'page');
      sheet.append(...content);
      const tab = button(name, () => {
        pages.forEach((p) => (p.hidden = p !== sheet));
        [...tabs.children].forEach((t) => t.classList.toggle('active', t === tab));
      });
      sheet.hidden = pages.length > 0;
      tab.classList.toggle('active', pages.length === 0);
      pages.push(sheet);
      tabs.append(tab);
    };

    page('Shape', this.shapeTools());
    page(
      'Light',
      this.slider('exposure', 'Exposure', -1),
      this.slider('contrast', 'Contrast', -1),
      this.slider('saturation', 'Saturation', -1),
      this.slider('warmth', 'Warmth', -1),
    );
    const filters = element('div', 'chips');
    for (const [id, name] of FILTERS) {
      const chip = button(name, () => this.change({ filter: id }));
      this.chips.set(id, chip);
      filters.append(chip);
    }
    page('Filters', filters, this.slider('strength', 'Strength', 0));
    page(
      'Detail',
      this.slider('sharpen', 'Sharpen', 0),
      this.slider('noise', 'Noise reduction', 0),
    );

    this.body.append(
      tabs,
      ...pages,
      button('Reset all', () => this.reset(true), 'wide'),
      element('p', 'muted', 'Press and hold the picture to compare without these edits.'),
    );
    this.box.append(heading, this.body);
    parent.append(this.box);
    this.show();
  }

  /** Whether anything differs from the untouched picture. */
  get active(): boolean {
    const e = this.edits;
    return (
      e.rotate !== 0 ||
      e.flip_h ||
      e.flip_v ||
      e.crop !== null ||
      [e.exposure, e.contrast, e.saturation, e.warmth, e.sharpen, e.noise].some((v) => v !== 0) ||
      (e.filter !== 'none' && e.strength > 0)
    );
  }

  set disabled(off: boolean) {
    this.body.disabled = off;
  }

  reset(notify = false) {
    this.edits = noEdits();
    this.show();
    if (notify) this.changed();
  }

  private change(part: Partial<Edits>) {
    Object.assign(this.edits, part);
    this.show();
    this.changed();
  }

  /** Brings the controls in line with the recipe. */
  private show() {
    for (const [name, { input, value }] of this.sliders) {
      input.value = String(this.edits[name]);
      value.textContent = String(Math.round(this.edits[name] * 100));
    }
    for (const [id, chip] of this.chips) {
      chip.classList.toggle('active', id === this.edits.filter);
    }
    this.cropButton.textContent = this.edits.crop ? 'Crop ✓' : 'Crop';
    this.badge.hidden = !this.active;
  }

  private slider(name: Slider, label: string, low: number): HTMLElement {
    const row = element('div', 'slider');
    const head = element('div', 'split');
    // Tapping the number puts the slider back.
    const value = button('', () => this.change({ [name]: noEdits()[name] }), 'value');
    value.title = 'Reset';
    head.append(element('span', '', label), value);
    const input = element('input');
    input.type = 'range';
    input.min = String(low);
    input.max = '1';
    input.step = '0.05';
    input.setAttribute('aria-label', label);
    input.addEventListener('input', () => this.change({ [name]: Number(input.value) }));
    this.sliders.set(name, { input, value });
    row.append(head, input);
    return row;
  }

  private shapeTools(): HTMLElement {
    const tools = element('div', 'tools');
    // The engine turns first and flips second. Turning what is on screen
    // therefore swaps the two flips, and carries the crop round with it.
    const turn = (clockwise: boolean) => {
      const { rotate, flip_h, flip_v, crop } = this.edits;
      this.change({
        rotate: (rotate + (clockwise ? 1 : 3)) % 4,
        flip_h: flip_v,
        flip_v: flip_h,
        crop:
          crop &&
          (clockwise
            ? { x: 1 - crop.y - crop.height, y: crop.x, width: crop.height, height: crop.width }
            : { x: crop.y, y: 1 - crop.x - crop.width, width: crop.height, height: crop.width }),
      });
    };
    const flip = (horizontal: boolean) => {
      const { flip_h, flip_v, crop } = this.edits;
      this.change({
        flip_h: horizontal ? !flip_h : flip_h,
        flip_v: horizontal ? flip_v : !flip_v,
        crop:
          crop &&
          (horizontal
            ? { ...crop, x: 1 - crop.x - crop.width }
            : { ...crop, y: 1 - crop.y - crop.height }),
      });
    };
    this.cropButton = button('Crop', async () => {
      const picture = await this.uncropped({ ...this.edits, crop: null });
      const chosen = await cropPicture(picture, this.edits.crop);
      if (chosen !== undefined) this.change({ crop: chosen });
    });
    tools.append(
      button('⟲ Left', () => turn(false)),
      button('⟳ Right', () => turn(true)),
      button('⇋ Mirror', () => flip(true)),
      button('⥯ Flip', () => flip(false)),
      this.cropButton,
    );
    return tools;
  }
}

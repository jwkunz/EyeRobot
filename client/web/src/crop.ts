// Full-screen choice of a part of a picture: the part to keep, with corners that
// can be dragged, or the spot to preview, a box of fixed size.
import type { Crop } from './editor';

const screen = document.getElementById('cropper') as HTMLDivElement;
const frame = document.getElementById('crop-frame') as HTMLDivElement;
const image = document.getElementById('crop-image') as HTMLImageElement;
const box = document.getElementById('crop-box') as HTMLDivElement;
const use = document.getElementById('crop-use') as HTMLButtonElement;

/** The smallest crop, as a share of each side. */
const SMALLEST = 0.05;
const WHOLE: Crop = { x: 0, y: 0, width: 1, height: 1 };

let area: Crop = { ...WHOLE };
let finish: ((result: Crop | null | undefined) => void) | null = null;
let drag: { pointer: number; edge: string; x: number; y: number; from: Crop } | null = null;
/** Whether a spot is being chosen rather than a crop. */
let spot = false;

const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high);

function draw() {
  box.style.left = `${area.x * 100}%`;
  box.style.top = `${area.y * 100}%`;
  box.style.width = `${area.width * 100}%`;
  box.style.height = `${area.height * 100}%`;
}

async function choose(source: string, from: Crop): Promise<Crop | null | undefined> {
  image.src = source;
  area = { ...from };
  screen.classList.toggle('spot', spot);
  use.textContent = spot ? 'Preview' : 'Use';
  screen.hidden = false;
  document.body.classList.add('viewing');
  history.pushState({ cropper: true }, '');
  draw();
  const result = await new Promise<Crop | null | undefined>((resolve) => (finish = resolve));
  screen.hidden = true;
  document.body.classList.remove('viewing');
  return result;
}

/**
 * Resolves to the chosen area, to null for the whole picture, or to undefined if
 * cancelled.
 */
export function cropPicture(
  source: string,
  current: Crop | null,
): Promise<Crop | null | undefined> {
  spot = false;
  return choose(source, current ?? { x: 0.08, y: 0.08, width: 0.84, height: 0.84 });
}

/**
 * Lets the user place a box of the given size, as fractions of the picture.
 * Resolves to the middle of the box, or to undefined if cancelled.
 */
export async function chooseSpot(
  source: string,
  width: number,
  height: number,
): Promise<{ x: number; y: number } | undefined> {
  spot = true;
  const chosen = await choose(source, {
    x: (1 - width) / 2,
    y: (1 - height) / 2,
    width,
    height,
  });
  return chosen ? { x: chosen.x + width / 2, y: chosen.y + height / 2 } : undefined;
}

function close(result: Crop | null | undefined) {
  const done = finish;
  finish = null;
  done?.(result);
}

/** Leaves by going back, so that the phone's back button works the same way. */
function leave(result: Crop | null | undefined) {
  close(result);
  history.back();
}

window.addEventListener('popstate', () => close(undefined));
document.getElementById('crop-cancel')!.addEventListener('click', () => leave(undefined));
document.getElementById('crop-whole')!.addEventListener('click', () => leave(null));
document.getElementById('crop-use')!.addEventListener('click', () => {
  const whole = !spot && area.width > 0.999 && area.height > 0.999;
  leave(whole ? null : { ...area });
});

frame.addEventListener('pointerdown', (event) => {
  event.preventDefault();
  const onBox = box.contains(event.target as Node);
  // A crop is dragged by its box; a spot can also be put down anywhere.
  if (!onBox && !spot) return;
  if (!onBox) {
    const size = frame.getBoundingClientRect();
    const at = (event.clientX - size.left) / size.width;
    const down = (event.clientY - size.top) / size.height;
    area.x = clamp(at - area.width / 2, 0, 1 - area.width);
    area.y = clamp(down - area.height / 2, 0, 1 - area.height);
    draw();
  }
  frame.setPointerCapture(event.pointerId);
  const edge = spot ? 'move' : ((event.target as HTMLElement).dataset.edge ?? 'move');
  drag = { pointer: event.pointerId, edge, x: event.clientX, y: event.clientY, from: { ...area } };
});

frame.addEventListener('pointermove', (event) => {
  if (!drag || drag.pointer !== event.pointerId) return;
  const size = frame.getBoundingClientRect();
  const dx = (event.clientX - drag.x) / size.width;
  const dy = (event.clientY - drag.y) / size.height;
  const { from, edge } = drag;
  if (edge === 'move') {
    area.x = clamp(from.x + dx, 0, 1 - from.width);
    area.y = clamp(from.y + dy, 0, 1 - from.height);
  } else {
    // Each corner moves two sides; the opposite ones stay.
    let left = from.x;
    let top = from.y;
    let right = from.x + from.width;
    let bottom = from.y + from.height;
    if (edge.includes('w')) left = clamp(left + dx, 0, right - SMALLEST);
    if (edge.includes('e')) right = clamp(right + dx, left + SMALLEST, 1);
    if (edge.includes('n')) top = clamp(top + dy, 0, bottom - SMALLEST);
    if (edge.includes('s')) bottom = clamp(bottom + dy, top + SMALLEST, 1);
    area = {
      x: left,
      y: top,
      width: Math.min(right - left, 1 - left),
      height: Math.min(bottom - top, 1 - top),
    };
  }
  draw();
});

const release = () => (drag = null);
frame.addEventListener('pointerup', release);
frame.addEventListener('pointercancel', release);

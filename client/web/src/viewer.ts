// A full-screen picture that can be zoomed and moved with fingers or a mouse.
// Given a second picture, it compares the two: the earlier one left of a divider
// that can be dragged across, the later one right of it, zoomed and moved as one.

const viewer = document.getElementById('viewer') as HTMLDivElement;
const image = document.getElementById('zoomed') as HTMLImageElement;
const title = document.getElementById('viewer-title') as HTMLElement;
const close = document.getElementById('close') as HTMLButtonElement;
const earlier = document.getElementById('zoomed-before') as HTMLImageElement;
const under = document.getElementById('under') as HTMLDivElement;
const divider = document.getElementById('divider') as HTMLDivElement;
const hint = document.getElementById('hint') as HTMLElement;
const sides = ['side-before', 'side-after'].map((id) => document.getElementById(id)!);

const HINT = 'Pinch or scroll to zoom · drag to move · double-tap to jump';

/** Where the divider stands, as a share of the screen's width. */
let split = 0.5;
/** The pointer dragging the divider, if one is. */
let sliding: number | null = null;

/** Zoom relative to "fits the screen", and the picture's top left corner. */
let zoom = 1;
let x = 0;
let y = 0;
/** Size of the picture when it fits the screen, and that as a share of full size. */
let width = 0;
let height = 0;
let fit = 1;

const fingers = new Map<number, { x: number; y: number }>();
let lastTap = 0;
let travelled = 0;

const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high);
/** Far enough to see single pixels of the picture clearly. */
const limit = () => Math.max(8, 4 / fit);

function place() {
  const w = width * zoom;
  const h = height * zoom;
  // Centre what is smaller than the screen; never drag a larger side off it.
  x = w <= viewer.clientWidth ? (viewer.clientWidth - w) / 2 : clamp(x, viewer.clientWidth - w, 0);
  y =
    h <= viewer.clientHeight
      ? (viewer.clientHeight - h) / 2
      : clamp(y, viewer.clientHeight - h, 0);
  image.style.transform = earlier.style.transform = `translate(${x}px, ${y}px) scale(${zoom})`;
}

function divide(to: number) {
  split = clamp(to, 0, 1);
  const percent = split * 100;
  under.style.clipPath = `inset(0 ${100 - percent}% 0 0)`;
  divider.style.left = `${percent}%`;
  divider.setAttribute('aria-valuenow', String(Math.round(percent)));
}

/** Changes the zoom while the point (px, py) of the screen stays put. */
function zoomAt(px: number, py: number, to: number) {
  const next = clamp(to, 1, limit());
  x = px - ((px - x) * next) / zoom;
  y = py - ((py - y) * next) / zoom;
  zoom = next;
  place();
}

function reset() {
  fit = Math.min(
    viewer.clientWidth / image.naturalWidth,
    viewer.clientHeight / image.naturalHeight,
  );
  width = image.naturalWidth * fit;
  height = image.naturalHeight * fit;
  // The earlier picture is stretched over the same space.
  image.style.width = earlier.style.width = `${width}px`;
  image.style.height = earlier.style.height = `${height}px`;
  zoom = 1;
  place();
}

export async function openViewer(source: string, caption: string, before?: string) {
  const comparing = before !== undefined;
  image.src = source;
  if (comparing) earlier.src = before;
  for (const part of [under, divider, ...sides]) part.hidden = !comparing;
  if (comparing) divide(0.5);
  hint.textContent = comparing ? `Drag the line to compare · ${HINT.toLowerCase()}` : HINT;
  title.textContent = caption;
  viewer.hidden = false;
  document.body.classList.add('viewing');
  // So that the phone's back button closes the viewer, not the app.
  history.pushState({ viewer: true }, '');
  await Promise.all([image, ...(comparing ? [earlier] : [])].map((i) => i.decode().catch(() => {})));
  reset();
}

function hide() {
  viewer.hidden = true;
  document.body.classList.remove('viewing');
  fingers.clear();
  sliding = null;
}

window.addEventListener('popstate', hide);
close.addEventListener('click', () => history.back());
window.addEventListener('keydown', (event) => {
  if (viewer.hidden) return;
  if (event.key === 'Escape') history.back();
  if (!divider.hidden && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
    divide(split + (event.key === 'ArrowLeft' ? -0.02 : 0.02));
  }
});
window.addEventListener('resize', () => {
  if (!viewer.hidden) reset();
});

viewer.addEventListener(
  'wheel',
  (event) => {
    event.preventDefault();
    zoomAt(event.clientX, event.clientY, zoom * Math.exp(-event.deltaY * 0.002));
  },
  { passive: false },
);

viewer.addEventListener('pointerdown', (event) => {
  if (event.target === close) return;
  viewer.setPointerCapture(event.pointerId);
  if (divider.contains(event.target as Node)) {
    sliding = event.pointerId;
    return;
  }
  if (fingers.size === 0) travelled = 0;
  fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
});

/** The centre of the first two fingers and the distance between them. */
function pair() {
  const [a, b] = [...fingers.values()];
  return {
    x: (a.x + b.x) / 2,
    y: (a.y + b.y) / 2,
    apart: Math.hypot(a.x - b.x, a.y - b.y),
  };
}

viewer.addEventListener('pointermove', (event) => {
  if (event.pointerId === sliding) {
    divide(event.clientX / viewer.clientWidth);
    return;
  }
  const old = fingers.get(event.pointerId);
  if (!old) return;
  const before = fingers.size > 1 ? pair() : null;
  fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
  travelled += Math.hypot(event.clientX - old.x, event.clientY - old.y);
  if (before) {
    const now = pair();
    x += now.x - before.x;
    y += now.y - before.y;
    zoomAt(now.x, now.y, zoom * (now.apart / Math.max(before.apart, 1)));
    travelled = Infinity; // a pinch is never a tap
  } else {
    x += event.clientX - old.x;
    y += event.clientY - old.y;
    place();
  }
});

function lift(event: PointerEvent) {
  if (event.pointerId === sliding) sliding = null;
  if (!fingers.delete(event.pointerId) || fingers.size > 0) return;
  if (event.type !== 'pointerup' || travelled > 12) return;
  const now = performance.now();
  if (now - lastTap < 320) {
    zoomAt(event.clientX, event.clientY, zoom > 1.01 ? 1 : Math.max(3, 1 / fit));
    lastTap = 0;
  } else {
    lastTap = now;
  }
}
viewer.addEventListener('pointerup', lift);
viewer.addEventListener('pointercancel', lift);

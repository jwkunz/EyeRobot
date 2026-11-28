// Choose a picture, enhance it, then save a copy or replace the original. Or
// choose several, and enhance and save them all.
import '@fontsource/orbitron/latin-600.css';
import '@fontsource/orbitron/latin-800.css';
import './style.css';

import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import { Batch, place, type News, type Summary } from './batch';
import { chooseSpot } from './crop';
import { watchIncoming } from './incoming';
import { Picture } from './picture';
import { drawStars } from './stars';
import { openViewer } from './viewer';

/** What choosing led to: one picture to work on, or a batch of names. */
type Opened = { picture: { name: string; preview: string } } | { batch: string[] };

interface Finished {
  width: number;
  height: number;
  device: string;
  seconds: number;
  preview: string;
  steps: string;
  no_replace: string | null;
  net_scale: number;
  max_pixels: number;
  can_decimate: boolean;
  notes: string[];
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const choose = $<HTMLButtonElement>('choose');
const several = $<HTMLButtonElement>('choose-several');
const folder = $<HTMLButtonElement>('choose-folder');
const original = $<HTMLImageElement>('original');
const result = $<HTMLImageElement>('result');
const model = $<HTMLSelectElement>('model');
const denoise = $<HTMLInputElement>('denoise');
const settings = $<HTMLFieldSetElement>('settings');
const enhance = $<HTMLButtonElement>('enhance');
const quick = $<HTMLButtonElement>('try');
const cancel = $<HTMLButtonElement>('cancel');
const save = $<HTMLButtonElement>('save');
const share = $<HTMLButtonElement>('share');
const apply = $<HTMLButtonElement>('apply');
const repeat = $<HTMLButtonElement>('repeat');
const decimate = $<HTMLButtonElement>('decimate');
const compare = $<HTMLButtonElement>('compare');
const replace = $<HTMLButtonElement>('replace');
const confirmation = $<HTMLDialogElement>('confirm');
const bar = $('bar');
const activity = $('activity');
const problem = $('problem');
const outcome = $('outcome');

/** Everything the buttons depend on. */
const state = {
  picked: false,
  /** The pictures chosen together, if several were. */
  batch: null as Batch | null,
  working: false,
  /** The latest result, if there is one. */
  latest: null as Finished | null,
  saved: false,
  replaced: false,
};
let started = 0;
let device = '';

function duration(seconds: number): string {
  const s = Math.round(seconds);
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${String(s % 60).padStart(2, '0')} s`;
}

// Adjusting the result makes it differ from whatever was saved before.
const source = new Picture('before', original, $('edit-before'), 'Adjust before enhancing', 'Original', render, fail);
const finished = new Picture('after', result, $('edit-after'), 'Adjust the result', 'Result', () => {
  state.saved = state.replaced = false;
  outcome.textContent = 'Not saved yet.';
  render();
}, fail);

/** A scale factor such as "8×", "1.5×" or "0.25×". */
function times(factor: number): string {
  return `${Number(factor.toFixed(4))}×`;
}

function megapixels(pixels: number): string {
  const millions = pixels / 1e6;
  return `${millions < 10 ? millions.toFixed(1) : Math.round(millions)} MP`;
}

function scale(): number {
  return Number(document.querySelector<HTMLInputElement>('input[name="scale"]:checked')!.value);
}

function render() {
  const { picked, batch, working, latest, saved, replaced } = state;
  choose.disabled = several.disabled = folder.disabled = settings.disabled = working;
  choose.textContent = picked || batch ? 'Choose another' : 'Choose picture';
  source.editor.disabled = finished.editor.disabled = working;
  apply.hidden = !finished.editor.active;
  apply.disabled = working;
  enhance.disabled = working || !(picked || batch);
  enhance.textContent = batch ? `Enhance and save all (${batch.names.length})` : 'Enhance';
  quick.disabled = working || !picked;
  quick.hidden = batch !== null;
  compare.disabled = share.disabled = working;
  save.disabled = working || saved;
  save.textContent = saved ? 'Saved ✓' : 'Save copy';
  // Whether another round fits depends on the size picked now.
  const next = latest ? latest.width * latest.height * scale() ** 2 : 0;
  const limit = latest?.max_pixels ?? Infinity;
  repeat.disabled = working || next > limit;
  $('too-big').hidden = next <= limit;
  $('too-big').textContent =
    `Repeat ${scale()}× would make ${Math.round(next / 1e6)} megapixels and the limit is ` +
    `${Math.round(limit / 1e6)}. Decimate first, or choose a smaller size.`;
  repeat.textContent = `Repeat ${scale()}×`;
  decimate.disabled = working || !latest?.can_decimate;
  replace.disabled = working || replaced || latest?.no_replace != null;
  replace.textContent = replaced ? 'Replaced ✓' : 'Replace original';
  $('results').hidden = !latest;
}

function fail(error: unknown) {
  problem.textContent = String(error);
  problem.hidden = false;
  problem.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

/** Runs something with every button held, and reports what goes wrong. */
async function work(action: () => Promise<void>) {
  state.working = true;
  problem.hidden = true;
  render();
  try {
    await action();
  } catch (error) {
    fail(error);
  }
  state.working = false;
  $('working').hidden = true;
  render();
  look();
}

/** Shows what was opened. null: nothing was, so keep what was there. */
function opened(what: Opened | null) {
  if (!what) return;
  state.latest = null;
  source.editor.reset();
  finished.editor.reset();
  state.picked = 'picture' in what;
  state.batch = null;
  Batch.hide();
  if ('picture' in what) {
    $('name').textContent = what.picture.name;
    source.set(what.picture.preview);
  } else {
    state.batch = new Batch(what.batch);
  }
  $('source').hidden = !state.picked;
}

for (const [button, which] of [
  [choose, 'one'],
  [several, 'several'],
  [folder, 'folder'],
] as const) {
  button.addEventListener('click', () =>
    work(async () => opened(await invoke<Opened | null>('choose', { which }))),
  );
}

/** For an AppImage: whether the applications menu starts it. */
let inMenu: boolean | null = null;

function offerMenu() {
  const button = $('menu');
  button.hidden = inMenu === null;
  button.textContent = inMenu ? 'Remove from the applications menu' : 'Add to the applications menu';
}

/** What this system offers. */
interface Platform {
  folders: boolean;
  menu: boolean | null;
  share: boolean;
}

invoke<Platform>('platform').then((platform) => {
  folder.hidden = !platform.folders;
  share.hidden = !platform.share;
  inMenu = platform.menu;
  offerMenu();
}, fail);

$('menu').addEventListener('click', async () => {
  try {
    await invoke('set_menu', { add: !inMenu });
    inMenu = !inMenu;
    offerMenu();
    $('menu-says').textContent = inMenu
      ? 'Added. EyeRobot is in your applications, and under “Open With” for pictures. If you move the AppImage, add it again.'
      : 'Removed.';
    $('menu-says').hidden = false;
  } catch (error) {
    fail(error);
  }
});

model.addEventListener('change', () => {
  $('denoise-row').hidden = model.value !== 'general';
});
denoise.addEventListener('input', () => {
  $('denoise-value').textContent = denoise.value;
});
settings.addEventListener('change', render);

/** The settings for enhancing, as the engine takes them. */
function request() {
  return {
    model: model.value,
    scale: scale(),
    denoise: Number(denoise.value),
    edits: source.editor.edits,
  };
}

/** Shows the progress panel. `measured` work reports how far it has got. */
function show(doing: string, measured: boolean) {
  $('working').hidden = false;
  cancel.hidden = !measured;
  bar.style.width = '';
  bar.classList.toggle('unknown', !measured);
  activity.textContent = doing;
  $('working').scrollIntoView({ behavior: 'smooth', block: 'nearest' });
}

/** Enhances a small part of the picture, to judge the settings by. */
async function preview() {
  try {
    const spot = await invoke<{ picture: string; width: number; height: number }>('preview_spot', {
      edits: source.editor.edits,
    });
    const centre = await chooseSpot(spot.picture, spot.width, spot.height);
    if (!centre) return;
    await work(async () => {
      show('Preparing…', true);
      const done = await invoke<{ before: string; after: string; device: string; seconds: number }>(
        'sample',
        { request: request(), ...centre },
      );
      const title = `Preview · ${duration(done.seconds)} on ${done.device}`;
      await openViewer(done.after, title, done.before);
    });
  } catch (error) {
    fail(error);
  }
}

quick.addEventListener('click', preview);

/**
 * One step: enhance the original, repeat on the result, halve the result or make
 * its edits permanent.
 */
function step(command: 'enhance' | 'repeat' | 'decimate' | 'apply') {
  return work(async () => {
    const enhancing = command === 'enhance' || command === 'repeat';
    const doing = enhancing
      ? 'Preparing…'
      : command === 'apply'
        ? 'Applying edits…'
        : 'Decimating…';
    show(doing, enhancing);
    const parameters = enhancing
      ? { request: request() }
      : command === 'apply'
        ? { edits: finished.editor.edits }
        : {};
    const done = await invoke<Finished>(command, parameters);
    state.latest = done;
    state.saved = state.replaced = false;
    // Applied edits are part of the picture now.
    if (command === 'apply') finished.editor.reset();
    finished.set(done.preview);
    $('net').textContent = `Net scale ${times(done.net_scale)}`;
    $('size').textContent =
      `${done.width}×${done.height} (${megapixels(done.width * done.height)})`;
    $('steps').textContent = done.steps;
    $('details').textContent = `${duration(done.seconds)} on ${done.device}`;
    outcome.textContent = [
      'Not saved yet.',
      ...(done.no_replace ? [`The original cannot be replaced: ${done.no_replace}.`] : []),
      ...done.notes,
    ].join('\n');
    $('results').hidden = false;
    $('results').scrollIntoView({ behavior: 'smooth' });
  });
}

/** Enhances every picture of the batch and saves each. */
function runBatch(batch: Batch) {
  return work(async () => {
    batch.clear();
    show('Preparing…', true);
    batch.finish(await invoke<Summary>('run_batch', { request: request() }));
  });
}

enhance.addEventListener('click', () =>
  state.batch ? runBatch(state.batch) : step('enhance'),
);
repeat.addEventListener('click', () => step('repeat'));
decimate.addEventListener('click', () => step('decimate'));
apply.addEventListener('click', () => step('apply'));

compare.addEventListener('click', async () => {
  try {
    const pair = await invoke<{ before: string; after: string }>('compare', {
      edits: finished.editor.edits,
    });
    await openViewer(pair.after, 'Compare', pair.before);
  } catch (error) {
    fail(error);
  }
});

cancel.addEventListener('click', () => {
  activity.textContent = 'Cancelling…';
  invoke('cancel');
});

save.addEventListener('click', () =>
  work(async () => {
    outcome.textContent = 'Saving…';
    try {
      const path = await invoke<string>('save', { edits: finished.editor.edits });
      state.saved = true;
      outcome.textContent = `Saved a copy:\n${place(path)}`;
    } catch (error) {
      outcome.textContent = 'Not saved yet.';
      throw error;
    }
  }),
);

share.addEventListener('click', () =>
  work(async () => {
    await invoke('share', { edits: finished.editor.edits });
  }),
);

replace.addEventListener('click', () => {
  confirmation.returnValue = '';
  confirmation.showModal();
});

confirmation.addEventListener('close', () => {
  if (confirmation.returnValue !== 'replace') return;
  work(async () => {
    await invoke('replace', { edits: finished.editor.edits });
    state.replaced = true;
    outcome.textContent = 'The original now holds this result.';
  });
});

listen<string>('starting', ({ payload }) => {
  device = payload;
  started = performance.now();
  activity.textContent = `Working on ${device}…`;
});

listen<[number, number]>('progress', ({ payload: [done, total] }) => {
  bar.style.width = `${(done / total) * 100}%`;
  const left = ((performance.now() - started) / 1000 / done) * (total - done);
  activity.textContent = [
    ...(state.batch ? [state.batch.position] : []),
    `${Math.floor((done / total) * 100)}%`,
    `${duration(left)} left`,
    device,
  ].join(' · ');
});

listen<News>('batch', ({ payload }) => state.batch?.tell(payload));

const look: () => void = watchIncoming({
  busy: () => state.working || document.body.classList.contains('viewing'),
  unsaved: () => state.latest !== null && !state.saved && !state.replaced,
  open: () => work(async () => opened(await invoke<Opened | null>('open_incoming'))),
  fail,
});

const sky = $<HTMLCanvasElement>('stars');
drawStars(sky);
let width = window.innerWidth;
window.addEventListener('resize', () => {
  if (window.innerWidth !== width) {
    width = window.innerWidth;
    drawStars(sky);
  }
});
$('show-licenses').addEventListener('click', async () => {
  $<HTMLDialogElement>('licenses').showModal();
  const text = $('license-text');
  try {
    const answer = await fetch('/licenses.txt');
    if (!answer.ok) throw new Error(`${answer.status}`);
    text.textContent = await answer.text();
  } catch (error) {
    text.textContent = `The license file could not be read: ${error}`;
  }
});

render();

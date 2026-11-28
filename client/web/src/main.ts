// M0 platform test screen. The real interface arrives with M2.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

interface SystemInfo {
  version: string;
  os: string;
  arch: string;
  cpu_threads: number;
  gpus: string[];
  /** Set if the app stopped during a GPU run last time. */
  crashed: string | null;
}

interface Result {
  load_seconds: number;
  run_seconds: number;
  megapixels_per_second: number;
  /** Likeness of the GPU's picture to the CPU's, once both have run. */
  gpu_vs_cpu_db: number | null;
  before: string;
  after: string;
}

type DeviceKind = 'cpu' | 'gpu';

const QUICK = ['realesr-animevideov3-x4', 'realesr-general-x4v3'];
const SLOW = ['realesrgan-x4plus-anime', 'realesrgan-x4plus'];
const STORE = 'eyerobot.results';

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const quick = $<HTMLButtonElement>('quick');
const slow = $<HTMLButtonElement>('slow');
const status = $('status');
const progress = $<HTMLProgressElement>('progress');
const results = $<HTMLTextAreaElement>('results');

let info: SystemInfo;

function load(): string[] {
  try {
    return JSON.parse(localStorage.getItem(STORE) ?? '[]');
  } catch {
    return [];
  }
}

let lines = load();

function header(): string {
  const gpus = info.gpus.join(', ') || 'none usable';
  return [
    `EyeRobot ${info.version} · ${info.os} ${info.arch}`,
    `CPU threads: ${info.cpu_threads}`,
    `GPU: ${gpus}`,
  ].join('\n');
}

function show() {
  results.value = [header(), '256×256 input, 4×, tile 128', '', ...lines].join('\n');
}

function record(line: string) {
  lines.push(line);
  try {
    localStorage.setItem(STORE, JSON.stringify(lines));
  } catch {
    // Results then last only until the app closes.
  }
  show();
}

function busy(on: boolean) {
  quick.disabled = slow.disabled = on;
  progress.hidden = !on;
}

async function run(models: string[]) {
  busy(true);
  // CPU first, so that each GPU picture has something to be compared with.
  const devices: DeviceKind[] = info.gpus.length ? ['cpu', 'gpu'] : ['cpu'];
  const total = models.length * devices.length;
  let step = 0;
  for (const model of models) {
    for (const device of devices) {
      step += 1;
      status.textContent = `${step} of ${total}: ${model} on the ${device.toUpperCase()}…`;
      progress.value = 0;
      const name = `${model.padEnd(24)} ${device}`;
      try {
        const r = await invoke<Result>('benchmark', { model, device });
        const match = r.gpu_vs_cpu_db === null ? '' : `  match ${r.gpu_vs_cpu_db.toFixed(0)} dB`;
        record(
          `${name}  ${r.run_seconds.toFixed(2)} s  (load ${r.load_seconds.toFixed(2)} s, ` +
            `${r.megapixels_per_second.toFixed(4)} MP/s)${match}`,
        );
        $<HTMLImageElement>('before').src = r.before;
        $<HTMLImageElement>('after').src = r.after;
        $('caption').textContent = `Before and after: ${model} on the ${device.toUpperCase()}`;
        $('pictures').hidden = false;
      } catch (error) {
        record(`${name}  FAILED: ${error}`);
      }
    }
  }
  status.textContent = 'Done. Tap "Copy results" to share them.';
  busy(false);
}

$('copy').addEventListener('click', async () => {
  try {
    await navigator.clipboard.writeText(results.value);
    status.textContent = 'Results copied.';
  } catch {
    results.select();
    status.textContent = 'Could not copy. The text is selected; copy it by hand.';
  }
});

$('clear').addEventListener('click', () => {
  lines = [];
  try {
    localStorage.removeItem(STORE);
  } catch {
    // Nothing was stored.
  }
  show();
});

async function start() {
  info = await invoke<SystemInfo>('system_info');
  $('device').textContent = header();
  if (info.crashed) {
    $('notice').textContent = `The app stopped during a GPU test last time: ${info.crashed}`;
    $('notice').hidden = false;
    record(`${info.crashed.padEnd(24)} gpu  CRASHED`);
  }
  await listen<[number, number]>('bench-progress', ({ payload: [done, total] }) => {
    progress.value = done / total;
  });
  quick.addEventListener('click', () => run(QUICK));
  slow.addEventListener('click', () => run(SLOW));
  quick.disabled = slow.disabled = false;
  show();
}

start().catch((error) => {
  $('device').textContent = `Could not start: ${error}`;
});

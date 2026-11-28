// The star field behind the app: drawn once, so it costs no battery.

export function drawStars(canvas: HTMLCanvasElement) {
  const ratio = window.devicePixelRatio || 1;
  const width = window.innerWidth;
  // Taller than the window, so a phone's changing toolbar never shows an edge.
  const height = Math.max(window.innerHeight, screen.height);
  canvas.width = width * ratio;
  canvas.height = height * ratio;
  canvas.style.height = `${height}px`;
  const g = canvas.getContext('2d');
  if (!g) return;
  g.scale(ratio, ratio);

  // The same sky every time.
  let seed = 7;
  const random = () => {
    seed = (seed * 48271) % 2147483647;
    return seed / 2147483647;
  };
  const tints = ['#ffffff', '#bfe9ff', '#d9c8ff', '#fff1cf'];
  const count = Math.round((width * height) / 2600);
  for (let i = 0; i < count; i += 1) {
    const x = random() * width;
    const y = random() * height;
    const size = random() ** 3 * 1.4 + 0.25;
    g.globalAlpha = 0.25 + random() * 0.7;
    g.fillStyle = tints[Math.floor(random() * tints.length)];
    g.beginPath();
    g.arc(x, y, size, 0, Math.PI * 2);
    g.fill();
    // A few bright ones get a halo.
    if (size > 1.3) {
      g.globalAlpha = 0.08;
      g.beginPath();
      g.arc(x, y, size * 2.5, 0, Math.PI * 2);
      g.fill();
    }
  }
}

// The homepage uses fixed Rust-rendered plates. Only the Workbench and
// interactive reference need the live renderer in epaper.mjs.
const rows = { daylight: 0, sleep: 1, library: 2, storage: 3, digits: 4 };
async function load(edition) {
  const image = new Image();
  image.src = new URL(`../assets/images/panel-${edition}.png`, import.meta.url);
  try {
    await image.decode();
    return image;
  } catch (error) {
    console.warn(`Panel preview unavailable: ${edition}`, error);
    return null;
  }
}
const [red, yellow] = await Promise.all([load('red'), load('yellow')]);

export function paintPreview(canvas, finish, name, number) {
  const edition = finish === 'Original' ? 'red' : 'yellow';
  const sheet = edition === 'red' ? red ?? yellow : yellow ?? red;
  const labels = {
    daylight: 'Daylight in Kyoto, 21 Jun · 14h 31m', sleep: 'Library asleep · Radios off',
    library: `${number} local copies`, storage: `microSD capacity · ${number} GB`,
  };
  const label = labels[name];
  if (canvas.ariaLabel === label && canvas.dataset.edition === edition) return;
  canvas.ariaLabel = label;
  canvas.dataset.edition = edition;
  const ctx = canvas.getContext('2d');
  if (!sheet) {
    ctx.fillStyle = '#f5f3e9';
    ctx.fillRect(0, 0, 296, 128);
    return;
  }
  ctx.drawImage(sheet, 0, rows[name] * 128, 296, 128, 0, 0, 296, 128);
  // Copy tabular digit cells without resampling, including multi-digit counts.
  if (number !== undefined) {
    for (const [i, digit] of [...String(number)].entries()) {
      ctx.drawImage(sheet, Number(digit) * 28, rows.digits * 128, 26, 48, 10 + i * 26, 24, 26, 48);
    }
  }
  canvas.dispatchEvent(new Event('change'));
}

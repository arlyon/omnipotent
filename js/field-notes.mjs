const dayMs = 86_400_000;
const digits = n => String(n).padStart(2, '0');
// Both exports encode minutes plus one so midnight is distinct from no event.
function time(code) {
  const minutes = code - 1;
  return code ? `${digits(Math.floor(minutes / 60))}:${digits(minutes % 60)}` : '--:--';
}

export function readings(calculator, day, coordinates) {
  const [lat, lon] = coordinates ?? [42.35389, -71.05028];
  const sun = calculator.sun(day, lat, lon);
  if (sun === -1) throw new RangeError('Invalid solar input');
  const rise = time(sun & 2047);
  const set = time((sun >> 11) & 2047);
  const polar = !(sun & 0x3fffff);
  const daylight = polar ? (sun & (1 << 22) ? 'Polar day' : 'Polar night') : `Rise ${rise} / Set ${set}`;
  const date = new Date(day * dayMs).toISOString().slice(0, 10);
  if (coordinates) {
    const location = `${Math.abs(lat).toFixed(3)} ${lat < 0 ? 'S' : 'N'} / ${Math.abs(lon).toFixed(3)} ${lon < 0 ? 'W' : 'E'}`;
    return {
      header: `Sun / ${date} UTC`, icon: polar && !(sun & (1 << 22)) ? 'moon' : 'sun',
      title: polar ? daylight : `Rise ${rise}`, detail: polar ? 'No horizon crossing' : `Set ${set}`,
      footer: location,
      label: `${date} UTC, ${location}. ${daylight}`,
    };
  }
  const high = [], low = [];
  for (let events = calculator.boston(day); events > 0n; events >>= 12n) {
    const entry = Number(events & 4095n);
    (entry & 2048 ? high : low).push(time(entry & 2047));
  }
  return {
    header: `Boston / ${date} UTC`, icon: 'sun',
    title: `HI ${high.join(' ')}`, detail: `LOW ${low.join(' ')}`, footer: daylight,
    label: `Boston Harbor, ${date} UTC. High tide ${high.join(' and ')}. Low tide ${low.join(' and ')}. ${daylight}`,
  };
}

async function load() {
  const response = await fetch(new URL('../assets/almanac.wasm', import.meta.url));
  if (!response.ok) throw new Error(`Almanac: HTTP ${response.status}`);
  const { instance } = await WebAssembly.instantiate(await response.arrayBuffer());
  return instance.exports;
}

export function fieldNotes(screen, panel) {
  const date = panel.querySelector('[type=date]');
  const place = panel.querySelector('select');
  const coords = panel.querySelector('#solar-coordinates');
  const inputs = [...coords.querySelectorAll('input')];
  const status = panel.querySelector('[role=status]');
  let calculator, loading;
  date.value = new Date().toISOString().slice(0, 10);

  function unavailable(message) {
    status.textContent = message;
    screen.content = { header: 'Field notes', title: 'No data', detail: 'Check inputs', footer: 'UTC', icon: 'sun', label: message };
  }
  function update() {
    if (panel.hidden) return;
    const custom = place.value === 'solar';
    coords.hidden = !custom;
    if (!date.validity.valid || (custom && inputs.some(input => !input.validity.valid))) {
      unavailable('Choose a date in 2000–2099 and valid coordinates. Latitude: −90 to 90. Longitude: −180 to 180.');
      return;
    }
    if (!calculator) return;
    screen.content = readings(calculator, date.valueAsNumber / dayMs, custom ? inputs.map(input => input.valueAsNumber) : null);
    status.textContent = custom
      ? 'Times in UTC. Use negative numbers for south and west. Tide predictions require station data.'
      : 'UTC estimates using NOAA station 8443970. Not for navigation.';
  }
  panel.addEventListener('input', update);
  return async visible => {
    panel.hidden = !visible;
    if (!visible) return;
    screen.state = 'field';
    if (!calculator) {
      status.textContent = 'Loading offline calculator…';
      if (loading) return;
      loading = true;
      try { calculator = await load(); }
      catch {
        if (!panel.hidden) unavailable('Calculator unavailable. Select Field notes to retry.');
        return;
      } finally { loading = false; }
    }
    update();
  };
}

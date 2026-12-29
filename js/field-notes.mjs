const dayMs = 86_400_000;
const digits = n => String(n).padStart(2, '0');
// Both exports encode minutes plus one so midnight is distinct from no event.
function time(code) {
  const minutes = code - 1;
  return code ? `${digits(Math.floor(minutes / 60))}:${digits(minutes % 60)}` : '--:--';
}

// The preview uses a locally installed copy of the signed R2 object. No
// coordinates leave the browser; only a change of position rescans the table.
const device = [42.35389, -71.05028];
export function install(calculator, bytes) {
  const ptr = calculator.reserve(bytes.byteLength);
  if (!ptr) throw new RangeError('Invalid tide collection length');
  new Uint8Array(calculator.memory.buffer, ptr, bytes.byteLength).set(bytes);
}
export function nearest(calculator, [lat, lon] = device) {
  const distance = calculator.select_gauge(lat, lon);
  if (!Number.isFinite(distance)) throw new RangeError('Invalid tide collection or coordinates');
  const name = new TextDecoder().decode(new Uint8Array(calculator.memory.buffer, calculator.gauge_name(), calculator.gauge_len()));
  return { distance, name };
}

export function readings(calculator, day, coordinates, gauge) {
  const [lat, lon] = coordinates ?? device;
  const sun = calculator.sun(day, lat, lon);
  if (sun === -1) throw new RangeError('Invalid solar input');
  const rise = time(sun & 2047);
  const set = time((sun >> 11) & 2047);
  const polar = !(sun & 0x3fffff);
  const daylight = polar ? (sun & (1 << 22) ? 'Polar day' : 'Polar night') : `Rise ${rise} / Set ${set}`;
  const date = new Date(day * dayMs).toISOString().slice(0, 10);
  if (!gauge) {
    const location = `${Math.abs(lat).toFixed(3)} ${lat < 0 ? 'S' : 'N'} / ${Math.abs(lon).toFixed(3)} ${lon < 0 ? 'W' : 'E'}`;
    return {
      header: `Sun / ${date} UTC`, icon: polar && !(sun & (1 << 22)) ? 'moon' : 'sun',
      title: polar ? daylight : `Rise ${rise}`, detail: polar ? 'No horizon crossing' : `Set ${set}`,
      footer: location,
      label: `${date} UTC, ${location}. ${daylight}`,
    };
  }
  const high = [], low = [];
  const eventsForDay = calculator.tides(day);
  if (!eventsForDay) return { header: `Tides / ${date} UTC`, title: 'No estimate', detail: 'Check tide tables', footer: daylight, icon: 'sun', label: `No tidal estimate. ${daylight}` };
  for (const entry of new Uint16Array(calculator.memory.buffer, calculator.tide_events(), eventsForDay)) {
    (entry & 2048 ? high : low).push(time(entry & 2047));
  }
  return {
    header: `${coordinates ? 'Tides' : 'Boston'} / ${date} UTC`, icon: 'sun',
    title: `HI ${high.join(' ') || '--'}`, detail: `LOW ${low.join(' ') || '--'}`, footer: daylight,
    label: `${coordinates ? gauge.name : 'Boston Harbor'}, ${date} UTC. High tide ${high.join(' and ') || 'none'}. Low tide ${low.join(' and ') || 'none'}. ${daylight}`,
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
  let calculator, loading, installed = false, position, gauge;
  date.value = new Date().toISOString().slice(0, 10);

  function unavailable(message) {
    status.textContent = message;
    screen.content = { header: 'Field notes', title: 'No data', detail: 'Check inputs', footer: 'UTC', icon: 'sun', label: message };
  }
  function update() {
    if (panel.hidden) return;
    const custom = place.value !== 'boston';
    coords.hidden = !custom;
    if (!date.validity.valid || (custom && inputs.some(input => !input.validity.valid))) {
      unavailable('Choose a date in 2000–2099 and valid coordinates. Latitude: −90 to 90. Longitude: −180 to 180.');
      return;
    }
    if (!calculator) return;
    const coordinates = custom ? inputs.map(input => input.valueAsNumber) : undefined;
    const tide = place.value !== 'solar' && installed;
    const key = (coordinates ?? device).join(',');
    if (tide && key !== position) {
      gauge = nearest(calculator, coordinates);
      position = key;
    }
    screen.content = readings(calculator, date.valueAsNumber / dayMs, coordinates, tide ? gauge : null);
    status.textContent = tide
      ? `Nearest gauge: ${gauge.name} · ${(gauge.distance / 1000).toFixed(1)} km. UTC estimates for this gauge only. Not for navigation.`
      : place.value === 'solar' ? 'Times in UTC. Use negative numbers for south and west.' : 'Tide collection unavailable. Showing solar times only.';
  }
  panel.addEventListener('input', update);
  return async visible => {
    panel.hidden = !visible;
    if (!visible) return;
    screen.state = 'field';
    if (loading) return;
    loading = true;
    status.textContent = 'Loading offline calculator…';
    try {
      calculator ??= await load();
      if (!installed) {
        const response = await fetch(new URL('../assets/data/tides-global.bin', import.meta.url));
        if (!response.ok) throw new Error(`Tide collection: HTTP ${response.status}`);
        install(calculator, new Uint8Array(await response.arrayBuffer()));
        gauge = nearest(calculator);
        position = device.join(',');
        installed = true;
      }
    } catch (error) {
      console.warn(error.message);
      if (!calculator && !panel.hidden) unavailable('Calculator unavailable. Select Field notes to retry.');
    } finally { loading = false; }
    update();
  };
}

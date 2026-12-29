// Workbench's stack builder always keeps the computer. Remove the last power
// input last, so a change between valid powered builds never reboots the device.
export function nextFit({batteries,usb,closed}, target) {
  if (batteries < target.batteries) return '[data-stack="battery"]';
  if (target.usb && !usb) return '[data-stack="usb"]';
  if (usb && !target.usb) return '[data-layer="usb"]';
  if (batteries > target.batteries) return '[data-layer="battery"]';
  if (!closed && batteries === 1 && !usb) return '#housing';
  return null;
}

// These are observations of the mounted Settings controls, not target values
// from the configurator (which describes a different, proposed capacity).
export function readings(doc) {
  const picker = doc.querySelector('.media-choice select');
  const storage = doc.querySelector('#storage:not([hidden]) > dl:last-of-type dd:last-child');
  const offers = doc.querySelector('#collections:not([hidden]) #offers:not([hidden]) .count small');
  return [
    picker?.selectedIndex === 1 ? picker.selectedOptions[0].textContent : null,
    storage ? `${storage.textContent} total` : null,
    offers?.textContent ?? null,
  ];
}

export function connect(root, variant, lab, onReady) {
  const stage = root.querySelector('.runtime');
  const message = root.querySelector('.message');
  const retry = root.querySelector('.retry');
  const frame = document.createElement('iframe');
  frame.title = variant === 'c' ? 'Omnipotent assembly and running library' : 'Omnipotent library running in Workbench';
  // Embedded Workbench uses a page-local flash image, not the normal card.
  frame.dataset.view=variant;
  // The same-origin Workbench can read the initial contacts before mounting,
  // so an exploded machine never starts a worker just to switch it off.
  if (variant === 'd') frame.machine = lab.machine;
  let timer, observer, update, sync;
  function fail(text, busy=false) {
    clearTimeout(timer);
    observer?.disconnect();
    frame.remove();
    const status = root.querySelector('.bench-label p');
    if (status) status.textContent = '';
    message.textContent = text;
    retry.hidden = false;
    root.querySelector('.separate').hidden = !busy;
    stage.dataset.status = 'error';
    root.querySelectorAll('[data-runtime]').forEach(button => button.disabled = true);
  }
  function start() {
    message.textContent = 'Starting the firmware…';
    retry.hidden = root.querySelector('.separate').hidden = true;
    stage.dataset.status = 'loading';
    update = null;
    timer = setTimeout(() => fail('The device didn’t start. Check that WebGL and browser storage are available.'), 60000);
    frame.src = lab.workbench('device');
    stage.append(frame);
  }
  retry.onclick = start;
  root.querySelector('.separate').href = location.href;
  frame.onload = () => {
    const doc = frame.contentDocument;
    if (!doc?.getElementById('workbench')) return fail('Workbench couldn’t load.');
    const css = doc.createElement('link');
    css.rel = 'stylesheet';
    css.href = new URL('./embed.css',import.meta.url).href;
    // Let the device boot before spending the first frame on a large CAD draw.
    doc.documentElement.dataset.embed = 'loading';
    css.onerror = () => fail('The device view couldn’t load.');
    doc.head.append(css);
    let finish;
    function check() {
      const power = doc.querySelector('#power-state')?.dataset.state;
      if (power === 'waiting') {
        clearTimeout(timer);
        message.textContent='Device in use. Close the other device view to continue here.';
        return;
      }
      if (power === 'error') {
        const busy = doc.querySelector('.device-panel')?.textContent.includes('Access Handle');
        return fail(busy ? 'Another view is using this storage. Close it and retry.' : 'Device storage couldn’t start. Use HTTPS or localhost and allow browser storage.', busy);
      }
      const notice = doc.querySelector('#message')?.textContent;
      if (notice?.includes('Could not load USB')) return fail('The USB base couldn’t load.');
      if (notice?.includes('3D unavailable')) return fail('The assembly needs WebGL. Enable hardware acceleration, then try again.');
      if (doc.querySelector('.device-panel > p')?.textContent.includes('Library unavailable')) return fail('The library couldn’t load.');
      if (!update) {
        const disconnected = power === 'offline' && frame.machine && doc.querySelector('.unreachable');
        if (!disconnected && !doc.querySelector('#device-scroll #app')) return;
        if(doc.documentElement.dataset.storage!=='persistent')return fail('Refresh to load the latest Workbench.');
        clearTimeout(timer);
        doc.documentElement.dataset.embed = variant;
        stage.dataset.status = 'ready';
        root.querySelectorAll('[data-runtime]').forEach(button => button.disabled = false);
        update = onReady(doc);
      }
      if (finish !== lab.state.finish) {
        finish = lab.state.finish;
        doc.querySelector(`[data-colour="${finish}"][aria-pressed=false]`)?.click();
      }
      update(power);
    }
    observer = new MutationObserver(check);
    observer.observe(doc.getElementById('workbench'), {childList:true,subtree:true,characterData:true,attributes:true,
      attributeFilter:['data-state','aria-label','aria-expanded','hidden']});
    sync = check;
    check();
  };
  lab.watch(() => { if (update && frame.isConnected) sync(); });
  function activate() {
    if (frame.isConnected || stage.dataset.status === 'error') return;
    visible.disconnect();
    start();
  }
  const visible = new IntersectionObserver(entries => {
    if (entries.some(entry => entry.isIntersecting)) activate();
  });
  visible.observe(root);
  frame.machine?.watch(({powered}) => { if (powered) activate(); });
}

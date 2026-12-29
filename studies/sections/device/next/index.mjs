import {enclosure, enclosureDefs} from '../../hardware/next/enclosure.mjs';
import {connect, nextFit} from '../runtime.mjs';
import {attach, loadGuides} from './guides.mjs';

const markup = `<div class="intro">
  <h2>Try the real <span>firmware.</span></h2>
  <p>We compiled the device’s Rust firmware to WebAssembly so you can have a poke around in your browser. Install a collection, search it or try an app. Downloads stay in this browser. To erase the simulated drive, choose Settings → Storage → Reset storage.</p>
</div>
<div class="controls">
  ${enclosureDefs}
  <div class="machine">${enclosure(null)}
    <button class="ink" type="button" data-runtime disabled aria-label="Enlarge live display" aria-expanded="false"><canvas width="296" height="128"></canvas></button>
  </div>
  <div><p class="connection"></p><p class="sample-status" role="status"></p></div>
</div>
<div class="runtime" data-status="loading">
  <div class="startup"><p class="message" role="status">Starting the firmware…</p>
    <button type="button" hidden class="retry">Try again</button>
    <a class="separate" hidden target="_blank" rel="noopener">Open separately ↗</a>
  </div>
</div>
<footer><p class="status" role="status"></p><a data-workbench="device">Open Workbench ↗</a></footer>`;

function display(root, lab) {
  const button = root.querySelector('.ink');
  const screens = root.querySelectorAll('.machine canvas');
  function zoom(open) {
    root.classList.toggle('enlarged', open);
    button.setAttribute('aria-expanded',String(open));
    button.setAttribute('aria-label', open ? 'Show device' : 'Enlarge live display');
  }
  button.onclick = () => zoom(!root.classList.contains('enlarged'));
  button.onblur = () => zoom(false);
  button.onkeydown = event => {if (event.key === 'Escape') zoom(false);};
  for (const screen of screens) lab.machine?.addScreen(screen);
  return canvas => {
    button.disabled = !canvas;
    if (!canvas || button.getAttribute('aria-description') === canvas.ariaLabel) return;
    if (!lab.machine) for (const screen of screens) screen.getContext('2d').drawImage(canvas,0,0);
    button.setAttribute('aria-description',canvas.ariaLabel);
  };
}

function live(root, doc, lab, draw) {
  const status = root.querySelector('.status');
  const samples = root.querySelector('.sample-status');
  const canvas = doc.querySelector('#framebuffer canvas');
  let previousPower, pending, boot = 0;
  return power => {
    // Match the configurator independently of the contacts on the rails.
    const next = nextFit({
      batteries:doc.querySelectorAll('[data-layer=battery]').length,
      usb:!!doc.querySelector('[data-layer=usb]'),
      closed:doc.querySelector('#housing').checked,
    },lab.state);
    if (next && !pending?.isConnected) {
      pending = doc.querySelector('[data-layer=head]');
      doc.querySelector(next).click();
    }
    draw(canvas);
    root.dataset.power = power;
    if (previousPower !== power) {
      previousPower = power;
      const version = ++boot;
      samples.textContent = '';
      if (power === 'online') loadGuides().then(registry => {
        if (version === boot && doc.defaultView?.frameElement?.isConnected) attach(doc,registry);
      }).catch(() => {
        if (version === boot) samples.textContent = 'Sample index unavailable. You can still open a local registry.';
      });
    }
    const label = power === 'offline' ? 'Power disconnected' : power === 'online' ? 'Firmware running' : 'Starting firmware…';
    if (status.textContent !== label) status.textContent = label;
  };
}

export function mount(root, v, lab) {
  root.replaceChildren(document.createRange().createContextualFragment(markup));
  const draw = display(root,lab);
  lab.machine?.watch(({powered,attached,online})=>{
    root.querySelector('.connection').textContent = !powered ? 'Assemble the device to connect.' :
      !attached ? 'Display disconnected. Last image retained.' : online ? 'Internet connected' : 'Local network only';
  });
  connect(root,v,lab,doc => live(root,doc,lab,draw));
}

import {face} from '../plates.mjs';
import {connect, nextFit} from '../runtime.mjs';
import {attach, loadGuides} from './guides.mjs';

const markup = `<div class="intro">
  <h2>Try the <span>firmware.</span></h2>
  <p>This is the device’s web interface, running against the prototype firmware in your browser. Anything you install stays on a temporary drive until you reload this page.</p>
</div>
<div class="controls">
  <div class="machine">${face}
    <button class="ink" type="button" data-runtime disabled aria-label="Enlarge live display" aria-expanded="false"><canvas width="296" height="128"></canvas></button>
  </div>
  <div>
    <button type="button" class="power" data-runtime disabled>
      <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M7.8 4.8a9 9 0 1 0 8.4 0M12 1v11"/></svg>
      <span>Turn it off</span></button>
    <p class="sample-status" role="status"></p>
  </div>
</div>
<div class="runtime" data-status="loading">
  <div class="startup"><p class="message" role="status">Starting the firmware…</p>
    <button type="button" hidden class="retry">Try again</button>
    <a class="separate" hidden target="_blank" rel="noopener">Open separately ↗</a>
  </div>
</div>
<footer><p class="status" role="status"></p><a data-workbench="device">Open Workbench ↗</a></footer>`;

function powerControl(root, doc, lab) {
  const button = root.querySelector('.power');
  let on = true, pending;
  function fit() {
    const current = {
      batteries:doc.querySelectorAll('[data-layer=battery]').length,
      usb:!!doc.querySelector('[data-layer=usb]'),
      closed:doc.querySelector('#housing').checked,
    };
    const next = nextFit(current, on ? lab.state : {batteries:0,usb:false});
    // USB can take an asynchronous board load. Workbench replaces the stack
    // list on each committed change, including the return to a closed shell.
    if (next && !pending?.isConnected) {
      pending = doc.querySelector('[data-layer=head]');
      doc.querySelector(next).click();
    }
  }
  button.onclick = () => {
    if (button.getAttribute('aria-disabled') === 'true') return;
    button.setAttribute('aria-disabled','true');
    on = !on;
    fit();
  };
  return power => {
    fit();
    const busy = pending?.isConnected || power === 'starting' || !!doc.querySelector('.transfer');
    button.setAttribute('aria-disabled', String(busy));
    button.querySelector('span').textContent = power === 'offline' ? 'Turn it on' : 'Turn it off';
    root.dataset.power = power;
  };
}

function display(root, doc) {
  const canvas = doc.querySelector('#framebuffer canvas');
  const button = root.querySelector('.ink');
  const copy = button.querySelector('canvas');
  button.disabled = !canvas;
  function zoom(open) {
    root.classList.toggle('enlarged', open);
    button.setAttribute('aria-expanded',String(open));
    button.setAttribute('aria-label', open ? 'Show device' : 'Enlarge live display');
  }
  button.onclick = () => zoom(!root.classList.contains('enlarged'));
  button.onblur = () => zoom(false);
  button.onkeydown = event => {if (event.key === 'Escape') zoom(false);};
  return () => {
    const label = canvas?.getAttribute('aria-label');
    if (!label || button.getAttribute('aria-description') === label) return;
    copy.getContext('2d').drawImage(canvas,0,0);
    button.setAttribute('aria-description',label);
  };
}

function live(root, doc, lab) {
  const fit = powerControl(root,doc,lab);
  const draw = display(root,doc);
  const status = root.querySelector('.status');
  const samples = root.querySelector('.sample-status');
  // Supply a local signed source via the native file picker. The app owns
  // verification, storage selection, navigation and every installation.
  let previousPower;
  let boot = 0;
  return power => {
    draw();
    fit(power);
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
  connect(root,v,lab,doc => live(root,doc,lab));
}

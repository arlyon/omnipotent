import { face, card } from './plates.mjs';
import { connect, nextFit, readings } from './runtime.mjs';

const workbench = `<a class="open" data-workbench="device">Open Workbench <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><path d="M4 14 14 4M4 4h10v10" stroke="currentColor" fill="none" stroke-width="1.5"/></svg></a>`;
const runtime = `<div class="runtime" data-status="loading">
  <div class="startup"><p class="message" role="status">Starting the firmware…</p>
    <button type="button" hidden class="retry">Try again</button>
    <a class="separate" hidden target="_blank" rel="noopener">Open separately ↗</a>
  </div>
</div>`;

function embedded(root) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="embedded">
    <div class="introduction">
      <h2>Try the <span>real thing.</span></h2>
      <p>This is the library you’d reach over local Wi-Fi. Here, the firmware runs right in your browser.</p>
      ${workbench}
    </div>
    <figure class="elevation">
      <div class="unit">${face}
        <button type="button" data-runtime disabled aria-label="Enlarge e-paper" aria-pressed="false"><canvas width="296" height="128"></canvas></button>
      </div>
      <figcaption><button type="button" data-runtime disabled class="magnify" aria-pressed="false">
        <svg width="21" height="21" viewBox="0 0 21 21" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="8" cy="8" r="6"/><path d="m12.5 12.5 6 6M5 8h6M8 5v6"/></svg>
        <span>Read display</span>
      </button></figcaption>
    </figure>
    ${runtime}
  </div>`));
  return doc => {
    const surface = doc.querySelector('#framebuffer canvas');
    const copy = root.querySelector('canvas');
    const figure = root.querySelector('figure');
    const zoom = root.querySelector('.magnify span');
    if (!surface) {
      figure.querySelectorAll('button').forEach(button => button.disabled = true);
      zoom.textContent = 'Display unavailable';
      return () => {};
    }
    for (const button of figure.querySelectorAll('button')) button.onclick = () => {
      const large = figure.classList.toggle('enlarged');
      for (const other of figure.querySelectorAll('button')) other.setAttribute('aria-pressed', String(large));
      zoom.textContent = large ? 'Show device' : 'Read display';
    };
    return () => {
      const label = surface.getAttribute('aria-label');
      if (copy.getAttribute('aria-label') === label) return;
      copy.getContext('2d').drawImage(surface,0,0);
      copy.parentElement.setAttribute('aria-description',label);
      copy.setAttribute('aria-label',label);
    };
  };
}

const steps = [
  ['Choose the card', 'Select microSD under Storage & downloads.', '.media-choice select'],
  ['Check its capacity', 'Open Storage breakdown for the total capacity.', '[aria-controls="storage-breakdown"]'],
  ['See what fits', 'Choose + Browse under Collections to compare sizes without downloading.', '#collections .heading button'],
];

function guided(root) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="guided">
    <div class="guide">
      <div class="guide-title">${card}<h2>Before you pack.</h2>
      <p>What fits on a virtual microSD card? Follow the steps in the live library to find out.</p></div>
      <ol>${steps.map(([title,detail],i) => `<li>
        <button type="button" data-runtime disabled aria-label="Find step ${i+1}: ${title}">
          <span class="number">0${i+1}</span><span>${title}</span><span class="pointer" aria-hidden="true">↗</span>
        </button><p>${detail}</p><output></output>
      </li>`).join('')}</ol>
      ${workbench}
    </div>
    ${runtime}
  </div>`));
  const rows = [...root.querySelectorAll('li')];
  return doc => {
    const fields = rows.map(row => row.querySelector('output'));
    fields.forEach(field => field.textContent = '');
    let wanted;
    function find() {
      if (wanted == null) return;
      const field = doc.querySelector(steps[wanted][2]);
      if (!field) return;
      wanted = null;
      const pane = doc.querySelector('#device-scroll');
      if (pane?.contains(field)) pane.scrollTop += field.getBoundingClientRect().top - pane.getBoundingClientRect().top - 56;
      field.focus({preventScroll:true});
      field.scrollIntoView({block:'nearest'});
      doc.querySelector('[data-locate]')?.removeAttribute('data-locate');
      field.dataset.locate = '';
      field.addEventListener('blur', () => field.removeAttribute('data-locate'), {once:true});
    }
    rows.forEach((row,i) => {
      row.querySelector('button').onclick = () => {
        wanted = i;
        if (!doc.querySelector('.media-choice')) doc.querySelector('#app nav a[href="/settings"]')?.click();
        find();
      };
    });
    function measure() {
      find();
      const [card, total, offers] = readings(doc);
      const now = [card, card && total, card && offers];
      rows.forEach((row,i) => {
        if (now[i] && fields[i].textContent !== now[i]) fields[i].textContent = now[i];
        row.toggleAttribute('data-done', !!fields[i].textContent);
      });
    }
    doc.querySelector('.device-panel').addEventListener('change', event => {
      if (event.target.closest('.media-choice')) {
        fields.forEach(field => field.textContent = '');
        queueMicrotask(measure);
      }
    });
    return measure;
  };
}

function linked(root, lab) {
  root.replaceChildren(document.createRange().createContextualFragment(`<div class="linked">
    <header><h2>Cut the power.</h2>
      <p>Remove the power modules from the model to stop the running firmware. Reconnect to bring the library back.</p>
      <button class="switch" type="button" data-runtime disabled>
        <svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8"><path d="M7.8 4.8a9 9 0 1 0 8.4 0M12 1v11"/></svg>
        <span>Disconnect power</span>
      </button>
    </header>
    ${runtime}
    <div class="bench-label"><p role="status"></p>${workbench}</div>
  </div>`));
  const button = root.querySelector('.switch');
  const status = root.querySelector('.bench-label p');
  return doc => {
    const scene = doc.querySelector('#scene');
    scene.setAttribute('aria-label','Drag or use arrow keys to orbit the model. Home resets the view.');
    let connected = true;
    let pending;
    function fit() {
      const actual = {
        batteries:doc.querySelectorAll('[data-layer=battery]').length,
        usb:!!doc.querySelector('[data-layer=usb]'),
        closed:doc.querySelector('#housing').checked,
      };
      const next = nextFit(actual, connected ? lab.state : {batteries:0,usb:false});
      if (next && !pending) {
        // The USB base loads asynchronously. Wait for the stack list to be
        // rebuilt rather than clicking its controls again during the import.
        const layer = doc.querySelector('[data-layer=head]');
        pending = layer;
        doc.querySelector(next).click();
      }
    }
    button.onclick = () => {
      if (button.getAttribute('aria-disabled') === 'true') return;
      connected = !connected;
      button.setAttribute('aria-disabled','true');
      fit();
    };
    return power => {
      if (!pending?.isConnected) pending = null;
      fit();
      const text = power === 'offline' ? 'Power disconnected' : power === 'online' ? 'Firmware running' : 'Booting firmware…';
      if (status.textContent !== text) status.textContent = text;
      button.setAttribute('aria-disabled',String(!!pending || power === 'starting'));
      button.querySelector('span').textContent = connected ? 'Disconnect power' : 'Reconnect power';
      root.querySelector('.linked').dataset.power = power;
    };
  };
}

export function mount(root,v,lab) {
  const render = {a:embedded,b:guided,c:linked}[v];
  connect(root,v,lab,render(root,lab));
}

<script>
  import {powerModules} from '../../js/module-tray.mjs';
</script>
<h3>Power modules</h3>
<p>Drag onto the device or tap to fit.</p>
<div id="modules">
  {#each powerModules as part}
    <button data-stack={part.id}>
      <img src={part.image} alt="" draggable="false">
      <strong>{part.name}</strong><small>{part.detail}</small>
    </button>
  {/each}
  <button data-stack="head">Add computer</button>
</div>
<h3>Your build</h3>
<div id="stack-list"></div>
<label id="case-option"><input type="checkbox" id="housing"> Show shell and cap</label>
<p id="stack-info" aria-live="polite"></p>

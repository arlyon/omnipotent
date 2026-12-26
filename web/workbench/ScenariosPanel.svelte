        <span class="kicker">03 / Four inks</span><h2>Screen scenarios.</h2>
        <p>Preview timed frames using the device renderer. Values are examples, not live sensor readings.</p>
        <p id="scenario-status" role="status"></p>
        <fieldset id="editor" disabled>
          <label>Scenario name<input id="scenario-name" maxlength="64"></label>
          <div class="row"><select aria-label="Saved scenarios" id="saved"></select><button id="new">New</button><button id="save" class="primary">Save</button></div>
          <h3>Timeline</h3><div id="frames" class="row"></div>
          <div class="row"><button id="restart" aria-label="Restart">↤</button><button id="play">Play</button><button id="step">Step</button><select aria-label="Playback speed" id="speed"><option value="1">1×</option><option value="2">2×</option><option value="4">4×</option></select><label><input id="loop" type="checkbox"> Loop</label></div>
          <div class="row"><button id="add-frame">Duplicate frame</button><button id="remove-frame">Delete frame</button></div>
          <h3>Apply a screen to this frame</h3><div id="presets" class="row"></div>
          <div class="fields"><label>Header<input id="field-header" maxlength="63"></label><label>Title<input id="field-title" maxlength="63"></label><label>Detail<input id="field-detail" maxlength="63"></label><label>Footer<input id="field-footer" maxlength="63"></label>
            <label>Icon<select id="field-icon"><option>moon</option><option>radio</option><option>books</option><option>mail</option><option>sun</option><option>battery</option></select></label>
            <label>Seconds<input id="field-seconds" type="number" min="1" max="300" required></label>
            <label>Battery %<input id="field-battery" type="number" min="0" max="100" placeholder="Hidden"></label><label>Storage %<input id="field-used" type="number" min="0" max="100" placeholder="Hidden"></label>
          </div>
          <label>Ink update<select id="waveform"><option value="partial">Partial · changed regions</option><option value="full">Full · flash and redraw</option><option value="instant">Instant</option></select></label>
          <button id="redraw">Flash and redraw</button>
          <label>Display edition<select id="edition"><option value="black-yellow">Black / yellow</option><option value="red-white">Red / white</option></select></label>
          <div class="row"><button id="export">Export JSON</button><button id="import-button">Import JSON</button><input hidden type="file" id="import" accept="application/json,.json"><button id="reset-scenario">Example</button></div>
        </fieldset>

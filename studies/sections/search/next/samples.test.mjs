import assert from 'node:assert/strict';
import test from 'node:test';
import {notes} from '../notes.mjs';
import {samples, publications, search, refinements, related, waveSpeed} from './samples.mjs';

test('the sample set keeps every original note once and indexes the additional tools', () => {
  assert.equal(samples.length,101);
  assert.deepEqual(new Set(publications),new Set(samples));
  for (const item of publications) assert.ok(search(item.title).includes(item), item.title);
  assert.deepEqual(search('electricity').map(item=>item.kind),['Calculator','Wiki','Game','Lesson','Tool']);
  assert.equal(search('games')[0].title,'All dark');
  assert.equal(new Set(samples.map(item => item.title)).size,samples.length);
  assert.deepEqual(search(' \t\n'),samples);
  for (const note of notes) assert.ok(search(note.title).some(item => item.body === note.body));
  assert.equal(notes.find(note => note.title === 'Solar cells in series').subject, 'Light');
  assert.deepEqual(search('SOLAR').map(item => item.kind),['Calculator','Article','Guide','Atlas','Clock']);
  assert.equal(search('radio')[0].kind,'Calculator');
  assert.equal(search('solar peak')[0].title,'Solar panel output');
  assert.equal(search('two shadows')[0].kind,'Guide');
});

test('all prefixes must match, presentation punctuation and duplicate terms do not affect ranking', () => {
  assert.deepEqual(search(' ＳＯＬＡＲ, solar!'),search('solar'));
  assert.deepEqual(search('sol pane').map(item => item.title),['Solar panel output']);
  assert.deepEqual(search('solar system').map(item => item.title),['The inner solar system']);
  for (const query of ['!?','🏁','太阳','<svg onload=alert(1)>','solar nonsense','\0']) assert.deepEqual(search(query),[]);
});

test('every offered refinement reduces the real results without dead ends', () => {
  for (const q of ['','solar','map','radio','water','water wave','a','light','xz']) {
    const hits = search(q), choices = refinements(q,hits);
    assert.equal(new Set(choices).size,choices.length);
    assert.ok(choices.length <= 3);
    for (const word of choices) {
      const next = search(`${q} ${word}`);
      assert.ok(next.length > 0 && next.length < hits.length);
      assert.ok(next.every(item => hits.includes(item)));
    }
  }
  assert.ok(refinements('water',search('water')).includes('wave'));
  assert.ok(refinements('water wave',search('water wave')).includes('speed'));
  assert.equal(search('water wave speed').length,1);
});

test('related items have the same authored subject, never the current item', () => {
  for (const item of samples) {
    const links = related(item);
    assert.equal(new Set(links).size,4);
    assert.ok(links.every(other => other !== item && other.subject === item.subject));
  }
});

test('local computations use their displayed units and physical assumptions', () => {
  const tool = q => search(q)[0].result;
  assert.equal(tool('solar panel')(20,4),'80 Wh');
  assert.equal(tool('solar panel')(5,1.5),'7.5 Wh');
  assert.equal(tool('solar panel')(100,0),'0 Wh');
  assert.equal(tool('solar time')(-180),'00:00');
  assert.equal(tool('solar time')(180),'00:00');
  assert.equal(tool('solar time')(-1),'11:56');
  assert.equal(tool('solar time')(45),'15:00');
  assert.equal(tool('solar system')(176),'2.00 Mercury orbits');
  assert.equal(tool('radio wavelength')(100),'3.00 m');
  assert.ok(Math.abs(waveSpeed(8)*8 - 99.92) < .01);
  assert.equal(tool('water wave')(8),'12.5 m/s');
  assert.equal(tool('maps')(1),'0.25 km');
  assert.equal(tool('light')(90),'41.8°');
});

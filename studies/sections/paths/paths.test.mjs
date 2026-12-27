import {test} from 'node:test';
import assert from 'node:assert/strict';
import {access} from './network.mjs';
import {handoff} from './handoff.mjs';

test('cutting the internet removes publisher access, not local browsing', () => {
  assert.deepEqual(access(true, true), {updates: true, browser: true});
  assert.deepEqual(access(false, true), {updates: false, browser: true});
});

test('a sleeping library serves nothing even when the internet is available', () => {
  for (const online of [true, false]) {
    assert.deepEqual(access(online, false), {updates: false, browser: false});
  }
});

test('a recipient cannot open a collection until the publisher copy has been passed on', () => {
  const publisher = {stop: 0};
  assert.deepEqual(handoff(publisher, 'peer'), publisher);
  const local = handoff(publisher, 'keep');
  assert.deepEqual(local, {stop: 1});
  assert.deepEqual(handoff(local, 'open'), local);
  assert.deepEqual(handoff(local, 'turn'), local);
});

for (const route of ['card', 'peer']) {
  test(`recipient via ${route} can read both pages and restart from the publisher`, () => {
    const delivered = handoff({stop: 1}, route);
    assert.deepEqual(delivered, {stop: 2, route});
    const opened = handoff(delivered, 'open');
    assert.deepEqual(opened, {...delivered, page: 1});
    const turned = handoff(opened, 'turn');
    assert.deepEqual(turned, {...delivered, page: 2});
    assert.deepEqual(handoff(turned, 'turn'), opened);
    assert.deepEqual(handoff(turned, 'restart'), {stop: 0});
  });
}

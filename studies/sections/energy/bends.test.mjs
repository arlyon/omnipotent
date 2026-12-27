import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFile} from 'node:fs/promises';
import {puzzle, turn, trace, resume} from './bends.mjs';
import {cover, gameDigest} from './takeaway.mjs';

test('the downloadable game matches the accepted source and preview', async () => {
  const bytes = await readFile(new URL('./bends.mjs', import.meta.url));
  assert.equal(createHash('sha256').update(bytes).digest('hex'), gameDigest);
  const game = puzzle(1);
  assert.deepEqual({...game, route: trace(game).route}, cover);
});

test('turning a tile can join the terminals, and a saved copy resumes that position', () => {
  const original = puzzle(1);
  assert.equal(trace(original).solved, false);
  const solved = turn(original, 17);
  assert.equal(trace(solved).solved, true);
  assert.equal(solved.moves, 1);
  assert.equal(turn(solved, 17).tiles, original.tiles);
  assert.deepEqual(resume(JSON.parse(JSON.stringify(solved))), solved);
  assert.deepEqual(resume({...solved, tiles: 'invalid'}), original);
});

test('successive puzzles start unsolved and admit a six-column path', () => {
  for (let level = 1; level <= 100; level++) {
    const game = puzzle(level);
    assert.equal(trace(game).solved, false);
    const tiles = [...game.tiles];
    let y = game.start;
    for (let x = 0; x < 6; x++) {
      const up = y > game.goal || (y === game.goal && y > 0);
      tiles[y * 6 + x] = up ? '1' : '0';
      y += up ? -1 : 1;
      tiles[y * 6 + x] = up ? '1' : '0';
    }
    assert.equal(trace({...game, tiles: tiles.join('')}).solved, true);
  }
});

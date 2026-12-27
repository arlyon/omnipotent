// The downloadable Bends game. One bit per tile selects the pair of bends.
const cols = 6;
const rows = 5;

// Sides clockwise: north, east, south, west. Each bend has exactly two ends;
// a path starting outside the board must eventually leave it again.
export function trace({tiles, start, goal}) {
  const route = [];
  let x = 0, y = start, side = 3;
  while (x >= 0 && x < cols && y >= 0 && y < rows) {
    const index = cols * y + x;
    const exit = side ^ (tiles[index] === '0' ? 1 : 3);
    route.push(index * 2 + (side === 2 || exit === 2 ? 1 : 0));
    if (exit === 0) y--;
    if (exit === 1) x++;
    if (exit === 2) y++;
    if (exit === 3) x--;
    side = exit ^ 2;
  }
  return {route, solved: x === cols && y === goal};
}

export function puzzle(level) {
  if (level === 1) return {level, start: 2, goal: 2, moves: 0, tiles: '010011110010101111010100011000'};
  let state = level;
  function draw(n) {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return Math.floor(state * n / 4294967296);
  }
  // Six alternating vertical and horizontal steps can reach any exit
  // of the same row parity. Replays use the same starting arrangement.
  const start = draw(rows);
  const goal = start % 2 + 2 * draw(start % 2 ? 2 : 3);
  const game = {level, start, goal, moves: 0};
  do {
    game.tiles = Array.from({length: cols * rows}, () => draw(2)).join('');
  } while (trace(game).solved);
  return game;
}

export function resume(saved) {
  if (!Number.isSafeInteger(saved?.level) || saved.level < 1 || !Number.isSafeInteger(saved.moves) || saved.moves < 0
    || typeof saved.tiles !== 'string' || !/^[01]{30}$/.test(saved.tiles)) return puzzle(1);
  return {...puzzle(saved.level), tiles: saved.tiles, moves: saved.moves};
}

export function turn(game, index) {
  const tiles = game.tiles.slice(0, index) + (game.tiles[index] === '0' ? '1' : '0') + game.tiles.slice(index + 1);
  return {...game, tiles, moves: game.moves + 1};
}

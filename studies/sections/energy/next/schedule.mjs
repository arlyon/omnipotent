export const day = 1440;
const minimum = 120;
const clock = minutes => ((minutes % day) + day) % day;
export const close = ({wake, duration}) => clock(wake + duration);

// Nine o’clock sits on the left; increasing times run clockwise.
export const angle = minutes => (minutes - 540) * 2 * Math.PI / day;
export const dialMinute = (x, y) => clock(540 + Math.atan2(-y, -x) * day / (2 * Math.PI));
export const turn = (from, to) => clock(to - from + day / 2) - day / 2;

// Unwrap each endpoint relative to the fixed one so passing midnight is continuous.
// A zero clock difference denotes 24 h, never a closed machine.
export function editTime(state, part, time) {
  const end = part === 'sleep' ? time : close(state);
  const start = part === 'wake' ? time : state.wake;
  const duration = Math.max(minimum, clock(end - start) || day);
  return {wake: part === 'wake' ? clock(end - duration) : start, duration};
}

export function bounds({wake, duration}, part) {
  if (part === 'arc') return {min: 0, now: wake, max: day - 1};
  if (part === 'wake') return {min: 0, now: day - duration, max: day - minimum};
  return {min: minimum, now: duration, max: day};
}

export function move(state, part, delta) {
  if (part === 'arc') return {wake: clock(state.wake + delta), duration: state.duration};
  const {min, now, max} = bounds(state, part);
  const step = Math.min(max, Math.max(min, now + delta)) - now;
  return part === 'wake'
    ? {wake: clock(state.wake + step), duration: state.duration - step}
    : {wake: state.wake, duration: state.duration + step};
}

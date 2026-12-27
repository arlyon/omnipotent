export const targetDays = 365;
const usableFraction = .8;
// BAK N21700CX-65E nominal ratings; mechanical fit is not yet verified.
const cellMAh = 6500, cellVoltage = 3.6;
const nominalWh = 3 * cellMAh / 1000 * cellVoltage;
export const cartridgeAssumption = `three ${cellMAh.toLocaleString('en-US')} mAh cells at ${cellVoltage} V`;
export const cartridgeWh = nominalWh * usableFraction;

// The Pi reference is continuous idle. Average the scheduled load over a day,
// rather than pretending to know the time of each individual search.
export function endurance(batteries, dailyMWh) {
  function supply(wh, watts) {
    const stored = Math.round(wh * 3600);
    const usable = stored * usableFraction;
    return {stored, usable, watts, seconds:usable / watts};
  }
  return {
    pi: supply(20 * 3.7, 5.1 * .6),
    device: batteries ? supply(batteries * nominalWh, dailyMWh / 24000) : null
  };
}
export const months = [
  ['April', 30], ['May', 31], ['June', 30], ['July', 31], ['August', 31], ['September', 30],
  ['October', 31], ['November', 30], ['December', 31], ['January', 31], ['February', 28], ['March', 31]
];

export function calendarAt(hours) {
  let day = Math.floor(hours / 24) % targetDays;
  for (const [name, length] of months) {
    if (day < length) return `${name} ${day + 1}, ${String(hours % 24).padStart(2, '0')}:00`;
    day -= length;
  }
}

// Currents are total load at 3.3 V, not increments above the connected baseline.
export function dailyPower({batteries, idleMA, searches, seconds, searchMA, minutes, transferMA, nightMA, hours=12}) {
  const searchHours = searches * seconds / 3600;
  const transferHours = minutes / 60;
  const idleHours = hours - searchHours - transferHours;
  if(idleHours<0||hours>24)throw new RangeError('Active time must fit inside the daily schedule');
  const mWh = {
    idle: 3.3 * idleMA * idleHours,
    search: 3.3 * searchMA * searchHours,
    transfer: 3.3 * transferMA * transferHours,
    night: 3.3 * nightMA * (24-hours)
  };
  const total = Object.values(mWh).reduce((a, b) => a + b);
  const usable = batteries * cartridgeWh * 1000;
  const budget = batteries ? usable / targetDays : null;
  return {
    mWh, total, budget,
    remaining: batteries ? budget - total : null,
    days: batteries ? Math.floor(usable / total) : null
  };
}

// Design assumptions, not bench measurements. USB input is excluded.
export const profile=Object.freeze({idleMA:2.5,searchMA:120,transferMA:220,seconds:5,sleepMA:.05});
export function estimate({batteries,duration,searches,minutes,night}){
  return dailyPower({...profile,batteries,searches,minutes,hours:duration/60,nightMA:night==='off'?0:profile.sleepMA});
}

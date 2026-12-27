// The dial gives each operation the same travel. separate() uses unequal
// intervals, ending at 96 mm. Only once clear can the stack move out to view.
export function railPosition(step) {
  const progress = step<=2 ? .13*step : Math.min(.78,.26+(step-2)*.65);
  const clearance = .025*Math.max(0,(step-2.8)/.2);
  return {progress,clearance};
}

// A0 is a direct feed, not a charger. Never put an A0 board under a cell stack.
export function powerChoice(batteries) {
  return {batteries,usb:batteries===0};
}

// The model's shoulders are 80 mm apart. A0 uses the KiCad datum, as in bench-view.
export function layerOffsets(count, separation) {
  const gap=.024*separation;
  return count ? [gap,0,...(count===2 ? [-.08-gap] : [])] : [gap, .081-.0045795];
}

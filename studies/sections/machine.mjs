// The homepage has one physical machine. Other peers and standalone Workbench
// sessions don't share its contacts, flash or connection to the publisher.
export function createMachine() {
  const listeners = new Set();
  const screens = new Set();
  let contacts = {powered:false, attached:false, online:true};
  let move, requested, ink;
  function update(patch) {
    if (Object.keys(patch).every(key => contacts[key] === patch[key])) return;
    contacts = {...contacts, ...patch};
    for (const listener of listeners) listener(contacts);
  }
  function paint(canvas) {
    if (!ink) return;
    canvas.getContext('2d').drawImage(ink,0,0);
    canvas.ariaLabel = ink.ariaLabel;
  }
  return {
    get state(){return contacts;},
    watch(listener){listeners.add(listener);listener(contacts);return ()=>listeners.delete(listener);},
    setInternet(online){update({online});},
    setContacts(powered,attached){update({powered,attached});},
    bindAssembly(action){move=action;if(requested!==undefined)move(requested);},
    assemble(closed){requested=closed;move?.(closed);},
    addScreen(canvas){screens.add(canvas);paint(canvas);},
    show(canvas){
      if(!contacts.attached)return;
      ink=canvas;
      for(const screen of screens)paint(screen);
    },
  };
}

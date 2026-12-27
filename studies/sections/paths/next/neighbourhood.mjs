// Two rings of six, linked across the rungs. Every machine has three direct
// peers. No triangles: crossing a link reveals a different neighbourhood.
export function createNetwork(finishes, initial, random=Math.random) {
  const colours=finishes.filter(name=>name!==initial);
  for(let i=colours.length-1;i>0;i--){
    const j=Math.floor(random()*(i+1));
    [colours[i],colours[j]]=[colours[j],colours[i]];
  }
  colours.unshift(initial);
  const nodes=Array.from({length:12},(_,id)=>{
    const row=id<6?0:6;
    return {id,finish:colours[(id+(row?3:0))%6],awake:true,
      neighbours:[row+(id+5)%6,(id+6)%12,row+(id+1)%6],
      files:new Set([id%4,(id+2)%4])};
  });
  const trail=[0];
  return {
    nodes,trail,online:true,
    get current(){return nodes[trail.at(-1)];},
    get nearby(){return this.current.neighbours.filter(id=>!trail.includes(id));},
    visit(id){
      const earlier=trail.indexOf(id);
      if(earlier>=0)trail.length=earlier+1;
      else if(this.current.neighbours.includes(id))trail.push(id);
      else throw new RangeError('Not a neighbour or previous hop');
    },
    source(file){
      if(!this.current.awake)return;
      return this.current.neighbours.map(id=>nodes[id]).find(peer=>peer.awake&&peer.files.has(file));
    },
    copy(file){
      const source=this.source(file);
      if(!source||this.current.files.has(file))return false;
      this.current.files.add(file);
      return true;
    }
  };
}

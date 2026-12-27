import {sections, keys, finishes, variant, choice, stateFrom, stateTo, order, curated, choices, recipeFrom, letters, isRevision} from './catalogue.mjs';
import {setupType} from './type.mjs';
import {preferredFinish} from '../../js/finish.mjs';
const $ = id=>document.getElementById(id);
const q = new URLSearchParams(location.search);
const modes = ['single','compare','page'];
let mode=q.get('mode')==='curated'?'page':choice(modes,q.get('mode')), key=choice(keys,q.get('section'));
const recipe=recipeFrom(q);
$('total').textContent=`${keys.reduce((n,k)=>n+choices(k).length,0)} studies`;
const selected=()=>recipe[keys.indexOf(key)];
const alternate=()=>selected()==='a'?'b':'a';
let other=variant(key,q.get('vs')||alternate());
const config=stateFrom(q);
config.finish=preferredFinish(q.get('colour'));
const addType=setupType(q,sync);
$('width').value=choice([...$('width').options].map(o=>o.value),q.get('width'));
$('width').oninput=()=>{sync();fit();};
function params(){
  const p=new URLSearchParams({section:key,p:recipe.join(''),mode,vs:other});
  p.set('width',$('width').value);
  addType(p);
  stateTo(p,config);
  return p;
}
function target(i=0){
  const p=params();
  p.delete('width');p.delete('vs');
  if(mode!=='page'){p.set('v',i?other:selected());p.delete('p');p.delete('mode');}
  return `preview.html?${p}`;
}
const frames=()=>[...document.querySelectorAll('iframe')];
function sync(source){
  history.replaceState(null,'',`?${params()}`);
  $('clean').href=target();
  $('colour').textContent=config.finish;
  for(const b of $('finishes').children)b.setAttribute('aria-pressed',String(b.title===config.finish));
  frames().forEach((f,i)=>{
    const url=target(i);f.closest('.pane').querySelector('a').href=url;
    if(f.contentWindow!==source) f.contentWindow.postMessage({type:'settings',query:url.split('?')[1]},location.origin);
  });
}
window.addEventListener('message',e=>{
  if(e.origin!==location.origin||!frames().some(f=>f.contentWindow===e.source))return;
  if(e.data?.type==='navigate'&&keys.includes(e.data.key)){
    key=e.data.key;mode='single';other=alternate();render();return;
  }
  if(e.data?.type==='configuration'){
    Object.assign(config,stateFrom(new URLSearchParams(e.data.query)));sync(e.source);
  }
});
function fit(){
  for(const f of frames()){
    const {clientWidth:w,clientHeight:h}=f.parentElement;
    const width=+$('width').value||w, scale=Math.min(1,w/width);
    f.style.width=`${width}px`;f.style.height=`${Math.ceil(h/scale)}px`;f.style.transform=`translateX(-50%) scale(${scale})`;
  }
}
const observer=new ResizeObserver(fit);
function select(k,short,second=false){
  const sel=document.createElement('select');
  sel.setAttribute('aria-label',`${second?'Comparison':sections[k][0]} variant`);
  choices(k).forEach((title,i)=>{
    const code=letters[i];
    const caption=`${code.toUpperCase()}  /  ${title}${isRevision(k,code)?' · New':''}`;
    const opt=new Option(short?code.toUpperCase():caption,code);opt.title=caption;sel.add(opt);
  });
  sel.value=second?other:recipe[keys.indexOf(k)];
  sel.title=sel.selectedOptions[0].title;
  sel.classList.toggle('new',isRevision(k,sel.value));
  sel.onchange=()=>{
    if(second)other=sel.value;
    else {recipe[keys.indexOf(k)]=sel.value;key=k;if(other===selected())other=alternate();}
    render();
    const area=short?$('rail'):$('previews');
    area.querySelector(`[aria-label="${sel.getAttribute('aria-label')}"]`)?.focus({preventScroll:true});
  };
  return sel;
}
function render(){
  observer.disconnect();$('previews').replaceChildren();$('list').replaceChildren();
  for(const b of document.querySelectorAll('[data-mode]'))b.setAttribute('aria-pressed',String(b.dataset.mode===mode));
  order.forEach((k,i)=>{
    const entry=document.createElement('div');entry.className='entry';
    const b=document.createElement('button'), no=document.createElement('span');no.textContent=String(i+1).padStart(2,'0');
    b.append(no,sections[k][0]);b.setAttribute('aria-pressed',String(key===k));
    b.onclick=()=>{key=k;other=alternate();if(mode==='page')mode='single';render();if(narrow.matches)fold(true);};
    entry.append(b,select(k,true));$('list').append(entry);
  });
  for(let i=0;i<(mode==='compare'?2:1);i++){
    const pane=document.createElement('div'),bar=document.createElement('div'),viewport=document.createElement('div'),f=document.createElement('iframe'),link=document.createElement('a');
    pane.className='pane';bar.className='bar';viewport.className='viewport';
    if(mode==='page')bar.textContent=keys.every((k,i)=>recipe[i]===curated[k])?'Curated homepage':'Full page · 10 sections';else bar.append(select(key,false,!!i));
    link.textContent='Open ↗';link.target='_blank';link.rel='noopener';bar.append(link);
    f.title=mode==='page'?'Composed homepage':`${sections[key][0]} ${i?other:selected()}`;
    f.onload=()=>f.contentWindow.postMessage({type:'settings',query:target(i).split('?')[1]},location.origin);
    f.src=target(i);viewport.append(f);pane.append(bar,viewport);$('previews').append(pane);observer.observe(viewport);
  }
  fit();sync();
}
for(const [name,[a,b]] of Object.entries(finishes)){
  const button=document.createElement('button');button.title=name;button.setAttribute('aria-label',name);
  button.style.background=`linear-gradient(115deg, ${a} 58%, ${b} 58%)`;
  button.onclick=()=>{config.finish=name;sync();};$('finishes').append(button);
}
for(const b of document.querySelectorAll('[data-mode]'))b.onclick=()=>{mode=b.dataset.mode;if(other===selected())other=alternate();render();};
function fold(closed){document.body.classList.toggle('fold',closed);$('menu').setAttribute('aria-expanded',String(!closed));}
const narrow=matchMedia('(max-width:840px)');fold(narrow.matches);narrow.onchange=()=>fold(narrow.matches);
$('menu').onclick=()=>fold(!document.body.classList.contains('fold'));
$('show-type').onclick=()=>{
  fold(false);
  $('rail').scrollTop=$('type').getBoundingClientRect().top-$('rail').getBoundingClientRect().top+$('rail').scrollTop;
  $('font').focus({preventScroll:true});
};
$('curated').onclick=()=>{
  keys.forEach((k,i)=>recipe[i]=curated[k]);
  mode='page';key='hero';other='c';render();if(narrow.matches)fold(true);
};
$('reset').onclick=render;
$('clear').onclick=()=>{Object.assign(config,stateFrom(new URLSearchParams()));render();};
$('share').onclick=async()=>{
  try{await navigator.clipboard.writeText(location.href);$('notice').textContent='Catalogue link copied';}
  catch{$('notice').textContent='Copy the URL in the address bar';}
  setTimeout(()=>$('notice').textContent='',2600);
};
render();

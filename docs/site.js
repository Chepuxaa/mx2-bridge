const $ = s => document.querySelector(s);
const all = s => [...document.querySelectorAll(s)];
const words = {
  map: ['Controller','Пульт'], lights: ['Lighting','Подсветка'], setup: ['Setup','Установка'],
  for: ['for','для'],
  lead: ['MX2 Bridge connects your controller to djay Pro on Windows. Mix on two decks with Neural Mix, effects and RGB feedback.', 'Управляй обеими деками, стемами и эффектами в djay Pro на Windows. MX2 Bridge передаёт команды и обновляет подсветку пульта.'],
  download: ['Download for Windows','Скачать для Windows'], explore: ['Explore controls','Изучить пульт'],
  test:['Test CLIP','Проверить CLIP'], mapTitle: ['Controls','Управление'], mapHelp: ['Select a control or hold Shift to explore shortcuts.', 'Выбери элемент на пульте. Удерживай Shift, чтобы увидеть сочетания.'],
  guide: ['Full control guide','Полное руководство'],
  ledTitle: ['See the underglow','Подсветка корпуса'], ledHelp: ['Simulation · Six LEDs on each side and two nine-segment level meters.', 'По шесть светодиодов с каждого бока. В центре — шкалы уровня дек A и B.'],
  setTitle: ['Get connected','Подключение'], release: ['Release notes & checksum','Релиз и контрольная сумма'],
  issue: ['Report an issue','Сообщить о проблеме'],
  about: ['An independent project by Chepuxaa. Unaffiliated with Native Instruments or Algoriddim.', 'Независимый проект Chepuxaa. Native Instruments и Algoriddim не участвуют в разработке.']
};
const steps = [
  [['Prepare your MX2','Подготовь MX2'],['Use Windows 11 x64 with Windows MIDI Services and virtual loopback support. Install the Native Instruments ASIO driver for MX2 audio. Open djay once, close it and Traktor, then connect the MX2 in Native mode.','Понадобится Windows 11 x64 с Windows MIDI Services и поддержкой виртуальных портов. Для звука через MX2 установи ASIO-драйвер Native Instruments. Открой djay один раз, закрой его и Traktor. Подключи MX2 в режиме Native.']],
  [['Install MX2 Bridge','Установи MX2 Bridge'],['Compare the unsigned installer with the SHA-256 checksum on GitHub. Run setup in Russian. Choose ASIO for main outputs 1–2 and headphones 3–4, and OSC for meters and track timing. Leave both unchecked to keep your settings.','Сверь SHA-256 установщика без цифровой подписи с контрольной суммой на GitHub. Запусти установку. ASIO назначает мастер на выходы 1–2 и наушники на 3–4. OSC включает шкалы и таймер. Сними обе галочки, чтобы сохранить свои настройки.']],
  [['Select the mapping','Выбери профиль'],['Open djay → Settings → MIDI Devices. Select MX2 Bridge as both the port and profile. Leave MX2 Engine alone. If needed, enable OSC in Advanced at 127.0.0.1 on port 10000.','В djay открой Settings → MIDI Devices. Выбери MX2 Bridge и как порт, и как профиль. MX2 Engine оставь свободным. При необходимости включи OSC в Advanced на 127.0.0.1, порт 10000.']],
  [['Check both decks','Проверь обе деки'],['Look for the gold tray icon. Press VIEW twice, turn BROWSE one click and check both audio outputs at low volume. Enable load protection in djay before playing.','Значок в трее должен стать золотым. Дважды нажми VIEW, прокрути BROWSE на один шаг и проверь оба выхода на малой громкости. Перед игрой включи защиту от загрузки на играющую деку.']]
];
const questions = [
  [['Is this a standalone MIDI mapping?','Это обычный MIDI-профиль?'],['Keep MX2 Bridge running in the tray. It reads native USB HID input, sends MIDI to djay and drives the LEDs. The mapping works with the bridge. Audio stays in djay.','Оставь MX2 Bridge работающим в трее. Он читает USB HID, передаёт MIDI в djay и управляет светодиодами. Профиль работает вместе с мостом. Звуком управляет djay.']],
  [['Why is the controller dark?','Почему пульт не горит?'],['The bridge releases the MX2 when djay closes. Open djay, check the profile and close other controller apps. A grey tray icon means waiting. Red signals a connection, mapping or lighting issue. Hover over the icon for details.','При закрытии djay мост освобождает MX2. Открой djay, проверь профиль и закрой другие программы управления пультом. Серый значок означает ожидание. Красный предупреждает о проблеме с подключением, профилем или светом. Наведи курсор на значок для подробностей.']],
  [['Why did the startup wave skip?','Почему не было стартовой волны?'],['Both decks must report that they are stopped. Leave buttons and jogs untouched during startup. Playback, audio activity or a control command can skip the animation.','Обе деки должны подтвердить паузу. При подключении отпусти кнопки и джоги. Воспроизведение, звуковой сигнал или команда с пульта могут отменить анимацию.']],
  [['Where are the meters and end warning?','Где шкалы и предупреждение о конце трека?'],['Start OSC transmission to 127.0.0.1 on port 10000 in djay. If you loaded a track before connecting, restart OSC or reload the track on a stopped deck. The red CLIP lamp uses MIDI independently.','Включи передачу OSC на 127.0.0.1, порт 10000. Если трек загружен до подключения, перезапусти OSC или заново загрузи трек на остановленной деке. Красная лампа CLIP работает отдельно через MIDI.']],
  [['What if controls double after sleep?','Что делать, если после сна команды дублируются?'],['Stop both decks. Choose Переподключить MX2 (Reconnect MX2) in the tray and wait for the lights. If needed, restart djay and check Audio Devices. Test VIEW, one BROWSE click and sound before your set.','Останови обе деки. В трее выбери «Переподключить MX2» и дождись подсветки. Если нужно, перезапусти djay и проверь Audio Devices. Перед сетом проверь VIEW, один шаг BROWSE и звук.']]
];
const modes = [
  [['Idle','Покой'],['Both sides stay blue when the decks are idle.','В покое обе стороны горят синим.']],
  [['Scratch','Скретч'],['A white trail follows the motion of the jog.','Белый след движется за джогом.']],
  [['Loop','Петля'],['Green waves mirror each other in time with the loop.','Зелёные волны движутся зеркально в ритме петли.']],
  [['Reverse','Реверс'],['Hold REV on a deck to send a red wave along its edge.','Удерживай REV на деке, чтобы по её краю прошла красная волна.']],
  [['Last 30 seconds','Последние 30 секунд'],['Red flashes once a second during playback, except in a loop or reverse.','В конце трека красный мигает раз в секунду. На паузе, в петле и при реверсе предупреждение отключено.']]
];
let lang=0, zone=0, mode=0, locked=false, held=false;
const t = pair => pair[lang];
const el = (tag, text) => {
  const node=document.createElement(tag);
  if(text!==undefined) node.textContent=text;
  return node;
};
const select = (btn,on) => btn.setAttribute('aria-pressed',String(on));
function makeButton(group,action){
  const button=el('button');
  button.addEventListener('click',action);
  $(group).append(button);
  return button;
}

let view=0;
const slides=all('.studio figure');
function gallery(n){
  view=(n+slides.length)%slides.length;
  slides.forEach((s,i)=>s.hidden=i!==view);
  all('.slides button').forEach((b,i)=>select(b,i===view));
}
slides.forEach((s,i)=>makeButton('.slides',()=>gallery(i)).setAttribute('aria-label','MX2 · '+(i+1)));
$('#next').onclick=()=>gallery(view+1);
$('#prev').onclick=()=>gallery(view-1);
gallery(0);
let touchX;
$('.studio').addEventListener('touchstart',e=>{touchX=e.changedTouches[0].clientX},{passive:true});
$('.studio').addEventListener('touchend',e=>{const delta=touchX-e.changedTouches[0].clientX;if(Math.abs(delta)>50)gallery(view+Math.sign(delta))});

// Hit areas follow the actual 1400 × 788 top view, cropped to 1007 × 640.
// Coordinates are centres in the uncropped image. All drawing uses the same scale.
let focused=0, lightTab=false;
const hitAreas=[];
const px=(n,span)=>n/span*100+'%';
function hit(z,r,x,y,w,h=w,round=h===w){
  const button=makeButton('#spots',()=>{
    if(lightTab)openTab(false);
    if(z<0){locked=!locked;mapping();return}
    zone=z;focused=r;mapping();
  });
  const a={z,r,button};
  hitAreas.push(a);
  button.tabIndex=-1;
  button.style.cssText='left:'+px(x-196,1007)+';top:'+px(y-74,640)+';width:'+px(w,1007)+';height:'+px(h,640)+';border-radius:'+(round?'50%':'4px');
}
for(const offset of [0,616]){
  const area=(z,r,x,...rest)=>hit(z,r,x+offset,...rest);
  area(0,0,391,366,309);
  area(0,0,528,244,34);area(0,0,553,280,34);
  area(0,1,243,598,58);area(0,1,243,667,58);
  area(0,2,228,280,34);area(0,3,255,244,34);
  area(-1,0,243,526,51,25);
  for(let n=0;n<4;n++){
    const x=315.5+n*50.3;
    area(1,n,x,600,46,23);
    for(const y of [639,678])area(1,0,x,y,46,35);
    const fx=243+n*59.2;
    area(4,n?1:0,fx,113,44);area(4,n?1:0,fx,164,44);
  }
  area(2,0,315,556,45);area(2,1,466,556,45);area(2,2,391,556,48,25);
  area(3,0,524,150,56);area(3,1,524,103,60,24);area(3,2,508,198,28,24);area(3,3,540,198,28,24);
  area(7,0,539,628,44,140);area(7,1,539,526,60,24);
}
for(const x of [628,770]){
  hit(4,2,x,162,55,24);
  hit(5,0,x,582,44,111);
  for(const y of [113,210,270,330])hit(5,1,x,y,44);
  hit(5,3,x,490,51,25);
  hit(6,2,x,392,44);hit(6,2,x,441,44);
}
hit(5,0,699,678,106,38);
hit(5,2,699,113,44);hit(5,2,699,154,16);
hit(5,3,699,270,44);hit(5,3,699,330,44);
hit(5,5,699,490,35);
for(const x of [676,722])hit(5,4,x,189,19,88);
hit(6,0,699,403,54,54,false);hit(6,1,699,444,53,24);
const channelMeters=all('.vu').map(v=>{
  const lamps=[];
  for(let i=0;i<9;i++){
    const dot=el('i');
    dot.style.top=px(224.5-74-i*8.9,640);
    v.append(dot);lamps.push(dot);
  }
  return lamps;
});
function level(side,n){
  channelMeters[side].forEach((lamp,i)=>lamp.classList.toggle('on',i<n));
}
function highlight(row){
  hitAreas.forEach(({z,r,button})=>{
    button.classList.toggle('target',(z===zone&&r===row)||(z===-1&&(locked||held))||(zone===7&&row===2&&z===7&&r===1));
  });
  all('#assignments button').forEach((btn,i)=>select(btn,row===i));
}
function mapping(){
  const shift=locked||held;
  select($('#shift'),shift);
  $('#zones').value=zone;
  hitAreas.forEach(({z,r,button})=>{
    button.title=z<0?'SHIFT':zones[z].rows[r][0];
    button.setAttribute('aria-label',button.title);
  });
  $('#assignments').replaceChildren(...zones[zone].rows.map(([name,normal,extra],i)=>{
    const row=el('div'), hasShift=shift&&extra;
    const label=el('dt'),key=el('button',(hasShift?'SHIFT + ':'')+name);
    label.append(key);
    row.append(label,el('dd',t(hasShift?extra:normal)));
    row.addEventListener('mouseenter',()=>highlight(i));
    row.addEventListener('mouseleave',()=>highlight(focused));
    key.addEventListener('focus',()=>highlight(i));
    row.onclick=()=>{focused=i;highlight(i)};
    return row;
  }));
  highlight(focused);
}
function openTab(light){
  lightTab=light;
  $('#lighting').hidden=!light;
  $('.mapInfo').hidden=light;
  $('#shift').hidden=light;
  $('#controller').classList.toggle('lightTab',light);
  select($('#showMap'),!light);
  select($('#showLight'),light);
  $('.diagram p').textContent=t(words[light?'ledHelp':'mapHelp']);
  paintLights(140);
  watchNav();
}
$('#zones').onchange=e=>{zone=Number(e.target.value);focused=0;mapping()};
function switchTab(light){
  const hash=light?'#lighting':'#controller';
  if(location.hash!==hash)try{history.replaceState(null,'',hash)}catch{}
  openTab(light);
}
$('#showMap').onclick=()=>switchTab(false);
$('#showLight').onclick=()=>switchTab(true);
function visit(light){
  openTab(light);
  $('#controller').scrollIntoView();
}
function follow(){
  if(['#lighting','#controller'].includes(location.hash))visit(location.hash==='#lighting');
}
window.addEventListener('hashchange',follow);
for(const a of all('nav a').slice(0,2)){
  a.addEventListener('click',e=>{
    e.preventDefault();
    if(location.hash!==a.hash)try{history.pushState(null,'',a.hash)}catch{}
    visit(a.hash==='#lighting');
  });
}

$('#shift').onclick=()=>{locked=!locked;mapping()};
function hold(value){if(value!==held){held=value;mapping()}}
window.addEventListener('keydown',e=>{if(e.key==='Shift')hold(true)});
window.addEventListener('keyup',e=>{if(e.key==='Shift')hold(false)});
window.addEventListener('blur',()=>hold(false));
modes.forEach((m,i)=>makeButton('#modes',()=>{mode=i;lighting()}));
function lighting(){
  all('#modes button').forEach((btn,i)=>{
    btn.textContent=t(modes[i][0]);
    select(btn,i===mode);
  });
  $('#lightText').textContent=t(modes[mode][1]);
  paintLights(140);
}
function translate(code){
  lang=Number(code==='ru');
  document.documentElement.lang=lang?'ru':'en';
  document.title=t(['MX2 Bridge — Traktor MX2 for djay Pro on Windows','MX2 Bridge — Traktor MX2 для djay Pro на Windows']);
  all('[data-t]').forEach(n=>n.textContent=t(words[n.dataset.t]));
  all('.language button').forEach(b=>select(b,b.lang===document.documentElement.lang));
  $('.guide').href='https://github.com/Chepuxaa/mx2-bridge/blob/main/docs/Guide.'+document.documentElement.lang+'.md';
  $('#zones').replaceChildren(...zones.map((z,i)=>new Option(t(z.title),i)));
  openTab(lightTab);
  $('#modes').setAttribute('aria-label',t(words.lights));
  const open=all('details').map(n=>n.open);
  $('#steps').replaceChildren(...steps.map(([title,text])=>{
    const li=el('li');li.append(el('h3',t(title)),el('p',t(text)));return li;
  }));
  $('#answers').replaceChildren(...questions.map(([q,a],i)=>{
    const d=el('details');d.open=!!open[i];d.append(el('summary',t(q)),el('p',t(a)));return d;
  }));
  mapping();lighting();sizeLabel();
}
all('.language button').forEach(b=>b.onclick=()=>{
  translate(b.lang);
  try{localStorage.setItem('mx2.lang',b.lang)}catch{}
});
function toggleNav(on){
  $('#nav').classList.toggle('open',on);
  $('#hamburger').setAttribute('aria-expanded',on);
}
$('#hamburger').onclick=()=>toggleNav(!$('#nav').classList.contains('open'));
document.addEventListener('click',e=>{if(!e.target.closest('#hamburger'))toggleNav(false)});
document.addEventListener('keydown',e=>{if(e.key==='Escape')toggleNav(false)});
const watchNav=()=>{
  const links=all('nav a');
  let current=links.filter(a=>a.hash!=='#lighting'&&$(a.hash).getBoundingClientRect().top<=innerHeight*.38).pop();
  if(current===links[0]&&lightTab)current=links[1];
  links.forEach(a=>a.classList.toggle('active',a===current));
};
window.addEventListener('scroll',watchNav,{passive:true});
watchNav();
let bytes=2789912;
function sizeLabel(){
  $('#size').textContent=(bytes/1e6).toLocaleString(lang?'ru':'en',{maximumFractionDigits:1})+t([' MB',' МБ']);
}
// Keep the stable latest/download URL usable even if GitHub limits the metadata request.
async function release(){
  try{
    const r=await fetch('https://api.github.com/repos/Chepuxaa/mx2-bridge/releases/latest',{signal:AbortSignal.timeout(5500)});
    if(!r.ok) return;
    const data=await r.json();
    const exe=data.assets.find(a=>a.name==='MX2-Bridge-Setup.exe');
    if(!exe||!/^v?\d+\.\d+\.\d+$/.test(data.tag_name))return;
    $('.version').textContent=data.tag_name;
    bytes=exe.size;sizeLabel();
  }catch{}
}

// LED demo uses the same nine dB thresholds and six positions per rail as the bridge.
// The two levels are synthetic. This page never connects to MIDI, USB or audio.
const rails=all('.rail');
const thresholds=[-48,-30,-21,-15,-12,-9,-6,-3,0];
const reduce=matchMedia('(prefers-reduced-motion: reduce)');
let clipTimer;
$('#clipTest').onclick=()=>{
  clearTimeout(clipTimer);$('.clip').classList.add('on');
  clipTimer=setTimeout(()=>$('.clip').classList.remove('on'),850);
};
function paintLights(ms){
  const time=ms/1000;
  const effect=lightTab?mode:0;
  rails.forEach((side,d)=>{
    const phase=time*2+d*.23;
    const db=-18+5*Math.sin(phase*1.6)+15*Math.exp(-(phase%1)*3.9);
    level(d,thresholds.filter(v=>v<=db).length);
    for(let index=0;index<6;index++){
      const x=d?index:5-index;
      let color='#1e57ff';
      if(effect===1){
        const trail=x-2.5-2.7*Math.sin(time*2.7);
        color='hsl(226 100% '+(55+45*Math.exp(-trail*trail*.8))+'%)';
      }else if(effect===2||effect===3){
        const loop=effect===2;
        const pos=loop?index-time*3:x+time*8;
        const diff=((pos%6)+6)%6;
        // Periodic, smooth peaks eliminate hard starts at the end of the six-LED sequence.
        const w=Math.pow((1+Math.cos(diff*Math.PI/3))/2,1.8);
        const power=.12+.88*w;
        color=loop?'rgb(8 247 146 / '+power+')':'rgb(255 37 34 / '+power+')';
      }else if(effect===4&&ms%1000<350) color='#ff2211';
      const property='--l'+index;
      if(side.style.getPropertyValue(property)!==color)side.style.setProperty(property,color);
    }
  });
}
let seen=false, last=0, frame;
function animate(ms){
  frame=null;
  if(!seen||document.hidden||reduce.matches)return;
  const moving=lightTab&&mode>=1&&mode<=3;
  if(moving||ms-last>=32){paintLights(ms);last=ms}
  startAnimation();
}
function startAnimation(){if(!frame)frame=requestAnimationFrame(animate)}
const observer=new IntersectionObserver(entries=>{
  seen=entries[0].isIntersecting;
  startAnimation();
});
observer.observe($('#mapUnit'));
document.addEventListener('visibilitychange',startAnimation);
reduce.addEventListener('change',()=>{paintLights(140);startAnimation()});
let initial=navigator.language.startsWith('ru')?'ru':'en';
try{initial=localStorage.getItem('mx2.lang')||initial}catch{}
translate(initial);follow();release();

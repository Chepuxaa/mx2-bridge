const $ = s => document.querySelector(s);
const all = s => [...document.querySelectorAll(s)];
const words = {
  map: ['Controller','Пульт'], lights: ['Lighting','Подсветка'], setup: ['Setup','Установка'],
  for: ['for','для'],
  lead: ['Scratch, mix stems and trigger effects with native HID control and RGB feedback.', 'Скретч, управление стемами и эффектами через Native HID с RGB-подсветкой.'],
  download: ['Download for Windows','Скачать для Windows'], explore: ['Explore controls','Изучить пульт'],
  mapTitle: ['Controller map','Карта пульта'], mapHelp: ['Pick a section. Hold Shift on your keyboard or use the switch.', 'Выбери секцию. Зажми Shift на клавиатуре или нажми переключатель.'],
  guide: ['Full control guide','Полное руководство'],
  ledTitle: ['See the underglow','Подсветка корпуса'], ledHelp: ['Preview the six LEDs on each side of the controller.', 'Посмотри, как работают шесть светодиодов с каждой стороны.'],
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
zones.forEach(({at},i)=>{
  const choose=()=>{zone=i; mapping()};
  makeButton('#zones',choose);
  at.forEach(([x,y])=>{
    const button=makeButton('#spots',choose);
    button.style.left=x+'%';
    button.style.top=y+'%';
    button.dataset.zone=i;
    button.textContent=i+1;
  });
});
function mapping(){
  const shift=locked||held;
  $('#controller').classList.toggle('shifted',shift);
  select($('#shift'),shift);
  all('#spots button').forEach(b=>{
    select(b,+b.dataset.zone===zone);
    const label=t(zones[b.dataset.zone].title);
    b.title=label;
    b.setAttribute('aria-label',label);
  });
  all('#zones button').forEach((b,i)=>{
    select(b,i===zone);
    b.replaceChildren(el('b',i+1),t(zones[i].title));
  });
  $('#index').textContent='0'+(zone+1);
  $('#zoneName').textContent=t(zones[zone].title);
  $('#assignments').replaceChildren(...zones[zone].rows.map(([name,normal,extra])=>{
    const row=el('div'), hasShift=shift&&extra;
    row.append(el('dt',(hasShift?'SHIFT + ':'')+name), el('dd',t(hasShift?extra:normal)));
    return row;
  }));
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
  paintLights(120);
}
function translate(code){
  lang=Number(code==='ru');
  document.documentElement.lang=lang?'ru':'en';
  document.title=t(['MX2 Bridge — Traktor MX2 for djay Pro on Windows','MX2 Bridge — Traktor MX2 для djay Pro на Windows']);
  all('[data-t]').forEach(n=>n.textContent=t(words[n.dataset.t]));
  all('.language button').forEach(b=>select(b,b.lang===document.documentElement.lang));
  $('.guide').href='https://github.com/Chepuxaa/mx2-bridge/blob/main/docs/Guide.'+document.documentElement.lang+'.md';
  $('#zones').setAttribute('aria-label',t(words.map));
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
  const current=links.filter(a=>$(a.hash).getBoundingClientRect().top<=innerHeight*.38).pop();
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
// The page previews the LED states locally. It never requests device access.
const pixels=Array.from({length:12},()=>{
  const pixel=el('i');$('#pixels').append(pixel);return pixel;
});
function paintLights(ms){
  pixels.forEach((pixel,i)=>{
    const x=i<6?5-i:i-6;
    let color='#194cff';
    if(mode===1){
      const offset=x-(2.5+2.7*Math.sin(ms/430));
      color='hsl(224 100% '+(55+45*Math.exp(-offset*offset))+ '%)';
    }
    if(mode===2||mode===3){
      const pos=mode===2?ms*3/1000:-ms/125;
      const d=(x-pos+600000)%6;
      const v=1-Math.min(d,6-d)/3;
      color='hsl('+(mode===2?149:3)+' 100% '+(21+38*v*v)+'%)';
    }
    if(mode===4&&ms%1000<350) color='#ff2211';
    pixel.style.setProperty('--led',color);
  });
}
const canvas=$('#wave'), ctx=canvas.getContext('2d');
const reduce=matchMedia('(prefers-reduced-motion: reduce)');
let width,height,scale;
function resize(){
  width=canvas.clientWidth;
  height=canvas.clientHeight;
  scale=Math.min(2,window.devicePixelRatio||1);
  canvas.width=Math.round(width*scale);canvas.height=Math.round(height*scale);
  drawWave(0);
}
function drawWave(ms){
  const time=ms/4000;
  ctx.setTransform(scale*width,0,0,scale*height,0,0);
  ctx.clearRect(0,0,1,1);
  ctx.globalCompositeOperation='lighter';
  // A pair of fine amber ribbons tucks behind the controller.
  for(let side=0;side<2;side++){
    ctx.save();
    if(side){ctx.translate(1,0);ctx.scale(-1,1)}
    const g=ctx.createLinearGradient(0,0,.4,0);
    g.addColorStop(0,'#ffb024');g.addColorStop(.14,'#ff930e');
    g.addColorStop(.26,'#c46706');g.addColorStop(1,'#37160000');
    ctx.strokeStyle=g;
    for(let i=0;i<60;i++){
      const u=i/59,sway=Math.sin(time+side*2+u*1.6);
      const a=.044*sway;
      ctx.globalAlpha= .17+.4*Math.pow(1-u,6)+.17*Math.pow(u,6);
      ctx.lineWidth=(i===0?1.55:.88)/height;
      ctx.beginPath();
      ctx.moveTo(-.09,.49+.40*u);
      ctx.bezierCurveTo(.032,.66-.22*u+a,.024,.09+.49*u+a,.122,.39+.10*u+a);
      ctx.bezierCurveTo(.227,.74-.25*u,.23,.24+.53*u+a,.45,.51);
      ctx.stroke();
    }
    ctx.restore();
  }
}
let animatedHero=true, animatedLights=false, last=0, frame;
function animate(ms){
  frame=null;
  if(document.hidden||reduce.matches)return;
  if(ms-last>40){
    if(animatedHero)drawWave(ms);
    if(animatedLights&&mode)paintLights(ms);
    last=ms;
  }
  if(animatedHero||(animatedLights&&mode))startAnimation();
}
function startAnimation(){if(!frame)frame=requestAnimationFrame(animate)}
const observer=new IntersectionObserver(entries=>{
  for(const entry of entries){
    if(entry.target===canvas)animatedHero=entry.isIntersecting;
    else animatedLights=entry.isIntersecting;
  }
  startAnimation();
});
observer.observe(canvas);observer.observe($('#pixels'));
$('#modes').addEventListener('click',startAnimation);
document.addEventListener('visibilitychange',startAnimation);
reduce.addEventListener('change',()=>{paintLights(120);startAnimation()});
new ResizeObserver(resize).observe(canvas);
let initial=navigator.language.startsWith('ru')?'ru':'en';
try{initial=localStorage.getItem('mx2.lang')||initial}catch{}
translate(initial);resize();release();

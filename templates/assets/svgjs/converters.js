// Ideal continuous conduction; the animated loop omits capacitor ripple current.
function drawConverter(host, spec) {
  const buck = spec.circuit === 'buck';
  const vin = spec.vin ?? (buck ? 48 : 12);
  let duty = spec.duty ?? .5;
  if (!Number.isFinite(vin) || vin <= 0 || !Number.isFinite(duty) || duty < .05 || duty > .95) throw Error('输入电压或占空比无效');
  const svg = SVG().addTo(host).viewbox(0,0,700,320).attr({role:'img','aria-label':spec.circuit + ' 理想变换器'});
  const wire = path => svg.path(path).fill('none').stroke({color:'currentColor',width:2.6,linecap:'round',linejoin:'round'});
  const label = (x,y,text) => svg.plain(text).font({family:'system-ui',size:20,weight:500}).fill('currentColor').center(x,y);
  function coil(x) {
    wire('M'+x+' 88'+ ' a12 14 0 0 1 24 0'.repeat(4));
    label(x+48,49,'L');
  }
  function diode(x,y,angle) {
    const g = svg.group();
    g.polygon('-15,-16 15,0 -15,16').fill('currentColor');
    g.line(15,-17,15,17).stroke({color:'currentColor',width:3});
    g.rotate(angle,0,0).translate(x,y);
  }
  wire('M64 150V88H150 M64 206V268H620V210 M620 146V88H460 M500 88V169 M500 187V268 M477 169H523 M477 187H523');
  svg.circle(56).center(64,178).fill('none').stroke({color:'currentColor',width:2.5});
  label(64,166,'+'); label(64,190,'−'); label(109,221,vin+' V');
  svg.rect(26,64).move(607,146).fill('none').stroke({color:'currentColor',width:2.6});
  label(655,178,'R'); label(549,178,'C');
  if (buck) {
    wire('M150 88H190 M258 88H350 M446 88H460 M310 88V163 M310 193V268');
    coil(350); diode(310,178,-90);
    label(339,178,'D'); label(222,39,'S');
  } else {
    wire('M246 88H370 M400 88H460 M310 88V144 M310 212V268');
    coil(150); diode(385,88,0);
    label(385,47,'D'); label(343,178,'S');
  }
  for (const x of [310,500]) for (const y of [88,268]) svg.circle(9).center(x,y).fill('currentColor');
  const ends = buck ? [[190,88],[258,88]] : [[310,212],[310,144]];
  const contact = wire('');
  for (const [x,y] of ends) svg.circle(8).center(x,y).fill('currentColor');
  const main = 'M64 268V88H150';
  const throughCoil = ' a12 14 0 0 1 24 0'.repeat(4);
  const load = 'H620V268';
  const onPath = buck ? main+'H350'+throughCoil+load+'H64' : main+throughCoil+'H310V268H64';
  const offPath = buck ? 'M310 268V88H350'+throughCoil+load+'H310' : main+throughCoil+load+'H64';
  const current = wire('').stroke({width:4}).addClass('PowerCurrent');
  const controls = document.createElement('div');
  controls.className = 'PowerControls';
  controls.innerHTML = '<button type="button">播放</button><button type="button">导通</button><button type="button">关断</button>' +
    '<label>占空比 <input type="range" min="5" max="95" step="1"><output></output></label>';
  const info = document.createElement('div');
  info.className = 'PowerInfo';
  host.append(controls,info);
  const [play,on,off] = controls.querySelectorAll('button');
  const slider = controls.querySelector('input');
  slider.value = duty * 100;
  let closed = true, timer;
  function paint() {
    contact.plot(buck ? (closed ? 'M190 88H258' : 'M190 88L252 59')
      : (closed ? 'M310 212V144' : 'M310 212L279 151'));
    current.plot(closed ? onPath : offPath);
    on.setAttribute('aria-pressed',closed);
    off.setAttribute('aria-pressed',!closed);
    controls.querySelector('output').textContent = slider.value+'%';
    const vout = buck ? vin*duty : vin/(1-duty);
    info.textContent = (closed ? 'S 导通 · 电感储能' : 'S 关断 · 电感放能') +
      '　理想 CCM 平均输出 ' + Number(vout.toFixed(2))+' V';
  }
  function stop() {
    current.node.style.animationPlayState = "paused";
    clearTimeout(timer);
    timer = undefined;
    play.textContent = '播放';
  }
  function cycle() {
    current.node.style.animationPlayState = "running";
    paint();
    play.textContent = '暂停';
    timer = setTimeout(() => { closed = !closed; cycle(); }, 4000*(closed ? duty : 1-duty));
  }
  play.onclick = () => timer ? stop() : cycle();
  on.onclick = () => { stop(); closed = true; paint(); };
  off.onclick = () => { stop(); closed = false; paint(); };
  slider.oninput = () => { duty = slider.value/100; paint(); };
  document.addEventListener('visibilitychange', () => { if (document.hidden) stop(); });
  paint();
}

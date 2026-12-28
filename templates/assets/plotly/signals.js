// A small arithmetic grammar. Notion expressions never run as JavaScript.
function compileSignal(source) {
  if (typeof source !== 'string' || source.length > 300) throw Error('表达式过长');
  const funcs = new Map(['sin','cos','tan','exp','log','log10','sqrt','abs','floor','ceil'].map(k => [k, Math[k]]));
  funcs.set('square', x => Math.sin(x) >= 0 ? 1 : -1);
  funcs.set('triangle', x => 2 / Math.PI * Math.asin(Math.sin(x)));
  const tokens = source.toLowerCase().match(/(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?|[a-z]+\d*|[^\s]/g) || [];
  let i = 0;
  function group() {
    if (tokens[i++] !== '(') throw Error('缺少左括号');
    const inner = expr(0);
    if (tokens[i++] !== ')') throw Error('缺少右括号');
    return inner;
  }
  function expr(min) {
    const token = tokens[i++];
    let left;
    if (token === 'x' || token === 't') left = x => x;
    else if (token === 'pi') left = () => Math.PI;
    else if (Number.isFinite(Number(token))) left = () => Number(token);
    else if (token === '(') { i--; left = group(); }
    else if (token === '-' || token === '+') {
      const operand = expr(3);
      left = x => token === '-' ? -operand(x) : operand(x);
    } else if (funcs.has(token)) {
      const fn = funcs.get(token), arg = group();
      left = x => fn(arg(x));
    } else throw Error('不支持的表达式');
    while (i < tokens.length) {
      const op = tokens[i];
      const rank = ['+', '-'].includes(op) ? 1 : ['*', '/'].includes(op) ? 2 : op === '^' ? 3 : -1;
      if (rank < min) break;
      i++;
      const a = left, b = expr(op === '^' ? rank : rank + 1);
      left = x => {
        const u = a(x), v = b(x);
        return op === '+' ? u+v : op === '-' ? u-v : op === '*' ? u*v : op === '/' ? u/v : u**v;
      };
    }
    return left;
  }
  const fn = expr(0);
  if (i !== tokens.length) throw Error('多余的表达式');
  return fn;
}

function numericList(list, max) {
  return Array.isArray(list) && list.length > 0 && list.length <= max && list.every(Number.isFinite);
}

// Coefficients are ordered by descending powers of s. Evaluate at s = jω.
function response(num, den, frequencies) {
  if (![num, den].every(c => numericList(c, 64) && c.some(v => v !== 0))) throw Error('传递函数系数无效');
  function polynomial(c, w) {
    let re = 0, im = 0;
    for (const k of c) [re, im] = [k - w * im, w * re];
    return [re, im];
  }
  let previous;
  return frequencies.map(w => {
    const [a,b] = polynomial(num, w), [c,d] = polynomial(den, w);
    const mag = c*c + d*d;
    const re = (a*c + b*d) / mag, im = (b*c - a*d) / mag;
    if (!Number.isFinite(re) || !Number.isFinite(im)) return { re:null, im:null, db:null, phase:null };
    if (!re && !im) return { re, im, db:null, phase:null };
    let phase = Math.atan2(im, re) * 180 / Math.PI;
    if (previous !== undefined) phase += 360 * Math.round((previous - phase) / 360);
    previous = phase;
    return { re, im, db:20 * Math.log10(Math.hypot(re, im)), phase };
  });
}

function plotSignals(host, spec) {
  const frequency = ['bode','nyquist'].includes(spec.plot);
  const range = spec.range ?? (frequency ? [0.1, 1000] : [0, 1]);
  const n = spec.samples ?? 1001;
  if (!numericList(range, 2) || !(range[1] > range[0]) || (frequency && range[0] <= 0) ||
      !Number.isInteger(n) || n < 2 || n > 10000) throw Error('范围或采样数无效');
  const x = Array.from({length:n}, (_,i) => {
    const f = i/(n-1);
    return frequency ? range[0] * (range[1]/range[0])**f : range[0] + (range[1]-range[0])*f;
  });
  const traces = [];
  const layout = { height: 340, margin:{l:66,r:26,b:56,t:24}, uirevision:'keep',
    paper_bgcolor:'transparent', plot_bgcolor:'transparent', legend:{orientation:'h', y:-.24, yanchor:'top'} };
  const axis = text => ({title:{text, font:{size:13}}, automargin:true});
  if (frequency) {
    const data = response(spec.num, spec.den, x);
    if (spec.plot === 'bode') {
      layout.height = 490;
      layout.showlegend = false;
      layout.xaxis = {...axis('ω (rad/s)'), type:'log', anchor:'y2'};
      layout.yaxis = {...axis('幅值 (dB)'), domain:[.56,1]};
      layout.yaxis2 = {...axis('相位 (°)'), domain:[0,.44]};
      traces.push({x, y:data.map(v=>v.db), name:'幅值'}, {x, y:data.map(v=>v.phase), yaxis:'y2', name:'相位'});
    } else {
      layout.height = 430;
      layout.xaxis = axis('Re');
      layout.yaxis = {...axis('Im'), scaleanchor:'x', scaleratio:1};
      for (const sign of [1,-1]) {
        traces.push({x:data.map(v=>v.re), y:data.map(v=>v.im===null ? null : v.im*sign),
          name:sign===1 ? 'ω > 0' : 'ω < 0', line:{dash:sign===1 ? 'solid':'dot'},
          customdata:x.map(w=>w*sign), hovertemplate:'ω = %{customdata:.4g} rad/s<br>Re %{x:.4g} · Im %{y:.4g}<extra></extra>'});
      }
      traces.push({x:[-1],y:[0],name:'−1 + j0',mode:'markers',marker:{symbol:'x',size:10,color:'#df6156'}});
    }
  } else {
    if (!Array.isArray(spec.series) || !spec.series.length || spec.series.length > 12) throw Error('缺少曲线');
    layout.xaxis = axis(spec.xlabel || (spec.plot === 'waveform' ? 't (s)' : 'x'));
    layout.yaxis = axis(spec.ylabel || 'y');
    for (const row of spec.series) {
      if (row.expr) {
        const values = x.map(compileSignal(row.expr)).map(v => Number.isFinite(v) ? v : null);
        if (values.every(v=>v===null)) throw Error('无有效采样点');
        traces.push({x, y:values, name:row.name || row.expr});
      } else {
        if (!numericList(row.x, 10000) || !numericList(row.y, 10000) || row.x.length !== row.y.length) throw Error('采样数据无效');
        traces.push({x:row.x, y:row.y, mode:'lines+markers', name:row.name || '采样'});
      }
    }
  }
  const plot = document.createElement('div');
  host.append(plot);
  function theme() {
    const css = getComputedStyle(host);
    const color = key => css.getPropertyValue(key).trim();
    const gridcolor = document.documentElement.dataset.theme === 'dark' ? 'rgba(180,197,220,.22)' : 'rgba(80,92,110,.18)';
    for (const key of ['xaxis','yaxis','yaxis2']) {
      if (layout[key]) Object.assign(layout[key], {gridcolor, zerolinecolor:color('--text-faint')});
    }
    const palette = [color('--accent'), '#de8345','#229c97','#a679d2','#d8587b'];
    layout.font = {color:color('--text-strong'), family:'system-ui, sans-serif'};
    return Plotly.react(plot, traces.map((t,i)=>({type:'scatter', mode:'lines', ...t,
      line:{color:palette[i%palette.length], ...t.line}})), {...layout},
      {responsive:true, displaylogo:false, modeBarButtonsToRemove:['lasso2d','select2d']});
  }
  const ready = theme();
  new MutationObserver(theme).observe(document.documentElement,{attributes:true,attributeFilter:['data-theme','data-style']});
  new ResizeObserver(()=>{ if (plot.clientWidth) Plotly.Plots.resize(plot).catch(()=>{}); }).observe(host);
  return ready;
}

if (typeof module !== 'undefined') module.exports = { compileSignal, response };

// Extract port declarations only. HDL expressions are labels, never evaluated.
function renderHdlBlocks(diagramButton) {
  function group(text) {
    if (!text.startsWith('(')) return null;
    let depth = 0;
    for (let i = 0; i < text.length; i++) {
      if (text[i] === '(') depth++;
      if (text[i] === ')' && --depth === 0)
        return [text.slice(1, i), text.slice(i + 1).trimStart()];
    }
    return null;
  }

  function vhdl(body) {
    const start = body.match(/^\s*generic\s*/i);
    if (start) body = group(body.slice(start[0].length))?.[1].replace(/^;\s*/, '') || '';
    const port = body.match(/^\s*port\s*/i);
    if (!port) return [];
    const list = group(body.slice(port[0].length));
    if (!list) return [];
    const pins = [];
    for (const part of list[0].split(';').filter(s => s.trim())) {
      const decl = part.trim().match(/^(?:signal\s+)?([\w,\s]+?)\s*:\s*(?:(inout|in|out|buffer)\s+)?(.+)$/i);
      if (!decl) return [];
      const range = decl[3].split(':=')[0].match(/\((.+?)\s+(?:downto|to)\s+(.+)\)/i);
      for (const name of decl[1].split(',')) {
        pins.push({ name: name.trim(), dir: (decl[2] || 'in').toLowerCase(),
          bus: range ? '[' + range[1] + ':' + range[2] + ']' : '' });
      }
    }
    return pins;
  }

  function verilog(body) {
    if (body.startsWith('#')) body = group(body.slice(1).trimStart())?.[1] || '';
    const header = group(body);
    if (!header || !header[0].trim()) return [];
    const ansi = /^(input|output|inout)\b/.test(header[0].trim());
    const lines = ansi ? [header[0]] : Array.from(header[1].matchAll(/(?:^|;)\s*((?:input|output|inout)\b[^;]+)/g), m => m[1]);
    const pins = [];
    for (const line of lines) {
      let dir, bus;
      for (const item of line.split(',')) {
        const decl = item.trim().match(/^(?:(input|output|inout)\b\s*(?:(?:wire|reg|logic|bit|signed|unsigned|var|tri)\b\s*)*(\[[^\]]+\])?\s*)?([a-zA-Z_]\w*)$/);
        if (!decl) return [];
        if (decl[1]) {
          dir = { input: 'in', output: 'out', inout: 'inout' }[decl[1]];
          bus = decl[2] || '';
        }
        if (!dir) return [];
        pins.push({ name: decl[3], dir, bus });
      }
    }
    if (!ansi) {
      const names = header[0].split(',').map(s => s.trim());
      if (names.length !== pins.length || pins.some(p => !names.includes(p.name))) return [];
    }
    return pins;
  }

  function draw(name, pins) {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    function add(tag, attrs, text) {
      const el = document.createElementNS(svg.namespaceURI, tag);
      for (const [key, value] of Object.entries(attrs)) el.setAttribute(key, value);
      if (text) el.textContent = text;
      svg.append(el);
    }
    const left = pins.filter(p => p.dir === 'in');
    const right = pins.filter(p => p.dir !== 'in');
    const size = side => Math.max(8, ...side.map(p => p.name.length + p.bus.length + 1));
    const w = Math.max(420, 192 + 10 * Math.max(name.length, size(left) + size(right)));
    const h = 76 + 34 * Math.max(left.length, right.length);
    svg.setAttribute('viewBox', '0 0 ' + w + ' ' + h);
    svg.setAttribute('width', w);
    svg.setAttribute('height', h);
    svg.setAttribute('class', 'HdlBlock');
    add('rect', { x: 60, y: 4, width: w - 120, height: h - 8, rx: 9, fill: 'var(--code-bg)', stroke: 'var(--accent)' });
    add('text', { x: w / 2, y: 32, 'text-anchor': 'middle', 'font-weight': 700, fill: 'var(--accent)' }, name);
    add('path', { d: 'M60 48H' + (w - 60), stroke: 'var(--border-subtle)' });
    for (const side of [left, right]) {
      const input = side === left;
      side.forEach((pin, i) => {
        const x = input ? 60 : w - 60;
        const y = 55 + (h - 60 - 34 * side.length) / 2 + i * 34 + 17;
        const start = input ? 6 : x;
        add('path', { d: 'M' + start + ' ' + y + 'h54', stroke: 'currentColor', 'stroke-width': pin.bus ? 2.5 : 1.5 });
        add('path', { d: 'M' + (start + 54) + ' ' + y + 'l-9 -5v10z' + (pin.dir === 'inout' ? 'M' + start + ' ' + y + 'l9 -5v10z' : '') });
        add('text', { x: x + (input ? 14 : -14), y: y + 5, 'text-anchor': input ? 'start' : 'end' },
          [pin.name, pin.bus].filter(Boolean).join(' '));
      });
    }
    return svg;
  }

  document.querySelectorAll('.PageRoot pre.Code > :is(code.language-vhdl,code.language-verilog,code.language-systemverilog)').forEach(code => {
    const isVhdl = code.classList.contains('language-vhdl');
    const text = code.textContent.replace(isVhdl ? /--[^\n]*/g : /\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, ' ').replace(/\s+/g, ' ');
    const pattern = isVhdl ? /\bentity\s+(\w+)\s+is\b/gi : /\bmodule\s+(\w+)\b/g;
    for (const match of text.matchAll(pattern)) {
      const body = text.slice(match.index + match[0].length).trimStart();
      const pins = isVhdl ? vhdl(body) : verilog(body.split(/\bendmodule\b/)[0]);
      if (!pins.length) continue;
      const button = diagramButton(draw(match[1], pins));
      button.setAttribute('aria-label', '放大 ' + match[1] + ' 端口图');
      code.parentElement.before(button);
    }
  });
}

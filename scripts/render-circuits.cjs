const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const crypto = require('node:crypto');
const { spawnSync } = require('node:child_process');

const compiler = path.join(__dirname, 'compile-circuit.cjs');
const version = fs.readFileSync(compiler, 'utf8') + fs.readFileSync('package-lock.json', 'utf8');
const cache = 'target/circuit-cache';
const hash = text => crypto.createHash('sha256').update(text).digest('hex');

function compile(source) {
  const name = hash(version + source) + '.svg';
  const file = path.join(cache, name);
  if (!fs.existsSync(file)) {
    fs.mkdirSync(cache, { recursive: true });
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'circuit-'));
    const input = path.join(tmp, 'source.tex');
    const output = path.join(tmp, 'diagram.svg');
    try {
      fs.writeFileSync(input, source);
      const fd = fs.openSync(output, 'w');
      let result;
      try {
        result = spawnSync(process.execPath, [compiler, input], {
          timeout: 30000, stdio: ['ignore', fd, 'inherit'], env: { PATH: process.env.PATH }
        });
      } finally {
        fs.closeSync(fd);
      }
      if (result.error || result.status !== 0) throw result.error || new Error('Compilation failed');
      const svg = fs.readFileSync(output, 'utf8');
      if (!svg.startsWith('<svg ') || !svg.endsWith('</svg>')) throw new Error('Unexpected compiler output');
      fs.writeFileSync(file, svg);
    } finally {
      fs.rmSync(tmp, { recursive: true, force: true });
    }
    console.log('Rendered', name);
  } else console.log('Cached', name);
  return file;
}

// Match only the generator's escaped code blocks. Leave ordinary LaTeX and prose alone.
function renderPage(file, root) {
  const html = fs.readFileSync(file, 'utf8');
  const blocks = /<pre class="Code"><code class="language-[\w-]+">([^<]*)<\/code><\/pre>/g;
  const output = html.replace(blocks, (block, text) => {
    const source = text.trim().replaceAll('&lt;', '<').replaceAll('&gt;', '>')
      .replaceAll('&quot;', '"').replaceAll('&#39;', "'").replaceAll('&amp;', '&');
    if (!/^\\begin\{(circuitikz|tikzpicture)\}[\s\S]*\\end\{\1\}$/.test(source)) return block;
    let svg;
    try {
      svg = compile(source);
    } catch (error) {
      console.warn('Circuit skipped in', file, error.message);
      return block;
    }
    const dest = path.join(root, 'assets/circuits', path.basename(svg));
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.copyFileSync(svg, dest);
    const url = path.relative(path.dirname(file), dest).split(path.sep).join('/');
    return `<div class="Image Image--Normal Circuit"><figure><img src="${url}" alt="电路图" loading="lazy"></figure></div>` +
      `<details class="WaveSource"><summary>绘图源码</summary>${block.replace('class="Code"', 'class="Code CircuitSource"')}</details>`;
  });
  if (output !== html) fs.writeFileSync(file, output);
}

if (require.main === module) {
  const root = 'public';
  for (const item of fs.readdirSync(root, { recursive: true })) {
    if (item.endsWith('.html')) renderPage(path.join(root, item), root);
  }
}

module.exports = { renderPage };

// One WASM instance per diagram. The parent enforces a timeout.
const fs = require('node:fs');
const path = require('node:path');
const render = require('node-tikzjax').default;

async function compile() {
  const source = fs.readFileSync(process.argv[2], 'utf8');
  const svg = await render('\\usepackage{circuitikz}\n\\begin{document}\n' + source + '\n\\end{document}');
  if (!svg.startsWith('<svg ') || !svg.includes('<path') ||
      /<\s*(script|foreignObject|image|iframe|a)\b|\son\w+\s*=|\\?@import|(?:href|src)="(?!#)/i.test(svg)) {
    throw new Error('Invalid or unsupported SVG');
  }
  // An SVG loaded through <img> cannot rely on fonts installed in the HTML page.
  const dir = path.dirname(require.resolve('node-tikzjax/package.json'));
  const fonts = new Set(Array.from(svg.matchAll(/font-family="([a-z0-9]+)"/gi), m => m[1]));
  let css = '';
  for (const name of fonts) {
    const file = path.join(dir, 'css/bakoma/ttf', name + '.ttf');
    const data = fs.readFileSync(file).toString('base64');
    css += `@font-face{font-family:${name};src:url(data:font/ttf;base64,${data}) format("truetype")}`;
  }
  process.stdout.write(svg.replace('>', '><style>' + css + '</style>'));
}
compile().catch(error => { console.error(error.message); process.exitCode = 1; });

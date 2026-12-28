const fs = require('node:fs');
const assert = require('node:assert/strict');
const { renderPage } = require('./render-circuits.cjs');

const root = 'target/circuit-preview';
const file = root + '/index.html';
const samples = ['buck', 'mosfet', 'igbt'];
const blocks = samples.map(name => {
  const text = fs.readFileSync('examples/' + name + '.tex', 'utf8')
    .replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  return `<h2>${name.toUpperCase()}</h2><pre class="Code"><code class="language-latex">${text}</code></pre>`;
});
fs.mkdirSync(root, { recursive: true });
const plain = '<pre class="Code"><code class="language-latex">x^2</code></pre>';
const base = '../../templates/';
const input = `<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>CircuitikZ 本地测试</title>
<link rel="stylesheet" href="${base}css/theme.css">
<link rel="stylesheet" href="${base}css/CustomSetting.css">
<main class="PageRoot" style="max-width:780px;margin:auto;padding:1rem">
${blocks.join('')}${plain}</main>
<script src="${base}assets/code-copy.js"></script>
<script src="${base}assets/image-viewer.js"></script></html>`;
fs.writeFileSync(file, input);
renderPage(file, root);
const output = fs.readFileSync(file, 'utf8');
assert.ok(output.includes(plain));
const images = [...output.matchAll(/<img src="([^"]+\.svg)"/g)];
assert.equal(images.length, samples.length);
for (const [, url] of images) {
  const svg = fs.readFileSync(root + '/' + url, 'utf8');
  assert.match(svg, /@font-face/);
  assert.match(svg, /<path/);
}
renderPage(file, root);
assert.equal(fs.readFileSync(file, 'utf8'), output);
console.log('Preview:', file);

// Articles under tag/<category>/ use relative URLs, including on GitHub Pages.
const nested = root + '/tag/test';
fs.mkdirSync(nested, { recursive: true });
fs.writeFileSync(nested + '/post.html', blocks[0].replace('language-latex', 'language-plaintext'));
renderPage(nested + '/post.html', root);
assert.ok(fs.readFileSync(nested + '/post.html', 'utf8').includes('../../' + images[0][1]));

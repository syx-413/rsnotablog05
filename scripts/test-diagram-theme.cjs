const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const dataset = {theme: 'light', style: 'moss'};
const frames = [];
let visibility, change;
const watch = vm.runInNewContext(
  fs.readFileSync('templates/assets/diagram-theme.js', 'utf8') + '\nwatchDiagramTheme;',
  {
    document: {documentElement: {dataset}},
    window: {IntersectionObserver: true},
    IntersectionObserver: class {
      constructor(cb) { visibility = cb; }
      observe() {}
    },
    MutationObserver: class {
      constructor(cb) { change = cb; }
      observe() {}
    },
    requestAnimationFrame: cb => frames.push(cb)
  }
);
const calls = [];
const flush = () => frames.splice(0).forEach(cb => cb());
const visible = (target, isIntersecting) => visibility([{target, isIntersecting}]);
watch('plot', () => calls.push('plot'));
watch('wave', () => calls.push('wave'), false);
visible('wave', true);
flush();
assert.deepEqual(calls, []);

// Only visible diagrams redraw, once per frame even with rapid toggles.
dataset.theme = 'dark';
change();
change();
assert.equal(frames.length, 1);
flush();
assert.deepEqual(calls, ['wave']);
visible('plot', true);
flush();
assert.deepEqual(calls, ['wave', 'plot']);

// WaveDrom skins depend on brightness only. A hidden chart that returns
// to its previous palette before entering the viewport needs no update.
dataset.style = 'lines';
change();
flush();
assert.deepEqual(calls, ['wave', 'plot', 'plot']);
visible('wave', false);
visible('plot', false);
for (const theme of ['light', 'dark']) {
  dataset.theme = theme;
  change();
}
assert.equal(frames.length, 0);
visible('plot', true);
visible('wave', true);
flush();
assert.equal(calls.length, 3);
console.log('Diagram theme tests passed');

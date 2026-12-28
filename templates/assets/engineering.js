document.querySelectorAll('.PageRoot pre.Code > :is(code.language-json, code.language-json5, code.language-plaintext)').forEach(code => {
  const pre = code.parentElement;
  let spec;
  try { spec = JSON5.parse(code.textContent); } catch { return; }
  const isPlot = ['function','waveform','bode','nyquist'].includes(spec?.plot);
  if (!isPlot && !['buck','boost'].includes(spec?.circuit)) return;
  const host = document.createElement('section');
  host.className = 'Engineering';
  const heading = document.createElement('h3');
  heading.textContent = spec.title || (isPlot ? spec.plot : spec.circuit.toUpperCase());
  host.append(heading);
  pre.before(host);
  try {
    const ready = isPlot ? plotSignals(host,spec) : drawConverter(host,spec);
    const details = document.createElement('details');
    details.className = 'WaveSource';
    const summary = document.createElement('summary');
    summary.textContent = '查看源码';
    pre.before(details);
    details.append(summary,pre);
    ready?.catch(() => { host.remove(); details.open = true; });
  } catch (error) {
    host.remove();
    console.warn('图表保留为源码',error);
  }
});

(() => {
  function diagramButton(content) {
    const diagram = document.createElement('button');
    diagram.className = 'Mermaid';
    diagram.type = 'button';
    diagram.setAttribute('aria-label', '放大图表');
    diagram.setAttribute('aria-haspopup', 'dialog');
    diagram.append(content);
    diagram.addEventListener('click', event => {
      if (event.target.closest('a')) return;
      const viewer = document.createElement('dialog');
      viewer.className = 'MermaidViewer';
      viewer.setAttribute('aria-label', '图表原图');
      const close = document.createElement('button');
      close.type = 'button';
      close.textContent = '关闭';

      viewer.onclick = e => {
        if (e.target === viewer) close.click();
      };
      // Move the SVG so marker and label IDs stay unique.
      diagram.style.height = diagram.offsetHeight + 'px';
      viewer.append(close, diagram.firstElementChild);
      diagram.after(viewer);
      viewer.oncancel = e => {
        e.preventDefault();
        close.click();
      };
      close.onclick = () => {
        viewer.close();
        diagram.append(viewer.lastElementChild);
        diagram.style.height = '';
        viewer.remove();
      };
      viewer.showModal();
    });
    return diagram;
  }

  document.querySelectorAll('.PageRoot pre.Code > code.language-mermaid').forEach((code, index) => {
    try {
      const { svg } = pele.render(code.textContent, { idPrefix: 'diagram-' + index });
      const holder = document.createElement('div');
      holder.innerHTML = svg;
      code.parentElement.replaceWith(diagramButton(holder.firstElementChild));
    } catch (error) {
      console.warn('Mermaid diagram could not be rendered', error);
    }
  });

  if (window.renderHdlBlocks) renderHdlBlocks(diagramButton);

  if (!window.WaveDrom || !window.JSON5) return;

  // WaveDrom 3.11.1 and JSON5 2.2.3. Never evaluate code from a post.
  const waves = [];
  function draw({ source, image, index }) {
    const output = document.createElement('div');
    output.id = 'wave-output-' + index;
    output.hidden = true;
    document.body.append(output);
    try {
      const config = { skin: document.documentElement.dataset.theme === 'dark' ? 'dark' : 'default', ...source.config };
      WaveDrom.RenderWaveForm(index, { ...structuredClone(source), config }, 'wave-output-', false, false);
      const svg = output.querySelector('svg');
      if (!svg) throw new Error('Invalid WaveDrom SVG');
      // Isolate the skin's global text styles and repeated SVG definition IDs.
      image.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(svg));
    } finally {
      output.remove();
    }
  }

  document.querySelectorAll('.PageRoot pre.Code > code').forEach((code, index) => {
    if (!code.matches('.language-json, .language-json5, .language-wavedrom, .language-plaintext, .language-text')) return;
    const text = code.textContent.trim();
    if (!text.startsWith('{')) return;
    try {
      let source = JSON5.parse(text.replace(/,$/, ''));
      if (typeof source.wave === 'string') source = { signal: [source] };
      const explicit = code.classList.contains('language-wavedrom');
      if (!explicit && !(Array.isArray(source.signal) && source.signal.flat(Infinity).some(row => typeof row?.wave === 'string'))) return;
      const image = new Image();
      image.alt = 'WaveDrom 时序图';
      const entry = { source, image, index };
      draw(entry);
      const pre = code.parentElement;
      const details = document.createElement('details');
      details.className = 'WaveSource';
      const summary = document.createElement('summary');
      summary.textContent = '时序图源码';
      pre.before(diagramButton(image), details);
      details.append(summary, pre);
      waves.push(entry);
    } catch (error) {
      if (code.classList.contains('language-wavedrom')) console.warn('WaveDrom', error);
    }
  });

  if (waves.length) new MutationObserver(() => waves.forEach(draw))
    .observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
})();

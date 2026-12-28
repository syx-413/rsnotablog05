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

  function peleFrame(svg, alternate) {
    const frame = document.createElement('div');
    frame.className = 'PeleFrame';
    const tools = document.createElement('div');
    tools.className = 'PeleTools';
    const stage = document.createElement('div');
    stage.className = 'PeleStage';
    frame.append(tools, stage);

    function control(label, path, action) {
      const button = document.createElement('button');
      button.type = 'button';
      button.title = label;
      button.setAttribute('aria-label', label);
      button.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${path}"/></svg>`;
      button.onclick = action;
      tools.append(button);
      return button;
    }

    let scale = 1, x = 0, y = 0, drag, viewer;
    function paint() {
      const art = stage.firstElementChild;
      // SVG preserves its aspect ratio inside the viewport. Exclude letterboxing.
      const box = art.viewBox.baseVal;
      const ratio = Math.min(stage.clientWidth / box.width, stage.clientHeight / box.height);
      const limitX = Math.max(0, (box.width * ratio * scale - stage.clientWidth) / 2);
      const limitY = Math.max(0, (box.height * ratio * scale - stage.clientHeight) / 2);
      x = Math.max(-limitX, Math.min(limitX, x));
      y = Math.max(-limitY, Math.min(limitY, y));
      art.style.transform = `translate(${x}px,${y}px) scale(${scale})`;
      stage.classList.toggle('pannable', limitX > 0 || limitY > 0);
      minus.disabled = scale <= 0.25;
      plus.disabled = scale >= 8;
    }
    function zoom(value) {
      const next = Math.max(.25, Math.min(8, value));
      x *= next / scale;
      y *= next / scale;
      scale = next;
      paint();
    }
    function fit() {
      x = y = 0;
      zoom(1);
    }
    const minus = control('缩小', 'M4 12h16', () => zoom(scale / 1.3));
    const plus = control('放大', 'M4 12h16M12 4v16', () => zoom(scale * 1.3));
    control('适应窗口', 'M9 4H4v5m11-5h5v5M4 15v5h5m11-5v5h-5', fit);
    const expand = control('展开图表', 'M14 4h6v6m0-6-7 7M10 20H4v-6m0 6 7-7', open);
    const close = control('关闭', 'M5 5l14 14M19 5 5 19', () => viewer.close());
    close.hidden = true;

    function open() {
      if (viewer) return;
      viewer = document.createElement('dialog');
      viewer.className = 'PeleDialog';
      viewer.setAttribute('aria-label', '图表预览');
      const spacer = document.createElement('div');
      spacer.style.height = frame.getBoundingClientRect().height + 'px';
      spacer.style.margin = getComputedStyle(frame).margin;
      frame.replaceWith(spacer);
      spacer.after(viewer);
      viewer.append(frame);
      expand.hidden = true;
      close.hidden = false;
      viewer.onclick = e => { if (e.target === viewer) viewer.close(); };
      viewer.onclose = () => {
        spacer.replaceWith(frame);
        viewer.remove();
        viewer = null;
        close.hidden = true;
        expand.hidden = false;
        fit();
        expand.focus({ preventScroll: true });
      };
      viewer.showModal();
      close.focus();
      fit();
    }

    function layout(art) {
      stage.replaceChildren(art);
      const { width, height } = art.viewBox.baseVal;
      stage.style.aspectRatio = width + ' / ' + height;
      fit();
    }
    layout(svg);
    if (alternate) {
      const toggle = document.createElement('button');
      toggle.className = 'PeleLayout';
      toggle.type = 'button';
      toggle.textContent = '切换竖排';
      toggle.onclick = () => {
        const horizontal = stage.firstElementChild === alternate;
        layout(horizontal ? svg : alternate);
        toggle.textContent = horizontal ? '切换竖排' : '切换横排';
      };
      frame.prepend(toggle);
    }

    stage.onpointerdown = e => {
      if (e.button || !e.isPrimary || e.target.closest('a')) return;
      stage.setPointerCapture(e.pointerId);
      drag = { left: e.clientX, top: e.clientY, x, y };
    };
    stage.onpointermove = e => {
      if (!drag || !e.isPrimary) return;
      x = drag.x + e.clientX - drag.left;
      y = drag.y + e.clientY - drag.top;
      paint();
    };
    stage.onpointerup = e => {
      if (!drag || !e.isPrimary) return;
      if (Math.hypot(e.clientX - drag.left, e.clientY - drag.top) < 5) {
        if (!viewer) open();
        else if (scale === 1) zoom(2);
        else fit();
      }
      drag = null;
    };
    stage.onpointercancel = () => { drag = null; };
    stage.addEventListener('wheel', e => {
      if (!viewer || e.ctrlKey) return;
      e.preventDefault();
      zoom(scale * Math.exp(-e.deltaY * .002));
    }, { passive: false });
    new ResizeObserver(paint).observe(stage);
    return frame;
  }

  // For flat LR diagrams, try starting the layout at a shared feedback hub.
  // A bare node reference changes Pele's traversal order without adding edges.
  function horizontalFlow(source, options) {
    const original = pele.render(source, options);
    if (original.width < 3 * original.height || !/^\s*(?:flowchart|graph) LR\s*\n/.test(source)) return original;
    const lines = source.trim().split('\n').slice(1).filter(line => line.trim());
    const outputs = new Map();
    for (const line of lines) {
      const edge = line.trim().match(/^([A-Za-z]\w*)(?:\["[^"]*"\])?\s+-->(?:\|[^|]*\|)?\s+([A-Za-z]\w*)(?:\["[^"]*"\])?$/);
      if (!edge) return original;
      if (!outputs.has(edge[1])) outputs.set(edge[1], []);
      outputs.get(edge[1]).push(edge[2]);
    }
    const hub = [...outputs].find(([, targets]) => targets.length >= 3);
    if (!hub) return original;
    const branches = hub[1].filter(id => outputs.get(id)?.length > 1);
    const order = [hub[0], ...branches].join('\n');
    const candidate = pele.render(source.replace(/ LR\s*\n/, ' LR\n' + order + '\n'), options);
    return candidate.width < original.width * .95 ? candidate : original;
  }

  document.querySelectorAll('.PageRoot pre.Code > code.language-mermaid').forEach((code, index) => {
    try {
      const source = code.textContent;
      const options = { idPrefix: 'diagram-' + index };
      if (/^\s*(flowchart|graph)\s/.test(source)) {
        options.config = { flowchart: { curve: 'step', nodeSpacing: 40, rankSpacing: 48 } };
      }
      const original = horizontalFlow(source, options);
      const holder = document.createElement('div');
      holder.innerHTML = original.svg;
      const svg = holder.firstElementChild;
      let alternate;
      // Only reorient wide flowcharts when the alternate layout improves label size.
      const width = code.parentElement.clientWidth || 778;
      if (svg.classList.contains('pele-flowchart') && original.width > width * 1.35 &&
          original.width > original.height * 1.5) {
        const compact = pele.render(source, {
          ...options, fontSize: 15, maxWidth: Math.min(width, 480),
          autoDirection: true, directionBreakpoint: 481
        });
        if (compact.width < original.width * 0.75 && compact.height > compact.width) {
          holder.innerHTML = compact.svg;
          alternate = holder.firstElementChild;
        }
      }
      code.parentElement.replaceWith(peleFrame(svg, alternate));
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

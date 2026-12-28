(() => {
  const images = [...document.querySelectorAll('.PageRoot .Image figure > img')];
  if (!images.length) return;

  const viewer = document.createElement('dialog');
  viewer.className = 'ImageViewer';
  viewer.setAttribute('aria-label', '图片查看器');
  viewer.innerHTML = `
    <div class="ImageViewer__stage"><img alt=""></div>
    <div class="ImageViewer__bar">
      <button aria-label="上一张">‹</button>
      <span aria-live="polite"></span>
      <button aria-label="下一张">›</button>
      <button aria-label="缩小">−</button>
      <button aria-label="适应窗口">100%</button>
      <button aria-label="放大">+</button>
      <button aria-label="关闭" autofocus>×</button>
    </div>`;
  document.body.append(viewer);
  const stage = viewer.firstElementChild;
  const photo = stage.firstElementChild;
  const counter = viewer.querySelector('span');
  const [prev, next, minus, fit, plus, close] = viewer.querySelectorAll('button');
  let index, scale, drag;

  function zoom(value, x = stage.clientWidth / 2, y = stage.clientHeight / 2) {
    const old = scale;
    scale = Math.min(8, Math.max(1, value));
    const left = stage.scrollLeft + x - photo.offsetLeft;
    const top = stage.scrollTop + y - photo.offsetTop;
    const width = photo.naturalWidth;
    const height = photo.naturalHeight;
    if (width && height) {
      photo.style.width = Math.min(stage.offsetWidth, stage.offsetHeight * width / height) * scale + 'px';
      stage.scrollLeft = left * scale / old + photo.offsetLeft - x;
      stage.scrollTop = top * scale / old + photo.offsetTop - y;
    }
    fit.textContent = Math.round(scale * 100) + '%';
    minus.disabled = scale === 1;
    plus.disabled = scale === 8;
    photo.style.cursor = scale === 1 ? 'zoom-in' : 'grab';
  }

  function show(i) {
    index = i;
    const source = images[i];
    counter.textContent = (i + 1) + ' / ' + images.length;
    prev.disabled = i === 0;
    next.disabled = i === images.length - 1;
    scale = 1;
    photo.alt = source.alt || '图片加载中';
    photo.style.width = '';
    photo.src = source.currentSrc || source.src;
    zoom(1);
  }

  photo.onload = () => {
    photo.alt = images[index].alt;
    zoom(scale);
  };
  photo.onerror = () => { photo.alt = '图片加载失败'; };
  prev.onclick = () => show(index - 1);
  next.onclick = () => show(index + 1);
  minus.onclick = () => zoom(scale / 1.5);
  plus.onclick = () => zoom(scale * 1.5);
  fit.onclick = () => zoom(1);
  close.onclick = () => viewer.close();
  viewer.onclose = () => { drag = null; };
  viewer.onkeydown = e => {
    const action = { ArrowLeft: prev, ArrowRight: next, '+': plus, '=': plus, '-': minus, '0': fit }[e.key];
    if (action && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      action.click();
    }
  };
  stage.onclick = e => { if (e.target === stage) viewer.close(); };
  stage.addEventListener('wheel', e => {
    if (e.ctrlKey) return;
    e.preventDefault();
    zoom(scale * Math.exp(-e.deltaY * 0.002), e.clientX, e.clientY);
  }, { passive: false });

  photo.draggable = false;
  photo.onpointerdown = e => {
    if (e.button !== 0 || !e.isPrimary) return;
    photo.setPointerCapture(e.pointerId);
    drag = { x: e.clientX, y: e.clientY, left: stage.scrollLeft, top: stage.scrollTop };
  };
  photo.onpointermove = e => {
    if (!drag || !e.isPrimary || scale === 1) return;
    stage.scrollLeft = drag.left + drag.x - e.clientX;
    stage.scrollTop = drag.top + drag.y - e.clientY;
  };
  photo.onpointerup = e => {
    if (!drag || !e.isPrimary) return;
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    drag = null;
    if (Math.hypot(dx, dy) < 5) zoom(scale === 1 ? 2 : 1, e.clientX, e.clientY);
    else if (scale === 1 && Math.abs(dx) > Math.max(50, Math.abs(dy))) (dx > 0 ? prev : next).click();
  };
  photo.onpointercancel = () => { drag = null; };
  window.addEventListener('resize', () => { if (viewer.open) zoom(1); });

  images.forEach((image, i) => {
    image.tabIndex = 0;
    image.setAttribute('role', 'button');
    image.setAttribute('aria-label', '查看大图 ' + (image.alt || i + 1));
    image.setAttribute('aria-haspopup', 'dialog');
    image.onclick = () => {
      viewer.showModal();
      show(i);
    };
    image.onkeydown = e => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        image.click();
      }
    };
  });
})();

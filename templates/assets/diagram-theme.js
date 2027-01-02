// Keep off-screen charts at their current palette until they approach the viewport.
const watchDiagramTheme = (() => {
  const root = document.documentElement;
  const entries = new Map();
  const nearby = new Set();
  let frame;
  function schedule() {
    if (frame || !nearby.size) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      for (const element of nearby) {
        const entry = entries.get(element);
        const key = entry.palette();
        if (key === entry.rendered) continue;
        entry.rendered = key;
        entry.draw();
      }
    });
  }

  const observer = window.IntersectionObserver && new IntersectionObserver(changes => {
    for (const {target, isIntersecting} of changes) {
      if (!isIntersecting) {
        nearby.delete(target);
        continue;
      }
      nearby.add(target);
      const entry = entries.get(target);
      if (entry.rendered !== entry.palette()) schedule();
    }
  }, { rootMargin: '240px 0px' });

  new MutationObserver(schedule).observe(root, {
    attributes: true, attributeFilter: ['data-theme', 'data-style']
  });
  return (element, draw, includeStyle = true) => {
    const palette = () => includeStyle ? root.dataset.theme + '/' + root.dataset.style : root.dataset.theme;
    entries.set(element, {draw, palette, rendered: palette()});
    if (observer) observer.observe(element);
    else nearby.add(element);
  };
})();

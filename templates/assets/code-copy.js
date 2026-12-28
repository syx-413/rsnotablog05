(() => {
  // Local files and non-secure origins may lack clipboard permissions.
  function copySelection(code) {
    const field = document.createElement('textarea');
    field.value = code.textContent;
    field.style.cssText = 'position:fixed;top:0;left:0;opacity:0';
    field.readOnly = true;
    const previous = document.activeElement;
    document.body.append(field);
    try {
      field.select();
      if (!document.execCommand('copy')) throw new Error('Copy denied');
    } finally {
      field.remove();
      previous?.focus({ preventScroll: true });
    }
  }

  document.querySelectorAll('.PageRoot pre.Code > code').forEach(code => {
    const pre = code.parentElement;
    const wrapper = document.createElement('div');
    wrapper.className = 'CodeBlock';
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'CodeCopy';
    button.textContent = '复制';
    button.setAttribute('aria-live', 'polite');
    let timer;
    button.onclick = async () => {
      clearTimeout(timer);
      try {
        try {
          await navigator.clipboard.writeText(code.textContent);
        } catch {
          copySelection(code);
        }
        button.textContent = '已复制';
      } catch {
        window.getSelection().selectAllChildren(code);
        button.textContent = '请手动复制';
      }
      timer = setTimeout(() => { button.textContent = '复制'; }, 1800);
    };
    pre.before(wrapper);
    wrapper.append(button, pre);
  });
})();

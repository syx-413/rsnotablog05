(() => {
  const form = document.querySelector('.Comments form');
  if (!form) return;
  const status = form.querySelector('[role=status]');
  const button = form.querySelector('button');
  const message = form.elements.message;
  const section = form.closest('.Comments');
  const heading = section.querySelector('h2');
  const existing = section.querySelectorAll('article').length;
  const list = document.createElement('div');
  const endpoint = new URL(form.action);
  endpoint.searchParams.set("page", form.elements.page.value);
  let revision = 0;

  async function sync(data) {
    const version = ++revision;
    const response = await fetch(endpoint, {
      method: data ? 'POST' : 'GET',
      headers: data ? { 'Content-Type': 'application/json' } : {},
      body: data ? JSON.stringify(Object.fromEntries(data)) : undefined,
      signal: AbortSignal.timeout(15000)
    });
    if (!response.ok) throw new Error(String(response.status));
    const rows = await response.json();
    if (version !== revision) return;
    const articles = rows.map(row => {
      const article = document.createElement('article');
      for (const [tag, text] of [['strong', row.name], ['time', new Date(row.created).toLocaleDateString('zh-CN')], ['p', row.content]]) {
        const node = document.createElement(tag);
        node.textContent = text;
        article.append(node);
      }
      return article;
    });
    list.replaceChildren(...articles);
    heading.textContent = '评论 · ' + (existing + rows.length);
  }

  form.before(list);
  if (location.protocol === 'file:') {
    status.textContent = '本地文件仅供查看，请通过博客网站留言。';
  } else {
    status.textContent = '留言将直接公开，请勿填写私人信息。';
    button.disabled = false;
  }
  const refresh = () => {
    if (!document.hidden && (!button.disabled || location.protocol === 'file:')) {
      sync().catch(() => {
        if (!button.disabled) status.textContent = '评论加载失败，请刷新重试。';
      });
    }
  };
  refresh();
  document.addEventListener('visibilitychange', refresh);
  setInterval(refresh, 60000);

  form.addEventListener('submit', async event => {
    event.preventDefault();
    if (button.disabled) return;
    if (!message.value.trim()) {
      status.textContent = '请填写留言内容。';
      message.focus();
      return;
    }
    const data = new FormData(form);
    data.set('message', message.value.trim());
    data.set('nickname', form.elements.nickname.value.trim() || '匿名');
    button.disabled = true;
    status.textContent = '正在发送…';
    try {
      await sync(data);
      if (message.value.trim() === data.get('message')) form.reset();
      status.textContent = '留言已公开。';
    } catch (error) {
      status.textContent = error.message === '429'
        ? '留言过于频繁或内容重复，请稍后再试。'
        : '未能确认发送成功，留言已保留，请稍后重试。';
    } finally {
      button.disabled = false;
    }
  });
})();

// Cloudflare Worker. Bind a D1 database as DB. Only the dashboard can delete rows.
const origins = new Set(['https://s413.date', 'http://s413.date', 'https://syx-413.github.io', 'http://localhost:8000', 'http://127.0.0.1:8000']);
function reply(data, status = 200) {
  return Response.json(data, {
    status,
    headers: {
      'Access-Control-Allow-Origin': '*',
      'Access-Control-Allow-Methods': 'GET, POST, OPTIONS',
      'Access-Control-Allow-Headers': 'Content-Type',
      'Cache-Control': 'no-store'
    }
  });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (url.pathname !== '/') return reply({}, 404);
    if (!env.DB) return reply({error: '请先绑定 D1 数据库 DB'}, 503);
    if (request.method === 'OPTIONS') return reply({});
    if (!['GET','POST'].includes(request.method)) return reply({}, 405);
    const page = url.searchParams.get('page');
    if (page === null && request.method === 'GET') return reply({status: 'ok'});
    if (!/^[a-f0-9]{32}$/.test(page || '')) return reply({}, 400);
    const db = env.DB;
    await db.prepare(`CREATE TABLE IF NOT EXISTS comments (
      id INTEGER PRIMARY KEY AUTOINCREMENT, page TEXT NOT NULL, title TEXT NOT NULL,
      name TEXT NOT NULL, content TEXT NOT NULL, created INTEGER NOT NULL
    )`).run();
    if (request.method === 'POST') {
      if (!origins.has(request.headers.get('Origin'))) return reply({}, 403);
      if (request.headers.get('Content-Type') !== 'application/json') return reply({}, 415);
      if (Number(request.headers.get('Content-Length') || Infinity) > 16384) return reply({}, 413);
      const input = await request.json().catch(() => null);
      const field = key => typeof input?.[key] === 'string' ? input[key].trim() : '';
      const content = field('message');
      const name = field('nickname') || '匿名';
      if (!content || content.length > 2000 || name.length > 40 || input._gotcha) return reply({}, 400);
      // One atomic statement prevents duplicate submissions and limits bursts per article.
      const now = Date.now();
      const result = await db.prepare(`INSERT INTO comments(page,title,name,content,created)
        SELECT ?,?,?,?,? WHERE NOT EXISTS (
          SELECT 1 FROM comments WHERE page=? AND (created>? OR (content=? AND created>?))
        )`).bind(page, field('title').slice(0,200), name, content, now, page, now-5000, content, now-60000).run();
      if (!result.meta.changes) return reply({}, 429);
    }
    const rows = await db.prepare('SELECT name,content,created FROM comments WHERE page=? ORDER BY id DESC')
      .bind(page).all();
    return reply(rows.results);
  }
};

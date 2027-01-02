(() => {
  'use strict';

  const script = document.currentScript;
  const rootURL = new URL('../', script.src);
  const config = window.__siteMusic || { playlist: null, tracks: [] };
  const tracks = Array.isArray(config.tracks) ? config.tracks : [];
  const storageKey = 'rsnotablog-music';
  const origin = location.protocol === 'file:' ? '*' : location.origin;

  // Each article keeps its normal scripts and navigation inside the reading frame.
  if (window.parent !== window) {
    document.documentElement.classList.add('MusicContent');
    const notify = (type, data = {}) => window.parent.postMessage({ type, ...data }, origin);
    const snapshot = () => notify('music:page', {
      url: location.href, title: document.title,
      theme: document.documentElement.dataset.theme,
      style: document.documentElement.dataset.style
    });
    document.addEventListener('DOMContentLoaded', snapshot);
    window.addEventListener('load', snapshot);
    window.addEventListener('hashchange', snapshot);
    window.addEventListener('popstate', snapshot);
    document.addEventListener('themechange', snapshot);
    window.addEventListener('resize', snapshot);
    snapshot();

    document.addEventListener('play', event => {
      const player = event.target;
      if (!player.matches?.('audio, video')) return;
      const src = player.currentSrc || player.src;
      if (player.matches('.MusicCard audio') && tracks.some(track => track.src === src)) {
        player.pause();
        notify('music:track', { src, time: player.currentTime });
      } else {
        notify('music:pause');
      }
    }, true);
    window.addEventListener('message', event => {
      if (event.source !== window.parent || event.data?.type !== 'music:pause-inline') return;
      document.querySelectorAll('audio, video').forEach(player => player.pause());
    });
    return;
  }

  if (!config.playlist && !tracks.length) return;

  let saved = {};
  try { saved = JSON.parse(sessionStorage.getItem(storageKey)) || {}; } catch (_) {}
  let index = Number.isInteger(saved.index) && tracks[saved.index] ? saved.index : 0;
  let mode = saved.mode === 'native' && tracks.length ? 'native' : config.playlist ? 'spotify' : 'native';
  let restoreTime = Number.isFinite(saved.time) && saved.time >= 0 ? saved.time : 0;
  let controller;
  let spotifyPlaying = false;
  let spotifyStarted = false;
  let fallback;
  let lastSaved = 0;

  const frame = document.createElement('iframe');
  frame.id = 'MusicContentFrame';
  frame.className = 'MusicContentFrame';
  frame.title = '页面内容';
  frame.allow = 'autoplay; encrypted-media; fullscreen; clipboard-write';
  frame.allowFullscreen = true;

  const dock = document.createElement('section');
  dock.className = 'MusicDock';
  dock.setAttribute('aria-label', '音乐播放器');
  dock.innerHTML = `
    <div class="MusicDock__Panel" id="MusicPanel" hidden>
      <header class="MusicDock__Header"><strong>音乐</strong><button class="MusicDock__Close" type="button" aria-label="收起播放器">×</button></header>
      <div class="MusicDock__Tabs" role="tablist" aria-label="音乐来源">
        <button type="button" id="MusicSpotifyTab" role="tab" aria-controls="MusicSpotify" data-mode="spotify">Spotify 歌单</button>
        <button type="button" id="MusicNativeTab" role="tab" aria-controls="MusicNative" data-mode="native">塞壬唱片</button>
      </div>
      <div class="MusicDock__Spotify" id="MusicSpotify" role="tabpanel" aria-labelledby="MusicSpotifyTab">
        <p class="MusicDock__Status" data-spotify-status>正在加载歌单…</p><div data-spotify-host></div>
      </div>
      <div class="MusicDock__Native" id="MusicNative" role="tabpanel" aria-labelledby="MusicNativeTab">
        <div class="MusicDock__Track"><div class="MusicDock__Cover" aria-hidden="true"></div><div><h2 class="MusicDock__Title"></h2><p class="MusicDock__Artist"></p></div></div>
        <audio controls preload="none"></audio>
        <div class="MusicDock__Volume" role="group" aria-label="音量控制">
          <button class="MusicDock__Mute" type="button" aria-label="静音" aria-pressed="false" title="静音">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M11 5 6 9H3v6h3l5 4z"/><path data-volume-waves d="M15 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14"/><path data-volume-muted hidden d="m16 9 6 6m0-6-6 6"/></svg>
          </button>
          <input id="MusicVolume" type="range" min="0" max="100" step="1" value="100" aria-label="音量">
          <output for="MusicVolume" data-volume-level>100%</output>
        </div>
        <div class="MusicDock__Steps">
          <button class="MusicDock__Step" type="button" data-step="-1" aria-label="上一首"><svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M5 4h2v16H5zm14 0v16L8 12z"/></svg></button>
          <button class="MusicDock__Step" type="button" data-step="1" aria-label="下一首"><svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M17 4h2v16h-2zM5 4l11 8-11 8z"/></svg></button>
        </div>
        <p class="MusicDock__Status" role="status" data-native-status hidden>音源暂时不可用。<a target="_blank" rel="noopener noreferrer">打开 Note</a></p>
      </div>
    </div>
    <button class="MusicDock__Toggle" type="button" aria-label="打开音乐播放器" aria-expanded="false" aria-controls="MusicPanel" title="音乐">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M9 18V5l11-2v13M9 8l11-2"/><ellipse cx="6" cy="18" rx="3" ry="2.5"/><ellipse cx="17" cy="16" rx="3" ry="2.5"/></svg>
    </button>`;

  const panel = dock.querySelector('.MusicDock__Panel');
  const toggle = dock.querySelector('.MusicDock__Toggle');
  const audio = dock.querySelector('audio');
  const spotifyPanel = dock.querySelector('#MusicSpotify');
  const nativePanel = dock.querySelector('#MusicNative');
  const tabs = [...dock.querySelectorAll('[data-mode]')];
  const nativeStatus = dock.querySelector('[data-native-status]');
  const volume = dock.querySelector('#MusicVolume');
  const mute = dock.querySelector('.MusicDock__Mute');
  const volumeLevel = dock.querySelector('[data-volume-level]');
  nativeStatus.querySelector('a').href = new URL(config.noteUrl || 'index.html', rootURL).href;
  if (Number.isFinite(saved.volume) && saved.volume >= 0 && saved.volume <= 1) audio.volume = saved.volume;
  audio.muted = saved.muted === true;
  let lastVolume = Number.isFinite(saved.lastVolume) && saved.lastVolume > 0 && saved.lastVolume <= 1
    ? saved.lastVolume : audio.volume || 1;
  tabs[0].hidden = !config.playlist;
  tabs[1].hidden = !tracks.length;
  dock.querySelector('.MusicDock__Tabs').hidden = !config.playlist || !tracks.length;
  dock.querySelector('.MusicDock__Steps').hidden = tracks.length < 2;

  function persist() {
    try { sessionStorage.setItem(storageKey, JSON.stringify({ mode, index, time: audio.currentTime || restoreTime, volume: audio.volume, muted: audio.muted, lastVolume })); } catch (_) {}
  }

  function updateVolume() {
    const silent = audio.muted || audio.volume === 0;
    const percent = Math.round((silent ? 0 : audio.volume) * 100);
    if (audio.volume > 0) lastVolume = audio.volume;
    volume.value = String(percent);
    volume.setAttribute('aria-valuetext', silent ? '静音' : `${percent}%`);
    volumeLevel.value = `${percent}%`;
    mute.setAttribute('aria-pressed', String(silent));
    mute.setAttribute('aria-label', silent ? '取消静音' : '静音');
    mute.title = silent ? '取消静音' : '静音';
    dock.querySelector('[data-volume-waves]').toggleAttribute('hidden', silent);
    dock.querySelector('[data-volume-muted]').toggleAttribute('hidden', !silent);
  }

  function updatePlaying() {
    dock.dataset.playing = String(spotifyPlaying || (!audio.paused && !audio.ended));
    toggle.title = !audio.paused && tracks[index] ? tracks[index].title : '音乐';
  }

  function pauseSpotify() {
    try { controller?.pause(); } catch (_) {}
    if (fallback) fallback.removeAttribute('src');
    spotifyPlaying = false;
    updatePlaying();
  }

  function pauseAll() {
    audio.pause();
    pauseSpotify();
  }

  function startSpotify() {
    if (!config.playlist) return;
    if (fallback && !fallback.getAttribute('src')) fallback.src = config.playlist;
    if (spotifyStarted) return;
    spotifyStarted = true;
    const host = dock.querySelector('[data-spotify-host]');
    const status = dock.querySelector('[data-spotify-status]');
    let initialized = false;
    let timeout;
    function plainFrame() {
      if (initialized) return;
      initialized = true;
      clearTimeout(timeout);
      fallback = document.createElement('iframe');
      fallback.src = config.playlist;
      fallback.title = 'Spotify 歌单播放器';
      fallback.allow = 'autoplay; clipboard-write; encrypted-media; fullscreen; picture-in-picture';
      host.replaceChildren(fallback);
      status.hidden = true;
    }
    function ready(api) {
      if (initialized) return;
      initialized = true;
      clearTimeout(timeout);
      try {
        api.createController(host, { uri: `spotify:playlist:${new URL(config.playlist).pathname.split('/').filter(Boolean).at(-1)}`, width: spotifyPanel.clientWidth || 320, height: 352 }, result => {
          controller = result;
          const embed = spotifyPanel.querySelector('iframe');
          if (embed) embed.style.width = '100%';
          status.hidden = true;
          controller.addListener('playback_update', event => {
            spotifyPlaying = event.data?.isPaused === false;
            if (spotifyPlaying && mode !== 'spotify') {
              controller.pause();
              spotifyPlaying = false;
              updatePlaying();
              return;
            }
            if (spotifyPlaying) {
              audio.pause();
              frame.contentWindow.postMessage({ type: 'music:pause-inline' }, origin);
            }
            updatePlaying();
          });
        });
      } catch (_) {
        initialized = false;
        plainFrame();
      }
    }
    if (window.__spotifyIframeAPI) { ready(window.__spotifyIframeAPI); return; }
    window.onSpotifyIframeApiReady = api => { window.__spotifyIframeAPI = api; ready(api); };
    const sdk = document.createElement('script');
    sdk.src = 'https://open.spotify.com/embed/iframe-api/v1';
    sdk.async = true;
    sdk.onerror = plainFrame;
    timeout = setTimeout(plainFrame, 8000);
    document.head.append(sdk);
  }

  function setMode(next) {
    if ((next === 'native' && !tracks.length) || (next === 'spotify' && !config.playlist)) return;
    mode = next;
    spotifyPanel.hidden = mode !== 'spotify';
    nativePanel.hidden = mode !== 'native';
    tabs.forEach(tab => {
      const selected = tab.dataset.mode === mode;
      tab.setAttribute('aria-selected', String(selected));
      tab.tabIndex = selected ? 0 : -1;
    });
    if (mode === 'native') {
      pauseSpotify();
      if (!audio.getAttribute('src')) selectTrack(index, restoreTime);
    } else {
      audio.pause();
      if (!panel.hidden) startSpotify();
    }
    persist();
  }

  function openPanel(open, focus = false) {
    panel.hidden = !open;
    toggle.setAttribute('aria-expanded', String(open));
    toggle.setAttribute('aria-label', open ? '收起音乐播放器' : '打开音乐播放器');
    if (open && mode === 'spotify') startSpotify();
    if (focus) (open ? tabs.find(tab => tab.dataset.mode === mode && !tab.hidden) || dock.querySelector('.MusicDock__Close') : toggle).focus();
  }

  function selectTrack(next, time = 0, play = false) {
    if (!tracks[next]) return;
    pauseSpotify();
    audio.pause();
    index = next;
    const track = tracks[index];
    restoreTime = Number.isFinite(time) && time >= 0 ? time : 0;
    if (audio.src !== track.src) audio.src = track.src;
    else if (audio.readyState >= 1) audio.currentTime = Math.min(restoreTime, audio.duration || restoreTime);
    dock.querySelector('.MusicDock__Title').textContent = track.title;
    dock.querySelector('.MusicDock__Artist').textContent = track.artist;
    const cover = dock.querySelector('.MusicDock__Cover');
    cover.replaceChildren();
    if (track.cover) {
      const image = document.createElement('img');
      image.src = track.cover;
      image.alt = '';
      image.onerror = () => { cover.textContent = '♫'; };
      cover.append(image);
    } else cover.textContent = '♫';
    audio.setAttribute('aria-label', `播放 ${track.title}`);
    nativeStatus.hidden = true;
    if ('mediaSession' in navigator && window.MediaMetadata) {
      navigator.mediaSession.metadata = new MediaMetadata({ title: track.title, artist: track.artist, artwork: track.cover ? [{ src: track.cover }] : [] });
    }
    if (play) audio.play().catch(() => { nativeStatus.hidden = false; });
    persist();
  }

  toggle.addEventListener('click', () => openPanel(panel.hidden, true));
  dock.querySelector('.MusicDock__Close').addEventListener('click', () => openPanel(false, true));
  dock.addEventListener('keydown', event => {
    if (event.key === 'Escape' && !panel.hidden) { openPanel(false, true); event.preventDefault(); }
    if (['ArrowLeft', 'ArrowRight'].includes(event.key) && tabs.includes(document.activeElement)) {
      const next = tabs.find(tab => !tab.hidden && tab !== document.activeElement);
      if (next) { setMode(next.dataset.mode); next.focus(); event.preventDefault(); }
    }
  });
  tabs.forEach(tab => tab.addEventListener('click', () => setMode(tab.dataset.mode)));
  volume.addEventListener('input', () => {
    const next = Number(volume.value) / 100;
    if (next === 0 && audio.volume > 0) lastVolume = audio.volume;
    audio.volume = next;
    audio.muted = false;
    updateVolume();
    persist();
  });
  mute.addEventListener('click', () => {
    if (audio.muted || audio.volume === 0) {
      if (audio.volume === 0) audio.volume = lastVolume;
      audio.muted = false;
    } else audio.muted = true;
    updateVolume();
    persist();
  });
  dock.querySelectorAll('[data-step]').forEach(button => button.addEventListener('click', () => {
    selectTrack((index + Number(button.dataset.step) + tracks.length) % tracks.length, 0, true);
  }));
  audio.addEventListener('loadedmetadata', () => {
    if (restoreTime > 0) audio.currentTime = Math.min(restoreTime, audio.duration);
    restoreTime = 0;
  });
  audio.addEventListener('play', () => {
    pauseSpotify();
    frame.contentWindow.postMessage({ type: 'music:pause-inline' }, origin);
    nativeStatus.hidden = true;
    updatePlaying();
  });
  audio.addEventListener('pause', () => { updatePlaying(); persist(); });
  audio.addEventListener('ended', () => {
    if (index + 1 < tracks.length) selectTrack(index + 1, 0, true);
    else updatePlaying();
  });
  audio.addEventListener('error', () => { nativeStatus.hidden = false; updatePlaying(); });
  audio.addEventListener('timeupdate', () => {
    if (Date.now() - lastSaved > 2000) { persist(); lastSaved = Date.now(); }
  });
  audio.addEventListener('volumechange', () => { updateVolume(); persist(); });
  window.addEventListener('pagehide', persist);

  // file: history entries cannot change paths. Keep the article in the
  // current entry so a reload restores it without affecting other tabs.
  const localFile = location.protocol === 'file:';
  function sitePage(value) {
    if (typeof value !== 'string') return null;
    let url;
    try { url = new URL(value); } catch (_) { return null; }
    return url.protocol === rootURL.protocol && url.origin === rootURL.origin &&
      url.host === rootURL.host && url.pathname.startsWith(rootURL.pathname) ? url : null;
  }

  window.addEventListener('message', event => {
    if (event.source !== frame.contentWindow || (location.protocol !== 'file:' && event.origin !== location.origin)) return;
    const message = event.data;
    if (message?.type === 'music:page') {
      const url = sitePage(message.url);
      if (!url) return;
      document.title = message.title;
      if (localFile) {
        if (history.state?.musicPage !== url.href) {
          history.replaceState({ ...history.state, musicPage: url.href }, '');
        }
      } else if (location.href !== url.href) {
        history.replaceState({ musicShell: true }, '', url.href);
      }
      const state = document.documentElement.dataset;
      const styleChanged = ['moss', 'lines'].includes(message.style) && state.style !== message.style;
      if (styleChanged) state.style = message.style;
      if (['light', 'dark'].includes(message.theme) && (styleChanged || state.theme !== message.theme)) {
        window.__applyTheme?.(message.theme, false);
      }
    } else if (message?.type === 'music:track') {
      const next = tracks.findIndex(track => track.src === message.src);
      if (next >= 0) { setMode('native'); selectTrack(next, message.time, true); openPanel(true); }
    } else if (message?.type === 'music:pause') {
      pauseAll();
    }
  });

  document.documentElement.classList.add('MusicShell');
  const restored = localFile ? sitePage(history.state?.musicPage) : null;
  frame.src = restored?.href || location.href;
  document.body.replaceChildren(frame, dock);
  setMode(mode);
  updateVolume();
  updatePlaying();
})();

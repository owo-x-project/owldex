// owldex の UI。HTML は常駐プロセスが作る。ここでは、リンクの横取り、先読み、SSE を受けての取り直し、
// 色分け、開閉と幅の変更だけを受け持つ。ページの差し替えは idiomorph で違う所だけを書き換える。
(() => {
  'use strict';

  const root = document.documentElement;
  const store = {
    get: (k) => { try { return localStorage.getItem(k); } catch { return null; } },
    set: (k, v) => { try { localStorage.setItem(k, v); } catch { /* 保てなくても動く */ } },
  };

  // ---- 開閉と幅の状態は、差し替えの外（html 要素）に持つ ----

  const width = store.get('owldex.panel-w');
  if (width) root.style.setProperty('--panel-w', `${width}px`);
  if (store.get('owldex.side-pinned') === '1') root.classList.add('side-pinned');

  // ---- 色分けと行の層 ----

  if (window.hljs) window.hljs.configure({ ignoreUnescapedHTML: true });

  /** 取ってきたページにも、今のページにも同じように施す。 */
  function enhance(scope) {
    const hljs = window.hljs;
    if (hljs) {
      scope.querySelectorAll('pre > code, .listingblock pre, .literalblock pre').forEach((el) => {
        if (el.dataset.highlighted || el.closest('[data-highlighted]')) return;
        if (el.tagName === 'PRE' && el.querySelector('code')) return;
        if (el.closest('.literalblock') && !el.className.includes('language-')) return;
        const lang = /language-([\w-]+)/.exec(el.className)?.[1];
        // 書いてある言語を highlight.js が知らなければ、色分けしない。書いていなければ推定させる。
        if (lang && (lang === 'plaintext' || !hljs.getLanguage(lang))) return;
        try { hljs.highlightElement(el); } catch { /* 読めない言語はそのまま */ }
      });
    }
    scope.querySelectorAll('pre[data-lines], pre[data-focus]').forEach((pre) => {
      if (pre.querySelector(':scope > .layer')) return;
      const code = pre.querySelector('code') || pre;
      const count = code.textContent.split('\n').length;
      const marks = pre.dataset.lines || '';
      const focus = new Set((pre.dataset.focus || '').split(',').filter(Boolean).map(Number));
      const layer = document.createElement('div');
      layer.className = 'layer';
      layer.setAttribute('aria-hidden', 'true');
      for (let i = 0; i < count; i++) {
        const line = document.createElement('div');
        const m = marks[i];
        if (m === 'i' || m === 'd') line.className = m;
        if (focus.has(i)) line.className = 'f';
        layer.append(line);
      }
      pre.prepend(layer);
    });
  }

  // ---- 差し替え ----

  const morphOptions = {
    morphStyle: 'outerHTML',
    callbacks: {
      // 開いている検索の結果は、差し替えで消さない。
      beforeNodeMorphed: (from) => !(from instanceof Element && from.id === 'results'),
      // 折りたたみは画面の上だけの状態なので、差し替えで消さない。
      beforeAttributeUpdated: (name) => name !== 'data-folded',
      // 右のパネルは、幅が縮むあいだに中身を消す。
      beforeNodeRemoved: (node) => {
        if (node instanceof Element && node.classList.contains('panel-inner')) {
          node.style.opacity = '0';
          setTimeout(() => node.remove(), 320);
          return false;
        }
        return true;
      },
    },
  };

  function swap(html, { closeMenus }) {
    const next = new DOMParser().parseFromString(html, 'text/html');
    enhance(next.body);
    if (closeMenus) {
      document.querySelectorAll('[popover]').forEach((p) => {
        try { p.hidePopover(); } catch { /* 閉じている */ }
      });
    }
    document.title = next.title;
    // 入力中の文字を守るのは検索欄だけにする。ほかの要素は、フォーカスがあっても中身を書き換える。
    const typing = document.activeElement?.id === 'q';
    window.Idiomorph.morph(document.body, next.body, { ...morphOptions, ignoreActiveValue: typing });
    afterSwap();
  }

  /** 右のパネルのコードを、目立たせる行までスクロールする。同じ所は二度スクロールしない。 */
  let lastFocus = '';
  function afterSwap() {
    const pre = document.querySelector('#panel .panel-body pre[data-focus]');
    const key = pre ? location.search : '';
    if (pre && key !== lastFocus) {
      const first = Number(pre.dataset.focus.split(',')[0]);
      const body = pre.closest('.panel-body');
      const lh = parseFloat(getComputedStyle(pre).lineHeight) || 26;
      body.scrollTop = Math.max(0, first * lh - body.clientHeight / 3);
    }
    lastFocus = key;
  }

  /** `#L<行>` は、その行より前で最も近いブロックへ。ほかはふつうのアンカーへ。 */
  function scrollToHash(hash) {
    const main = document.getElementById('main');
    if (!hash) { main.scrollTop = 0; return; }
    const m = /^#L(\d+)$/.exec(hash);
    let target = null;
    if (m) {
      const line = Number(m[1]);
      for (const el of main.querySelectorAll('[data-source-line]')) {
        if (Number(el.dataset.sourceLine) <= line) target = el;
      }
    } else {
      target = document.getElementById(decodeURIComponent(hash.slice(1)));
    }
    if (target) target.scrollIntoView({ block: 'start' });
    else main.scrollTop = 0;
  }

  // ---- 先読みと移動 ----

  const cache = new Map();

  function load(url) {
    let p = cache.get(url);
    if (!p) {
      p = fetch(url, { headers: { Accept: 'text/html' } }).then(async (r) => {
        const type = r.headers.get('content-type') || '';
        if (!type.startsWith('text/html')) return { url: r.url, html: null };
        return { url: r.url, html: await r.text() };
      });
      cache.set(url, p);
      setTimeout(() => { if (cache.get(url) === p) cache.delete(url); }, 15000);
    }
    return p;
  }

  function internal(a) {
    if (!(a instanceof HTMLAnchorElement) || !a.href) return false;
    if (a.target || a.hasAttribute('download')) return false;
    const u = new URL(a.href);
    if (u.origin !== location.origin) return false;
    if (u.pathname.startsWith('/assets/') || u.pathname.startsWith('/plugins/')) return false;
    if (u.searchParams.has('raw')) return false;
    // 同じページの中のアンカーは、ブラウザに任せる。
    if (u.pathname === location.pathname && u.search === location.search && u.hash) return false;
    return true;
  }

  async function navigate(url, { push }) {
    const before = new URL(location.href);
    const target = new URL(url, location.href);
    cache.delete(target.href.split('#')[0]);
    let page;
    try {
      page = await load(target.href.split('#')[0]);
    } catch {
      location.href = target.href;
      return;
    }
    cache.delete(target.href.split('#')[0]);
    if (page.html === null) { location.href = target.href; return; }
    const final = new URL(page.url);
    final.hash = target.hash;
    if (push) history.pushState({}, '', final.href);
    swap(page.html, { closeMenus: true });
    hideResults();
    if (final.pathname !== before.pathname || final.hash) scrollToHash(final.hash);
  }

  document.addEventListener('pointerover', (e) => {
    const a = e.target instanceof Element ? e.target.closest('a') : null;
    if (a && internal(a)) load(a.href.split('#')[0]).catch(() => {});
  });

  document.addEventListener('click', (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const el = e.target instanceof Element ? e.target : null;
    if (!el) return;

    const copy = el.closest('.req-id');
    if (copy) {
      e.preventDefault();
      navigator.clipboard?.writeText(copy.dataset.copy).then(() => {
        copy.classList.add('copied');
        setTimeout(() => copy.classList.remove('copied'), 1200);
      });
      return;
    }
    const title = el.closest('.req-title');
    if (title && !el.closest('a')) {
      title.parentElement.toggleAttribute('data-folded');
      return;
    }
    const a = el.closest('a');
    if (a && internal(a)) {
      e.preventDefault();
      navigate(a.href, { push: true });
    }
  });

  // 同じページの中のアンカー（検索の結果の節の `#L<行>` など）は、ブラウザが移したあとで位置を合わせる。
  window.addEventListener('hashchange', () => scrollToHash(location.hash));

  window.addEventListener('popstate', () => navigate(location.href, { push: false }));

  document.addEventListener('change', (e) => {
    const sel = e.target;
    if (sel instanceof HTMLSelectElement && sel.hasAttribute('data-nav')) navigate(sel.value, { push: true });
  });

  // ---- 小窓は押した印の下に出す ----

  document.addEventListener('toggle', (e) => {
    const pop = e.target;
    if (!(pop instanceof HTMLElement) || e.newState !== 'open') return;
    const btn = document.querySelector(`[popovertarget="${pop.id}"]`);
    if (!btn) return;
    const r = btn.getBoundingClientRect();
    pop.style.top = `${r.bottom + 8}px`;
    const right = btn.closest('.right');
    const left = right ? r.right - pop.offsetWidth : r.left;
    pop.style.left = `${Math.max(8, Math.min(left, innerWidth - pop.offsetWidth - 8))}px`;
  }, true);

  // ---- 検索欄 ----

  let searchTimer = 0;
  let searchSeq = 0;

  function hideResults() {
    const box = document.getElementById('results');
    if (box) box.hidden = true;
  }

  async function runSearch(q) {
    const box = document.getElementById('results');
    const form = document.querySelector('form.search');
    if (!box || !form) return;
    const seq = ++searchSeq;
    if (!q.trim()) { box.hidden = true; box.replaceChildren(); return; }
    const url = `${form.getAttribute('action')}?q=${encodeURIComponent(q)}`;
    const html = await fetch(url).then((r) => r.text()).catch(() => '');
    if (seq !== searchSeq) return;
    const doc = new DOMParser().parseFromString(html, 'text/html');
    const results = doc.getElementById('search-results');
    box.replaceChildren(...(results ? results.childNodes : []));
    box.hidden = document.activeElement !== document.getElementById('q') || !box.childElementCount;
  }

  document.addEventListener('input', (e) => {
    if (!(e.target instanceof HTMLInputElement) || e.target.id !== 'q') return;
    clearTimeout(searchTimer);
    const q = e.target.value;
    searchTimer = setTimeout(() => runSearch(q), 200);
  });

  document.addEventListener('focusin', (e) => {
    if (e.target instanceof HTMLInputElement && e.target.id === 'q') {
      const box = document.getElementById('results');
      if (box && box.childElementCount && e.target.value.trim()) box.hidden = false;
    }
  });

  document.addEventListener('focusout', (e) => {
    if (e.target instanceof HTMLInputElement && e.target.id === 'q') setTimeout(hideResults, 150);
  });

  document.addEventListener('submit', (e) => {
    const form = e.target;
    if (!(form instanceof HTMLFormElement) || !form.classList.contains('search')) return;
    e.preventDefault();
    const q = form.querySelector('#q').value;
    navigate(`${form.getAttribute('action')}?q=${encodeURIComponent(q)}`, { push: true });
  });

  document.addEventListener('keydown', (e) => {
    if (e.key === '/' && !(e.target instanceof HTMLInputElement) && !(e.target instanceof HTMLTextAreaElement)) {
      e.preventDefault();
      document.getElementById('q')?.focus();
    } else if (e.key === 'Escape' && e.target instanceof HTMLInputElement && e.target.id === 'q') {
      hideResults();
      e.target.blur();
    }
  });

  // ---- 左のサイドバー ----

  document.addEventListener('pointerenter', (e) => {
    if (e.target instanceof Element && e.target.id === 'edge') root.classList.add('side-hover');
  }, true);

  document.addEventListener('pointerleave', (e) => {
    if (e.target instanceof Element && e.target.id === 'side') root.classList.remove('side-hover');
  }, true);

  document.addEventListener('click', (e) => {
    if (!(e.target instanceof Element) || !e.target.closest('#side-toggle')) return;
    const pinned = !root.classList.contains('side-pinned') && !root.classList.contains('side-hover');
    root.classList.toggle('side-pinned', pinned);
    root.classList.remove('side-hover');
    store.set('owldex.side-pinned', pinned ? '1' : '0');
  });

  // ---- 右のパネルの幅 ----

  let drag = null;
  document.addEventListener('pointerdown', (e) => {
    if (!(e.target instanceof Element) || e.target.id !== 'sep') return;
    const panel = document.getElementById('panel');
    if (!panel || !panel.classList.contains('open')) return;
    e.preventDefault();
    drag = { x: e.clientX, w: panel.getBoundingClientRect().width };
    root.classList.add('dragging');
  });
  document.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const w = Math.max(320, Math.min(innerWidth - 360, drag.w - (e.clientX - drag.x)));
    root.style.setProperty('--panel-w', `${Math.round(w)}px`);
  });
  document.addEventListener('pointerup', () => {
    if (!drag) return;
    drag = null;
    root.classList.remove('dragging');
    store.set('owldex.panel-w', parseInt(getComputedStyle(root).getPropertyValue('--panel-w'), 10));
  });

  // ---- ファイルの変更を受けて取り直す ----

  let refreshTimer = 0;
  function refresh() {
    clearTimeout(refreshTimer);
    refreshTimer = setTimeout(async () => {
      const url = location.href.split('#')[0];
      cache.clear();
      try {
        const r = await fetch(url, { headers: { Accept: 'text/html' } });
        if ((r.headers.get('content-type') || '').startsWith('text/html')) swap(await r.text(), { closeMenus: false });
      } catch { /* 常駐プロセスが止まった */ }
    }, 80);
  }

  const events = new EventSource('/events');
  events.addEventListener('changed', (e) => {
    let data = {};
    try { data = JSON.parse(e.data); } catch { return; }
    const b = document.body.dataset;
    if (data.worktree === b.worktree || (b.diffWorktree !== undefined && data.worktree === b.diffWorktree)) refresh();
  });
  events.addEventListener('worktrees', refresh);

  // ---- 標準の部品の受け口 ----

  if (!customElements.get('owldex-part')) {
    customElements.define('owldex-part', class extends HTMLElement {
      connectedCallback() {
        if (this.shadowRoot) return;
        const pre = document.createElement('pre');
        pre.textContent = this.dataset.json || '';
        this.attachShadow({ mode: 'open' }).append(pre);
      }
    });
  }

  enhance(document.body);
  afterSwap();
  if (location.hash) scrollToHash(location.hash);
})();

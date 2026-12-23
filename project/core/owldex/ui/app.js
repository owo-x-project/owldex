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

  // ---- 明るい表示と暗い表示 ----

  // 押すと今と逆の表示を選び、保つ。頭のスクリプトが、読み込むたびに保った表示を付ける。
  document.addEventListener('click', (e) => {
    if (!(e.target instanceof Element) || !e.target.closest('#theme-toggle')) return;
    const next = root.dataset.theme === 'dark' ? 'light' : 'dark';
    root.dataset.theme = next;
    store.set('owldex.theme', next);
  });

  // ---- 色分けと行の層 ----

  if (window.hljs) window.hljs.configure({ ignoreUnescapedHTML: true });

  /** 取ってきたページにも、今のページにも同じように施す。 */
  function enhanceNow(scope) {
    const hljs = window.hljs;
    if (hljs) {
      scope.querySelectorAll('pre > code, .listingblock pre, .literalblock pre').forEach((el) => {
        if (el.dataset.highlighted || el.closest('[data-highlighted]')) return;
        if (el.tagName === 'PRE' && el.querySelector('code')) return;
        if (el.closest('.literalblock') && !el.className.includes('language-')) return;
        const lang = /language-([\w-]+)/.exec(el.className)?.[1];
        // 書いてある言語を highlight.js が知らなければ、色分けしない。書いていなければ推定させる。
        if (lang && (lang === 'plaintext' || !hljs.getLanguage(lang))) return;
        // 長大なコードや言語推定でメインスレッドを止めない。本文自体は常に表示する。
        if (el.textContent.length > (lang ? 120000 : 24000)) return;
        try { hljs.highlightElement(el); } catch { /* 読めない言語はそのまま */ }
      });
    }
    scope.querySelectorAll('pre[data-lines], pre[data-focus]').forEach((pre) => {
      if (pre.querySelector(':scope > .layer')) return;
      const marks = pre.dataset.lines || '';
      const focus = new Set((pre.dataset.focus || '').split(',').filter(Boolean).map(Number));
      const layer = document.createElement('div');
      layer.className = 'layer';
      layer.setAttribute('aria-hidden', 'true');
      const lines = new Map();
      for (let i = 0; i < marks.length; i++) {
        if (marks[i] === 'i' || marks[i] === 'd') lines.set(i, marks[i]);
      }
      for (const i of focus) lines.set(i, 'f');
      for (const [i, mark] of lines) {
        const line = document.createElement('div');
        line.className = mark;
        line.style.top = `${i}lh`;
        layer.append(line);
      }
      pre.prepend(layer);
    });
  }

  // 色分けは画面の近くのコードだけに行い、長い文書の遷移を妨げない。
  let codeObserver;
  function enhance(scope) {
    codeObserver?.disconnect();
    const blocks = [...scope.querySelectorAll('pre')];
    if (!('IntersectionObserver' in window)) { enhanceNow(scope); return; }
    codeObserver = new IntersectionObserver((entries, observer) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        observer.unobserve(entry.target);
        const pre = entry.target;
        if (!pre.isConnected) continue;
        // 親ではなくこの pre だけを対象にする。
        enhanceNow({ querySelectorAll: (selector) => [
          ...(pre.matches(selector) ? [pre] : []), ...pre.querySelectorAll(selector),
        ] });
      }
    }, { rootMargin: '300px' });
    blocks.forEach((pre) => codeObserver.observe(pre));
  }

  // ---- 差し替え ----

  const morphOptions = {
    morphStyle: 'outerHTML',
    callbacks: {
      // 開いている検索の結果は、差し替えで消さない。
      // 前と同じ絵の地図は、倍率と場所を保つために触らない。一覧で開いた本文も、変わっていなければ取り直さない。
      beforeNodeMorphed: (from, to) => !(from instanceof Element && (from.id === 'results'
        || (from.matches('.map-view, .item-body') && from.dataset.version === to.dataset?.version))),
      // 折りたたみと、全画面で開いた図は、画面の上だけの状態なので、差し替えで消さない。
      beforeAttributeUpdated: (name, node) => name !== 'data-folded'
        && !(name === 'open' && node.closest('.outline'))
        && !(name === 'popover' && node.classList.contains('std-diagram')),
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

  function swap(html, { closeMenus, replaceMain = false }) {
    const next = new DOMParser().parseFromString(html, 'text/html');
    if (closeMenus) {
      hideNote();
      document.querySelectorAll('[popover]').forEach((p) => {
        try { p.hidePopover(); } catch { /* 閉じている */ }
      });
    }
    document.title = next.title;
    // 入力中の文字を守るのは検索欄だけにする。ほかの要素は、フォーカスがあっても中身を書き換える。
    const typing = document.activeElement?.id === 'q';
    const options = { ...morphOptions, ignoreActiveValue: typing };
    const main = document.getElementById('main');
    const incoming = next.getElementById('main');
    if (main && incoming) {
      if (replaceMain) outline.keep();
      if (replaceMain) main.replaceChildren(...incoming.childNodes);
      else window.Idiomorph.morph(main, incoming, options);
    }
    const tree = document.getElementById('spec-tree');
    const nextTree = next.getElementById('spec-tree');
    if (nextTree?.hasAttribute('data-tree-partial')) {
      if (!tree || tree.dataset.treeKey !== nextTree.dataset.treeKey) throw Error('目次の世代が違う');
      tree.querySelector('.tree-link.current')?.classList.remove('current');
      tree.querySelector('.toc')?.remove();
      const current = [...tree.querySelectorAll('.tree-link')].find((a) =>
        a.getAttribute('href') === nextTree.dataset.treeCurrent);
      if (current) {
        current.classList.add('current');
        const toc = nextTree.querySelector('.toc');
        if (toc) (current.closest('summary') || current).after(toc);
        for (let el = current.parentElement; el && el !== tree; el = el.parentElement) {
          if (el.tagName === 'DETAILS') el.open = true;
        }
      }
      if (nextTree.dataset.treeCurrent) tree.dataset.treeCurrent = nextTree.dataset.treeCurrent;
      else delete tree.dataset.treeCurrent;
      const links = document.getElementById('side-links');
      const nextLinks = next.getElementById('side-links');
      if (links && nextLinks) window.Idiomorph.morph(links, nextLinks, options);
    } else {
      const side = document.getElementById('side'), nextSide = next.getElementById('side');
      if (side && nextSide) window.Idiomorph.morph(side, nextSide, options);
    }
    for (const id of ['bar', 'panel']) {
      const from = document.getElementById(id), to = next.getElementById(id);
      if (from && to) window.Idiomorph.morph(from, to, options);
    }
    for (const name of ['data-worktree', 'data-diff-worktree']) {
      if (next.body.hasAttribute(name)) document.body.setAttribute(name, next.body.getAttribute(name));
      else document.body.removeAttribute(name);
    }
    connectEvents();
    outline.restore();
    enhance(document.body);
    applyParts();
    observeParts();
    applyExport();
    atlas.apply();
    outline.apply();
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
    if (!hash) { main.scrollTop = 0; outline.settle(main); return; }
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
    for (let d = target?.closest('.outline details'); d; d = d.parentElement.closest('details')) d.open = true;
    if (target) target.scrollIntoView({ block: 'start' });
    else main.scrollTop = 0;
  }

  // ---- 先読みと移動 ----

  const cache = new Map();
  const PAGE_LIMIT = 12;
  const PAGE_TTL = 5000;
  const pageHeaders = { Accept: 'text/html', 'X-Owldex-Deferred': '1' };
  const treeKey = () => document.getElementById('spec-tree')?.dataset.treeKey || '';
  const requestHeaders = () => ({ ...pageHeaders, 'X-Owldex-Tree': treeKey() });
  let pendingNavigation = null;
  let displayedUrl = new URL(location.href);
  let loadingTimer = 0;
  let navigationAnimation;
  let navigationVersion = 0;

  // code / side / at は横のパネルだけの指定。その他の変更は本文を取り直す。
  function navigationRegion(from, to) {
    const mainQuery = (u) => {
      const q = new URLSearchParams(u.search);
      q.delete('code');
      q.delete('side');
      q.delete('at');
      q.sort();
      return q.toString();
    };
    if (from.pathname !== to.pathname || mainQuery(from) !== mainQuery(to)) return 'main';
    return from.search !== to.search ? 'panel' : 'main';
  }

  function stopLoading() {
    clearTimeout(loadingTimer);
    root.classList.remove('loading-main', 'loading-panel');
    for (const id of ['main', 'panel']) document.getElementById(id)?.removeAttribute('aria-busy');
  }

  function startLoading(region, version) {
    stopLoading();
    navigationAnimation?.cancel();
    document.getElementById(region)?.setAttribute('aria-busy', 'true');
    loadingTimer = setTimeout(() => {
      if (version === navigationVersion && pendingNavigation) root.classList.add('loading-' + region);
    }, 120);
  }

  function revealRegion(region) {
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
    const el = region === 'main' ? document.getElementById('main')
      : document.querySelector('#panel.open .panel-body');
    // 画面全体のスナップショットや待ち時間を増やすフェードアウトは行わない。
    navigationAnimation = el?.animate?.([{ opacity: 0.35 }, { opacity: 1 }], {
      duration: 180, easing: 'ease-out',
    });
  }
  let refreshController = null;
  let refreshTimer = 0;
  let refreshNeeded = false;
  let hoverTimer = 0;
  let prefetch = null;

  function dropPage(url, abort = true) {
    const entry = cache.get(url);
    if (!entry) return;
    cache.delete(url);
    if (abort) entry.controller.abort();
  }

  function load(url) {
    const old = cache.get(url);
    if (old && old.treeKey === treeKey() && (old.expires > Date.now() || pendingNavigation?.entry === old)) {
      cache.delete(url);
      cache.set(url, old);
      return old;
    }
    dropPage(url);
    const controller = new AbortController();
    const entry = { controller, treeKey: treeKey(), expires: Infinity, promise: null };
    entry.promise = fetch(url, { headers: requestHeaders(), signal: controller.signal }).then(async (r) => {
      const type = r.headers.get('content-type') || '';
      const page = { url: r.url, html: type.startsWith('text/html') ? await r.text() : null };
      entry.expires = Date.now() + PAGE_TTL;
      // 大きなページはブラウザの HTTP キャッシュに任せる。
      if (page.html?.length > 2 * 1024 * 1024 || !r.ok || page.html === null) {
        if (cache.get(url) === entry) dropPage(url, false);
      }
      return page;
    }).catch((error) => {
      if (cache.get(url) === entry) dropPage(url, false);
      throw error;
    });
    cache.set(url, entry);
    while (cache.size > PAGE_LIMIT) {
      const key = [...cache.keys()].find((k) => cache.get(k) !== pendingNavigation?.entry);
      if (key === undefined) break;
      dropPage(key);
    }
    return entry;
  }

  function cancelRefresh() {
    clearTimeout(refreshTimer);
    refreshController?.abort();
    refreshController = null;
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
    const before = displayedUrl;
    const target = new URL(url, location.href);
    const key = target.href.split('#')[0];
    const version = ++navigationVersion;
    cancelRefresh();
    clearTimeout(hoverTimer);
    partController?.abort();
    const previous = pendingNavigation;
    if (prefetch && prefetch.key !== key) {
      if (cache.get(prefetch.key) === prefetch.entry) dropPage(prefetch.key);
      prefetch = null;
    }
    if (previous && previous.key !== key) {
      previous.entry.controller.abort();
      if (cache.get(previous.key) === previous.entry) dropPage(previous.key, false);
    }
    // 先読み中の頼みも含め、今必要な URL の頼みをそのまま使う。
    const entry = previous?.key === key ? previous.entry : load(key);
    pendingNavigation = { key, entry, target, push };
    startLoading(navigationRegion(before, target), version);
    try {
      const page = await entry.promise;
      if (version !== navigationVersion) return;
      if (page.html === null) { location.href = target.href; return; }
      const final = new URL(page.url);
      final.hash = target.hash;
      if (push && final.href !== location.href) history.pushState({}, '', final.href);
      const region = navigationRegion(before, final);
      swap(page.html, { closeMenus: true, replaceMain: final.pathname !== before.pathname });
      displayedUrl = final;
      hideResults();
      if (final.pathname !== before.pathname || final.hash) scrollToHash(final.hash);
      stopLoading();
      if (before.pathname !== final.pathname || before.search !== final.search) revealRegion(region);
    } catch (error) {
      if (version === navigationVersion && error.name !== 'AbortError') location.href = target.href;
    } finally {
      if (version === navigationVersion) {
        pendingNavigation = null;
        stopLoading();
        if (refreshNeeded) { refreshNeeded = false; refresh(); }
      }
    }
  }

  document.addEventListener('pointerover', (e) => {
    const a = e.target instanceof Element ? e.target.closest('a') : null;
    if (!a || !internal(a) || a.contains(e.relatedTarget) || pendingNavigation) return;
    clearTimeout(hoverTimer);
    const key = a.href.split('#')[0];
    hoverTimer = setTimeout(() => {
      if (pendingNavigation || prefetch) return;
      const entry = load(key);
      prefetch = { key, entry };
      entry.promise.catch(() => {}).finally(() => {
        if (prefetch?.entry === entry) prefetch = null;
      });
    }, 80);
  });
  document.addEventListener('pointerout', (e) => {
    const a = e.target instanceof Element ? e.target.closest('a') : null;
    if (a && !a.contains(e.relatedTarget)) clearTimeout(hoverTimer);
  });

  document.addEventListener('click', (e) => {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const el = e.target instanceof Element ? e.target : null;
    if (!el) return;

    const code = el.closest('.code-copy');
    if (code) {
      e.preventDefault();
      const pre = code.closest('.listingblock')?.querySelector('pre');
      navigator.clipboard?.writeText(pre?.querySelector('code')?.innerText ?? pre?.innerText ?? '').then(() => {
        code.classList.add('copied');
        setTimeout(() => code.classList.remove('copied'), 1200);
      });
      return;
    }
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

  // ---- 書き出し ----

  // 形式に合わせて、対象の欄と比べる相手の表示を出し入れする。
  function syncExport(menu) {
    const opt = menu.querySelector('select[name="format"]')?.selectedOptions[0];
    if (!opt) return;
    menu.querySelector('select[name="format"]').title = opt.title;
    const target = menu.querySelector('.export-target');
    if (target) target.hidden = !opt.hasAttribute('data-target');
    const against = menu.querySelector('.export-against');
    if (against) against.hidden = !opt.hasAttribute('data-against');
  }

  document.addEventListener('change', (e) => {
    const menu = e.target instanceof Element && e.target.closest('#export-menu');
    if (menu) syncExport(menu);
  });

  // 書き出している間は、ページを差し替えてもボタンを押せないままにする。
  let exporting = false;
  function applyExport() {
    const menu = document.getElementById('export-menu');
    if (!menu) return;
    syncExport(menu);
    const go = menu.querySelector('.export-go');
    go.disabled = exporting;
    go.textContent = exporting ? '書き出し中…' : '書き出す';
  }

  document.addEventListener('click', async (e) => {
    const go = e.target instanceof Element && e.target.closest('#export-menu .export-go');
    if (!go || exporting) return;
    const menu = go.closest('#export-menu');
    const opt = menu.querySelector('select[name="format"]').selectedOptions[0];
    const q = new URLSearchParams();
    const target = menu.querySelector('select[name="target"]')?.value;
    if (opt.hasAttribute('data-target') && target) q.set('target', target);
    const against = menu.querySelector('.export-against')?.dataset.against;
    if (opt.hasAttribute('data-against') && against) q.set('against', against);
    const url = menu.dataset.url + encodeURIComponent(opt.value) + (q.size ? `?${q}` : '');
    const error = menu.querySelector('.export-error');
    error.hidden = true;
    exporting = true;
    applyExport();
    try {
      const res = await fetch(url);
      if (!res.ok) throw new Error(await res.text());
      const name = /filename="([^"]*)"/.exec(res.headers.get('content-disposition') || '')?.[1] || opt.value;
      const href = URL.createObjectURL(await res.blob());
      const a = document.createElement('a');
      a.href = href;
      a.download = name;
      document.body.append(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(href), 60000);
    } catch (err) {
      const shown = document.querySelector('#export-menu .export-error');
      shown.textContent = err instanceof Error && err.message ? err.message : '書き出せなかった';
      shown.hidden = false;
    } finally {
      exporting = false;
      applyExport();
    }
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

  // ---- 根拠などの脚注 ----

  // 印ごとの中身を、1 つの小窓に写して最前面に出す。表の横スクロールの枠に切り取られない。
  let notePop = null;
  let noteMark = null;
  let notePinned = false;
  let noteClosing = false;
  let noteTimer = 0;

  function hideNote() {
    clearTimeout(noteTimer);
    noteMark?.classList.remove('open');
    noteMark = null;
    notePinned = false;
    if (notePop?.matches(':popover-open')) notePop.hidePopover();
  }

  function showNote(mark, pinned) {
    clearTimeout(noteTimer);
    if (noteMark === mark && notePop?.matches(':popover-open')) {
      notePinned ||= pinned;
      return;
    }
    const body = mark.parentElement?.querySelector('.note-body');
    if (!body) return;
    hideNote();
    if (!notePop) {
      notePop = document.createElement('div');
      notePop.id = 'note-pop';
      notePop.className = 'pop';
      notePop.setAttribute('popover', 'manual');
      document.body.append(notePop);
    }
    // 複数の資料は、間の区切りを改行に替えて 1 行に 1 つずつ並べる。
    notePop.replaceChildren(...[...body.childNodes].map((n) =>
      n.nodeType === Node.TEXT_NODE && /^[\s,、]+$/.test(n.data) ? document.createElement('br') : n.cloneNode(true)));
    notePop.querySelectorAll('a[href^="http"]').forEach((a) => {
      const site = document.createElement('span');
      site.className = 'note-site';
      site.textContent = new URL(a.href).hostname;
      a.after(site);
    });
    noteMark = mark;
    notePinned = pinned;
    mark.classList.add('open');
    notePop.showPopover();
    placeNote();
  }

  function placeNote() {
    const r = noteMark.getBoundingClientRect();
    const below = r.bottom + 6;
    const top = below + notePop.offsetHeight > innerHeight - 8 ? r.top - notePop.offsetHeight - 6 : below;
    notePop.style.top = `${Math.max(8, top)}px`;
    notePop.style.left = `${Math.max(8, Math.min(r.left, innerWidth - notePop.offsetWidth - 8))}px`;
  }

  document.addEventListener('pointerover', (e) => {
    if (e.pointerType === 'touch' || !(e.target instanceof Element)) return;
    const mark = e.target.closest('.note-mark');
    if (mark && !(notePinned && noteMark !== mark)) { showNote(mark, false); return; }
    if (e.target.closest('#note-pop')) { clearTimeout(noteTimer); return; }
    // 印から小窓へ移る間に閉じないよう、少し待つ。
    if (noteMark && !notePinned) {
      clearTimeout(noteTimer);
      noteTimer = setTimeout(hideNote, 160);
    }
  });
  document.addEventListener('focusin', (e) => {
    if (!(e.target instanceof Element)) return;
    const mark = e.target.closest('.note-mark');
    // Esc で閉じて印に戻ったときは、開き直さない。
    if (noteClosing) return;
    if (mark?.matches(':focus-visible')) showNote(mark, false);
    else if (!mark && !e.target.closest('#note-pop')) hideNote();
  });
  document.addEventListener('click', (e) => {
    if (!(e.target instanceof Element)) return;
    const mark = e.target.closest('button.note-mark');
    if (mark) {
      if (noteMark === mark && notePinned) { hideNote(); return; }
      showNote(mark, true);
      // キーボードで開いたら、中のリンクへ進めるようにする。
      if (e.detail === 0) notePop?.querySelector('a')?.focus();
    } else if (!e.target.closest('#note-pop')) hideNote();
  });
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || !noteMark) return;
    const mark = noteMark;
    const inside = notePop?.contains(document.activeElement);
    hideNote();
    if (inside) {
      noteClosing = true;
      mark.focus();
      noteClosing = false;
    }
  });
  document.addEventListener('scroll', (e) => {
    if (!noteMark || e.target === notePop) return;
    // キーボードで選んだ印は、見える位置までブラウザがスクロールするので、閉じずに付いていく。
    if (noteMark.matches(':focus-visible')) placeNote();
    else hideNote();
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

  function refresh() {
    cancelRefresh();
    // すべての worktree に依存するプラグインがあるため、変更時は先読みを捨てる。
    for (const [url, entry] of cache) dropPage(url, entry !== pendingNavigation?.entry);
    if (pendingNavigation) { refreshNeeded = true; return; }
    const version = navigationVersion;
    const url = location.href.split('#')[0];
    refreshTimer = setTimeout(async () => {
      const controller = new AbortController();
      refreshController = controller;
      try {
        const r = await fetch(url, { headers: requestHeaders(), signal: controller.signal, cache: 'no-cache' });
        if (!(r.headers.get('content-type') || '').startsWith('text/html')) return;
        const html = await r.text();
        if (!controller.signal.aborted && version === navigationVersion &&
            url === location.href.split('#')[0] && !pendingNavigation) {
          swap(html, { closeMenus: false });
        }
      } catch { /* 中止、または常駐プロセスが止まった */ }
      finally { if (refreshController === controller) refreshController = null; }
    }, 80);
  }

  let events;
  let eventWorktree;
  function connectEvents() {
    const worktree = document.body.dataset.worktree || '';
    if (events && worktree === eventWorktree) return;
    events?.close();
    eventWorktree = worktree;
    const prefix = worktree ? '/w/' + encodeURIComponent(worktree) : '';
    events = new EventSource(prefix + '/events');
    events.addEventListener('changed', (e) => {
      let data = {};
      try { data = JSON.parse(e.data); } catch { return; }
      const b = document.body.dataset;
      if (pendingNavigation || data.worktree === b.worktree || (b.diffWorktree !== undefined && data.worktree === b.diffWorktree)) refresh();
      else for (const [url, entry] of cache) dropPage(url, entry !== pendingNavigation?.entry);
    });
    events.addEventListener('worktrees', refresh);
    let connected = false;
    events.addEventListener('open', () => { if (connected) refresh(); connected = true; });
  }
  connectEvents();

  // ---- 標準の部品 ----
  // 表と図の HTML は常駐プロセスが作る。ここでは動きを足し、操作した状態を部品ごとに覚えて、
  // morph で差し替えた後に当て直す。部品はページの中の順番で、開いた行は最初のセルの文字で見分ける。

  // owldex-impl: ui.live-update
  const partStates = new Map();
  let partKeys = new WeakMap();
  let pluginPositions = new WeakMap();

  function partState(el, selector, init) {
    // 遅延取得の完了順ではなく、本文中のプラグインの位置を使う。
    let index = partKeys.get(el);
    if (index === undefined) {
      const wrapper = el.closest('.plugin-view');
      // 一覧の本文は開いた順に増えるので、ページの中の順番ではなく、項目の中の順番を使う。
      const item = el.closest('.outline details[id]');
      const nth = (all, one) => [...all].indexOf(one);
      index = item ? `${item.id}:${nth(item.querySelectorAll('.plugin-view'), wrapper)}:${wrapper
        ? nth(wrapper.querySelectorAll(selector), el)
        : [...item.querySelectorAll(selector)].filter((p) => !p.closest('.plugin-view')).indexOf(el)}`
        : wrapper ? `plugin:${pluginPositions.get(wrapper)}:${[...wrapper.querySelectorAll(selector)].indexOf(el)}`
        : `other:${[...document.querySelectorAll(selector)].filter((p) => !p.closest('.plugin-view')).indexOf(el)}`;
      partKeys.set(el, index);
    }
    const key = `${location.pathname}${location.search}|${selector}|${index}`;
    let s = partStates.get(key);
    if (!s) {
      s = init();
      partStates.set(key, s);
      if (partStates.size > 1024) partStates.delete(partStates.keys().next().value);
    }
    return s;
  }

  // owldex-impl: ui.standard-table
  const tableState = (t) => partState(t, '.std-table', () => ({ col: -1, dir: 0, filter: '', open: new Set() }));
  const groupsOf = (t) => t.querySelectorAll(':scope > table > tbody.std-group');
  const detailOf = (r) => (r.nextElementSibling?.classList.contains('std-detail') ? r.nextElementSibling : null);

  /** まとまりの中だけで並べ替える。まとまりの順、小計の行、合計の行は動かさず、内訳は元の行と一緒に動かす。 */
  function sortTable(t, s) {
    const heads = t.querySelectorAll(':scope > table > thead th');
    heads.forEach((th, i) => {
      if (i === s.col && s.dir) th.setAttribute('aria-sort', s.dir > 0 ? 'ascending' : 'descending');
      else th.removeAttribute('aria-sort');
    });
    const numeric = heads[s.col]?.classList.contains('num');
    const value = (r) => r.children[s.col]?.dataset.sort ?? '';
    const compare = (a, b) => {
      const order = Number(a.dataset.i) - Number(b.dataset.i);
      if (!s.dir || s.col < 0) return order;
      let c;
      if (numeric) {
        const x = parseFloat(value(a));
        const y = parseFloat(value(b));
        c = (Number.isNaN(x) ? -Infinity : x) - (Number.isNaN(y) ? -Infinity : y);
        if (Number.isNaN(c)) c = 0;
      } else {
        c = value(a).localeCompare(value(b), 'ja', { numeric: true });
      }
      return c ? c * s.dir : order;
    };
    groupsOf(t).forEach((tb) => {
      const rows = [...tb.querySelectorAll(':scope > tr.std-row')];
      const pairs = rows.map((r) => [r, detailOf(r)]).sort((a, b) => compare(a[0], b[0]));
      const anchor = tb.querySelector(':scope > tr.std-subtotal');
      for (const [r, d] of pairs) {
        tb.insertBefore(r, anchor);
        if (d) tb.insertBefore(d, anchor);
      }
    });
  }

  /** 入力した文字をどれかのセルに含む行だけを出す。まとまりの名前に含むときは、まとまりを小計ごと出す。 */
  function filterTable(t, s) {
    const input = t.querySelector(':scope > .std-filter');
    if (input && input.value !== s.filter) input.value = s.filter;
    const q = s.filter.trim().toLowerCase();
    groupsOf(t).forEach((tb) => {
      const byName = q !== '' && tb.dataset.name.toLowerCase().includes(q);
      let any = false;
      tb.querySelectorAll(':scope > tr.std-row').forEach((r) => {
        const hit = !q || byName || [...r.children].some((td) => td.textContent.toLowerCase().includes(q));
        r.classList.toggle('std-out', !hit);
        detailOf(r)?.classList.toggle('std-out', !hit);
        if (hit) any = true;
      });
      tb.classList.toggle('std-out', q !== '' && !any);
      tb.querySelector(':scope > tr.std-subtotal')?.classList.toggle('std-out', q !== '' && !byName);
    });
    t.querySelector(':scope > table > tbody.std-totals')?.classList.toggle('std-out', q !== '');
  }

  function openRows(t, s) {
    t.querySelectorAll(':scope > table > tbody > tr.std-row.has-detail').forEach((r) => {
      const open = s.open.has(r.dataset.key);
      r.classList.toggle('open', open);
      const d = detailOf(r);
      if (d) d.hidden = !open;
    });
  }

  function applyTable(t) {
    const s = tableState(t);
    if (s.dir) sortTable(t, s);
    filterTable(t, s);
    openRows(t, s);
  }

  document.addEventListener('click', (e) => {
    const el = e.target instanceof Element ? e.target : null;
    if (!el) return;
    const th = el.closest('.std-table > table > thead th');
    if (th) {
      const t = th.closest('.std-table');
      const s = tableState(t);
      const col = [...th.parentElement.children].indexOf(th);
      // 押すたびに、昇順、降順、元の順と切り替える。
      if (s.col !== col) { s.col = col; s.dir = 1; } else s.dir = s.dir === 1 ? -1 : s.dir === -1 ? 0 : 1;
      sortTable(t, s);
      return;
    }
    const row = el.closest('.std-table > table > tbody > tr.std-row.has-detail');
    if (row && !el.closest('a, button')) {
      const t = row.closest('.std-table');
      const s = tableState(t);
      if (s.open.has(row.dataset.key)) s.open.delete(row.dataset.key);
      else s.open.add(row.dataset.key);
      openRows(t, s);
    }
  });

  document.addEventListener('input', (e) => {
    const input = e.target;
    if (!(input instanceof HTMLInputElement) || !input.classList.contains('std-filter')) return;
    const t = input.closest('.std-table');
    const s = tableState(t);
    s.filter = input.value;
    filterTable(t, s);
  });

  // owldex-impl: ui.standard-diagram
  const diagramState = (d) => partState(d, '.std-diagram', () => ({ k: 1, x: 0, y: 0 }));

  function applyDiagram(d) {
    const s = diagramState(d);
    const view = d.querySelector(':scope > .std-diagram-view');
    const moved = !(s.k === 1 && !s.x && !s.y);
    if (view) view.style.transform = moved ? `translate(${s.x}px, ${s.y}px) scale(${s.k})` : '';
    const scale = d.querySelector(':scope > .std-diagram-tools > .std-diagram-scale');
    if (scale) scale.textContent = `${Math.round(s.k * 100)}%`;
    d.classList.toggle('moved', moved);
    fitFull(d);
  }

  // 全画面のモーダルは、図の部品そのものを popover で最前面に出す。
  // 本文の領域は container-type で固定の配置を閉じ込めるので、position: fixed では画面を覆えない。
  const isFull = (d) => d.matches(':popover-open');

  /** 全画面で開いている図の SVG を、縦横の比を保って領域いっぱいに広げる。閉じたら元に戻す。 */
  function fitFull(d) {
    const svg = d.querySelector(':scope > .std-diagram-view > svg');
    if (!svg) return;
    const box = svg.viewBox?.baseVal;
    if (!isFull(d) || !box || !box.width || !box.height) {
      svg.style.removeProperty('width');
      svg.style.removeProperty('height');
      return;
    }
    const k = Math.min(d.clientWidth / box.width, d.clientHeight / box.height);
    svg.style.width = `${box.width * k}px`;
    svg.style.height = `${box.height * k}px`;
  }

  function openFull(d) {
    d.setAttribute('popover', 'manual');
    d.showPopover();
    Object.assign(diagramState(d), { k: 1, x: 0, y: 0 });
    applyDiagram(d);
    d.querySelector(':scope > .std-diagram-tools > .std-diagram-close')?.focus();
  }

  document.addEventListener('click', (e) => {
    const b = e.target instanceof Element ? e.target.closest('.std-diagram-tools > :is(.std-diagram-full, .std-diagram-close)') : null;
    if (!b) return;
    const d = b.closest('.std-diagram');
    if (b.classList.contains('std-diagram-full')) openFull(d);
    else d.hidePopover();
  });
  // 閉じたら（Esc、ページの移動も含む）、popover を外して本文の中の表示に戻す。
  document.addEventListener('toggle', (e) => {
    const d = e.target;
    if (!(d instanceof Element) || !d.classList.contains('std-diagram') || e.newState !== 'closed') return;
    d.removeAttribute('popover');
    Object.assign(diagramState(d), { k: 1, x: 0, y: 0 });
    applyDiagram(d);
    d.querySelector(':scope > .std-diagram-tools > .std-diagram-full')?.focus({ preventScroll: true });
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    const d = document.querySelector('.std-diagram:popover-open');
    if (!d) return;
    e.preventDefault();
    d.hidePopover();
  });
  window.addEventListener('resize', () => {
    document.querySelectorAll('.std-diagram:popover-open').forEach(fitFull);
  });

  // 右上のボタン。拡大と縮小は図の真ん中を動かさずに行う。
  document.addEventListener('click', (e) => {
    const b = e.target instanceof Element ? e.target.closest('.std-diagram-tools > [data-zoom]') : null;
    if (!b) return;
    const d = b.closest('.std-diagram');
    if (b.dataset.zoom === 'reset') {
      Object.assign(diagramState(d), { k: 1, x: 0, y: 0 });
      applyDiagram(d);
      return;
    }
    // 図（SVG）の見えている部分の真ん中を基準にする。層は箱の幅いっぱいなので、SVG で測る。
    const r = d.getBoundingClientRect();
    const view = d.querySelector(':scope > .std-diagram-view');
    const v = (view.querySelector(':scope > svg') || view).getBoundingClientRect();
    const cx = (Math.max(r.left, v.left) + Math.min(r.right, v.right)) / 2 - r.left;
    const cy = (Math.max(r.top, v.top) + Math.min(r.bottom, v.bottom)) / 2 - r.top;
    zoomAt(d, cx, cy, b.dataset.zoom === 'in' ? 1.25 : 0.8);
  });

  /** 図の箱の左上から測った点 (px, py) を動かさずに、倍率を ratio 倍にする。 */
  function zoomAt(d, px, py, ratio) {
    const s = diagramState(d);
    // 点は図の箱の左上から測る。層の変形の原点は層の元の位置なので、その分を差し引く。
    const view = d.querySelector(':scope > .std-diagram-view');
    px -= view.offsetLeft;
    py -= view.offsetTop;
    const k = Math.min(20, Math.max(0.2, s.k * ratio));
    s.x = px - (px - s.x) * (k / s.k);
    s.y = py - (py - s.y) * (k / s.k);
    s.k = k;
    applyDiagram(d);
  }

  // 何も押さないホイールはページのスクロールに任せる。全画面では、スクロールするページがないので拡大と縮小に使う。
  document.addEventListener('wheel', (e) => {
    const d = e.target instanceof Element ? e.target.closest('.std-diagram') : null;
    if (!d || !(e.ctrlKey || e.metaKey || isFull(d))) return;
    e.preventDefault();
    const r = d.getBoundingClientRect();
    zoomAt(d, e.clientX - r.left, e.clientY - r.top, Math.exp(-e.deltaY * 0.002));
  }, { passive: false });

  // マウスはドラッグで動かす。タッチは、1 本の指をページのスクロールに任せ、2 本の指で動かし、つまんで拡大する。
  const pointers = new Map();
  let gesture = null;
  document.addEventListener('pointerdown', (e) => {
    const d = e.target instanceof Element ? e.target.closest('.std-diagram') : null;
    if (!d || (e.pointerType === 'mouse' && e.button !== 0)) return;
    if (e.target.closest('.std-diagram-tools')) return;
    if (gesture && gesture.d !== d) return;
    const touch = e.pointerType === 'touch';
    // 2 本目の指が同じ図に来るまでは、1 本目の指を覚えるだけにする。
    if (touch && !gesture && [...pointers.values()].some((p) => p.d !== d)) pointers.clear();
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY, d });
    // 全画面では、スクロールするページがないので 1 本の指でも動かす。
    if (touch && pointers.size < 2 && !isFull(d)) return;
    if (!touch) e.preventDefault();
    for (const id of pointers.keys()) if (d.hasPointerCapture && !d.hasPointerCapture(id)) d.setPointerCapture(id);
    gesture = { d };
    d.classList.add('dragging');
  });
  // 2 本の指の間は、ページのスクロールを止めて図を動かす。
  document.addEventListener('touchmove', (e) => {
    if (gesture && e.touches.length >= 2) e.preventDefault();
  }, { passive: false });
  document.addEventListener('pointermove', (e) => {
    if (!gesture || !pointers.has(e.pointerId)) return;
    const d = gesture.d;
    const prev = [...pointers.values()];
    pointers.set(e.pointerId, { x: e.clientX, y: e.clientY, d });
    const now = [...pointers.values()];
    const s = diagramState(d);
    if (now.length >= 2) {
      const dist = (p) => Math.hypot(p[0].x - p[1].x, p[0].y - p[1].y);
      const mid = (p) => [(p[0].x + p[1].x) / 2, (p[0].y + p[1].y) / 2];
      const [px, py] = mid(prev);
      const [nx, ny] = mid(now);
      s.x += nx - px;
      s.y += ny - py;
      const r = d.getBoundingClientRect();
      if (dist(prev) > 0) zoomAt(d, nx - r.left, ny - r.top, dist(now) / dist(prev));
      else applyDiagram(d);
      return;
    }
    const before = prev[0];
    s.x += e.clientX - before.x;
    s.y += e.clientY - before.y;
    applyDiagram(d);
  });
  const release = (e) => {
    if (!pointers.delete(e.pointerId) || pointers.size || !gesture) return;
    gesture.d.classList.remove('dragging');
    gesture = null;
  };
  document.addEventListener('pointerup', release);
  document.addEventListener('pointercancel', release);

  document.addEventListener('dblclick', (e) => {
    const d = e.target instanceof Element ? e.target.closest('.std-diagram') : null;
    if (!d || e.target.closest('.std-diagram-tools')) return;
    Object.assign(diagramState(d), { k: 1, x: 0, y: 0 });
    applyDiagram(d);
  });

  /** 差し替えの後に、覚えた状態を当て直す。 */
  function applyParts(scope = document) {
    if (scope === document) {
      partKeys = new WeakMap();
      pluginPositions = new WeakMap();
      document.querySelectorAll('.plugin-view').forEach((p, i) => pluginPositions.set(p, i));
      // 標準部品を一度だけ走査する。
      for (const selector of ['.std-table', '.std-diagram']) {
        let i = 0;
        document.querySelectorAll(selector).forEach((el) => {
          if (!el.closest('.plugin-view, .outline')) partKeys.set(el, `other:${i++}`);
        });
      }
      document.querySelectorAll('.std-table').forEach(applyTable);
      document.querySelectorAll('.std-diagram').forEach(applyDiagram);
    } else {
      scope.querySelectorAll('.std-table').forEach(applyTable);
      scope.querySelectorAll('.std-diagram').forEach(applyDiagram);
    }
  }

  // ---- 正本全体の地図 ----
  // 絵は常駐プロセスが作る。ここでは、拡大と移動、見出しの出し入れ、つながる点の強調だけを受け持つ。

  // owldex-impl: ui.map
  const atlas = (() => {
    const SVG = 'http://www.w3.org/2000/svg';
    /** ページのパスごとの、場所と倍率。ほかのページから戻ったときも同じ所を見せる。 */
    const views = new Map();
    let map = null;
    let hover = null;
    /** 右のパネルの一覧で指している点。 */
    let marked = null;
    let labelTimer = 0;
    let fitTimer = 0;
    let frame = 0;

    const el = (name, attrs) => {
      const e = document.createElementNS(SVG, name);
      for (const k in attrs) e.setAttribute(k, attrs[k]);
      return e;
    };
    const dotOf = (target) => {
      const a = target instanceof Element ? target.closest('.map .dot') : null;
      return a && map ? map.dots.find((d) => d.el === a) : null;
    };
    const isleOf = (target) => {
      const g = target instanceof Element ? target.closest('.map .isle') : null;
      return g && map ? map.isles.find((s) => s.el === g) : null;
    };

    function read(svg) {
      const dots = [...svg.querySelectorAll('.dot')].map((a) => {
        const at = a.transform.baseVal.getItem(0).matrix;
        return {
          el: a, x: at.e, y: at.f, r: a.querySelector('.mark').r.baseVal.value,
          key: a.id.slice('point:'.length), label: a.getAttribute('aria-label'),
          requirement: a.classList.contains('requirement'), near: new Set(), to: new Set(),
          /** 差分で、変わった所か見直しの候補。 */
          told: a.matches('.changed, .candidate'),
          /** 進み具合で、印の足りない要件。 */
          lacking: a.matches('.code-none, .code-impl'),
        };
      });
      for (const d of dots) {
        for (const i of d.el.dataset.to.split(' ').filter(Boolean)) {
          d.near.add(dots[i]);
          d.to.add(dots[i]);
          dots[i].near.add(d);
        }
      }
      const names = svg.querySelectorAll('.map-names > .name');
      const isles = [...svg.querySelectorAll('.isle')].map((g, i) => {
        const c = g.querySelector('.ground');
        return {
          el: g, x: c.cx.baseVal.value, y: c.cy.baseVal.value, r: c.r.baseVal.value,
          name: names[i], sub: names[i].classList.contains('sub'),
        };
      });
      return {
        svg, version: svg.dataset.version, comparing: svg.classList.contains('comparing'), dots, isles, selected: null, view: null,
        camera: svg.querySelector('.map-camera'),
        lines: svg.querySelector('.map-lines'),
        labels: svg.querySelector('.map-labels'),
      };
    }

    const focused = () => {
      const d = dotOf(document.activeElement);
      return d?.el.matches(':focus-visible') ? d : null;
    };
    const active = () => hover || focused() || map.selected;
    /** 拡大しても、点は倍率ほどには大きくしない。 */
    const dotScale = () => map.view.k ** -0.45;

    // -- 強調 --

    /** 見直しの候補と、その元の要件の間の線か。 */
    const isRelation = (a, b) => a.to.has(b) && a.el.matches('.candidate') && b.el.matches('.requirement:is(.modified, .gone)');

    function paint() {
      const on = active();
      map.svg.classList.toggle('focus', !!on);
      for (const d of map.dots) {
        d.el.classList.toggle('hot', d === on || d === marked);
        d.el.classList.toggle('near', !!on?.near.has(d));
        d.el.classList.toggle('selected', d === map.selected);
      }
      map.lines.replaceChildren(...[...(on?.near || [])].map((o) => {
        const cx = (on.x + o.x) / 2 - (o.y - on.y) * 0.14;
        const cy = (on.y + o.y) / 2 + (o.x - on.x) * 0.14;
        const line = el('path', { d: `M${on.x} ${on.y}Q${cx} ${cy} ${o.x} ${o.y}` });
        line.classList.toggle('relation', isRelation(on, o) || isRelation(o, on));
        return line;
      }));
      labels();
    }

    // -- 見出し --

    const LINE = 16;
    const widths = new Map();
    const ruler = document.createElement('canvas').getContext('2d');
    function width(text, font) {
      const key = `${font}|${text}`;
      if (!widths.has(key)) {
        ruler.font = font;
        widths.set(key, ruler.measureText(text).width);
      }
      return widths.get(key);
    }
    const family = (name) => getComputedStyle(root).getPropertyValue(name).trim();

    /** 長い見出しを 3 行までに折る。 */
    function wrap(text, font) {
      if (width(text, font) <= 180) return [text];
      const out = [''];
      for (const w of text.match(/(?:[\w.\-/`]+\s?|.)[、。」）]*/gu)) {
        if (out.at(-1) && width(out.at(-1) + w, font) > 170) {
          if (out.length === 3) { out[2] += '…'; break; }
          out.push('');
        }
        out[out.length - 1] += w;
      }
      return out;
    }

    /** 重ならない見出しだけを置く。何も指していないときは、差分なら変わった所を、ほかは拡大するほど多く出す。 */
    function labels() {
      clearTimeout(labelTimer);
      labelTimer = 0;
      const { x, y, k } = map.view;
      const frameBox = map.svg.getBoundingClientRect();
      const used = [];
      const hits = (b, owner) => used.some((u) => u.owner !== owner
        && b.x < u.x + u.w + 3 && u.x < b.x + b.w + 3 && b.y < u.y + u.h + 1 && u.y < b.y + b.h + 1);
      const legend = map.svg.parentElement.querySelector('.map-legend')?.getBoundingClientRect();
      if (legend) used.push({ x: legend.left - frameBox.left, y: legend.top - frameBox.top, w: legend.width, h: legend.height });

      // 島の名前。島の上下、少しずらした上下、左右の順に、ほかの名前と島に重ならない所へ置く。
      const serif = family('--serif');
      const isles = map.isles.map((s) => ({ s, x: x + s.x * k, y: y + s.y * k, r: s.r * k }));
      const onIsle = (b, own) => isles.some((i) => i.s !== own
        && Math.hypot(i.x - Math.max(b.x, Math.min(i.x, b.x + b.w)), i.y - Math.max(b.y, Math.min(i.y, b.y + b.h))) < i.r);
      isles.sort((a, b) => a.s.sub - b.s.sub || b.r - a.r);
      const spotsOf = (i, size) => {
        const w = width(i.s.name.textContent, `600 ${size}px ${serif}`);
        const h = size * 1.4;
        const [up, down, slip, side] = [-i.r - 4 - h, i.r + 4, w * 0.35, i.r + 6 + w / 2];
        return [[0, up], [0, down], [slip, up], [-slip, up], [slip, down], [-slip, down], [side, -h / 2], [-side, -h / 2]]
          .map(([dx, top]) => ({ x: i.x + dx - w / 2, y: i.y + top, w, h, dx, top, size, owner: i.s }));
      };
      for (const i of isles) {
        const size = k < 0.62 ? 10.5 : i.s.sub ? 12.5 : 14.5;
        // 置ける所がなければ、少し小さい字でも試す。最上位のノードの名前は、島に重なっても出す。
        const spots = [size, 10.5].flatMap((n) => spotsOf(i, n));
        const spot = spots.find((b) => !hits(b, i.s) && !onIsle(b, i.s))
          || spots.find((b) => !hits(b, i.s) && !i.s.sub);
        i.s.name.classList.toggle('off', !spot);
        if (!spot) continue;
        used.push(spot);
        i.s.name.style.fontSize = `${spot.size}px`;
        i.s.name.style.transform = `translate(${i.s.x}px, ${i.s.y}px) scale(calc(1 / var(--k)))`;
        i.s.name.setAttribute('x', spot.dx);
        i.s.name.setAttribute('y', spot.top + spot.size * 1.08);
      }

      const on = active();
      const rank = (d) => (d === on || d === marked ? 1000 : 0) + (d.told ? 100 : 0)
        + (d.lacking ? 60 : 0) + (d.requirement ? 20 : 0) + d.near.size;
      const wanted = on ? [on, ...on.near]
        : map.comparing ? map.dots.filter((d) => d.told)
          : k > 1.7 ? map.dots : [];
      const shown = [...new Set([...wanted, ...(marked ? [marked] : [])])]
        .map((d) => ({ d, x: x + d.x * k, y: y + d.y * k, r: d.r * dotScale() * k }))
        .filter((p) => p.x > -40 && p.y > -20 && p.x < frameBox.width + 40 && p.y < frameBox.height + 20)
        .sort((a, b) => rank(b.d) - rank(a.d));
      for (const p of shown) used.push({ x: p.x - p.r, y: p.y - p.r, w: 2 * p.r, h: 2 * p.r, owner: p.d });
      const sans = family('--sans');
      const texts = [];
      for (const p of shown) {
        const strong = p.d === on || p.d === marked;
        const font = `${strong ? 600 : 500} 12.5px ${sans}`;
        const lines = wrap(p.d.label, font);
        const w = Math.max(...lines.map((l) => width(l, font)));
        const h = lines.length * LINE;
        const q = p.r + 5;
        const spots = [
          { dx: q, dy: -h / 2, left: 0, anchor: 'start' }, { dx: -q, dy: -h / 2, left: -w, anchor: 'end' },
          { dx: 0, dy: q - 2, left: -w / 2, anchor: 'middle' }, { dx: 0, dy: -q - h + 2, left: -w / 2, anchor: 'middle' },
        ];
        const box = (s) => ({ x: p.x + s.dx + s.left, y: p.y + s.dy, w, h });
        const inside = (b) => b.x >= 0 && b.y >= 0 && b.x + b.w <= frameBox.width && b.y + b.h <= frameBox.height;
        const spot = spots.find((s) => inside(box(s)) && !hits(box(s), p.d)) || (strong ? spots[0] : null);
        if (!spot) continue;
        used.push(box(spot));
        const text = el('text', { 'text-anchor': spot.anchor, class: strong ? 'strong' : '' });
        text.style.transform = `translate(${p.d.x}px, ${p.d.y}px) scale(calc(1 / var(--k)))`;
        lines.forEach((l, i) => {
          const line = el('tspan', { x: spot.dx, y: spot.dy + LINE * i + 12.5 });
          line.textContent = l;
          text.append(line);
        });
        texts.push(text);
      }
      map.labels.replaceChildren(...texts);
    }

    // -- 拡大と移動 --

    function put() {
      const { x, y, k } = map.view;
      map.camera.setAttribute('transform', `translate(${x} ${y}) scale(${k})`);
      map.svg.style.setProperty('--k', k);
      map.svg.style.setProperty('--dot', dotScale());
      if (!labelTimer) labelTimer = setTimeout(() => { if (map) labels(); }, 90);
    }

    function go(to, animated) {
      cancelAnimationFrame(frame);
      const from = { ...map.view };
      if (!animated || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
        Object.assign(map.view, to);
        put();
        return;
      }
      const start = performance.now();
      const step = (now) => {
        if (!map) return;
        const t = Math.min(1, Math.max(0, (now - start) / 380));
        const e = 1 - (1 - t) ** 3;
        for (const n of ['x', 'y', 'k']) map.view[n] = from[n] + (to[n] - from[n]) * e;
        put();
        if (t < 1) frame = requestAnimationFrame(step);
      };
      frame = requestAnimationFrame(step);
    }

    function fit(x0, y0, x1, y1, max, animated) {
      const { width: w, height: h } = map.svg.getBoundingClientRect();
      const k = Math.min(w / (x1 - x0), h / (y1 - y0), max);
      if (!(k > 0)) return;
      go({ k, x: w / 2 - (x0 + x1) / 2 * k, y: h / 2 - (y0 + y1) / 2 * k }, animated);
    }

    function fitAll(animated) {
      map.view.moved = false;
      const s = map.isles;
      if (!s.length) { fit(0, 0, 100, 100, 1, false); return; }
      // 島の名前の分だけ、上と下を多めに空ける。
      fit(Math.min(...s.map((i) => i.x - i.r)) - 24, Math.min(...s.map((i) => i.y - i.r)) - 34,
        Math.max(...s.map((i) => i.x + i.r)) + 24, Math.max(...s.map((i) => i.y + i.r)) + 20, 2, animated);
    }

    function zoomTo(isle) {
      map.view.moved = true;
      const r = isle.r * 1.2;
      fit(isle.x - r, isle.y - r, isle.x + r, isle.y + r, 6, true);
    }

    /** 画面の外か端にある点を、見える所へ動かす。 */
    function reveal(d) {
      const { width: w, height: h } = map.svg.getBoundingClientRect();
      const { x, y, k } = map.view;
      const px = x + d.x * k;
      const py = y + d.y * k;
      const [mx, my] = [Math.min(80, w / 4), Math.min(40, h / 4)];
      if (px < mx || px > w - mx || py < my || py > h - my) go({ k, x: w / 2 - d.x * k, y: h / 2 - d.y * k }, true);
    }

    function zoomAt(px, py, ratio) {
      const v = map.view;
      const k = Math.min(10, Math.max(0.2, v.k * ratio));
      v.moved = true;
      go({ k, x: px - (px - v.x) * k / v.k, y: py - (py - v.y) * k / v.k }, false);
    }

    const resized = new ResizeObserver(() => {
      if (!map) return;
      clearTimeout(fitTimer);
      // 右のパネルが開き閉じする間は待ち、幅が決まってから合わせる。
      fitTimer = setTimeout(() => {
        if (!map) return;
        if (map.selected) reveal(map.selected);
        else if (!map.view.moved) fitAll(true);
        labels();
      }, 120);
    });

    /** ページを差し替えた後に、場所と倍率と選んだ点を当て直す。 */
    function apply() {
      const box = document.querySelector('#main > .map');
      const svg = box?.querySelector('.map-view');
      if (!svg) {
        resized.disconnect();
        cancelAnimationFrame(frame);
        map = hover = marked = null;
        return;
      }
      const before = map?.selected?.key;
      if (map?.svg !== svg || map.version !== svg.dataset.version) {
        cancelAnimationFrame(frame);
        if (map?.svg !== svg) { resized.disconnect(); resized.observe(svg); }
        map = read(svg);
        hover = null;
      }
      marked = null;
      map.selected = map.dots.find((d) => d.key === box.dataset.selected) || null;
      let view = views.get(location.pathname);
      if (!view) views.set(location.pathname, view = { moved: false });
      map.view = view;
      if (!view.k || (!view.moved && !map.selected && !before)) fitAll(false);
      else put();
      paint();
      if (map.selected && map.selected.key !== before) {
        document.querySelector('#panel .panel-body')?.scrollTo(0, 0);
        reveal(map.selected);
      }
    }

    // 書体が後から届いたら、幅を測り直す。
    document.fonts?.addEventListener('loadingdone', () => { widths.clear(); if (map) labels(); });

    // -- 操作 --

    const pointers = new Map();
    let press = null;
    let dragged = false;

    document.addEventListener('wheel', (e) => {
      if (!map || !(e.target instanceof Element) || !e.target.closest('.map-view')) return;
      e.preventDefault();
      const r = map.svg.getBoundingClientRect();
      zoomAt(e.clientX - r.left, e.clientY - r.top, Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0016)));
    }, { passive: false });

    document.addEventListener('pointerdown', (e) => {
      if (!map || !(e.target instanceof Element) || !e.target.closest('.map-view') || e.button !== 0) return;
      cancelAnimationFrame(frame);
      if (!pointers.size) { press = [e.clientX, e.clientY]; dragged = false; }
      pointers.set(e.pointerId, [e.clientX, e.clientY]);
    });
    document.addEventListener('pointermove', (e) => {
      if (!map || !pointers.has(e.pointerId)) return;
      const old = pointers.get(e.pointerId);
      const now = [e.clientX, e.clientY];
      if (!dragged && Math.hypot(now[0] - press[0], now[1] - press[1]) > 4) {
        dragged = true;
        map.svg.classList.add('dragging');
      }
      if (!dragged) return;
      pointers.set(e.pointerId, now);
      const other = [...pointers].find(([id]) => id !== e.pointerId)?.[1];
      if (other) {
        const r = map.svg.getBoundingClientRect();
        const far = (p) => Math.hypot(p[0] - other[0], p[1] - other[1]) || 1;
        zoomAt(other[0] - r.left, other[1] - r.top, far(now) / far(old));
      } else {
        map.view.moved = true;
        map.view.x += now[0] - old[0];
        map.view.y += now[1] - old[1];
        put();
      }
    });
    for (const name of ['pointerup', 'pointercancel']) {
      document.addEventListener(name, (e) => {
        if (!pointers.delete(e.pointerId) || pointers.size) return;
        map?.svg.classList.remove('dragging');
        // 動かした後に続く click を読み飛ばしてから戻す。
        setTimeout(() => { dragged = false; });
      });
    }
    // 点はリンクなので、つかんで動かすとブラウザの引っぱり操作が始まる。
    document.addEventListener('dragstart', (e) => {
      if (e.target instanceof Element && e.target.closest('.map-view')) e.preventDefault();
    });

    const setHover = (d) => { if (hover !== d) { hover = d; paint(); } };
    document.addEventListener('pointerover', (e) => {
      if (!map || pointers.size) return;
      setHover(dotOf(e.target));
      const key = e.target instanceof Element ? e.target.closest('#panel [data-point]')?.dataset.point : null;
      const next = key ? map.dots.find((d) => d.key === key) : null;
      if ((next || null) !== marked) { marked = next || null; paint(); }
    });
    document.addEventListener('focusin', () => { if (map) paint(); });
    document.addEventListener('focusout', (e) => { if (map && dotOf(e.target)) paint(); });

    const close = () => {
      const a = document.querySelector('#panel .panel-head .close');
      if (a) navigate(a.href, { push: true });
    };
    document.addEventListener('click', (e) => {
      if (!map || !(e.target instanceof Element) || !e.target.closest('.map-view')) return;
      if (dragged) { e.preventDefault(); return; }
      if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
      const dot = dotOf(e.target);
      const isle = isleOf(e.target);
      if (dot) {
        e.preventDefault();
        if (dot !== map.selected) navigate(dot.el.href.baseVal, { push: true });
      } else if (isle) zoomTo(isle);
      else if (map.selected) close();
    });
    document.addEventListener('dblclick', (e) => {
      if (map && e.target === map.svg) fitAll(true);
    });

    document.addEventListener('keydown', (e) => {
      if (!map || e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === 'Escape') {
        // 小窓、検索、図の全画面を閉じる Esc では、地図を動かさない。
        if (document.querySelector(':popover-open') || e.target instanceof HTMLInputElement) return;
        map.view.moved = false;
        if (map.selected) close();
        else fitAll(true);
        return;
      }
      const here = dotOf(e.target) || isleOf(e.target);
      if (!here) return;
      if ((e.key === 'Enter' || e.key === ' ') && here.name) {
        e.preventDefault();
        zoomTo(here);
        return;
      }
      const way = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowDown: [0, 1], ArrowUp: [0, -1] }[e.key];
      if (!way) return;
      e.preventDefault();
      // 向きに沿って近く、横にずれていない点へ移る。
      let best = null;
      let least = Infinity;
      for (const d of map.dots) {
        const [dx, dy] = [d.x - here.x, d.y - here.y];
        const along = dx * way[0] + dy * way[1];
        const cost = along + 2 * Math.abs(dx * way[1] - dy * way[0]);
        if (d !== here && along > 0.1 && cost < least) [best, least] = [d, cost];
      }
      if (best) {
        best.el.focus({ preventScroll: true });
        reveal(best);
      }
    // 脚注の小窓などを閉じる処理より先に、何が開いているかを見る。
    }, true);

    return { apply };
  })();

  // ---- 正本全体の見出しの一覧 ----
  // 折りたたみは details なので、ここでは一度に開く深さの切り替えと、開いた所を覚えることだけを受け持つ。

  // owldex-impl: ui.outline
  const outline = (() => {
    /** ページと比べる相手ごとの、選んだ深さ、開け閉めした所、読んでいた位置。ほかのページから戻ったときも同じ所を見せる。 */
    const states = new Map();
    const find = () => document.querySelector('#main > .outline');
    /** 今出している一覧の状態。ページを移るときは、差し替えより先に URL が変わるので、URL からは引かない。 */
    let shown;
    function stateOf(box) {
      const key = location.pathname + '?' + (new URLSearchParams(location.search).get('diff') || '');
      if (!states.has(key)) states.set(key, { depth: box.dataset.depth, open: new Map(), top: 0, base: 0 });
      return states.get(key);
    }
    /** 深さだけで決まる、開くかどうか。変わっていない所と全文は、いつも閉じておく。 */
    const byDepth = (d, depth) => (d.matches('.node') ? depth !== 'node' && !d.closest('.rest')
      : depth === 'text' && d.matches('.item:is(.added, .modified)'));

    /** 離れたときの、取り終えた本文。戻ったときにすぐ入れて、読んでいた位置をずらさない。 */
    let bodies = new Map();
    const nameOf = (body) => `${body.closest('details').id} ${body.dataset.version}`;
    function keep() {
      const box = find();
      if (!box) return;
      bodies = new Map([...box.querySelectorAll('.item-body')]
        .filter((b) => !b.querySelector('.item-pending, .plugin-error')).map((b) => [nameOf(b), [...b.childNodes]]));
      // 画面の外のコードの高さは見積もりなので、一番上に見えている見出しも覚えて、位置を合わせる。
      const edge = document.getElementById('main').getBoundingClientRect().top;
      const first = [...box.querySelectorAll('summary')].find((e) => e.getBoundingClientRect().top >= edge
        && !e.parentElement.parentElement.closest('details:not([open])'));
      shown.anchor = first && { id: first.parentElement.id, y: first.getBoundingClientRect().top };
    }
    function restore() {
      for (const b of find()?.querySelectorAll('.item-body') || []) {
        const nodes = b.querySelector('.item-pending') && bodies.get(nameOf(b));
        if (nodes) b.replaceChildren(...nodes);
      }
    }

    /** 差し替えた後に、開いた所と深さを当て直す。 */
    function apply() {
      const box = find();
      if (!box) return;
      const state = shown = stateOf(box);
      for (const d of box.querySelectorAll('details[id]')) {
        const open = state.open.get(d.id) ?? byDepth(d, state.depth);
        if (d.open !== open) d.open = open;
      }
      for (const b of box.querySelectorAll('.depths button')) {
        b.classList.toggle('on', b.dataset.depth === state.depth);
        b.setAttribute('aria-pressed', b.dataset.depth === state.depth);
      }
    }

    // toggle は上に伝わらないので、下りの途中で受ける。
    document.addEventListener('toggle', (e) => {
      const box = find();
      if (box && e.target instanceof HTMLDetailsElement && box.contains(e.target)) shown.open.set(e.target.id, e.target.open);
    }, true);
    document.addEventListener('click', (e) => {
      const button = e.target instanceof Element ? e.target.closest('.outline .depths button') : null;
      if (!button) return;
      shown.depth = button.dataset.depth;
      shown.open.clear();
      apply();
    });
    document.getElementById('main').addEventListener('scroll', (e) => {
      if (!find()) return;
      shown.top = e.target.scrollTop;
      if (!location.hash) shown.base = shown.top;
    }, { passive: true });
    /** 読んでいた位置に戻す。一覧でないページでは何もしない。 */
    function settle(main) {
      if (!find()) return;
      // ほかのページからは最後に見ていた位置に、一覧の中の移動からは移る前の位置に戻す。
      const { anchor } = shown;
      const top = anchor ? shown.top : shown.base;
      // 合わせるのは戻ったときの 1 度だけ。一覧の中での移動では使わない。
      shown.anchor = null;
      main.scrollTop = top;
      const el = anchor && document.getElementById(anchor.id)?.querySelector('summary');
      if (!el) return;
      const align = () => { if (el.isConnected) main.scrollTop += el.getBoundingClientRect().top - anchor.y; };
      align();
      // 画面の外のコードの高さは、最初に描いた後に見積もりへ変わるので、もう一度合わせる。
      requestAnimationFrame(() => requestAnimationFrame(align));
    }
    return { apply, keep, restore, settle };
  })();

  // 本文と別に取得する図表。見えているものを優先し、同時実行数を制限する。
  let partObserver;
  let partController;
  function observeParts() {
    partObserver?.disconnect();
    partController?.abort();
    const controller = new AbortController();
    partController = controller;
    const queue = [];
    let running = 0;
    const pump = () => {
      while (!controller.signal.aborted && running < 2 && queue.length) {
        const el = queue.shift();
        if (!el.isConnected) continue;
        running++;
        fetch(el.dataset.partUrl, { signal: controller.signal, headers: { Accept: 'text/html' } })
          .then(async (r) => {
            const content = await r.text();
            if (!r.ok) {
              // エラー応答は HTML として挿入せず、状態と本文を診断として扱う。
              throw Error([`HTTP ${r.status} ${r.statusText || ''}`.trim(), content.trim()].filter(Boolean).join('\n'));
            }
            if (controller.signal.aborted || !el.isConnected) return;
            const template = document.createElement('template');
            template.innerHTML = content;
            const wrapper = el.parentElement;
            el.replaceWith(template.content);
            if (wrapper) { enhanceNow(wrapper); applyParts(wrapper); }
          })
          .catch((err) => {
            if (!controller.signal.aborted && el.isConnected) {
              const reason = err instanceof Error ? err.message : String(err);
              el.className = 'plugin-error';
              el.removeAttribute('data-part-url');
              el.textContent = '内容を取得できませんでした。ページを再読み込みしてください。' + (reason ? '\n' + reason : '');
              el.setAttribute('role', 'alert');
            }
          })
          .finally(() => { running--; pump(); });
      }
    };
    const parts = document.querySelectorAll('[data-part-url]');
    if ('IntersectionObserver' in window) {
      partObserver = new IntersectionObserver((entries, observer) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          observer.unobserve(entry.target);
          queue.push(entry.target);
        }
        pump();
      }, { rootMargin: '400px' });
      parts.forEach((el) => partObserver.observe(el));
    } else { queue.push(...parts); pump(); }
  }

  enhance(document.body);
  applyParts();
  observeParts();
  atlas.apply();
  outline.apply();
  afterSwap();
  if (location.hash) scrollToHash(location.hash);
})();

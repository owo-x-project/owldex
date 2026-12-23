const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const source = fs.readFileSync(path.join(__dirname, 'app.js'), 'utf8');
const nav = source.slice(source.indexOf('  const cache = new Map();'),
  source.indexOf("  document.addEventListener('pointerover'"));
const refreshCode = source.slice(source.indexOf('  function refresh() {'),
  source.indexOf('  let events;'));

function setup() {
  const location = new URL('http://localhost/specs/start');
  const requests = [], swaps = [], historyUrls = [];
  const busy = new Set(), classes = new Set(), animations = [];
  const region = id => ({
    setAttribute(name) { if (name === 'aria-busy') busy.add(id); },
    removeAttribute(name) { if (name === 'aria-busy') busy.delete(id); },
    animate() { animations.push(id); return { cancel() {} }; },
  });
  const main = region('main'), panel = region('panel');
  const tree = { dataset: { treeKey: 'gen' } };
  const env = {
    fetch(url, options) {
      return new Promise(resolve => requests.push({ url, options, resolve }));
    },
    location,
    history: { pushState(_, __, url) { location.href = url; historyUrls.push(url); } },
    root: { classList: {
      add(...names) { names.forEach(name => classes.add(name)); },
      remove(...names) { names.forEach(name => classes.delete(name)); },
    } },
    document: {
      getElementById(id) { return id === 'spec-tree' ? tree : id === 'panel' ? panel : main; },
      querySelector() { return panel; },
    },
    window: { matchMedia: () => ({ matches: false }) },
    swap(html) { swaps.push(html); },
    hideResults() {}, scrollToHash() {}, URL, URLSearchParams, AbortController, setTimeout, clearTimeout,
  };
  const api = new Function('env', 'const { fetch, location, history, root, document, swap, hideResults, scrollToHash, URL, URLSearchParams, AbortController, setTimeout, clearTimeout, window } = env; let partController;\n'
    + nav + refreshCode + '\nreturn { load, navigate, refresh, cache };')(env);
  function reply(i, html) {
    requests[i].resolve({
      url: requests[i].url, ok: true,
      headers: { get: () => 'text/html' },
      text: async () => html,
    });
  }
  return { ...api, requests, swaps, historyUrls, reply, tree, busy, classes, animations, location };
}
const url = name => 'http://localhost/specs/' + name;

test('地図の点を選んでも、地図ではなく右のパネルだけを読み込み中にする', async () => {
  const x = setup();
  const map = 'http://localhost/map';
  const first = x.navigate(map, { push: true });
  x.reply(0, 'map');
  await first;
  x.animations.length = 0;
  const select = x.navigate(map + '?at=a.one', { push: true });
  assert.deepEqual([...x.busy], ['panel']);
  x.reply(1, 'map');
  await select;
  assert.deepEqual(x.animations, ['panel']);
});

test('先読み中のリクエストをクリック時に再利用する', async () => {
  const x = setup();
  x.load(url('a'));
  const navigation = x.navigate(url('a'), { push: true });
  assert.equal(x.requests.length, 1);
  x.reply(0, 'a');
  await navigation;
  assert.deepEqual(x.swaps, ['a']);
});

test('応答が逆順に到着しても最後の移動だけを反映する', async () => {
  const x = setup();
  const a = x.navigate(url('a'), { push: true });
  const b = x.navigate(url('b'), { push: true });
  const c = x.navigate(url('c'), { push: true });
  assert.equal(x.requests[0].options.signal.aborted, true);
  assert.equal(x.requests[1].options.signal.aborted, true);
  x.reply(2, 'c'); await c;
  x.reply(0, 'a'); x.reply(1, 'b');
  await Promise.all([a,b]);
  assert.deepEqual(x.swaps, ['c']);
  assert.deepEqual(x.historyUrls, [url('c')]);
});

test('SSE の更新が新しい移動を上書きしない', async () => {
  const x = setup();
  x.refresh();
  await new Promise(resolve => setTimeout(resolve, 100));
  assert.equal(x.requests.length, 1);
  const navigation = x.navigate(url('a'), { push: true });
  assert.equal(x.requests[0].options.signal.aborted, true);
  x.reply(1, 'a'); await navigation;
  x.reply(0, 'old'); await new Promise(resolve => setTimeout(resolve, 0));
  assert.deepEqual(x.swaps, ['a']);
});

test('目次の世代が異なる応答は再利用しない', async () => {
  const x = setup();
  const old = x.load(url('a'));
  x.reply(0, 'old'); await old.promise;
  x.tree.dataset.treeKey = 'new';
  const current = x.navigate(url('a'), { push: true });
  assert.equal(x.requests.length, 2);
  x.reply(1, 'new'); await current;
  assert.deepEqual(x.swaps, ['new']);
});

test('遅い本文の移動だけに読み込み表示を出す', async () => {
  const x = setup();
  const a = x.navigate(url('a'), { push: true });
  assert.deepEqual([...x.busy], ['main']);
  assert.equal(x.classes.size, 0);
  await new Promise(resolve => setTimeout(resolve, 150));
  assert.deepEqual([...x.classes], ['loading-main']);
  x.reply(0, 'a'); await a;
  assert.equal(x.classes.size, 0);
  assert.equal(x.busy.size, 0);
  assert.deepEqual(x.animations, ['main']);
});

test('右パネルだけの移動で本文を覆わず、古い応答でも解除しない', async () => {
  const x = setup();
  const a = x.navigate(url('start?code=test:a'), { push: true });
  const b = x.navigate(url('start?code=test:b'), { push: true });
  await new Promise(resolve => setTimeout(resolve, 150));
  assert.deepEqual([...x.classes], ['loading-panel']);
  assert.deepEqual([...x.busy], ['panel']);
  x.reply(0, 'old'); await a;
  assert.deepEqual([...x.classes], ['loading-panel']);
  x.reply(1, 'new'); await b;
  assert.equal(x.classes.size, 0);
  assert.deepEqual(x.animations, ['panel']);
});

test('履歴を戻るときも実際に表示中のページを基準にする', async () => {
  const x = setup();
  const a = x.navigate(url('a'), { push: true });
  x.reply(0, 'a'); await a;
  x.location.href = url('start');
  const back = x.navigate(x.location.href, { push: false });
  x.reply(1, 'start'); await back;
  assert.deepEqual(x.animations, ['main', 'main']);
  assert.deepEqual(x.historyUrls, [url('a')]);
});

test('図表の取得に失敗したとき HTTP 状態と原因を文字として表示する', async () => {
  const el = {
    dataset: { partUrl: '/specs/a/index.adoc?part=9' },
    isConnected: true,
    setAttribute(name, value) { this[name] = value; },
    removeAttribute(name) { if (name === 'data-part-url') delete this.dataset.partUrl; },
  };
  const code = source.slice(source.indexOf('  let partObserver;'),
    source.indexOf('  enhance(document.body);', source.indexOf('  let partObserver;')));
  const env = {
    document: { querySelectorAll: () => [el] },
    window: {},
    fetch: async () => ({
      ok: false, status: 500, statusText: 'Internal Server Error',
      text: async () => 'renderer failed: <img src=x onerror=alert(1)>',
    }),
  };
  new Function('env', 'const { document, window, fetch } = env;\n'
    + code + '\nobserveParts();')(env);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(el.className, 'plugin-error');
  assert.equal(el.role, 'alert');
  assert.match(el.textContent, /HTTP 500 Internal Server Error/);
  assert.match(el.textContent, /renderer failed: <img src=x onerror=alert\(1\)>/);
  assert.equal(el.dataset.partUrl, undefined);
});

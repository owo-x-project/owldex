const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const source = fs.readFileSync(path.join(__dirname, 'app.js'), 'utf8');
const nav = source.slice(source.indexOf('  const cache = new Map();'),
  source.indexOf("  document.addEventListener('pointerover'"));
const refreshCode = source.slice(source.indexOf('  function refresh() {'),
  source.indexOf('  const events = new EventSource'));

function setup() {
  const location = new URL('http://localhost/specs/start');
  const requests = [], swaps = [], historyUrls = [];
  const main = { setAttribute() {}, removeAttribute() {} };
  const tree = { dataset: { treeKey: 'gen' } };
  const env = {
    fetch(url, options) {
      return new Promise(resolve => requests.push({ url, options, resolve }));
    },
    location,
    history: { pushState(_, __, url) { location.href = url; historyUrls.push(url); } },
    root: { classList: { add() {}, remove() {} } },
    document: { getElementById(id) { return id === 'spec-tree' ? tree : main; } },
    swap(html) { swaps.push(html); },
    hideResults() {}, scrollToHash() {}, URL, AbortController, setTimeout, clearTimeout,
  };
  const api = new Function('env', 'const { fetch, location, history, root, document, swap, hideResults, scrollToHash, URL, AbortController, setTimeout, clearTimeout } = env; let partController;\n'
    + nav + refreshCode + '\nreturn { load, navigate, refresh, cache };')(env);
  function reply(i, html) {
    requests[i].resolve({
      url: requests[i].url, ok: true,
      headers: { get: () => 'text/html' },
      text: async () => html,
    });
  }
  return { ...api, requests, swaps, historyUrls, reply, tree };
}
const url = name => 'http://localhost/specs/' + name;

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

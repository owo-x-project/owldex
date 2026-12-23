//! 常駐プロセス。リポジトリごとに 1 つ動き、すべての worktree を受け持つ。
//!
//! localhost の HTTP を 1 つ待ち受け、UI のページ、SSE、MCP サーバーとフックからの頼みを受ける。
//! SSE の接続（MCP サーバーと UI）がすべてなくなって `IDLE` たったら止まる。

pub(crate) mod tools;
mod watch;
mod worktree;

use std::{
    collections::BTreeMap,
    convert::Infallible,
    ops::{Deref, DerefMut},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    extract::{Path as AxPath, State as AxState},
    http::StatusCode,
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, post},
};

use owldex_plugin_host::{Opened, Others};
use serde::Deserialize;
use tokio::sync::{broadcast, watch as tokio_watch};
use tokio_stream::wrappers::ReceiverStream;

use crate::{instance, repo, report};
pub use tools::MAIN_NAME;
pub(crate) use watch::resync_now as discover_worktrees;
pub use worktree::Worktree;

/// 接続がなくなってから止まるまでの待ち。
const IDLE: Duration = Duration::from_secs(10);

/// SSE で知らせること。
#[derive(Clone, Debug)]
pub enum Notice {
    /// worktree のファイルが変わった。
    Changed {
        worktree: String,
        paths: Vec<String>,
    },
    /// worktree が加わったか、消えた。
    Worktrees,
}

/// 常駐プロセスが持つもの。
#[derive(Clone)]
pub struct State {
    /// worktree の名前（メインの worktree は空）ごと。
    pub worktrees: BTreeMap<String, Worktree>,
    unwatched: Unwatched,
}

/// 見張れなかった worktree の名前と理由。git の共通ディレクトリか、見張りの全体なら、名前は `None`。
/// 見張りのスレッドは状態の錠がふさがっている間に見張りを始めるので、状態の錠とは別に守る。
type Unwatched = Arc<Mutex<BTreeMap<Option<String>, String>>>;

impl State {
    /// `worktree` のファイルの変更に気付けないなら、その理由。
    pub fn unwatched(&self, worktree: &str) -> Option<String> {
        let map = self.unwatched.lock().unwrap_or_else(|e| e.into_inner());
        map.get(&Some(worktree.to_string()))
            .or_else(|| map.get(&None))
            .cloned()
    }

    /// `root` を直下とする worktree。
    pub fn worktree_at(&mut self, root: &Path) -> Option<&mut Worktree> {
        let root = repo::canonical(root);
        self.worktrees.values_mut().find(|w| w.root == root)
    }

    /// プラグインがほかの worktree を名前で開く口。今持っている文書モデルを渡す。
    pub fn others(&self) -> Others {
        type Held = (
            PathBuf,
            Arc<owldex_model::Workspace>,
            Arc<owldex_model::code_refs::CodeRefs>,
        );
        let map: BTreeMap<String, Held> = self
            .worktrees
            .values()
            .map(|w| {
                let name = if w.name.is_empty() {
                    tools::MAIN_NAME.to_string()
                } else {
                    w.name.clone()
                };
                (name, (w.root.clone(), w.ws.clone(), w.code.clone()))
            })
            .collect();
        Others::new(move |name| {
            map.get(name).map(|(root, ws, code)| Opened {
                root: root.clone(),
                ws: ws.clone(),
                code: code.clone(),
            })
        })
    }
}

struct Conns {
    count: usize,
    /// 接続がなくなった時刻。接続があれば `None`。
    idle_since: Option<Instant>,
    stopping: bool,
}

pub struct Daemon {
    pub common: PathBuf,
    /// メインの worktree の直下。
    pub main: PathBuf,
    state: Mutex<State>,
    writer: Mutex<()>,
    pub(crate) ui_cache: crate::ui::Cache,
    notices: broadcast::Sender<Notice>,
    conns: Mutex<Conns>,
    worker: Mutex<Option<std::sync::mpsc::Sender<watch::Msg>>>,
    unwatched: Unwatched,
}

impl Daemon {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 更新側だけを直列化する。検査中も UI は最後に確定したスナップショットを読める。
    fn edit(&self) -> StateUpdate<'_> {
        let writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let next = self.lock().clone();
        StateUpdate {
            daemon: self,
            _writer: writer,
            next: Some(next),
        }
    }

    fn unwatched(&self) -> MutexGuard<'_, BTreeMap<Option<String>, String>> {
        self.unwatched.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn notify(&self, notice: Notice) {
        let _ = self.notices.send(notice);
    }

    /// worktree の一覧を取り直すよう、見張りに頼む。
    pub fn resync(&self) {
        if let Some(tx) = self
            .worker
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            let _ = tx.send(watch::Msg::Resync);
        }
    }

    fn conns(&self) -> MutexGuard<'_, Conns> {
        self.conns.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// 読み込み・検査は確定済みの状態の錠を離して実行し、最後にまとめて公開する。
struct StateUpdate<'a> {
    daemon: &'a Daemon,
    _writer: MutexGuard<'a, ()>,
    next: Option<State>,
}

impl Deref for StateUpdate<'_> {
    type Target = State;
    fn deref(&self) -> &State {
        self.next.as_ref().expect("更新中")
    }
}

impl DerefMut for StateUpdate<'_> {
    fn deref_mut(&mut self) -> &mut State {
        self.next.as_mut().expect("更新中")
    }
}

impl Drop for StateUpdate<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        if let Some(next) = self.next.take() {
            let previous = {
                let mut state = self.daemon.lock();
                self.daemon.ui_cache.invalidate();
                std::mem::replace(&mut *state, next)
            };
            // 大きな索引を破棄する時間も UI の錠に含めない。
            drop(previous);
        }
    }
}

/// 接続が切れたら数を減らす。
struct ConnGuard(Arc<Daemon>);

impl Drop for ConnGuard {
    fn drop(&mut self) {
        let mut c = self.0.conns();
        c.count -= 1;
        if c.count == 0 {
            c.idle_since = Some(Instant::now());
        }
    }
}

/// `owldex daemon <root>`。錠を取れなければ、ほかの常駐プロセスが動いているので何もせずに終わる。
pub fn run(root: &Path) -> Result<()> {
    let found = repo::locate(root)?;
    crate::detach::require_attached(&found.toplevel)?;
    let dir = instance::state_dir(&found.common);
    // 錠の様子を見るプロセスが一瞬だけ持つことがあるので、少しのあいだ取り直す。
    let mut lock = None;
    for _ in 0..20 {
        lock = instance::take_lock(&dir)?;
        if lock.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let Some(_lock) = lock else {
        return Ok(());
    };
    // 新しい版に入れ替わる途中なら、古い版は立たない。
    if !instance::may_start(&dir) {
        return Ok(());
    }
    // 異常終了した常駐プロセスが残した `daemon.json` を、つなぐ側が読まないよう先に消す。
    instance::remove_stale_info(&dir);

    let worktrees = repo::worktrees(&found.toplevel)?;
    let main = worktrees
        .iter()
        .find(|w| w.name.is_empty())
        .map(|w| w.root.clone())
        .unwrap_or_else(|| found.toplevel.clone());

    let (notices, _) = broadcast::channel(256);
    let unwatched = Unwatched::default();
    let daemon = Arc::new(Daemon {
        common: found.common.clone(),
        main: main.clone(),
        writer: Mutex::new(()),
        state: Mutex::new(State {
            worktrees: BTreeMap::new(),
            unwatched: unwatched.clone(),
        }),
        ui_cache: crate::ui::Cache::default(),
        notices,
        conns: Mutex::new(Conns {
            count: 0,
            idle_since: Some(Instant::now()),
            stopping: false,
        }),
        worker: Mutex::new(None),
        unwatched,
    });

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("非同期の実行環境を作れない")?;
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind(("127.0.0.1", 0)))
        .context("待ち受けられない")?;
    let port = listener.local_addr()?.port();
    let pid = std::process::id();

    // 読み終えるまで、頼みを待たせる。
    let mut state = daemon.lock();
    let (stop_tx, mut stop_rx) = tokio_watch::channel(false);
    let app = router(daemon.clone());
    let server = runtime.spawn(async move {
        axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = stop_rx.wait_for(|s| *s).await;
            })
            .await
    });
    instance::write_info(
        &dir,
        &instance::DaemonInfo {
            port,
            pid,
            version: instance::version().to_string(),
        },
    )?;

    for w in worktrees
        .into_iter()
        .filter(|w| crate::detach::attached(&w.root))
    {
        let wt = Worktree::load(w.name.clone(), w.root);
        state.worktrees.insert(w.name, wt);
    }
    let roots = state
        .worktrees
        .values()
        .map(|w| (w.name.clone(), w.root.clone(), w.files.clone()))
        .collect();
    watch::spawn(daemon.clone(), roots);
    drop(state);

    // 接続がなくなって `IDLE` たったら止まる。止まると決めたら、新しい接続を受けない。
    runtime.block_on(async {
        loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let mut c = daemon.conns();
            if c.stopping {
                break;
            }
            if c.idle_since.is_some_and(|t| t.elapsed() >= IDLE) {
                c.stopping = true;
                break;
            }
        }
    });
    instance::remove_info(&dir, pid);
    let _ = stop_tx.send(true);
    let _ = runtime.block_on(async { tokio::time::timeout(Duration::from_secs(5), server).await });
    runtime.shutdown_timeout(Duration::from_secs(1));
    Ok(())
}

fn router(daemon: Arc<Daemon>) -> Router {
    Router::new()
        .route("/events", get(main_events))
        .route("/w/{name}/events", get(worktree_events))
        .route("/api/call", post(api_call))
        .route("/api/check", post(api_check))
        .route("/api/shutdown", post(api_shutdown))
        .fallback(get(crate::ui::handle))
        .with_state(daemon)
}

async fn main_events(AxState(daemon): AxState<Arc<Daemon>>) -> Response {
    events(daemon, "").await
}

async fn worktree_events(
    AxState(daemon): AxState<Arc<Daemon>>,
    AxPath(name): AxPath<String>,
) -> Response {
    events(daemon, &name).await
}

/// SSE。対象の worktree の導入設定がなくなったときに接続を終了する。
/// 起動直後は読み込みの間ずっと状態の錠がふさがるので、接続を先に受けてから worktree を確かめる。
/// 確かめる前に応答しないと、プラグインのコンパイルが長い回に MCP サーバーが待ちきれない。
async fn events(daemon: Arc<Daemon>, name: &str) -> Response {
    {
        let mut c = daemon.conns();
        if c.stopping {
            return (StatusCode::SERVICE_UNAVAILABLE, "止まるところ").into_response();
        }
        c.count += 1;
        c.idle_since = None;
    }
    let guard = ConnGuard(daemon.clone());
    let mut notices = daemon.notices.subscribe();
    let (tx, rx) = tokio::sync::mpsc::channel(16);
    let name = name.to_string();
    tokio::spawn(async move {
        let _guard = guard;
        let lookup = daemon.clone();
        let root = tokio::task::spawn_blocking(move || {
            if !lookup.lock().worktrees.contains_key(&name) {
                watch::resync_now(&lookup);
            }
            lookup.lock().worktrees.get(&name).map(|w| w.root.clone())
        })
        .await
        .ok()
        .flatten();
        // 導入されていない worktree なら、何も送らずに閉じる。
        let Some(root) = root.filter(|root| crate::detach::attached(root)) else {
            return;
        };
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        while crate::detach::attached(&root) {
            tokio::select! {
                _ = tx.closed() => break,
                _ = tick.tick() => {},
                notice = notices.recv() => {
                    match notice {
                        Ok(notice) => {
                            if tx.try_send(Ok::<_, Infallible>(notice_event(notice))).is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });
    Sse::new(ReceiverStream::new(rx))
        .keep_alive(KeepAlive::default())
        .into_response()
}

fn notice_event(notice: Notice) -> Event {
    match notice {
        Notice::Changed { worktree, paths } => Event::default()
            .event("changed")
            .data(serde_json::json!({ "worktree": worktree, "paths": paths }).to_string()),
        Notice::Worktrees => Event::default().event("worktrees").data("{}"),
    }
}

#[derive(Deserialize)]
struct CallReq {
    root: PathBuf,
    name: String,
    #[serde(default)]
    arguments: serde_json::Value,
}

#[derive(Deserialize)]
struct CheckReq {
    root: PathBuf,
    /// AI が書いたファイル
    #[serde(default)]
    paths: Vec<String>,
    /// AI が読んだファイル
    #[serde(default)]
    read: Vec<String>,
}

type ApiResult = Result<Json<serde_json::Value>, (StatusCode, String)>;

/// 重い処理を、非同期の実行環境の外で動かす。
async fn blocking<F>(daemon: Arc<Daemon>, f: F) -> ApiResult
where
    F: FnOnce(&Daemon) -> Result<serde_json::Value, (StatusCode, String)> + Send + 'static,
{
    tokio::task::spawn_blocking(move || f(&daemon))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .map(Json)
}

fn unknown_root(root: &Path) -> (StatusCode, String) {
    (
        StatusCode::NOT_FOUND,
        format!(
            "この常駐プロセスが受け持つ worktree ではない: {}",
            root.display()
        ),
    )
}

/// `root` の worktree が見つからなければ、worktree の一覧を取り直してもう一度探す。
fn with_worktree<T>(
    daemon: &Daemon,
    root: &Path,
    update: bool,
    f: impl FnOnce(&mut State, &str) -> T,
) -> Result<T, (StatusCode, String)> {
    if !crate::detach::attached(root) {
        return Err(unknown_root(root));
    }
    if daemon.lock().worktree_at(root).is_none() {
        watch::resync_now(daemon);
    }
    let run = |state: &mut State| {
        let name = state
            .worktree_at(root)
            .map(|w| w.name.clone())
            .ok_or_else(|| unknown_root(root))?;
        Ok(f(state, &name))
    };
    if update {
        run(&mut daemon.edit())
    } else {
        let mut snapshot = daemon.lock().clone();
        run(&mut snapshot)
    }
}

/// MCP のツールの一覧、指示文、リソースの一覧と中身。
#[derive(Deserialize)]
struct ShutdownReq {
    /// 止めるよう頼んだ owldex の版
    version: String,
}

/// 新しい版の owldex に頼まれて止まる。新しい接続を受けず、頼んだ側の版を `next-version` に残し、
/// `daemon.json` を消す。止まるのは待ち受けの見張りが行う。
// owldex-impl: workspace.newest-version
async fn api_shutdown(
    AxState(daemon): AxState<Arc<Daemon>>,
    Json(req): Json<ShutdownReq>,
) -> Response {
    let mut c = daemon.conns();
    if !c.stopping {
        c.stopping = true;
        let dir = instance::state_dir(&daemon.common);
        if let Err(e) = instance::write_next_version(&dir, &req.version) {
            eprintln!("owldex: {e:#}");
        }
        instance::remove_info(&dir, std::process::id());
    }
    Json(serde_json::json!({})).into_response()
}

/// MCP のツールの呼び出し。
async fn api_call(AxState(daemon): AxState<Arc<Daemon>>, Json(req): Json<CallReq>) -> ApiResult {
    blocking(daemon, move |d| {
        let (text, is_error, changed) =
            with_worktree(d, &req.root, req.name == "mv", |state, name| {
                tools::call(state, name, &req.name, req.arguments)
            })?;
        if let Some((worktree, paths)) = changed {
            d.notify(Notice::Changed { worktree, paths });
        }
        Ok(serde_json::json!({ "text": text, "isError": is_error }))
    })
    .await
}

/// 編集の直後のフックからの頼み。見張りを待たずにファイルを読み直し、検査し直して、
/// そのファイルと、それを参照するファイルの問題に、見る範囲にかかったプラグインの問題を加えて返す。
async fn api_check(AxState(daemon): AxState<Arc<Daemon>>, Json(req): Json<CheckReq>) -> ApiResult {
    blocking(daemon, move |d| {
        let (lines, index, name) = with_worktree(d, &req.root, true, |state, name| {
            let wt = state.worktrees.get_mut(name).expect("見つけた worktree");
            let findings = report::hook_findings(&req.paths, &req.read, |changed| {
                let ran = wt.apply(changed);
                let mut findings =
                    owldex_check::related(&wt.ws, &wt.code, wt.core_findings(), changed);
                findings.extend(ran.into_iter().flat_map(|(_, f)| f));
                Ok(findings)
            })
            .expect("常駐プロセスの検査は失敗しない");
            let lines: Vec<String> = findings.iter().map(report::line).collect();
            let index = crate::guide::index_for(
                findings.iter().map(|f| f.rule.as_str()),
                wt.host.iter().flat_map(|h| h.manifests()),
            );
            (lines, index, name.to_string())
        })?;
        d.notify(Notice::Changed {
            worktree: name,
            paths: req.paths.into_iter().chain(req.read).collect(),
        });
        Ok(serde_json::json!({ "findings": lines, "index": index }))
    })
    .await
}

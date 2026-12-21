//! プロジェクトへの導入と、通常の文書・画像と軽い版への引き継ぎ。

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, bail, ensure};
use owldex_model::{
    Document, Workspace,
    code_refs::{CodeRefs, tracked_files},
    parent,
    paths::{normalize, relative},
    tree::{self, Block, BlockKind},
};
use owldex_plugin_host::{
    Fragment, OFFICIAL_PLUGINS, Others, PlacedCall, PluginHost, RenderTarget, Source,
    parse_declarations, read_declarations, table,
};

const CONFIG: &str = "docs/owldex.toml";
const SETTINGS: &str = ".claude/settings.json";
/// Claude Code の marketplace の名前と、owldex の Claude Code プラグインの名前。
const MARKETPLACE: &str = "owldex";
const MARKETPLACE_REPO: &str = "owo-x-project/owldex";
const FULL_PLUGIN: &str = "owldex@owldex";
/// 軽い版を持たない公式プラグイン。書き出しだけで、外したあとに案内することがない。
const WITHOUT_LITE: [&str; 1] = ["pdf"];
const CACHE: &str = ".owldex/plugins";

pub fn attached(root: &Path) -> bool {
    root.join(CONFIG).is_file()
}

pub fn require_attached(root: &Path) -> Result<()> {
    ensure!(
        attached(root),
        "このプロジェクトに導入されていない。owldex attach を実行する"
    );
    Ok(())
}

// owldex-impl: detach.attach
// owldex-impl: detach.preview
pub fn attach(root: &Path, config: Option<&Path>, plugins: &[String], dry_run: bool) -> Result<()> {
    let _lock = transition_lock(root, dry_run)?;
    let installed = read_optional(&checked_path(root, CONFIG)?)?;
    if let Some(bytes) = &installed {
        ensure!(
            config.is_none() && plugins.is_empty(),
            "導入済みのプラグインは docs/owldex.toml で変更する"
        );
        parse_declarations(std::str::from_utf8(bytes)?).map_err(anyhow::Error::msg)?;
        if !dry_run {
            prepare(root, &read_declarations(root)?)?;
        }
        println!("導入済み: {CONFIG}");
        return Ok(());
    }
    let ws = Workspace::load(root)?;
    ensure!(ws.has_specs, "docs/specs/ がない");
    let mut text = if let Some(path) = config {
        fs::read_to_string(path).with_context(|| format!("{} を読めない", path.display()))?
    } else {
        String::new()
    };
    let mut names = parse_declarations(&text)
        .map_err(anyhow::Error::msg)?
        .into_iter()
        .map(|d| d.name)
        .collect::<BTreeSet<_>>();
    let requested = if config.is_none() {
        inferred_plugins(root, &ws)
            .into_iter()
            .chain(plugins.iter().cloned())
            .collect::<BTreeSet<_>>()
    } else {
        plugins.iter().cloned().collect()
    };
    for name in requested {
        ensure!(
            OFFICIAL_PLUGINS.contains(&name.as_str()),
            "外部プラグイン {name} の取得元は --config で指定する"
        );
        if names.insert(name.clone()) {
            text.push_str(&format!("\n[plugins.{name}]\n"));
        }
    }
    let declarations = parse_declarations(&text).map_err(anyhow::Error::msg)?;
    println!("作成: {CONFIG}");
    for declaration in &declarations {
        println!("プラグイン: {}", declaration.name);
    }
    let settings = settings_change(root, leave_lite)?;
    if let Some((_, after)) = &settings {
        println!(
            "{}: {SETTINGS}",
            if after.is_some() {
                "更新"
            } else {
                "取り外し"
            }
        );
    }
    if !dry_run {
        checked_path(root, CACHE)?;
        prepare(root, &declarations)?;
        write_new(&checked_path(root, CONFIG)?, text.as_bytes())?;
        if let Some((before, after)) = settings {
            let path = checked_path(root, SETTINGS)?;
            ensure!(
                read_optional(&path)?.as_ref() == Some(&before),
                "計画を作ったあとに変更された: {SETTINGS}"
            );
            match after {
                Some(after) => replace_file(&path, &after)?,
                None => fs::remove_file(&path)?,
            }
        }
    }
    Ok(())
}

/// 書き換える前の中身と、書き換えたあとの中身。あとの中身が `None` なら、設定が空になったのでファイルを消す。
type SettingsChange = (Vec<u8>, Option<Vec<u8>>);

/// `.claude/settings.json` を `edit` で書き換えた結果。変わらなければ `None`。
fn settings_change(
    root: &Path,
    edit: impl FnOnce(&mut serde_json::Value) -> bool,
) -> Result<Option<SettingsChange>> {
    let Some(before) = read_optional(&checked_path(root, SETTINGS)?)? else {
        return Ok(None);
    };
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&before) else {
        println!("形式を確認できない設定: {SETTINGS}");
        return Ok(None);
    };
    if !edit(&mut value) {
        return Ok(None);
    }
    if value.as_object().is_some_and(|entries| entries.is_empty()) {
        return Ok(Some((before, None)));
    }
    let mut after = serde_json::to_vec_pretty(&value)?;
    after.push(b'\n');
    Ok(Some((before, Some(after))))
}

/// 軽い版の Claude Code プラグインの名前。本体は `owldex-lite`、公式プラグインは `owldex-lite-<名前>`。
fn lite_plugin(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("owldex-lite-{name}@{MARKETPLACE}"),
        None => format!("owldex-lite@{MARKETPLACE}"),
    }
}

fn is_lite_plugin(key: &str) -> bool {
    key.strip_suffix(&format!("@{MARKETPLACE}"))
        .is_some_and(|name| name == "owldex-lite" || name.starts_with("owldex-lite-"))
}

/// owldex を止め、本体と、宣言されていた公式プラグインの軽い版を有効にする。
/// 入れていない人にも marketplace が知られるよう、marketplace の宣言がなければ足す。
// owldex-impl: detach.lite
fn enter_lite(value: &mut serde_json::Value, plugins: &BTreeSet<String>) -> bool {
    let Some(settings) = value.as_object_mut() else {
        return false;
    };
    let before = serde_json::Value::Object(settings.clone());
    let enabled = settings
        .entry("enabledPlugins")
        .or_insert_with(|| serde_json::json!({}));
    if let Some(enabled) = enabled.as_object_mut() {
        enabled.retain(|key, _| !is_lite_plugin(key));
        enabled.insert(FULL_PLUGIN.into(), false.into());
        enabled.insert(lite_plugin(None), true.into());
        for name in plugins {
            if OFFICIAL_PLUGINS.contains(&name.as_str()) && !WITHOUT_LITE.contains(&name.as_str()) {
                enabled.insert(lite_plugin(Some(name)), true.into());
            }
        }
    }
    let marketplaces = settings
        .entry("extraKnownMarketplaces")
        .or_insert_with(|| serde_json::json!({}));
    if let Some(marketplaces) = marketplaces.as_object_mut() {
        marketplaces.entry(MARKETPLACE).or_insert_with(
            || serde_json::json!({ "source": { "source": "github", "repo": MARKETPLACE_REPO } }),
        );
    }
    serde_json::Value::Object(settings.clone()) != before
}

/// 軽い版と、owldex を止める指定を外す。marketplace の宣言は owldex も使うので残す。
// owldex-impl: detach.attach
fn leave_lite(value: &mut serde_json::Value) -> bool {
    let Some(enabled) = value
        .get_mut("enabledPlugins")
        .and_then(|v| v.as_object_mut())
    else {
        return false;
    };
    let count = enabled.len();
    enabled.retain(|key, on| {
        !is_lite_plugin(key) && !(key == FULL_PLUGIN && on.as_bool() == Some(false))
    });
    let changed = count != enabled.len();
    if enabled.is_empty() {
        value.as_object_mut().unwrap().remove("enabledPlugins");
    }
    changed
}

fn prepare(root: &Path, declarations: &[owldex_plugin_host::Declaration]) -> Result<()> {
    PluginHost::load_declared(root, declarations).context("プラグインを用意できない")?;
    Ok(())
}

fn inferred_plugins(root: &Path, ws: &Workspace) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (name, dir) in [
        ("plan", "plans"),
        ("decisions", "decisions"),
        ("estimate", "estimates"),
        ("wiki", "wiki"),
    ] {
        if root.join("docs").join(dir).is_dir() {
            found.insert(name.to_string());
        }
    }
    for file in ws.nodes.iter().flat_map(|n| &n.files) {
        if let Some(name) = [
            (".d2", "diagram"),
            (".openapi.yaml", "api"),
            (".openapi.json", "api"),
            (".schema.dbml", "database"),
            (".asyncapi.yaml", "events"),
            (".asyncapi.json", "events"),
            (".events.yaml", "events"),
            (".events.json", "events"),
            (".batch.yaml", "batch"),
        ]
        .iter()
        .find_map(|(suffix, plugin)| file.ends_with(suffix).then_some(*plugin))
        {
            found.insert(name.to_string());
        }
    }
    found
}

// owldex-impl: detach.handoff
// owldex-impl: detach.integration
pub fn detach(root: &Path, dry_run: bool) -> Result<()> {
    let _lock = transition_lock(root, dry_run)?;
    if !attached(root) {
        let mut plan = Plan::default();
        plan.remove_cache(root)?;
        plan.remove_integrations(root)?;
        plan.print();
        if !dry_run {
            plan.apply(root, None)?;
        }
        return Ok(());
    }

    let config = checked_path(root, CONFIG)?;
    let mut plan = Plan::default();
    plan.remove_file(root, CONFIG)?;
    let host = PluginHost::load_existing(root)?;
    let ws = Arc::new(Workspace::load_with_places(
        root,
        &crate::report::document_places(&host),
    )?);
    let files = Arc::new(tracked_files(root)?);
    let code = Arc::new(CodeRefs::scan_files(root, files.iter().map(String::as_str)));
    let mut views = Views {
        root,
        host: &host,
        ws: ws.clone(),
        files: files.clone(),
        code,
        exports: BTreeMap::new(),
    };
    for doc in ws.documents.iter().chain(ws.place_documents()) {
        views.convert(doc, &mut plan)?;
    }
    let declarations = read_declarations(root)?;
    for declaration in &declarations {
        if let Source::Path(path) = &declaration.source {
            plan.remove_file(root, path)?;
        }
    }
    plan.remove_unused_diagrams(root, &ws, &files)?;
    plan.remove_integrations(root)?;
    let names = declarations.into_iter().map(|d| d.name).collect();
    plan.switch_to_lite(root, &names)?;
    plan.remove_cache(root)?;
    if crate::repo::locate(root).is_ok_and(|repo| repo.common.join("owldex").exists()) {
        plan.notices
            .insert("旧版の実行時ファイルが Git の共通ディレクトリに残っている".into());
    }
    for m in host.manifests() {
        if !m.commands.is_empty()
            || !m.export_formats.is_empty()
            || m.implements("check")
            || !m.ui.pages.is_empty()
        {
            println!("停止するプラグイン処理: {}", m.name);
        }
    }
    plan.print();
    if !dry_run {
        // 先に出力をそろえる。各ファイルの置き換えを完了してから導入設定を外す。
        plan.apply(root, Some(&config))?;
    }
    Ok(())
}

fn transition_lock(root: &Path, dry_run: bool) -> Result<Option<File>> {
    if dry_run {
        return Ok(None);
    }
    let file = project_lock(root)?;
    file.try_lock()
        .context("対象のプロジェクトで導入操作または読み込みが実行中")?;
    Ok(Some(file))
}

pub fn installed_lock(root: &Path) -> Result<Option<File>> {
    if !attached(root) {
        return Ok(None);
    }
    let file = project_lock(root)?;
    file.lock_shared()?;
    Ok(attached(root).then_some(file))
}

fn project_lock(root: &Path) -> Result<File> {
    let dir = crate::instance::state_dir(&crate::repo::canonical(root));
    fs::create_dir_all(&dir)?;
    File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("installation.lock"))
        .context("導入操作の錠を開けない")
}

#[derive(Default)]
struct Plan {
    writes: BTreeMap<String, Change>,
    removals: BTreeMap<String, Vec<u8>>,
    diagram_sources: BTreeSet<String>,
    notices: BTreeSet<String>,
}

struct Change {
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

impl Plan {
    fn add(&mut self, root: &Path, path: &str, bytes: Vec<u8>) -> Result<()> {
        let before = read_optional(&checked_path(root, path)?)?;
        if let Some(old) = &before {
            ensure!(*old == bytes, "既存のファイルと内容が衝突する: {path}");
            return Ok(());
        }
        if let Some(old) = self.writes.get(path) {
            ensure!(old.after == bytes, "複数の出力が同じパスを使う: {path}");
            return Ok(());
        }
        self.writes.insert(
            path.to_string(),
            Change {
                before,
                after: bytes,
            },
        );
        Ok(())
    }

    /// 取り外しで書き換えた `.claude/settings.json` を、さらに軽い版へ切り替える。ファイルがなければ作る。
    fn switch_to_lite(&mut self, root: &Path, plugins: &BTreeSet<String>) -> Result<()> {
        let removed = self.removals.remove(SETTINGS);
        let (before, mut value) = match (self.writes.remove(SETTINGS), removed) {
            (Some(change), _) => (change.before, serde_json::from_slice(&change.after)?),
            (None, Some(bytes)) => (Some(bytes), serde_json::json!({})),
            (None, None) => match read_optional(&checked_path(root, SETTINGS)?)? {
                Some(bytes) => match serde_json::from_slice(&bytes) {
                    Ok(value) => (Some(bytes), value),
                    // 形式を確かめられない設定は、取り除くときと同じく知らせるだけにする。
                    Err(_) => return Ok(()),
                },
                None => (None, serde_json::json!({})),
            },
        };
        enter_lite(&mut value, plugins);
        let mut after = serde_json::to_vec_pretty(&value)?;
        after.push(b'\n');
        if before.as_ref() != Some(&after) {
            self.writes
                .insert(SETTINGS.into(), Change { before, after });
        }
        Ok(())
    }

    fn remove_file(&mut self, root: &Path, path: &str) -> Result<()> {
        if let Some(bytes) = read_optional(&checked_path(root, path)?)? {
            self.removals.insert(path.to_string(), bytes);
        }
        Ok(())
    }

    fn remove_cache(&mut self, root: &Path) -> Result<()> {
        for path in [".owldex/owldex", ".owldex/owldex.exe"] {
            self.remove_file(root, path)?;
        }
        let cache = checked_path(root, CACHE)?;
        if !cache.is_dir() {
            return Ok(());
        }
        for entry in fs::read_dir(cache)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .context("キャッシュのファイル名が UTF-8 ではない")?;
            let temporary = name.rsplit_once(".tmp").is_some_and(|(_, pid)| {
                !pid.is_empty() && pid.bytes().all(|byte| byte.is_ascii_digit())
            });
            let installed = [".wasm", ".cwasm", ".manifest.json"]
                .iter()
                .any(|suffix| name.ends_with(suffix));
            if entry.file_type()?.is_file() && (installed || temporary) {
                self.remove_file(root, &format!("{CACHE}/{name}"))?;
            }
        }
        Ok(())
    }

    fn remove_unused_diagrams(
        &mut self,
        root: &Path,
        ws: &Workspace,
        files: &BTreeSet<String>,
    ) -> Result<()> {
        if self.diagram_sources.is_empty() {
            return Ok(());
        }
        // 取り込み、文書例、正本の外から参照される元ファイルは残す。
        let mut used = BTreeSet::new();
        let doc_paths: BTreeSet<_> = ws
            .documents
            .iter()
            .chain(ws.place_documents())
            .map(|d| owldex_model::worktree_path(&d.path))
            .collect();
        for path in files.union(&doc_paths) {
            let text = match self.writes.get(path) {
                Some(change) => String::from_utf8(change.after.clone()).ok(),
                None => fs::read_to_string(root.join(path)).ok(),
            };
            let Some(text) = text else {
                continue;
            };
            for source in &self.diagram_sources {
                if path != source
                    && (text.contains(file_name(source))
                        || (path.ends_with(".d2")
                            && text.contains(&format!(
                                "@{}",
                                file_name(source).trim_end_matches(".d2")
                            ))))
                {
                    used.insert(source.clone());
                }
            }
        }
        for path in self
            .diagram_sources
            .difference(&used)
            .cloned()
            .collect::<Vec<_>>()
        {
            self.remove_file(root, &path)?;
        }
        Ok(())
    }

    fn remove_integrations(&mut self, root: &Path) -> Result<()> {
        for path in [
            ".mcp.json",
            ".claude/settings.json",
            ".claude/settings.local.json",
        ] {
            let path_on_disk = checked_path(root, path)?;
            let Some(bytes) = read_optional(&path_on_disk)? else {
                continue;
            };
            let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                self.notices
                    .insert(format!("形式を確認できない設定: {path}"));
                continue;
            };
            if strip_integrations(&mut value) {
                if value.as_object().is_some_and(|entries| entries.is_empty()) {
                    self.removals.insert(path.into(), bytes);
                } else {
                    let mut updated = serde_json::to_vec_pretty(&value)?;
                    updated.push(b'\n');
                    self.writes.insert(
                        path.into(),
                        Change {
                            before: Some(bytes),
                            after: updated,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn print(&self) {
        for (path, change) in &self.writes {
            let action = if change.before.is_some() {
                "更新"
            } else {
                "作成"
            };
            println!("{action}: {path}");
        }
        for path in self.removals.keys() {
            println!("取り外し: {path}");
        }
        for notice in &self.notices {
            println!("{notice}");
        }
    }

    fn apply(self, root: &Path, config: Option<&Path>) -> Result<()> {
        for (path, change) in &self.writes {
            ensure!(
                read_optional(&checked_path(root, path)?)? == change.before,
                "計画を作ったあとに変更された: {path}"
            );
        }
        for (path, before) in &self.removals {
            ensure!(
                read_optional(&checked_path(root, path)?)?.as_ref() == Some(before),
                "計画を作ったあとに変更された: {path}"
            );
        }
        // 文書より先に図表と設定を置くので、途中で中断しても参照先は失わない。
        for replace in [false, true] {
            for (path, change) in &self.writes {
                if change.before.is_some() == replace {
                    let target = checked_path(root, path)?;
                    if replace {
                        replace_file(&target, &change.after)?;
                    } else {
                        write_new(&target, &change.after)?;
                    }
                }
            }
        }
        for path in self
            .removals
            .keys()
            .filter(|p| *p != CONFIG && !p.starts_with(".owldex/"))
        {
            fs::remove_file(checked_path(root, path)?)
                .with_context(|| format!("{path} を取り外せない"))?;
        }
        if let Some(config) = config {
            fs::remove_file(config)?;
        }
        for path in self.removals.keys().filter(|p| p.starts_with(".owldex/")) {
            fs::remove_file(checked_path(root, path)?)
                .with_context(|| format!("{path} を取り外せない"))?;
        }
        for dir in [CACHE, ".owldex"] {
            let _ = fs::remove_dir(root.join(dir));
        }
        Ok(())
    }
}

fn own_command(command: &str) -> bool {
    // Claude Code プラグインの起動スクリプトと、owldex を直接呼ぶ既知の登録だけを除く。
    let words: Vec<_> = command.split_whitespace().collect();
    let Some(exe) = words.first() else {
        return false;
    };
    let exe = exe.trim_matches(['\'', '"']);
    let name = exe.rsplit(['/', '\\']).next().unwrap_or(exe);
    matches!(name, "owldex" | "owldex.exe" | "owldex.cmd")
        || (command.starts_with("cd \"${CLAUDE_PLUGIN_ROOT}/bin\";")
            && command.contains("./owldex.cmd hook "))
}

fn strip_integrations(value: &mut serde_json::Value) -> bool {
    let mut changed = false;
    // marketplace の宣言は、取り外したあとに軽い版を入れるのに使うので残す。
    // owldex を止める指定（false）は、取り外しが書いたものなので残す。
    if let Some(settings) = value
        .get_mut("enabledPlugins")
        .and_then(|v| v.as_object_mut())
        && settings
            .get(FULL_PLUGIN)
            .is_some_and(|on| on.as_bool() != Some(false))
    {
        settings.remove(FULL_PLUGIN);
        changed = true;
    }
    if let Some(servers) = value.get_mut("mcpServers").and_then(|v| v.as_object_mut())
        && servers
            .get("owldex")
            .and_then(|v| v.get("command"))
            .and_then(|v| v.as_str())
            .is_some_and(own_command)
    {
        servers.remove("owldex");
        changed = true;
    }
    if value
        .get("statusLine")
        .and_then(|v| v.get("command"))
        .and_then(|v| v.as_str())
        .is_some_and(own_command)
    {
        value.as_object_mut().unwrap().remove("statusLine");
        changed = true;
    }
    if let Some(hooks) = value.get_mut("hooks").and_then(|v| v.as_object_mut()) {
        hooks.retain(|_, event| {
            let Some(groups) = event.as_array_mut() else {
                return true;
            };
            let count = groups.len();
            groups.retain_mut(|group| {
                let Some(commands) = group.get_mut("hooks").and_then(|v| v.as_array_mut()) else {
                    return true;
                };
                let count = commands.len();
                commands.retain(|hook| {
                    !hook
                        .get("command")
                        .and_then(|v| v.as_str())
                        .is_some_and(own_command)
                });
                changed |= count != commands.len();
                count == 0 || !commands.is_empty()
            });
            count == 0 || !groups.is_empty()
        });
    }
    if changed && let Some(settings) = value.as_object_mut() {
        for name in ["enabledPlugins", "mcpServers", "hooks"] {
            if settings
                .get(name)
                .and_then(|v| v.as_object())
                .is_some_and(|entries| entries.is_empty())
            {
                settings.remove(name);
            }
        }
    }
    changed
}

struct Views<'a> {
    root: &'a Path,
    host: &'a PluginHost,
    ws: Arc<Workspace>,
    files: Arc<BTreeSet<String>>,
    code: Arc<CodeRefs>,
    exports: BTreeMap<(String, Option<String>), BTreeMap<String, Vec<u8>>>,
}

impl Views<'_> {
    fn export(&mut self, format: &str, target: Option<&str>, output: &str) -> Result<Vec<u8>> {
        let key = (format.to_string(), target.map(str::to_string));
        let files = match self.exports.entry(key) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let output = self.host.export(
                    self.root,
                    self.files.as_ref().clone(),
                    self.ws.clone(),
                    self.code.clone(),
                    Others::none(),
                    format,
                    target,
                    None,
                )?;
                entry.insert(output.into_iter().collect())
            }
        };
        files
            .get(output)
            .cloned()
            .with_context(|| format!("{format} の書き出しに {output} がない"))
    }

    // owldex-impl: detach.views
    fn convert(&mut self, doc: &Document, plan: &mut Plan) -> Result<()> {
        let host = self.host;
        let manifests: Vec<_> = host.manifests().collect();
        let macros: Vec<_> = manifests
            .iter()
            .flat_map(|m| m.block_macros.iter().cloned())
            .collect();
        let document = owldex_model::worktree_path(&doc.path);
        let model = tree::build(doc, &macros);
        let lines: Vec<_> = doc.source.split('\n').collect();
        let mut edits = BTreeMap::new();
        let mut blocks = vec![];
        crate::ui::collect_calls(&model.blocks, &mut blocks);
        for b in blocks {
            let target = b.target.as_deref().unwrap_or_default();
            let macro_name = b.macro_name.as_deref().unwrap_or_default();
            let image = b.kind == BlockKind::Image;
            let (plugin, source) = if image {
                let Ok(source) = normalize(parent(&document), target) else {
                    continue;
                };
                let Some(plugin) = manifests.iter().find(|m| {
                    m.attached_forms
                        .iter()
                        .any(|form| source.ends_with(&format!(".{}.{}", form.kind, form.extension)))
                }) else {
                    continue;
                };
                (*plugin, Some(source))
            } else {
                let Some(plugin) = manifests
                    .iter()
                    .find(|m| m.block_macros.iter().any(|name| name == macro_name))
                else {
                    continue;
                };
                let source = (!target.is_empty())
                    .then(|| normalize(parent(&document), target).ok())
                    .flatten()
                    .filter(|p| self.files.contains(p));
                (*plugin, source)
            };
            let marker = if image {
                format!("image::{target}[")
            } else {
                format!("{macro_name}::{target}[")
            };
            let Some(index) = (b.start.line.saturating_sub(1)..b.end.line.min(lines.len()))
                .find(|i| lines[*i].trim_start().starts_with(&marker))
            else {
                bail!(
                    "{document}:{}: 正本内の参照位置を確認できない",
                    b.start.line
                );
            };
            let title = if image {
                lines[index]
                    .trim_start()
                    .strip_prefix(&marker)
                    .and_then(|s| s.strip_suffix(']'))
                    .and_then(|s| s.split(',').next())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("定義")
            } else {
                macro_name
            };
            let render_target = placed(b, &document, source.as_deref(), image);
            let output_prefix = if let Some(source) = source.as_deref().filter(|_| image) {
                format!(
                    "docs/shared/{}",
                    source
                        .strip_prefix("docs/specs/")
                        .or_else(|| source.strip_prefix("docs/"))
                        .unwrap_or(source)
                )
            } else {
                // 置き場の文書は `<置き場>/…` の下に置き、正本の文書と重ならないようにする。
                let doc_stem = document
                    .strip_prefix("docs/specs/")
                    .or_else(|| document.strip_prefix("docs/"))
                    .unwrap_or(&document)
                    .trim_end_matches(".adoc");
                format!("docs/shared/{doc_stem}/{macro_name}-{}", index + 1)
            };
            let aggregate = !image
                && macro_name == format!("{}-index", plugin.name)
                && (target.is_empty()
                    || b.attributes
                        .iter()
                        .any(|(k, v)| k == "scope" && v == "node"))
                && b.attributes
                    .iter()
                    .all(|(k, v)| k == "scope" && v == "node")
                && matches!(
                    plugin.name.as_str(),
                    "api" | "database" | "events" | "batch"
                );
            let fragment = if aggregate {
                None
            } else if image
                && plugin.name == "diagram"
                && plugin.export_formats.iter().any(|f| f.name == "svg")
                && source
                    .as_deref()
                    .is_some_and(|s| s.starts_with("docs/specs/"))
            {
                let path = source
                    .as_deref()
                    .and_then(|s| s.strip_prefix("docs/specs/"))
                    .and_then(|s| s.strip_suffix(".d2"))
                    .context("D2 図のパスを特定できない")?;
                Some(Fragment::Diagram(String::from_utf8(self.export(
                    "svg",
                    None,
                    &format!("{path}.svg"),
                )?)?))
            } else if plugin.implements("render") {
                self.host
                    .render_shared(
                        self.root,
                        self.files.clone(),
                        self.ws.clone(),
                        self.code.clone(),
                        Others::none(),
                        &plugin.name,
                        &render_target,
                    )
                    .with_context(|| format!("{document}:{}: 図表を書き出せない", index + 1))?
            } else {
                None
            };
            let (path, rendered_image) = if aggregate {
                let format = format!("{}-markdown", plugin.name);
                let node = if target.is_empty() {
                    parent(&document)
                } else {
                    target
                };
                let path = format!("{output_prefix}.md");
                let markdown = self.export(&format, Some(node), &format!("{}.md", plugin.name))?;
                plan.add(self.root, &path, markdown)?;
                (path, false)
            } else {
                match fragment {
                    Some(Fragment::Diagram(svg)) => {
                        let stem = output_prefix.strip_suffix(".d2").unwrap_or(&output_prefix);
                        let path = format!("{stem}.svg");
                        plan.add(self.root, &path, svg.into_bytes())?;
                        if let Some(source) = source.as_deref().filter(|p| p.ends_with(".d2")) {
                            plan.diagram_sources.insert(source.to_string());
                        }
                        (path, true)
                    }
                    Some(Fragment::Table(table)) => {
                        let path = format!("{output_prefix}.md");
                        plan.add(self.root, &path, table::markdown(&table).into_bytes())?;
                        (path, false)
                    }
                    Some(Fragment::Markup(svg)) if svg.trim_start().starts_with("<svg") => {
                        let path = format!("{output_prefix}.svg");
                        plan.add(self.root, &path, svg.into_bytes())?;
                        (path, true)
                    }
                    _ => {
                        let Some(source) = source
                            .filter(|p| self.files.contains(p) && self.root.join(p).is_file())
                        else {
                            bail!(
                                "{document}:{}: {macro_name} の静的な表示も定義への参照も用意できない",
                                index + 1
                            );
                        };
                        plan.notices.insert(format!(
                            "表示を定義へのリンクに置き換える: {document}:{}",
                            index + 1
                        ));
                        (source, false)
                    }
                }
            };
            let rel = relative(&document, &path);
            let original = lines[index].trim_start();
            let indent = &lines[index][..lines[index].len() - original.len()];
            let replacement = if rendered_image && image {
                let attributes = original.strip_prefix(&marker).unwrap_or_default();
                format!("{indent}image::{rel}[{attributes}")
            } else if rendered_image {
                format!("{indent}image::{rel}[{title}]")
            } else {
                format!("{indent}link:{rel}[{title}]")
            };
            edits.insert(index, replacement);
        }
        if !edits.is_empty() {
            let edited = lines
                .iter()
                .enumerate()
                .map(|(i, line)| edits.get(&i).map_or(*line, String::as_str))
                .collect::<Vec<_>>()
                .join(if doc.crlf { "\r\n" } else { "\n" });
            let old = if doc.crlf {
                doc.source.replace('\n', "\r\n")
            } else {
                doc.source.clone()
            };
            ensure!(
                fs::read(checked_path(self.root, &document)?)? == old.as_bytes(),
                "計画を作ったあとに変更された: {document}"
            );
            plan.writes.insert(
                document,
                Change {
                    before: Some(old.into_bytes()),
                    after: edited.into_bytes(),
                },
            );
        }
        Ok(())
    }
}

fn placed(b: &Block, document: &str, source: Option<&str>, image: bool) -> RenderTarget {
    let target = PlacedCall {
        document: document.to_string(),
        start: (b.start.line as u32, b.start.col as u32),
        end: (b.end.line as u32, b.end.col as u32),
        name: b.macro_name.clone().unwrap_or_default(),
        target: if image {
            source.unwrap_or_default().to_string()
        } else {
            b.target.clone().unwrap_or_default()
        },
        attributes: b.attributes.clone(),
    };
    if image {
        RenderTarget::AttachedImage(target)
    } else {
        RenderTarget::BlockMacro(target)
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// 変更先がプロジェクトの通常のファイルであることを、存在する親も含めて確認する。
fn checked_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut full = root.to_path_buf();
    for component in Path::new(rel).components() {
        let Component::Normal(name) = component else {
            bail!("プロジェクト外のパス: {rel}");
        };
        ensure!(
            name != ".git",
            "Git の管理ディレクトリは変更できない: {rel}"
        );
        full.push(name);
        match fs::symlink_metadata(&full) {
            Ok(meta) => ensure!(
                !meta.file_type().is_symlink(),
                "シンボリックリンクを通るパス: {rel}"
            ),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("{} を確認できない", full.display())),
        }
    }
    Ok(full)
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("{} を読めない", path.display())),
    }
}

fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("保存先のディレクトリがない")?;
    fs::create_dir_all(parent)?;
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .open(path)
        .with_context(|| format!("{} を作れない", path.display()))?;
    if let Err(error) = file.write_all(data) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error).with_context(|| format!("{} を書けない", path.display()));
    }
    Ok(())
}

fn replace_file(path: &Path, data: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .context("書き換え先の名前がない")?
        .to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.owldex-{}.tmp", std::process::id()));
    write_new(&tmp, data)?;
    let result = (|| {
        fs::set_permissions(&tmp, fs::metadata(path)?.permissions())?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result.with_context(|| format!("{} を更新できない", path.display()))
}

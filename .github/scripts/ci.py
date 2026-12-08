"""最後に成功した main の CI から、再検証する対象を決める。"""
import hashlib
import json
import os
import subprocess
import sys

from release import PLUGINS


def category(path):
    """不明な入力は共通の変更として扱い、検証を省略しない。"""
    if path.startswith("project/core/") or path == ".github/workflows/core-build.yml":
        return "core"
    if path.startswith("project/claude-code/") or path.startswith(".claude-plugin/"):
        return "launcher"
    for part in PLUGINS:
        if path.startswith(f"project/plugins/{part}/"):
            return part
    if path.startswith("docs/") or path in ("README.md", "CLAUDE.md"):
        return "docs"
    return "common"


def select(paths):
    categories = {category(path) for path in paths}
    common = "common" in categories
    core = common or "core" in categories
    launcher = common or "launcher" in categories
    plugins = [part for part in PLUGINS if common or part in categories]
    integration = core or bool(plugins)
    return {"core": core, "launcher": launcher, "plugins": plugins,
            "integration": integration}


def git(*args):
    return subprocess.check_output(["git", *args])


def successful_base():
    """比較先が取得できなければ全対象を検証する。PR は merge commit の木を比較する。"""
    try:
        url = (f"repos/{os.environ['GITHUB_REPOSITORY']}/actions/workflows/ci.yml/runs"
               "?branch=main&event=push&status=success&per_page=100")
        runs = json.loads(subprocess.check_output(["gh", "api", url]))["workflow_runs"]
        head = git("rev-parse", "HEAD").decode().strip()
        for run in runs:
            sha = run["head_sha"]
            if sha != head and run["conclusion"] == "success" and subprocess.run(
                ["git", "merge-base", "--is-ancestor", sha, "HEAD"],
                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            ).returncode == 0:
                return sha
    except (OSError, subprocess.CalledProcessError, ValueError, KeyError) as error:
        print(f"比較先の取得に失敗したため全対象を検証する: {error}", file=sys.stderr)
    return None


def changed_paths(base):
    if base is None:
        return [".github/workflows/ci.yml"]
    try:
        raw = git("diff", "--name-only", "--no-renames", "-z", base, "HEAD")
    except subprocess.CalledProcessError:
        return [".github/workflows/ci.yml"]
    return [p.decode("utf-8", errors="surrogateescape") for p in raw.split(b"\0") if p]


def wasm_keys():
    """同じビルド入力から作った wasm だけを再利用する。Git のモードとシンボリックリンクも含む。"""
    hashes = {part: hashlib.sha256() for part in PLUGINS}
    for entry in git("ls-tree", "-r", "-z", "HEAD").split(b"\0"):
        if not entry:
            continue
        _, path = entry.split(b"\t", 1)
        kind = category(path.decode("utf-8", errors="surrogateescape"))
        for part, digest in hashes.items():
            if kind in ("common", part):
                digest.update(entry + b"\0")
    return {part: digest.hexdigest() for part, digest in hashes.items()}


def main():
    base = successful_base()
    paths = changed_paths(base)
    result = select(paths)
    keys = wasm_keys() if result["integration"] else {}
    matrix = [{"part": part, "test": part in result["plugins"], "key": keys[part]}
              for part in PLUGINS] if result["integration"] else []
    print(json.dumps({"base": base, "paths": paths, **result}, ensure_ascii=True, indent=2))
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        for name in ("core", "launcher", "integration"):
            print(f"{name}={str(result[name]).lower()}", file=out)
        print("matrix=" + json.dumps(matrix), file=out)


if __name__ == "__main__":
    main()

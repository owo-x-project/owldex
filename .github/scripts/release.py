"""配布の版と成果物の再利用を管理する。標準ライブラリと git, gh だけを使う。"""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

PLUGINS = ("plan", "decisions", "estimate", "diagram", "pdf", "events")
TARGETS = (
    "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl",
    "x86_64-apple-darwin", "aarch64-apple-darwin", "x86_64-pc-windows-msvc.exe",
)
ASSETS = {
    "core": ["owldex-" + t for t in TARGETS] + ["owldex-licenses.txt"],
    **{p: [p + ".wasm", p + "-licenses.txt"] for p in PLUGINS},
}
COMMON = (".mise.toml", ".gitattributes", ".github/workflows/release.yml",
          ".github/scripts/release.py", "project/plugins/wit", "LICENSE-MIT", "LICENSE-APACHE")
LICENSE_INPUTS = ("project/core/about.toml", "project/core/about.hbs")
VERSION = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)")
DIGEST = re.compile(r"sha256:[0-9a-f]{64}")


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def version(value):
    if not VERSION.fullmatch(value):
        raise ValueError(f"版が正しくない: {value}")
    return tuple(map(int, value.split(".")))


def release_number(tag):
    if not tag.startswith("v"):
        raise ValueError(f"タグが正しくない: {tag}")
    return version(tag[1:])


def component_version(part, ref):
    if part == "diagram":
        source = run("git", "show", f"{ref}:project/plugins/diagram/export_owldex_plugin_manifest/manifest.go")
        return re.search(r'^const Version = "([^"]+)"$', source, re.M)[1]
    path = "project/core/Cargo.toml" if part == "core" else f"project/plugins/{part}/Cargo.toml"
    manifest = tomllib.loads(run("git", "show", f"{ref}:{path}"))
    return (manifest["workspace"]["package"] if part == "core" else manifest["package"])["version"]


def changed(part, paths):
    roots = COMMON + LICENSE_INPUTS + (("project/core", ".github/workflows/core-build.yml") if part == "core" else (f"project/plugins/{part}",))
    return any(path == root or path.startswith(root + "/") for path in paths for root in roots)


def asset_digests(release):
    return {a["name"]: a["digest"] for a in release.get("assets", [])
            if a.get("state") == "uploaded" and DIGEST.fullmatch(a.get("digest") or "")}


def decide(paths, digests):
    return {part: not changed(part, paths) and all(name in digests for name in names)
            for part, names in ASSETS.items()}


def releases():
    pages = json.loads(run("gh", "api", "--paginate", "--slurp",
                           f"repos/{os.environ['GITHUB_REPOSITORY']}/releases?per_page=100"))
    return [r for page in pages for r in page]


def previous_release(tag):
    current = release_number(tag)
    candidates = []
    for release in releases():
        if release["draft"]:
            continue
        try:
            number = release_number(release["tag_name"])
        except ValueError:
            continue
        if number < current and subprocess.run(
            ["git", "merge-base", "--is-ancestor", release["tag_name"] + "^{commit}", "HEAD"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        ).returncode == 0:
            candidates.append((number, release))
    return max(candidates, key=lambda item: item[0])[1] if candidates else None


def plan(tag):
    release_number(tag)
    previous = previous_release(tag)
    versions = {p: component_version(p, "HEAD") for p in ASSETS}
    for value in versions.values():
        version(value)
    if previous:
        old = previous["tag_name"]
        paths = run("git", "diff", "--name-only", "--no-renames", old, "HEAD").splitlines()
        digests = asset_digests(previous)
        reuse = decide(paths, digests)
        for part, value in versions.items():
            # 初めて配布するプラグインには前の版がない。
            if part in PLUGINS and not all(name in digests for name in ASSETS[part]):
                old_path = (f"project/plugins/{part}/Cargo.toml" if part != "diagram" else
                            "project/plugins/diagram/export_owldex_plugin_manifest/manifest.go")
                if subprocess.run(["git", "cat-file", "-e", f"{old}:{old_path}"],
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode != 0:
                    continue
            before = component_version(part, old)
            if version(value) < version(before):
                raise ValueError(f"{part} の版を下げられない: {before} -> {value}")
    else:
        old, digests = "", {}
        reuse = {p: False for p in ASSETS}
    return {"previous": old, "reuse": reuse, "digests": digests, "versions": versions}


def write_plan(tag):
    result = plan(tag)
    Path("release-plan.json").write_text(json.dumps(result), encoding="utf-8")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        plugins = [p for p in PLUGINS if not result["reuse"][p]]
        print("core=" + str(not result["reuse"]["core"]).lower(), file=out)
        print("plugins=" + json.dumps(plugins), file=out)
        print("has_plugins=" + str(bool(plugins)).lower(), file=out)
    print(json.dumps(result, ensure_ascii=False, indent=2))


def reuse_assets(tag):
    result = json.loads(Path("release-plan.json").read_text(encoding="utf-8"))
    directory = Path("reused")
    directory.mkdir(exist_ok=True)
    for part, reuse in result["reuse"].items():
        if not reuse:
            continue
        for name in ASSETS[part]:
            subprocess.check_call(["gh", "release", "download", result["previous"],
                                   "--pattern", name, "--dir", str(directory), "--clobber"])
            path = directory / name
            with path.open("rb") as source:
                actual = "sha256:" + hashlib.file_digest(source, "sha256").hexdigest()
            if actual != result["digests"][name]:
                raise ValueError(f"再利用する {name} のチェックサムが合わない")
            subprocess.check_call(["gh", "release", "upload", tag, str(path), "--clobber"])


def verify(tag):
    # タグによる取得は公開済みのリリースを返すため、下書きも含む一覧から探す。
    release = next((r for r in releases() if r["tag_name"] == tag), None)
    if release is None:
        raise ValueError(f"リリースがない: {tag}")
    actual = asset_digests(release)
    expected = {name for names in ASSETS.values() for name in names}
    if set(actual) != expected or len(release["assets"]) != len(expected):
        raise ValueError(f"成果物が揃っていない: {expected - set(actual)}; 余分: {set(actual) - expected}")
    if not release["draft"]:
        raise ValueError("公開済みリリースは更新しない")


if __name__ == "__main__":
    {"plan": write_plan, "reuse": reuse_assets, "verify": verify}[sys.argv[1]](sys.argv[2])

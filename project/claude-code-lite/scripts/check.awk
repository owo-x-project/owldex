# owldex-impl: lite.check
# docs/ の AsciiDoc の文書の、ID の重なりと、xref、image、include の行き先、文書の頭、
# docs/specs/ の名前、設計からの参照、コードからの指し方を確かめる。
# 標準入力に、リポジトリの直下からのパスを 1 行に 1 つずつ受け取る。`.adoc` は文書として読み、
# docs/specs/ の下のほかのファイルとディレクトリ（末尾に / を付ける）は名前だけを確かめる。
# 環境変数 OWLDEX_LITE_CODE_CMD に、要件を指すコメントのありそうなファイルを 1 行に 1 つずつ出すコマンドを受け取る。
# -v で渡すと \ が解釈されるので、環境変数で受け取る。
# 見つけた問題を `<パス>:<行>: error[<規則>]: <説明>` の形で標準出力に出す。

function dirname(p) {
    if (p !~ /\//) return "."
    sub(/\/[^\/]*$/, "", p)
    return p
}

# `a/b/../c` を `a/c` にする。リポジトリの外に出るパスは "" を返す。
function normalize(p,    n, parts, i, out, k, j) {
    n = split(p, parts, "/")
    k = 0
    for (i = 1; i <= n; i++) {
        if (parts[i] == "" || parts[i] == ".") continue
        if (parts[i] == "..") {
            if (k == 0) return ""
            k--
            continue
        }
        out[++k] = parts[i]
    }
    p = ""
    for (j = 1; j <= k; j++) p = p (j > 1 ? "/" : "") out[j]
    return p
}

function exists(p,    r, line) {
    if (p in known) return known[p]
    r = (getline line < p)
    close(p)
    known[p] = (r >= 0)
    return known[p]
}

function report(file, line, rule, message) {
    print file ":" line ": error[" rule "]: " message
    problems++
}

# 区切りのブロック（ソース、リテラル、コメントなど）の中かを、行ごとに追う。
function in_block(line) {
    if (line ~ /^(----+|\.\.\.\.+|\/\/\/\/+|\+\+\+\++|````*)[ \t]*$/) {
        if (fence == "") { fence = line; return 1 }
        if (line == fence) { fence = ""; return 1 }
    }
    return fence != ""
}

# コードのスパンとパススルーを除いた行。例として書いた参照を数えない。
function strip_spans(line) {
    gsub(/`[^`]*`/, "", line)
    gsub(/\+[^+]+\+/, "", line)
    return line
}

function collect(file,    line, rest, id, lineno) {
    fence = ""
    lineno = 0
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        if (in_block(line) || line ~ /^\/\//) continue
        rest = line
        while (match(rest, /\[\[[A-Za-z_][A-Za-z0-9_.:-]*(,[^]]*)?\]\]/)) {
            id = substr(rest, RSTART + 2, RLENGTH - 4)
            sub(/,.*/, "", id)
            add_anchor(file, id, lineno, RSTART == 1 && rest == line)
            rest = substr(rest, RSTART + RLENGTH)
        }
        if (match(line, /^\[#[A-Za-z_][A-Za-z0-9_:-]*/)) {
            add_anchor(file, substr(line, 3, RLENGTH - 2), lineno, 0)
        }
        rest = line
        while (match(rest, /anchor:[A-Za-z_][A-Za-z0-9_.:-]*\[/)) {
            add_anchor(file, substr(rest, RSTART + 7, RLENGTH - 8), lineno, 0)
            rest = substr(rest, RSTART + RLENGTH)
        }
    }
    close(file)
}

function add_anchor(file, id, lineno, requirement) {
    if ((file SUBSEP id) in anchors) {
        report(file, lineno, "duplicate-anchor", "ID `" id "` が同じ文書の中で重なっている")
        return
    }
    anchors[file, id] = lineno
    # 行頭の [[<ID>]] は要件。要件の ID はリポジトリ全体で一意にする。
    if (requirement && file ~ /^docs\/specs\//) {
        if (id in requirements) {
            report(file, lineno, "duplicate-id", "要件の ID `" id "` が " requirements[id] " と重なっている")
        } else {
            requirements[id] = file ":" lineno
            req_file[id] = file
            req_line[id] = lineno
        }
    }
}

function check_target(file, lineno, kind, target,    path, anchor, at) {
    if (target ~ /[{}<>]/ || target ~ /^[a-z]+:\/\//) return
    anchor = ""
    at = index(target, "#")
    if (at > 0) {
        anchor = substr(target, at + 1)
        target = substr(target, 1, at - 1)
    }
    if (target == "") {
        path = file
    } else {
        path = normalize(dirname(file) "/" target)
        if (path == "" || !exists(path)) {
            report(file, lineno, kind "-target", "`" target "` がない")
            return
        }
    }
    if (anchor != "" && file ~ /\/(design|architecture)\.adoc$/) designed[path, anchor] = 1
    if (anchor != "" && path ~ /\.adoc$/ && !((path SUBSEP anchor) in anchors)) {
        if (!(path in listed)) collect(path)
        listed[path] = 1
        if (!((path SUBSEP anchor) in anchors)) {
            report(file, lineno, kind "-target", "`" path "` に ID `" anchor "` がない")
        }
    }
}

function check(file,    line, rest, target, lineno) {
    fence = ""
    lineno = 0
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        if (in_block(line) || line ~ /^\/\//) continue
        if (match(line, /^include::[^[]+\[/)) {
            check_target(file, lineno, "include", substr(line, 10, RLENGTH - 10))
        }
        rest = strip_spans(line)
        while (match(rest, /xref:[^[ \t]+\[/)) {
            check_target(file, lineno, "xref", substr(rest, RSTART + 5, RLENGTH - 6))
            rest = substr(rest, RSTART + RLENGTH)
        }
        rest = strip_spans(line)
        while (match(rest, /image::?[^[ \t:]+\[/)) {
            target = substr(rest, RSTART, RLENGTH - 1)
            sub(/^image::?/, "", target)
            check_target(file, lineno, "image", target)
            rest = substr(rest, RSTART + RLENGTH)
        }
    }
    close(file)
}

function is_name(n) {
    return n ~ /^[a-z0-9]+(-[a-z0-9]+)*$/
}

# docs/specs/ の下のディレクトリとファイルの名前。
function check_name(p,    n, base, stem) {
    if (p ~ /\/$/) {
        n = p
        sub(/\/$/, "", n)
        sub(/^.*\//, "", n)
        if (!is_name(n)) report(p, 1, "node-name", "ノードの名前 `" n "` は、小文字の英字と数字をハイフンでつないだ形にする")
        return
    }
    base = p
    sub(/^.*\//, "", base)
    if (base ~ /^(index|requirements|architecture|design)\.adoc$/) return
    if (base ~ /^[^.]+\.adoc$/) {
        report(p, 1, "unknown-file", "`" base "` は正本の 4 種類のファイル（index、requirements、architecture、design）ではない")
        return
    }
    stem = base
    sub(/\..*$/, "", stem)
    if (base !~ /^[^.]+\.[^.]+\.[^.]+$/ || !is_name(stem)) {
        report(p, 1, "attached-file-name", "付随ファイルの名前 `" base "` は、`<名前>.<種類>.<拡張子>` にし、名前は小文字の英字と数字をハイフンでつないだ形にする")
    }
}

# 文書の頭。docs/specs/ の文書は、タイトル、`:description:`、`:toc: left` だけを書ける。ほかの文書はタイトルだけを確かめる。
function check_header(file,    line, lineno, titled, spec, toc, name, value) {
    spec = (file ~ /^docs\/specs\//)
    lineno = 0
    titled = 0
    toc = 0
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        if (!titled) {
            if (line ~ /^[ \t]*$/ || line ~ /^\/\//) continue
            if (line ~ /^= [^ ]/) { titled = 1; continue }
            report(file, lineno, "missing-title", "文書の頭に `= タイトル` がない")
            break
        }
        if (line ~ /^[ \t]*$/) break
        if (!spec || line ~ /^\/\//) continue
        if (match(line, /^:[^:]+:/)) {
            name = substr(line, 2, RLENGTH - 2)
            value = substr(line, RLENGTH + 1)
            gsub(/^[ \t]+|[ \t]+$/, "", value)
            if (name == "toc") {
                toc = 1
                if (value != "left") report(file, lineno, "toc-left", "目次の指定は `:toc: left` とする")
            } else if (name != "description") {
                report(file, lineno, "disallowed-attribute", "属性 `" name "` は書けない。文書の頭に書けるのはタイトル、説明、目次の指定だけ")
            }
        } else {
            report(file, lineno, "disallowed-header-line", "文書の頭に書けるのはタイトル、説明、目次の指定だけ")
        }
    }
    close(file)
    if (titled && spec && !toc) report(file, 1, "toc-left", "文書の頭に `:toc: left` がない")
    if (!titled && lineno > 0 && line ~ /^[ \t]*$/) report(file, 1, "missing-title", "文書の頭に `= タイトル` がない")
}

# コードの行頭のコメントにある `owldex-impl:` と `owldex-test:` を拾う。
function scan_code(    code_cmd, path, line, lineno, rest, kind, id) {
    code_cmd = ENVIRON["OWLDEX_LITE_CODE_CMD"]
    if (code_cmd == "") return
    while ((code_cmd | getline path) > 0) {
        sub(/\r$/, "", path)
        sub(/^\.\//, "", path)
        if (path == "" || path ~ /^docs\//) continue
        lineno = 0
        while ((getline line < path) > 0) {
            lineno++
            if (line !~ /owldex-(impl|test):/) continue
            rest = line
            sub(/\r$/, "", rest)
            if (!match(rest, /^[ \t]*(\/\/+|#+|--+|;+|%+|'+|\/\*+|\*+|<!--|\(\*|\{-)[ \t]*owldex-(impl|test):[ \t]*/)) continue
            kind = (substr(rest, 1, RLENGTH) ~ /owldex-impl:/) ? "impl" : "test"
            rest = substr(rest, RLENGTH + 1)
            if (!match(rest, /^[a-z0-9][a-z0-9.-]*/)) continue
            id = substr(rest, 1, RLENGTH)
            sub(/[.-]+$/, "", id)
            rest = substr(rest, RLENGTH + 1)
            if (rest !~ /^[ \t]*(\*\/|-->|\*\)|-\})?[ \t]*$/) continue
            code_n++
            code_kind[code_n] = kind
            code_id[code_n] = id
            code_at[code_n] = path ":" lineno
            if (kind == "impl") implemented[id] = 1
            else tested[id] = 1
        }
        close(path)
    }
    close(code_cmd)
}

function check_coverage(    id, file, dir, i, at) {
    for (id in req_file) {
        file = req_file[id]
        dir = dirname(file)
        if (exists(dir "/design.adoc") && !((file SUBSEP id) in designed)) {
            report(file, req_line[id], "undesigned-requirement", "要件 `" id "` を `design.adoc` か `architecture.adoc` から参照していない。設計で足すことがなければ「要件のとおりに作るもの」の節に並べる")
        }
        if ((id in implemented) && !(id in tested)) {
            report(file, req_line[id], "untested-requirement", "要件 `" id "` は `owldex-impl:` で実装から指されているが、`owldex-test:` で指すテストがない")
        }
    }
    for (i = 1; i <= code_n; i++) {
        if (!(code_id[i] in req_file)) {
            at = code_at[i]
            print at ": error[broken-code-reference]: `owldex-" code_kind[i] ":` が指す要件 `" code_id[i] "` がない"
            problems++
        }
    }
}

{
    sub(/\r$/, "")
    if ($0 == "") next
    if ($0 ~ /^docs\/specs\/./ && ($0 ~ /\/$/ || $0 !~ /\.adoc$/)) { names[++name_count] = $0; next }
    if ($0 !~ /\.adoc$/) next
    files[++count] = $0
    listed[$0] = 1
}

END {
    for (i = 1; i <= name_count; i++) check_name(names[i])
    for (i = 1; i <= count; i++) {
        check_header(files[i])
        if (files[i] ~ /^docs\/specs\//) check_name(files[i])
    }
    for (i = 1; i <= count; i++) collect(files[i])
    fence = ""
    for (i = 1; i <= count; i++) check(files[i])
    scan_code()
    check_coverage()
    exit problems > 0
}

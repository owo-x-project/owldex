# owldex-impl: lite.check
# docs/ の AsciiDoc の文書の、ID の重なりと、xref、image、include の行き先を確かめる。
# 標準入力に、リポジトリの直下からの文書のパスを 1 行に 1 つずつ受け取る。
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

{ sub(/\r$/, ""); if ($0 != "") { files[++count] = $0; listed[$0] = 1 } }

END {
    for (i = 1; i <= count; i++) collect(files[i])
    fence = ""
    for (i = 1; i <= count; i++) check(files[i])
    exit problems > 0
}

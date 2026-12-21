# owldex-impl: lite.check
# docs/wiki/ の文書の頭と置き方を確かめる。
# 標準入力に、リポジトリの直下からの docs/wiki/ の下のファイルのパスを 1 行に 1 つずつ受け取る。
# 見つけた問題を `<パス>:<行>: error[<規則>]: <説明>` の形で標準出力に出す。

function report(file, line, rule, message) {
    print file ":" line ": error[" rule "]: " message
    problems++
}

function is_name(s) {
    return s ~ /^[a-z0-9]+(-[a-z0-9]+)*$/
}

function is_date(s) {
    return s ~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$/
}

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

function check_names(file,    rel, n, parts, i, name) {
    rel = substr(file, length("docs/wiki/") + 1)
    n = split(rel, parts, "/")
    for (i = 1; i <= n; i++) {
        name = parts[i]
        if (i == n) {
            if (name !~ /\.adoc$/) return
            sub(/\.adoc$/, "", name)
        }
        if (!is_name(name)) {
            report(file, 1, "file-name", "名前 `" name "` は、小文字の英字、数字、ハイフンで書く")
            break
        }
    }
    if (n - 1 > 2) report(file, 1, "depth", "主題のディレクトリは 2 段までにする")
}

function check_doc(file,    line, lineno, started, inhead, name, value, attr, attrline, fence, target, resolved, rest) {
    for (name in attr) delete attr[name]
    lineno = 0
    started = 0
    inhead = 1
    fence = ""
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        if (inhead) {
            if (line ~ /^[ \t]*$/) { if (started) inhead = 0; continue }
            started = 1
            if (line ~ /^\/\//) continue
            if (line ~ /^= /) continue
            if (match(line, /^:[^: ]+:/)) {
                name = substr(line, 2, RLENGTH - 2)
                value = substr(line, RLENGTH + 1)
                sub(/^[ \t]+/, "", value); sub(/[ \t]+$/, "", value)
                if (!(name in attr)) { attr[name] = value; attrline[name] = lineno }
                continue
            }
            continue
        }
        if (fence != "") { if (line == fence) fence = ""; continue }
        if (line == "----" || line == "...." || line == "++++" || line == "////") { fence = line; continue }
        if (match(line, /^\[\[[^]]*\]\]/)) {
            rest = substr(line, RLENGTH + 1)
            if (match(rest, /::/) && (substr(rest, RSTART + 2) == "" || substr(rest, RSTART + 2) ~ /^ /))
                report(file, lineno, "requirement-form", "wiki に要件の形（行頭が `[[<ID>]]` の説明リストの項目）を書かない。決まりは正本に書く")
        }
    }
    close(file)
    if (!("description" in attr) || attr["description"] == "") report(file, 1, "missing-attribute", "文書の頭に `:description:` を書く")
    if (!("wiki-type" in attr) || attr["wiki-type"] == "") report(file, 1, "missing-attribute", "文書の頭に `:wiki-type:` を書く")
    else if (attr["wiki-type"] !~ /^(task|troubleshooting|reference|concept)$/)
        report(file, attrline["wiki-type"], "attribute-value", "`:wiki-type:` は `task`、`troubleshooting`、`reference`、`concept` のどれかにする")
    if ("wiki-verified" in attr) {
        value = attr["wiki-verified"]
        if (!(match(value, /^[^ ]+ +/) && is_date(substr(value, 1, index(value, " ") - 1)) && substr(value, RLENGTH + 1) ~ /^(human|ai)$/))
            report(file, attrline["wiki-verified"], "attribute-value", "`:wiki-verified:` は `YYYY-MM-DD human` か `YYYY-MM-DD ai` と書く")
    }
    if (("wiki-stale-after" in attr) && !is_date(attr["wiki-stale-after"]))
        report(file, attrline["wiki-stale-after"], "attribute-value", "`:wiki-stale-after:` は `YYYY-MM-DD` と書く")
    if ("wiki-superseded-by" in attr) {
        target = attr["wiki-superseded-by"]
        resolved = normalize(dirname(file) "/" target)
        if (resolved == "" || !(resolved in docs))
            report(file, attrline["wiki-superseded-by"], "superseded-by", "置き換えた先 `" target "` が wiki の文書にない")
    }
}

{ sub(/\r$/, ""); if ($0 != "") { files[++n] = $0; if ($0 ~ /\.adoc$/) docs[$0] = 1 } }

END {
    for (i = 1; i <= n; i++) {
        check_names(files[i])
        if (files[i] ~ /\.adoc$/) check_doc(files[i])
    }
    exit problems > 0
}

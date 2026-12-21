# owldex-impl: lite.check
# docs/plans/ の作業計画のファイル名と見出しを確かめる。
# 標準入力に、リポジトリの直下からの docs/plans/ の下のファイルのパスを 1 行に 1 つずつ受け取る。
# 見つけた問題を `<パス>:<行>: error[plan/<規則>]: <説明>` の形で標準出力に出す。

function report(file, line, rule, message) {
    print file ":" line ": error[plan/" rule "]: " message
    problems++
}

function is_name(s) { return s ~ /^[a-z0-9]+(-[a-z0-9]+)*$/ }
function is_number(s) { return s ~ /^[0-9]+[a-z]*$/ }

# ファイル名を読み、番号と待つ先を覚える。形が違えば 0 を返す。
function parse(path,    n, parts, who, file, stem, after, at, rest, number, kind, content, items, i, item, k) {
    n = split(path, parts, "/")
    if (n != 4) {
        report(path, 1, "file-name", "docs/plans/<担当>/ の直下に置く")
        return 0
    }
    who = parts[3]; file = parts[4]
    if (!is_name(who)) {
        report(path, 1, "file-name", "担当の名前 `" who "` は、小文字の英字と数字をハイフンでつないだ形にする")
        return 0
    }
    if (file !~ /\.md$/) {
        report(path, 1, "file-name", "作業計画は Markdown（`.md`）で書く")
        return 0
    }
    stem = substr(file, 1, length(file) - 3)
    after = ""
    at = index(stem, "--after-")
    if (at > 0) {
        after = substr(stem, at + 8)
        stem = substr(stem, 1, at - 1)
    }
    if (stem !~ /^phase-[^-]+-[^-]+-./) {
        report(path, 1, "file-name", "`phase-<番号>-<種類>-<内容>[--after-<担当>-<番号>[+<担当>-<番号>…]].md` の形にする")
        return 0
    }
    rest = substr(stem, 7)
    number = substr(rest, 1, index(rest, "-") - 1); rest = substr(rest, length(number) + 2)
    kind = substr(rest, 1, index(rest, "-") - 1); content = substr(rest, length(kind) + 2)
    if (!is_number(number)) {
        report(path, 1, "file-name", "番号 `" number "` は数字にする。間に足すときは `02a` のように枝番を付ける")
        return 0
    }
    if (kind != "auto" && kind != "discussion" && kind != "review") {
        report(path, 1, "file-name", "種類 `" kind "` は `auto`、`discussion`、`review` のどれかにする")
        return 0
    }
    if (!is_name(content)) {
        report(path, 1, "file-name", "内容 `" content "` は、小文字の英字と数字をハイフンでつないだ形にする")
        return 0
    }
    waits[path] = ""
    if (after != "") {
        k = split(after, items, "+")
        for (i = 1; i <= k; i++) {
            item = items[i]
            if (!match(item, /-[0-9]+[a-z]*$/) || !is_name(substr(item, 1, RSTART - 1))) {
                report(path, 1, "file-name", "`--after-` の `" item "` は `<担当>-<番号>` の形にする")
                return 0
            }
            waits[path] = waits[path] " " item
        }
    }
    if ((who SUBSEP number) in numbers) {
        report(path, 1, "duplicate-number", "担当 `" who "` の番号 `" number "` が " numbers[who, number] " と重なっている")
    } else {
        numbers[who, number] = path
    }
    owner[path] = who; kinds[path] = kind; nums[path] = number
    return 1
}

function check_after(path,    k, items, i, item, who, number) {
    k = split(waits[path], items, " ")
    for (i = 1; i <= k; i++) {
        item = items[i]
        match(item, /-[0-9]+[a-z]*$/)
        who = substr(item, 1, RSTART - 1); number = substr(item, RSTART + 1)
        if (who == owner[path]) {
            report(path, 1, "after-same-assignee", "`--after-` に同じ担当のフェーズ `" item "` を書かない")
        } else if (!((who SUBSEP number) in numbers) && !(owner[path] != "main" && nums[path] ~ /^0*1$/)) {
            report(path, 1, "after-target", "`--after-` の `" item "` のフェーズがない")
        }
    }
}

function check_headings(path,    line, lineno, fence, title, need, n, i, found) {
    lineno = 0; fence = ""
    split("", found)
    while ((getline line < path) > 0) {
        lineno++
        sub(/\r$/, "", line)
        if (line ~ /^(```|~~~)/) {
            if (fence == "") fence = substr(line, 1, 3)
            else if (substr(line, 1, 3) == fence) fence = ""
            continue
        }
        if (fence != "" || line !~ /^#+[ \t]/) continue
        title = line
        sub(/^#+[ \t]+/, "", title); sub(/[ \t]+$/, "", title)
        if (line ~ /^##[ \t]/) found[title] = 1
        if (title ~ /持ち越し|積み残し|残課題|残作業|今後の課題|後回し|宿題|TODO/) {
            report(path, lineno, "carryover-section", "持ち越しを溜める節「" title "」を置かない。後続のフェーズか枝番のフェーズに振り分ける")
        }
    }
    close(path)
    if (kinds[path] == "discussion") n = split("開始時の指示 目的と前提 完了条件", need, " ")
    else n = split("開始時の指示 目的と前提 作業 受け持つ置き場 完了条件", need, " ")
    for (i = 1; i <= n; i++) {
        if (!(need[i] in found)) report(path, 1, "missing-heading", "`## " need[i] "` の見出しがない")
    }
}

{ sub(/\r$/, ""); if ($0 != "") files[++count] = $0 }

END {
    for (i = 1; i <= count; i++) ok[i] = parse(files[i])
    for (i = 1; i <= count; i++) if (ok[i]) { check_after(files[i]); check_headings(files[i]) }
    exit problems > 0
}

# owldex-impl: lite.check
# docs/estimates/ の工数の表と内訳を、正本の要件と比べて確かめる。
# 標準入力に、リポジトリの直下からのパスを 1 行に 1 つずつ受け取る。
# docs/estimates/ の下のファイルと、docs/specs/ の AsciiDoc の文書を渡す。
# 見つけた問題を `<パス>:<行>: <error|warning>[<規則>]: <説明>` の形で標準出力に出す。
# 読めるのは、見積もりの書き方が使う形の TOML（表の見出しと `キー = 値` の行）だけ。

function report(file, line, level, rule, message) {
    print file ":" line ": " level "[" rule "]: " message
    if (level == "error") problems++
    else warnings++
}

function trim(s) {
    sub(/^[ \t]+/, "", s)
    sub(/[ \t]+$/, "", s)
    return s
}

# 引用符の外の `#` からあとのコメントを除く。
function strip_comment(s,    i, c, q) {
    q = ""
    for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        if (q != "") { if (c == q) q = "" }
        else if (c == "\"" || c == "'") q = c
        else if (c == "#") return substr(s, 1, i - 1)
    }
    return s
}

function unquote(s) {
    s = trim(s)
    if (s ~ /^".*"$/ || s ~ /^'.*'$/) s = substr(s, 2, length(s) - 2)
    return s
}

function is_name(s) {
    return s ~ /^[a-z0-9]+(-[a-z0-9]+)*$/
}

function is_number(s) {
    return s ~ /^[0-9]+(\.[0-9]+)?$/
}

# 正本の要件を集める。行頭が `[[<ID>]]` の説明リストの項目を要件とする。
function collect_requirements(file,    line, lineno, fence, id, top) {
    fence = ""
    lineno = 0
    top = file
    sub(/^docs\/specs\//, "", top)
    if (top ~ /\//) sub(/\/.*/, "", top)
    else top = "index"
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        if (line ~ /^(----+|\.\.\.\.+|\/\/\/\/+|\+\+\+\++|````*)[ \t]*$/) {
            if (fence == "") fence = line
            else if (line == fence) fence = ""
            continue
        }
        if (fence != "" || line ~ /^\/\//) continue
        if (match(line, /^\[\[[A-Za-z_][A-Za-z0-9_.:-]*\]\]/) && substr(line, RLENGTH + 1) ~ /::([ \t]|$)/) {
            id = substr(line, 3, RLENGTH - 4)
            if (!(id in req_top)) {
                req_top[id] = top
                req_at[id] = file ":" lineno
                req_order[++nreq] = id
            }
        }
    }
    close(file)
}

function check_rates(file,    line, lineno, section, key, value, kind, k) {
    lineno = 0
    section = ""
    has_rates = 1
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        line = trim(strip_comment(line))
        if (line == "") continue
        if (line ~ /^\[\[[^]]*\]\]$/) {
            section = trim(substr(line, 3, length(line) - 4))
            if (section != "phases") report(file, lineno, "error", "invalid-file", "表の並び `[[" section "]]` は書かない。工程は `[[phases]]` で書く")
            continue
        }
        if (line ~ /^\[[^]]*\]$/) {
            section = trim(substr(line, 2, length(line) - 2))
            if (section ~ /^kinds\./) {
                kind = unquote(substr(section, 7))
                if (!is_name(kind)) report(file, lineno, "error", "invalid-file", "作業の種類の名前 `" kind "` は小文字の英字と数字をハイフンでつないで書く")
                kinds[kind] = 1
                kind_line[kind] = lineno
                section = "kinds"
                current_kind = kind
            } else if (section != "factors") {
                report(file, lineno, "error", "invalid-file", "表 `[" section "]` は書かない")
            }
            continue
        }
        if (!match(line, /^[A-Za-z0-9_"'-]+[ \t]*=/)) {
            report(file, lineno, "error", "invalid-file", "読めない行: " line)
            continue
        }
        key = unquote(trim(substr(line, 1, index(line, "=") - 1)))
        value = trim(substr(line, index(line, "=") + 1))
        if (section == "") {
            if (key != "unit") report(file, lineno, "error", "invalid-file", "決めた欄のほかは書かない: `" key "`")
            else if (value !~ /^".+"$/) report(file, lineno, "error", "invalid-file", "`unit` は文字列で書く")
        } else if (section == "phases") {
            if (key == "id") {
                if (!is_name(unquote(value))) report(file, lineno, "error", "invalid-file", "工程の `id` は小文字の英字と数字をハイフンでつないで書く")
                phases[unquote(value)] = 1
                nphases++
            } else if (key != "label") report(file, lineno, "error", "invalid-file", "工程に書けるのは `id` と `label` だけ")
        } else if (section == "factors") {
            if (key != "requirement-only" && key != "designed" && key != "implemented") report(file, lineno, "error", "invalid-file", "係数に書けるのは `requirement-only`、`designed`、`implemented` だけ")
            else if (!is_number(value) || value + 0 <= 0) report(file, lineno, "error", "invalid-file", "係数 `" key "` は 0 より大きい数で書く")
        } else if (section == "kinds") {
            kfield[current_kind, key] = lineno
            if (key == "label") {
                if (value !~ /^".*"$/) report(file, lineno, "error", "invalid-file", "`label` は文字列で書く")
            } else if (!is_number(value)) {
                report(file, lineno, "error", "invalid-file", "作業の種類 `" current_kind "` の `" key "` は 0 以上の数で書く")
            }
        }
    }
    close(file)
    if (nphases == 0) { phases["design"] = 1; phases["impl"] = 1; phases["unit-test"] = 1 }
    for (k in kinds) {
        if (((k, "ai-hours") in kfield) != ((k, "ai-tokens") in kfield))
            report(file, kind_line[k], "error", "invalid-file", "作業の種類 `" k "` の `ai-hours` と `ai-tokens` は 2 つとも書くか、2 つとも書かない")
    }
    for (key in kfield) {
        split(key, parts, SUBSEP)
        if (parts[2] != "label" && parts[2] != "modify" && parts[2] != "ai-hours" && parts[2] != "ai-tokens" && !(parts[2] in phases))
            report(file, kfield[key], "error", "invalid-file", "作業の種類 `" parts[1] "` の `" parts[2] "` は工程にない")
    }
}

function close_entry(file) {
    if (entry != "" && !has_note) report(file, entry_line, "error", "invalid-file", "要件 `" entry "` の内訳に、考えた理由の短いメモを `note` で書く")
}

function check_breakdown(file, name,    line, lineno, key, value, id) {
    if (name != "index" && !(name in tops)) report(file, 1, "error", "invalid-file", "内訳のファイルの名前 `" name "` が、正本の最上位のノードの名前でも `index` でもない")
    lineno = 0
    entry = ""
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        line = trim(strip_comment(line))
        if (line == "") continue
        if (line ~ /^\[[^]]*\]$/ && line !~ /^\[\[/) {
            close_entry(file)
            id = unquote(substr(line, 2, length(line) - 2))
            entry = id
            entry_line = lineno
            has_note = 0
            written[id] = 1
            if (!(id in req_top)) report(file, lineno, "error", "orphan-breakdown", "要件 `" id "` が正本にない")
            else if (req_top[id] != name) report(file, lineno, "error", "orphan-breakdown", "要件 `" id "` の内訳は `docs/estimates/breakdowns/" req_top[id] ".toml` に書く")
            continue
        }
        if (entry == "") {
            report(file, lineno, "error", "invalid-file", "内訳は要件の ID ごとの `[\"<ID>\"]` の表で書く")
            continue
        }
        if (index(line, "=") == 0) { report(file, lineno, "error", "invalid-file", "読めない行: " line); continue }
        key = unquote(trim(substr(line, 1, index(line, "=") - 1)))
        value = trim(substr(line, index(line, "=") + 1))
        if (key == "note") {
            if (unquote(value) != "" && value ~ /^["'].*["']$/) has_note = 1
            continue
        }
        if (value !~ /^[0-9]+$/) {
            report(file, lineno, "error", "invalid-file", "要件 `" entry "` の作業の種類 `" key "` には、個数を 0 以上の整数で書く")
        } else if (has_rates && !(key in kinds)) {
            report(file, lineno, "error", "unknown-kind", "作業の種類 `" key "` が工数の表にない。要るなら、表に足すよう人に提案する")
        }
    }
    close(file)
    close_entry(file)
}

{
    sub(/\r$/, "")
    if ($0 ~ /^docs\/specs\/.*\.adoc$/) {
        specs[++nspecs] = $0
        t = $0
        sub(/^docs\/specs\//, "", t)
        if (t ~ /\//) { sub(/\/.*/, "", t); tops[t] = 1 }
    } else if ($0 ~ /^docs\/estimates\//) {
        estimates[++nest] = $0
    }
}

END {
    for (i = 1; i <= nspecs; i++) collect_requirements(specs[i])
    if (nest == 0) exit 0
    rates = "docs/estimates/rates.toml"
    found = 0
    for (i = 1; i <= nest; i++) if (estimates[i] == rates) found = 1
    if (found) check_rates(rates)
    else report(estimates[1], 1, "error", "invalid-file", "工数の表 `" rates "` がない")
    for (i = 1; i <= nest; i++) {
        f = estimates[i]
        if (f == rates) continue
        if (f ~ /^docs\/estimates\/breakdowns\/[^\/]+\.toml$/) {
            name = f
            sub(/^docs\/estimates\/breakdowns\//, "", name)
            sub(/\.toml$/, "", name)
            check_breakdown(f, name)
        } else {
            report(f, 1, "error", "invalid-file", "`docs/estimates/` に置けるのは `rates.toml` と `breakdowns/<最上位のノードの名前>.toml` だけ")
        }
    }
    for (i = 1; i <= nreq; i++) {
        id = req_order[i]
        if (!(id in written)) {
            split(req_at[id], loc, ":")
            report(loc[1], loc[2], "warning", "missing-breakdown", "要件 `" id "` の内訳が `docs/estimates/breakdowns/" req_top[id] ".toml` にない。要件と設計を読んで内訳を下書きする")
        }
    }
    exit problems > 0
}

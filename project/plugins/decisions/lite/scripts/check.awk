# owldex-impl: lite.check
# docs/decisions/ の記録の、1 行の形と id の重なり、about の行き先を確かめる。
# 標準入力に、リポジトリの直下からの docs/decisions/*.jsonl のパスを 1 行に 1 つずつ受け取る。
# 見つけた問題を `<パス>:<行>: error[decisions/<規則>]: <説明>` の形で標準出力に出す。

function report(file, line, rule, message) {
    print file ":" line ": error[decisions/" rule "]: " message
    problems++
}

function skip_space() { while (pos <= length(text) && substr(text, pos, 1) ~ /[ \t]/) pos++ }

# pos から JSON の文字列を読み、中身を value に入れる。読めなければ 0 を返す。
function read_string(    c, out) {
    if (substr(text, pos, 1) != "\"") return 0
    pos++
    out = ""
    while (pos <= length(text)) {
        c = substr(text, pos, 1)
        if (c == "\"") { pos++; value = out; return 1 }
        if (c == "\\") {
            c = substr(text, pos + 1, 1)
            if (c == "u") { out = out "?"; pos += 6; continue }
            if (index("\"\\/bfnrt", c) == 0) return 0
            out = out (c == "n" ? "\n" : c == "t" ? "\t" : c)
            pos += 2
            continue
        }
        out = out c
        pos++
    }
    return 0
}

# 1 行を、文字列の値だけを持つ JSON のオブジェクトとして読む。読めなければ理由を返す。
function parse(    key, count, c) {
    split("", record)
    pos = 1
    skip_space()
    if (substr(text, pos, 1) != "{") return "JSON のオブジェクトにする"
    pos++
    count = 0
    while (1) {
        skip_space()
        if (substr(text, pos, 1) == "}" && count == 0) { pos++; break }
        if (!read_string()) return "項目の名前を JSON の文字列で書く"
        key = value
        skip_space()
        if (substr(text, pos, 1) != ":") return "項目の名前の後に `:` を書く"
        pos++
        skip_space()
        if (!read_string()) return "`" key "` の値を JSON の文字列で書く"
        if (key in record) return "`" key "` が重なっている"
        record[key] = value
        count++
        skip_space()
        c = substr(text, pos, 1)
        pos++
        if (c == "}") break
        if (c != ",") return "項目を `,` で区切り、`}` で閉じる"
    }
    skip_space()
    if (pos <= length(text)) return "1 行に 1 件だけを書く"
    return ""
}

function has_anchor(path, id,    line, found) {
    found = 0
    while ((getline line < path) > 0) {
        if (index(line, "[[" id "]]") || index(line, "[[" id ",") || index(line, "[#" id "]") || index(line, "anchor:" id "[")) { found = 1; break }
    }
    close(path)
    return found
}

function exists(path,    r, line) {
    r = (getline line < path)
    close(path)
    return r >= 0
}

function check_about(file, lineno, about,    path, id, at) {
    path = about; id = ""
    at = index(about, "#")
    if (at > 0) { path = substr(about, 1, at - 1); id = substr(about, at + 1) }
    if (path == "" || path ~ /(^|\/)\.\.(\/|$)/ || !exists("docs/specs/" path)) {
        report(file, lineno, "about-target", "`about` の `" path "` が docs/specs/ にない")
    } else if (id != "" && !has_anchor("docs/specs/" path, id)) {
        report(file, lineno, "about-target", "`docs/specs/" path "` に ID `" id "` がない")
    }
}

function check(file,    lineno, reason, n, i, key, keys) {
    lineno = 0
    while ((getline text < file) > 0) {
        lineno++
        sub(/\r$/, "", text)
        if (text ~ /^[ \t]*$/) continue
        reason = parse()
        if (reason != "") { report(file, lineno, "invalid-record", reason); continue }
        n = split("id about rejected reason", keys, " ")
        for (i = 1; i <= n; i++) {
            if (!(keys[i] in record) || record[keys[i]] == "") report(file, lineno, "invalid-record", "`" keys[i] "` を書く")
        }
        for (key in record) {
            if (key != "id" && key != "about" && key != "rejected" && key != "reason") {
                report(file, lineno, "invalid-record", "`" key "` は書かない。項目は `id`、`about`、`rejected`、`reason` だけにする")
            }
        }
        if ("id" in record && record["id"] != "") {
            if (record["id"] !~ /^[a-z0-9]+(-[a-z0-9]+)*$/) {
                report(file, lineno, "invalid-record", "`id` は小文字の英字、数字、ハイフンで書く")
            } else if (record["id"] in ids) {
                report(file, lineno, "duplicate-id", "`id` の `" record["id"] "` が " ids[record["id"]] " と重なっている")
            } else {
                ids[record["id"]] = file ":" lineno
            }
        }
        if ("about" in record && record["about"] != "") check_about(file, lineno, record["about"])
    }
    close(file)
}

{ sub(/\r$/, ""); if ($0 != "") check($0) }

END { exit problems > 0 }

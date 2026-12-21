# owldex-impl: lite.check
# バッチと非同期ジョブの定義（*.batch.yaml）の形と、依存の先と循環を確かめる。
# 標準入力に、リポジトリの直下からの定義のパスを 1 行に 1 つずつ受け取る。
# -v zones=<タイムゾーンの一覧のパス> で IANA のタイムゾーン名の一覧を受け取る。
# 見つけた問題を `<パス>:<行>: error[invalid-job]: <説明>` の形で標準出力に出す。
# 読めるのは、このプラグインの書き方が使うブロックの形の YAML と、`[a, b]` の形の並び。

function report(file, line, message) {
    print file ":" line ": error[invalid-job]: " message
    problems++
}

function trim(s) {
    sub(/^[ \t]+/, "", s)
    sub(/[ \t]+$/, "", s)
    return s
}

# 前後の引用符を外す。
function unquote(s) {
    s = trim(s)
    if (s ~ /^".*"$/ || s ~ /^'.*'$/) s = substr(s, 2, length(s) - 2)
    return s
}

# 引用符の外の ` #` からあとのコメントを除く。
function strip_comment(s,    i, c, q, out) {
    q = ""
    for (i = 1; i <= length(s); i++) {
        c = substr(s, i, 1)
        if (q != "") { if (c == q) q = "" }
        else if (c == "\"" || c == "'") q = c
        else if (c == "#" && (i == 1 || substr(s, i - 1, 1) ~ /[ \t]/)) return substr(s, 1, i - 1)
    }
    return s
}

function is_duration(v) {
    return v ~ /^0*[1-9][0-9]*(ms|s|m|h|d|w)$/
}

function is_text(v) {
    return unquote(v) != ""
}

# cron の 1 つの欄。名前は大文字と小文字を区別しない。
function number(s, lo, hi, names,    n, k, list, i) {
    if (s ~ /^[0-9]+$/) { n = s + 0 }
    else {
        n = -1
        k = split(names, list, " ")
        for (i = 1; i <= k; i++) if (toupper(s) == list[i]) n = i - 1 + lo
        if (n < 0) return -1
    }
    return (n >= lo && n <= hi) ? n : -1
}

function cron_field(s, lo, hi, names,    parts, k, i, base, step, a, b, ab) {
    k = split(s, parts, ",")
    for (i = 1; i <= k; i++) {
        base = parts[i]; step = 1
        if (index(base, "/") > 0) {
            step = substr(base, index(base, "/") + 1)
            base = substr(base, 1, index(base, "/") - 1)
            if (step !~ /^[0-9]+$/) return 0
            step += 0
        }
        if (base == "*") { a = lo; b = hi }
        else if (index(base, "-") > 0) {
            split(base, ab, "-")
            a = number(ab[1], lo, hi, names); b = number(ab[2], lo, hi, names)
            if (a < 0 || b < 0) return 0
        } else {
            a = number(base, lo, hi, names); b = a
            if (a < 0) return 0
        }
        if (a > b || step < 1 || step > hi - lo + 1) return 0
    }
    return 1
}

function is_cron(v,    f) {
    if (split(unquote(v), f, /[ \t]+/) != 5) return 0
    return cron_field(f[1], 0, 59, "") && cron_field(f[2], 0, 23, "") && cron_field(f[3], 1, 31, "") \
        && cron_field(f[4], 1, 12, "JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC") \
        && cron_field(f[5], 0, 7, "SUN MON TUE WED THU FRI SAT")
}

# 1 つのジョブの値を記録する。j はジョブの通し番号、key は `trigger.type` のようなジョブからのパス。
function set(j, key, value, line) {
    has[j, key] = 1
    val[j, key] = value
    at[j, key] = line
    if (index(key, ".") == 0 && !((j, "@keys") in val)) val[j, "@keys"] = ""
    if (index(key, ".") == 0) val[j, "@keys"] = val[j, "@keys"] " " key
}

function add_dep(j, ref, line) {
    ref = unquote(ref)
    deps[j, ++ndeps[j]] = ref
    depline[j, ndeps[j]] = line
}

function parse(file,    line, lineno, indent, content, d, key, value, parent, item, j, rest, n, i, refs) {
    depth = 0
    lineno = 0
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        line = strip_comment(line)
        if (line ~ /^[ \t]*$/) continue
        if (line ~ /^(---|\.\.\.)[ \t]*$/) continue
        match(line, /^ */)
        indent = RLENGTH
        content = substr(line, indent + 1)
        item = 0
        if (content ~ /^-( |$)/) {
            item = 1
            while (depth > 0 && ind[depth] >= indent) depth--
            parent = depth > 0 ? pth[depth] : ""
            rest = trim(substr(content, 2))
            if (parent == "jobs") {
                j = ++njobs
                jobfile[j] = file
                jobline[j] = lineno
                ind[++depth] = indent + 1
                pth[depth] = "@job"
                jobat[depth] = j
                if (rest == "") continue
                content = rest
                indent = indent + 2
            } else {
                if (parent ~ /^@job/ && cur > 0) {
                    key = substr(parent, 6)
                    if (key == "dependsOn") add_dep(cur, rest, lineno)
                    else has[cur, key "[]"] = 1
                }
                continue
            }
        }
        if (!match(content, /^[A-Za-z0-9_-]+:( |$)/)) {
            if (!item) report(file, lineno, "読めない行: " content)
            continue
        }
        key = substr(content, 1, RLENGTH - 1)
        sub(/:$/, "", key); sub(/: $/, "", key)
        value = trim(substr(content, RLENGTH + 1))
        while (depth > 0 && ind[depth] >= indent) depth--
        parent = depth > 0 ? pth[depth] : ""
        # 今のジョブの番号を、入れ子をたどって求める。
        cur = 0
        for (d = depth; d > 0; d--) if (pth[d] == "@job") { cur = jobat[d]; break }
        if (parent == "") {
            top[file, key] = value
            topline[file, key] = lineno
            path = key
        } else if (parent == "@job") {
            path = "@job." key
            set(cur, key, value, lineno)
        } else if (parent ~ /^@job\./) {
            path = parent "." key
            set(cur, substr(parent, 6) "." key, value, lineno)
        } else {
            path = parent "." key
        }
        if (cur > 0 && path == "@job.dependsOn" && value ~ /^\[.*\]$/) {
            n = split(substr(value, 2, length(value) - 2), refs, ",")
            for (i = 1; i <= n; i++) if (trim(refs[i]) != "") add_dep(cur, trim(refs[i]), lineno)
        }
        if (value == "") {
            ind[++depth] = indent
            pth[depth] = path
        }
    }
    close(file)
}

function allowed(list, key,    k, a, i) {
    k = split(list, a, " ")
    for (i = 1; i <= k; i++) if (a[i] == key) return 1
    return 0
}

function check_file(file,    key) {
    for (key in seen_top) delete seen_top[key]
    if (!((file, "version") in top)) report(file, 1, "必須項目 version がない")
    else if (unquote(top[file, "version"]) != "1") report(file, topline[file, "version"], "未対応の version")
    if (!((file, "jobs") in top)) report(file, 1, "必須項目 jobs がない")
}

function check_job(j,    file, line, keys, k, i, key, t, list, m, ref, seenref) {
    file = jobfile[j]; line = jobline[j]
    for (key in seenref) delete seenref[key]
    split("id name description trigger", list, " ")
    for (i = 1; i <= 4; i++) if (!((j, list[i]) in has)) { report(file, line, "必須項目 " list[i] " がない"); return }
    k = split(val[j, "@keys"], keys, " ")
    for (i = 1; i <= k; i++) {
        if (!allowed("id name description trigger inputs outputs targets effects completion timeout concurrency idempotent retry dependsOn failure", keys[i]))
            report(file, at[j, keys[i]], "未対応の項目 " keys[i])
    }
    id = unquote(val[j, "id"])
    ids[j] = id
    if (id !~ /^[a-z0-9]+(-[a-z0-9]+)*$/) report(file, at[j, "id"], "id は小文字の英字・数字・ハイフンで書く")
    else if ((file, id) in jobkey) report(file, at[j, "id"], "重複した id: " id)
    else jobkey[file, id] = j
    for (i = 2; i <= 3; i++) if (!is_text(val[j, list[i]])) report(file, at[j, list[i]], list[i] " は空でない文字列")
    t = unquote(val[j, "trigger.type"])
    for (key in has) {
        split(key, m, SUBSEP)
        if (m[1] == j && m[2] ~ /^trigger\./) {
            sub(/^trigger\./, "", m[2])
            if (t == "cron" && !allowed("type expression timezone", m[2])) report(file, at[j, "trigger." m[2]], "trigger の未対応の項目 " m[2])
            if ((t == "queue" || t == "event" || t == "after") && !allowed("type source", m[2])) report(file, at[j, "trigger." m[2]], "trigger の未対応の項目 " m[2])
            if (t == "manual" && m[2] != "type") report(file, at[j, "trigger." m[2]], "trigger の未対応の項目 " m[2])
        }
    }
    if (t == "cron") {
        if (!((j, "trigger.expression") in has) || !is_cron(val[j, "trigger.expression"]))
            report(file, at[j, "trigger"], "cron は有効な5フィールド式")
        if (!((j, "trigger.timezone") in has) || !(unquote(val[j, "trigger.timezone"]) in zone))
            report(file, at[j, "trigger"], "timezone は IANA タイムゾーン名（references/timezones.txt の一覧）")
    } else if (t == "queue" || t == "event" || t == "after") {
        if (!is_text(val[j, "trigger.source"])) report(file, at[j, "trigger"], "source は空でない文字列")
        else if (t == "after") add_dep(j, val[j, "trigger.source"], at[j, "trigger.source"])
    } else if (t != "manual") {
        report(file, at[j, "trigger"], "未対応の trigger.type")
    }
    split("inputs outputs targets effects completion concurrency", list, " ")
    for (i = 1; i <= 6; i++) if ((j, list[i]) in has && !is_text(val[j, list[i]])) report(file, at[j, list[i]], list[i] " は空でない文字列")
    if ((j, "timeout") in has && !is_duration(unquote(val[j, "timeout"]))) report(file, at[j, "timeout"], "timeout は正の単位付き時間")
    if ((j, "idempotent") in has && val[j, "idempotent"] !~ /^(true|false)$/) report(file, at[j, "idempotent"], "idempotent は真偽値")
    if ((j, "retry") in has) {
        if (val[j, "retry.maxAttempts"] !~ /^0*[1-9][0-9]*$/ || !is_duration(unquote(val[j, "retry.interval"])))
            report(file, at[j, "retry"], "retry は初回を含む正の maxAttempts と単位付き interval が必要")
    }
    for (key in has) {
        split(key, m, SUBSEP)
        if (m[1] == j && m[2] ~ /^retry\./ && !allowed("retry.maxAttempts retry.interval", m[2])) report(file, at[j, m[2]], "retry の未対応の項目 " substr(m[2], 7))
        if (m[1] == j && m[2] ~ /^failure\./) {
            if (!allowed("failure.notification failure.recovery failure.dataState", m[2])) report(file, at[j, m[2]], "failure の未対応の項目 " substr(m[2], 9))
            else if (!is_text(val[j, m[2]])) report(file, at[j, m[2]], "failure の各項目は空でない文字列")
        }
    }
    for (i = 1; i <= ndeps[j]; i++) {
        ref = deps[j, i]
        if (ref == "" || (ref in seenref)) report(file, depline[j, i], "dependsOn に空または重複した参照がある")
        seenref[ref] = 1
    }
}

# 依存の参照を `<パス>#<id>` にそろえる。
function target(j, ref) {
    return index(ref, "#") > 0 ? ref : jobfile[j] "#" ref
}

BEGIN {
    while ((getline z < zones) > 0) { sub(/\r$/, "", z); if (z !~ /^#/ && z != "") zone[z] = 1 }
    close(zones)
}

{ sub(/\r$/, ""); if ($0 != "") parse($0); files[++nfiles] = $0 }

END {
    for (i = 1; i <= nfiles; i++) check_file(files[i])
    for (j = 1; j <= njobs; j++) check_job(j)
    for (j = 1; j <= njobs; j++) key_of[jobfile[j] "#" ids[j]] = j
    for (j = 1; j <= njobs; j++) {
        for (i = 1; i <= ndeps[j]; i++) {
            t = target(j, deps[j, i])
            if (!(t in key_of)) report(jobfile[j], depline[j, i], "依存先がない: " t)
        }
    }
    # 循環を、各ジョブから深さ優先でたどって探す。
    for (j = 1; j <= njobs; j++) {
        for (k in visited) delete visited[k]
        sp = 0
        for (i = 1; i <= ndeps[j]; i++) { t = target(j, deps[j, i]); if (t in key_of) stack[++sp] = key_of[t] }
        while (sp > 0) {
            n = stack[sp--]
            if (n == j) { report(jobfile[j], jobline[j], "循環する依存"); break }
            if (n in visited) continue
            visited[n] = 1
            for (i = 1; i <= ndeps[n]; i++) { t = target(n, deps[n, i]); if (t in key_of) stack[++sp] = key_of[t] }
        }
    }
    exit problems > 0
}

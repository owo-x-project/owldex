# 比べる相手から変わった要件と、それを指すコードが変わったか、コードだけが変わった要件を出す。
# 標準入力に「<種類>\t<パス>」の行を受け取る。種類は changed、spec、oldspec、code、oldcode、maybesub。

function quote(s) {
    gsub(/'/, "'\\''", s)
    return "'" s "'"
}

# 比べる相手の版（old が 1）か、今の作業ツリーのファイルの次の行を、L に読む。
function next_line(path, old,    r) {
    if (old) r = (old_command(path) | getline L)
    else r = (getline L < path)
    if (r > 0) sub(/\r$/, "", L)
    return r > 0
}

function done(path, old) {
    if (old) close(old_command(path))
    else close(path)
}

function old_command(path) {
    return "git show " quote(ENVIRON["OWLDEX_LITE_BASE"] path)
}

function trim(s) {
    gsub(/^[ \t\n]+|[ \t\n]+$/, "", s)
    return s
}

# 要件の本文。文書を移しただけの違いを変更に数えないよう、xref の先のパスは比べない。
function keep(id, old, body,    out) {
    if (id == "") return
    sub(/(\n\[[^\n]*\])+[ \t\n]*$/, "", body)
    out = ""
    while (match(body, /xref:[^#[ \t\n]*#/)) {
        out = out substr(body, 1, RSTART - 1) "xref:#"
        body = substr(body, RSTART + RLENGTH)
    }
    body = trim(out body)
    if (old) old_body[id] = body
    else new_body[id] = body
}

function read_spec(path, old,    lineno, id, body, title, fence, i) {
    lineno = 0
    id = ""
    fence = ""
    while (next_line(path, old)) {
        lineno++
        if (L ~ /^(----+|\.\.\.\.+|\/\/\/\/+|\+\+\+\++|````*)[ \t]*$/) {
            if (fence == "") fence = L
            else if (fence == L) fence = ""
        } else if (fence == "") {
            if (L ~ /^\/\//) continue
            if (L ~ /^==+ /) {
                keep(id, old, body)
                id = ""
            } else if (L ~ /^\[\[[a-z0-9][a-z0-9.-]*\]\].*::([ \t]|$)/) {
                keep(id, old, body)
                i = index(L, "]]")
                id = substr(L, 3, i - 3)
                title = substr(L, i + 2)
                sub(/::([ \t].*)?$/, "", title)
                if (old) {
                    old_order[++old_n] = id
                    old_file[id] = path
                    old_title[id] = title
                } else {
                    order[++n] = id
                    at[id] = path ":" lineno ":1"
                    titles[id] = title
                }
                body = substr(L, i + 2)
                continue
            }
        }
        if (id != "") body = body "\n" L
    }
    keep(id, old, body)
    done(path, old)
}

# 範囲（続けて並んだ印と、次の印の前までの中身）を 1 つ閉じる。印の行は中身に含めない。
function close_span(old, state,    k) {
    if (m == 0) return
    body = trim(body)
    if (old) {
        known[body] = 1
        for (k = 1; k <= m; k++) {
            gone_n++
            gone_id[gone_n] = mark_id[k]
            gone_key[gone_n] = P SUBSEP mark_id[k] SUBSEP mark_kind[k]
            gone_body[gone_n] = mark_id[k] SUBSEP mark_kind[k] SUBSEP body
            gone_line[gone_n] = "  " P ": " mark_kind[k] " 印が消えた"
            before[gone_key[gone_n]]++
        }
    } else {
        if (state == "") state = (!(P in changed) || (body in known)) ? "変更なし" : "変更あり"
        for (k = 1; k <= m; k++) {
            code_n++
            code_id[code_n] = mark_id[k]
            code_state[code_n] = state
            code_line[code_n] = "  " mark_at[k] " " state
            if (state == "変更なし") same[mark_id[k]] = 1
            if (state == "変更あり") differs[mark_id[k]] = 1
            marked[mark_id[k]] = 1
            now[P SUBSEP mark_id[k] SUBSEP mark_kind[k]]++
            now_body[mark_id[k] SUBSEP mark_kind[k] SUBSEP body] = 1
        }
    }
    m = 0
    body = ""
}

function read_code(path, old, state,    lineno, rest, kind, id, col) {
    P = path
    m = 0
    body = ""
    lineno = 0
    while (next_line(path, old)) {
        lineno++
        rest = L
        id = ""
        if (match(rest, /^[ \t]*(\/\/+|#+|--+|;+|%+|'+|\/\*+|\*+|<!--|\(\*|\{-)[ \t]*owldex-(impl|test):[ \t]*/)) {
            kind = (substr(rest, 1, RLENGTH) ~ /owldex-impl:/) ? "impl" : "test"
            col = RLENGTH + 1
            rest = substr(rest, RLENGTH + 1)
            if (match(rest, /^[a-z0-9][a-z0-9.-]*/)) {
                id = substr(rest, 1, RLENGTH)
                sub(/[.-]+$/, "", id)
                rest = substr(rest, length(id) + 1)
                if (rest !~ /^[ \t]*(\*\/|-->|\*\)|-\})?[ \t]*$/) id = ""
            }
        }
        if (id == "") {
            if (m > 0) body = body "\n" L
            continue
        }
        if (trim(body) != "") close_span(old, state)
        m++
        mark_id[m] = id
        mark_kind[m] = kind
        mark_at[m] = path ":" lineno ":" col ": " kind
    }
    close_span(old, state)
    done(path, old)
}

# ファイルの中で減った印のうち、中身ごとほかのファイルに移ったものでなければ、消えたとする。
function find_gone(    k, key) {
    for (k = 1; k <= gone_n; k++) {
        key = gone_key[k]
        # 同じファイルの同じ印は、1 回だけ示す。
        if ((key in told) || before[key] <= now[key] + 0 || (gone_body[k] in now_body)) continue
        told[key] = 1
        code_n++
        code_id[code_n] = gone_id[k]
        code_state[code_n] = "印が消えた"
        code_line[code_n] = gone_line[k]
        differs[gone_id[k]] = 1
    }
}

function show_code(id, differing,    k) {
    for (k = 1; k <= code_n; k++) {
        if (code_id[k] != id) continue
        if (differing && code_state[k] != "変更あり" && code_state[k] != "印が消えた") continue
        print code_line[k]
    }
}

BEGIN { FS = "\t" }

{
    sub(/^\.\//, "", $2)
    if ($1 == "changed") changed[$2] = 1
    else {
        total++
        kind_of[total] = $1
        path_of[total] = $2
        if ($1 == "code") own[$2] = 1
    }
}

END {
    for (i = 1; i <= total; i++) {
        p = path_of[i]
        if (kind_of[i] == "spec") read_spec(p, 0)
        # 変わっていない文書は、今の中身をそのまま比べる相手の中身とする。
        if (kind_of[i] == "oldspec") {
            if (p in changed) read_spec(p, 1)
        }
        if (kind_of[i] == "oldcode" && (p in changed)) read_code(p, 1, "")
    }
    for (i = 1; i <= total; i++) {
        p = path_of[i]
        if (kind_of[i] == "code") read_code(p, 0, "")
        if (kind_of[i] == "maybesub" && !(p in own)) read_code(p, 0, "submodule の中なので比べられない")
    }

    find_gone()
    print "比べる相手: " ENVIRON["OWLDEX_LITE_LABEL"]
    print ""
    print "変わった要件"
    count = 0
    for (i = 1; i <= n; i++) {
        id = order[i]
        file = at[id]
        sub(/:[0-9]+:1$/, "", file)
        if (id in old_body) change = (old_body[id] == new_body[id]) ? "" : "変わった"
        else change = (file in changed) ? "増えた" : ""
        # 変わっていない文書にある要件は、比べる相手にもある。
        if (change == "") { quiet[id] = 1; continue }
        count++
        note = ""
        if (!(id in marked)) note = "（コードからの印なし）"
        else if (change == "変わった" && (id in same) && !(id in differs)) note = "（指しているコードに変更なし）"
        print at[id] ": " change " " id " " titles[id] note
        show_code(id, 0)
    }
    for (i = 1; i <= old_n; i++) {
        id = old_order[i]
        if (id in new_body) continue
        count++
        print old_file[id] ": 消えた " id " " old_title[id]
        show_code(id, 0)
    }
    if (count == 0) print "なし"
    print ""
    print "コードだけが変わった要件"
    count = 0
    for (i = 1; i <= n; i++) {
        id = order[i]
        if (!(id in quiet) || !(id in differs)) continue
        count++
        print at[id] ": " id " " titles[id]
        show_code(id, 1)
    }
    if (count == 0) print "なし"
}

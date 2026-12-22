# owldex-impl: lite.check
# DBML の定義（*.schema.dbml）を確かめる。
# 標準入力に、リポジトリの直下からの定義のパスを 1 行に 1 つずつ受け取る。
# 見つけた問題を `<パス>:<行>: error[invalid-definition]: <説明>` の形で標準出力に出す。

function report(file, line, message) {
    print file ":" line ": error[invalid-definition]: " message
    problems++
}

function trim(s) {
    sub(/^[ \t]+/, "", s)
    sub(/[ \t]+$/, "", s)
    return s
}

function unquote(s) {
    s = trim(s)
    if (s ~ /^".*"$/ || s ~ /^`.*`$/) s = substr(s, 2, length(s) - 2)
    return s
}

# 引用符の外の // からあとを除く。
function strip_comment(line,    i, ch, q) {
    q = ""
    for (i = 1; i <= length(line); i++) {
        ch = substr(line, i, 1)
        if (q == "" && (ch == "'" || ch == "\"" || ch == "`")) q = ch
        else if (q != "" && ch == q) q = ""
        else if (q == "" && substr(line, i, 2) == "//") break
    }
    return substr(line, 1, i - 1)
}

# 引用符の外の { と } の数の差。
function braces(line,    i, ch, q, n) {
    q = ""
    n = 0
    for (i = 1; i <= length(line); i++) {
        ch = substr(line, i, 1)
        if (q == "" && (ch == "'" || ch == "\"" || ch == "`")) q = ch
        else if (q != "" && ch == q) q = ""
        else if (q == "" && ch == "{") n++
        else if (q == "" && ch == "}") n--
    }
    return n
}

# 引用符と括弧の外の . で分ける。
function split_dots(s, parts,    i, ch, q, depth, n, cur) {
    n = 0
    cur = ""
    q = ""
    depth = 0
    for (i = 1; i <= length(s); i++) {
        ch = substr(s, i, 1)
        if (q == "" && (ch == "\"" || ch == "`")) q = ch
        else if (q != "" && ch == q) q = ""
        else if (q == "" && ch == "(") depth++
        else if (q == "" && ch == ")") depth--
        if (q == "" && depth == 0 && ch == ".") { parts[++n] = cur; cur = ""; continue }
        cur = cur ch
    }
    parts[++n] = cur
    return n
}

function qualify(name,    parts, n) {
    n = split_dots(name, parts)
    if (n >= 2) return unquote(parts[1]) "." unquote(parts[2])
    return "public." unquote(parts[1])
}

# 行の頭の識別子（引用符つきも）を取り出す。
function first_ident(s) {
    s = trim(s)
    if (match(s, /^"[^"]*"/) || match(s, /^`[^`]*`/)) return substr(s, 2, RLENGTH - 2)
    if (match(s, /^[^ \t\[{]+/)) return substr(s, 1, RLENGTH)
    return ""
}

function add_ref(file, line, endpoint) {
    nref++
    rfile[nref] = file
    rline[nref] = line
    rend[nref] = trim(endpoint)
}

# `a.b > c.d` の形から両端を集める。
function ref_pair(file, line, s,    op) {
    s = trim(s)
    sub(/\[.*$/, "", s)
    if (!match(s, /[ \t]*(<>|<|>|-)[ \t]*/)) return
    add_ref(file, line, substr(s, 1, RSTART - 1))
    add_ref(file, line, substr(s, RSTART + RLENGTH))
}

function check_endpoint(i,    parts, n, table, cols, c, nc, k, col) {
    n = split_dots(rend[i], parts)
    if (n < 2) {
        report(rfile[i], rline[i], "参照の先は <テーブル>.<列> で書く: " rend[i])
        return
    }
    cols = trim(parts[n])
    if (n == 2) {
        table = unquote(parts[1])
        if (table in alias) table = alias[table]
        else table = "public." table
    } else {
        table = unquote(parts[n - 2]) "." unquote(parts[n - 1])
    }
    if (!(table in tables)) {
        report(rfile[i], rline[i], "テーブル " table " がない")
        return
    }
    if (cols ~ /^\(.*\)$/) cols = substr(cols, 2, length(cols) - 2)
    nc = split(cols, c, ",")
    for (k = 1; k <= nc; k++) {
        col = unquote(c[k])
        if (!((table SUBSEP col) in columns)) report(rfile[i], rline[i], "列 " table "." col " がない")
    }
}

function check(file,    line, lineno, depth, d, d2, i, table, s, name, projects, inref, multiline, rest) {
    split("", tables); split("", columns); split("", alias)
    nref = 0
    depth = 0
    table = ""
    projects = 0
    inref = 0
    multiline = 0
    lineno = 0
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        # ''' で囲んだ複数行の文字列は読み飛ばす
        if (multiline) {
            if (line ~ /'''/) multiline = 0
            continue
        }
        if (gsub(/'''/, "'''", line) % 2 == 1) {
            multiline = 1
            sub(/'''.*$/, "", line)
        }
        s = trim(strip_comment(line))
        if (s == "") continue
        d = braces(s)
        if (depth == 0) {
            if (s ~ /^[Pp]roject([ \t]|\{)/) {
                if (++projects == 2) report(file, lineno, "複数の Project は別ファイルに分ける")
            } else if (s ~ /^[Tt]able[ \t]/) {
                rest = trim(substr(s, 6))
                sub(/[ \t]*[\[{].*$/, "", rest)
                name = rest
                sub(/[ \t]+[Aa][Ss][ \t]+.*$/, "", name)
                table = qualify(name)
                if (table in tables) report(file, lineno, "テーブル " table " が重なっている")
                tables[table] = lineno
                if (match(rest, /[ \t][Aa][Ss][ \t]+/)) alias[unquote(substr(rest, RSTART + RLENGTH))] = table
            } else if (s ~ /^[Rr]ef([ \t]|:|\{)/) {
                rest = s
                sub(/^[Rr]ef[^:{]*/, "", rest)
                if (rest ~ /^:/) ref_pair(file, lineno, substr(rest, 2))
                else if (rest ~ /^\{/) {
                    rest = trim(substr(rest, 2))
                    sub(/\}[ \t]*$/, "", rest)
                    if (rest != "") ref_pair(file, lineno, rest)
                    else inref = 1
                }
            }
        } else if (inref && depth == 1) {
            if (s !~ /^\}/) ref_pair(file, lineno, s)
        } else if (table != "" && depth == 1 && s !~ /^(\}|[Nn]ote[ \t]*[:{]|[Ii]ndexes[ \t]*\{)/) {
            name = first_ident(s)
            if (name != "") {
                if ((table SUBSEP name) in columns) report(file, lineno, "列 " table "." name " が重なっている")
                columns[table, name] = lineno
                if (match(s, /\[.*\]/)) {
                    rest = substr(s, RSTART + 1, RLENGTH - 2)
                    while (match(rest, /ref[ \t]*:[ \t]*(<>|<|>|-)[ \t]*[^,\]]+/)) {
                        d2 = substr(rest, RSTART, RLENGTH)
                        sub(/^ref[ \t]*:[ \t]*(<>|<|>|-)[ \t]*/, "", d2)
                        add_ref(file, lineno, d2)
                        rest = substr(rest, RSTART + RLENGTH)
                    }
                }
            }
        }
        depth += d
        if (depth <= 0) {
            if (depth < 0) report(file, lineno, "{ と } の数が合わない")
            depth = 0
            table = ""
            inref = 0
        }
    }
    close(file)
    if (depth != 0) report(file, lineno, "{ と } の数が合わない")
    for (i = 1; i <= nref; i++) check_endpoint(i)
}

{ sub(/\r$/, ""); if ($0 != "") check($0) }

END { exit problems > 0 }

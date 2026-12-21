# YAML と JSON の定義を、JSON Pointer のパスごとの節に平らにする。
# 検査の awk と一緒に `awk -f tree.awk -f check.awk` で読む。
# owldex-lite-api と owldex-lite-events で同じ中身を持つ。
#
# 読んだ結果:
#   node[p]       節が書かれた行。ルートは ""、子は "<親>/<名前>"（名前の ~ は ~0、/ は ~1）
#   kind[p]       "map"、"seq"、"scalar" のどれか
#   value[p]      スカラーの値（引用符を外したもの）
#   nchild[p]     子の数。child[p, i] が i 番目（1 から）の子の名前
#   nref          $ref の数。ref[i] が参照先、refline[i] が行
# YAML は、ブロックの形と、入れ子のない簡単なフローの形（[a, b] と {a: b}）だけを読む。

function tree_reset() {
    split("", node); split("", kind); split("", value)
    split("", nchild); split("", child); split("", seqn)
    split("", ref); split("", refline)
    nref = 0
    node[""] = 1
    kind[""] = "map"
}

function esc(s) {
    gsub(/~/, "~0", s)
    gsub(/\//, "~1", s)
    return s
}

function trim(s) {
    sub(/^[ \t]+/, "", s)
    sub(/[ \t]+$/, "", s)
    return s
}

function unquote(s) {
    s = trim(s)
    if (s ~ /^'.*'$/) {
        s = substr(s, 2, length(s) - 2)
        gsub(/''/, "'", s)
    } else if (s ~ /^".*"$/) {
        s = substr(s, 2, length(s) - 2)
        gsub(/\\"/, "\"", s)
        gsub(/\\\\/, "\\", s)
    }
    return s
}

function add(parent, name, line,    p) {
    p = parent "/" esc(name)
    if (!(p in node)) {
        node[p] = line
        nchild[parent]++
        child[parent, nchild[parent]] = name
    }
    return p
}

function add_ref(target, line) {
    ref[++nref] = target
    refline[nref] = line
}

# 引用符の外の ` #` からあとを除く。
function strip_comment(c,    i, ch, q, out) {
    q = ""
    for (i = 1; i <= length(c); i++) {
        ch = substr(c, i, 1)
        if (q == "" && (ch == "'" || ch == "\"")) q = ch
        else if (q != "" && ch == q) q = ""
        else if (q == "" && ch == "#" && (i == 1 || substr(c, i - 1, 1) ~ /[ \t]/)) break
    }
    return trim(substr(c, 1, i - 1))
}

# `キー: 値` の行なら KEY と REST に分けて 1 を返す。
function key_of(c,    rest) {
    KEY = ""
    REST = ""
    if (c ~ /^"/) {
        if (!match(c, /^"([^"\\]|\\.)*"/)) return 0
        KEY = unquote(substr(c, 1, RLENGTH))
        rest = substr(c, RLENGTH + 1)
    } else if (c ~ /^'/) {
        if (!match(c, /^'([^']|'')*'/)) return 0
        KEY = unquote(substr(c, 1, RLENGTH))
        rest = substr(c, RLENGTH + 1)
    } else if (c ~ /^[[{]/) {
        return 0
    } else {
        if (!match(c, /:([ \t]|$)/)) return 0
        KEY = trim(substr(c, 1, RSTART - 1))
        rest = substr(c, RSTART)
    }
    if (rest !~ /^[ \t]*:([ \t]|$)/) return 0
    sub(/^[ \t]*:[ \t]*/, "", rest)
    REST = rest
    return 1
}

# 入れ子のないフローの形を子に分ける。入れ子があれば、中の $ref だけを拾う。
function set_flow(p, v, line,    body, n, parts, i, k, r) {
    body = substr(v, 2, length(v) - 2)
    if (body ~ /[][{}]/) {
        kind[p] = (v ~ /^\[/) ? "seq" : "map"
        r = v
        while (match(r, /\$ref["']?[ \t]*:[ \t]*["']?[^"' ,}\]]+/)) {
            k = substr(r, RSTART, RLENGTH)
            sub(/^\$ref["']?[ \t]*:[ \t]*["']?/, "", k)
            add_ref(k, line)
            r = substr(r, RSTART + RLENGTH)
        }
        return
    }
    n = (trim(body) == "") ? 0 : split(body, parts, ",")
    if (v ~ /^\[/) {
        kind[p] = "seq"
        for (i = 1; i <= n; i++) {
            k = add(p, seqn[p]++, line)
            kind[k] = "scalar"
            value[k] = unquote(parts[i])
        }
    } else {
        kind[p] = "map"
        for (i = 1; i <= n; i++) {
            if (!key_of(trim(parts[i]))) continue
            k = add(p, KEY, line)
            kind[k] = "scalar"
            value[k] = unquote(REST)
            if (KEY == "$ref") add_ref(value[k], line)
        }
    }
}

function set_scalar(p, v, line) {
    v = trim(v)
    if (v ~ /^\[.*\]$/ || v ~ /^\{.*\}$/) {
        set_flow(p, v, line)
        return
    }
    kind[p] = "scalar"
    value[p] = unquote(v)
}

function parse_yaml(file,    line, lineno, top, ind, pth, isitem, block, n, c, parent, p, rest) {
    tree_reset()
    lineno = 0
    top = 0
    ind[0] = -1
    pth[0] = ""
    isitem[0] = 0
    block = -1
    while ((getline line < file) > 0) {
        lineno++
        sub(/\r$/, "", line)
        if (block >= 0) {
            if (line ~ /^[ \t]*$/) continue
            match(line, /^ */)
            if (RLENGTH > block) continue
            block = -1
        }
        if (line ~ /^[ \t]*(#.*)?$/ || line ~ /^(---|\.\.\.)([ \t]|$)/) continue
        match(line, /^ */)
        n = RLENGTH
        c = strip_comment(substr(line, n + 1))
        while (c ~ /^-([ \t]|$)/) {
            while (top > 0 && (ind[top] > n || (ind[top] == n && isitem[top]))) top--
            parent = pth[top]
            kind[parent] = "seq"
            p = add(parent, seqn[parent]++, lineno)
            top++
            ind[top] = n
            pth[top] = p
            isitem[top] = 1
            rest = substr(c, 2)
            match(rest, /^[ \t]*/)
            n = n + 1 + RLENGTH
            c = substr(rest, RLENGTH + 1)
        }
        if (c == "") continue
        if (key_of(c)) {
            while (top > 0 && ind[top] >= n) top--
            parent = pth[top]
            kind[parent] = "map"
            p = add(parent, KEY, lineno)
            if (REST == "") {
                top++
                ind[top] = n
                pth[top] = p
                isitem[top] = 0
            } else if (REST ~ /^[|>]/) {
                kind[p] = "scalar"
                value[p] = ""
                block = n
            } else {
                set_scalar(p, REST, lineno)
                if (KEY == "$ref") add_ref(value[p], lineno)
            }
        } else if (top > 0 && isitem[top] && ind[top] < n) {
            set_scalar(pth[top], c, lineno)
        }
    }
    close(file)
}

function json_value(d, k, v, line,    p, name) {
    if (jtype[d] == "obj") {
        name = jkey[d]
        jhaskey[d] = 0
    } else if (jtype[d] == "arr") {
        name = seqn[jpath[d]]++
    } else {
        kind[""] = k
        return ""
    }
    p = add(jpath[d], name, line)
    kind[p] = k
    if (k == "scalar") {
        value[p] = v
        if (name == "$ref") add_ref(v, line)
    }
    return p
}

function parse_json(file,    s, line, n, i, ch, lineno, d, j, str, lit, p) {
    tree_reset()
    s = ""
    while ((getline line < file) > 0) s = s line "\n"
    close(file)
    n = length(s)
    lineno = 1
    d = 0
    jtype[0] = "top"
    jpath[0] = ""
    for (i = 1; i <= n; ) {
        ch = substr(s, i, 1)
        if (ch == "\n") { lineno++; i++; continue }
        if (ch ~ /[ \t\r,:]/) { i++; continue }
        if (ch == "\"") {
            str = ""
            for (j = i + 1; j <= n; j++) {
                ch = substr(s, j, 1)
                if (ch == "\\") { str = str substr(s, j + 1, 1); j++; continue }
                if (ch == "\"") break
                str = str ch
            }
            i = j + 1
            if (jtype[d] == "obj" && !jhaskey[d]) {
                jkey[d] = str
                jhaskey[d] = 1
            } else {
                json_value(d, "scalar", str, lineno)
            }
            continue
        }
        if (ch == "{" || ch == "[") {
            p = json_value(d, ch == "{" ? "map" : "seq", "", lineno)
            d++
            jtype[d] = (ch == "{") ? "obj" : "arr"
            jpath[d] = p
            jhaskey[d] = 0
            i++
            continue
        }
        if (ch == "}" || ch == "]") { if (d > 0) d--; i++; continue }
        match(substr(s, i), /^[^ \t\r\n,:\]}]+/)
        lit = substr(s, i, RLENGTH)
        i += RLENGTH
        json_value(d, "scalar", lit, lineno)
    }
}

function parse_tree(file) {
    if (file ~ /\.json$/) parse_json(file)
    else parse_yaml(file)
}

# $ref をたどった先の節。たどれなければ元の節。
function resolve(p,    k, r) {
    for (k = 0; k < 32 && ((p "/$ref") in node); k++) {
        r = value[p "/$ref"]
        if (r !~ /^#/ || !(substr(r, 2) in node)) break
        p = substr(r, 2)
    }
    return p
}

function at(p) {
    return (p in node) ? node[p] : 1
}

function blank(p) {
    return !(p in node) || kind[p] != "scalar" || trim(value[p]) == ""
}

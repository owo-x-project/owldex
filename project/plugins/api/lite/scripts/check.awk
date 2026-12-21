# owldex-impl: lite.check
# OpenAPI の定義（*.openapi.yaml、*.openapi.json）を確かめる。tree.awk と一緒に読む。
# 標準入力に、リポジトリの直下からの定義のパスを 1 行に 1 つずつ受け取る。
# 見つけた問題を `<パス>:<行>: error[invalid-definition]: <説明>` の形で標準出力に出す。

function report(file, line, message) {
    print file ":" line ": error[invalid-definition]: " message
    problems++
}

function check_refs(file,    i, r) {
    for (i = 1; i <= nref; i++) {
        r = ref[i]
        if (r !~ /^#/) report(file, refline[i], "文書外の $ref は未対応: " r)
        else if (!(substr(r, 2) in node)) report(file, refline[i], "参照先がない: " r)
    }
}

function is_method(m) {
    return m ~ /^(get|put|post|delete|options|head|patch|trace)$/
}

# Path Item と操作の parameters を読み、path パラメータの名前を havepath に集める。
function parameters(file, list, label,    i, e, in_, name, seen) {
    if (!(list in node)) return
    list = resolve(list)
    if (kind[list] != "seq") {
        report(file, at(list), label ": parameters は配列で書く")
        return
    }
    split("", seen)
    for (i = 1; i <= nchild[list]; i++) {
        e = resolve(list "/" child[list, i])
        in_ = value[e "/in"]
        name = value[e "/name"]
        if (in_ == "" || name == "" || ((in_ SUBSEP name) in seen)) {
            report(file, at(list "/" child[list, i]), label ": パラメータが不正または重複")
            continue
        }
        seen[in_, name] = 1
        if (in_ == "path") {
            if (value[e "/required"] != "true") {
                report(file, at(list "/" child[list, i]), label ": path パラメータは必須")
            }
            havepath[name] = 1
        }
    }
}

function operation(file, path, item, method,    op, label, id, rp, i, s, rs, rest, name) {
    op = resolve(item "/" method)
    label = method " " path
    if (kind[op] != "map") {
        report(file, at(item "/" method), label ": 操作はオブジェクトで書く")
        return
    }
    if ((op "/callbacks") in node) report(file, at(op "/callbacks"), label ": callbacks は未対応")
    id = value[op "/operationId"]
    if (id != "") {
        if (id in ids) report(file, at(op "/operationId"), "operationId が重複している: " id)
        ids[id] = 1
    }
    rp = resolve(op "/responses")
    if (!(rp in node) || nchild[rp] == 0) {
        report(file, at(item "/" method), label ": responses がない")
    } else {
        for (i = 1; i <= nchild[rp]; i++) {
            s = child[rp, i]
            if (s ~ /^x-/) continue
            rs = resolve(rp "/" esc(s))
            # たどれない参照は check_refs が示す
            if ((rs "/$ref") in node) continue
            if (blank(rs "/description")) report(file, at(rp "/" esc(s)), label ": " s " の description がない")
        }
    }
    split("", havepath)
    parameters(file, item "/parameters", label)
    parameters(file, op "/parameters", label)
    rest = path
    while (match(rest, /\{[^}]+\}/)) {
        name = substr(rest, RSTART + 1, RLENGTH - 2)
        if (!(name in havepath)) report(file, at(item "/" method), label ": path パラメータ " name " がない")
        rest = substr(rest, RSTART + RLENGTH)
    }
}

function check(file,    version, paths, i, name, item, j, m) {
    parse_tree(file)
    split("", ids)
    version = value["/openapi"]
    if (version !~ /^3\.[01]\.[0-9]+$/) {
        report(file, at("/openapi"), "対応していない OpenAPI の版: " version)
        return
    }
    if (blank("/info/title") || blank("/info/version")) {
        report(file, at("/info"), "info.title と info.version が必要")
    }
    if ("/webhooks" in node) report(file, at("/webhooks"), "webhooks は未対応")
    check_refs(file)
    paths = "/paths"
    if (!(paths in node)) {
        if (!(version ~ /^3\.1/ && ("/components" in node))) report(file, 1, "paths がない")
        return
    }
    if (kind[paths] != "map") {
        report(file, at(paths), "paths はオブジェクトで書く")
        return
    }
    for (i = 1; i <= nchild[paths]; i++) {
        name = child[paths, i]
        if (name ~ /^x-/) continue
        if (name !~ /^\//) {
            report(file, at(paths "/" esc(name)), "API パスが / で始まっていない: " name)
            continue
        }
        item = resolve(paths "/" esc(name))
        for (j = 1; j <= nchild[item]; j++) {
            m = child[item, j]
            if (is_method(m)) operation(file, name, item, m)
            else if (m !~ /^(summary|description|servers|parameters|\$ref)$/ && m !~ /^x-/) {
                report(file, at(item "/" esc(m)), "未対応の Path Item の項目: " m)
            }
        }
    }
}

{ sub(/\r$/, ""); if ($0 != "") check($0) }

END { exit problems > 0 }

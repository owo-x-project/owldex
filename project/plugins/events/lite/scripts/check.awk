# owldex-impl: lite.check
# AsyncAPI の定義（*.asyncapi.yaml、*.asyncapi.json）と内部イベントの定義（*.events.yaml）を確かめる。
# tree.awk と一緒に読む。標準入力に、リポジトリの直下からの定義のパスを 1 行に 1 つずつ受け取る。
# 見つけた問題を `<パス>:<行>: error[contract]: <説明>` の形で標準出力に出す。

function report(file, line, message) {
    print file ":" line ": error[contract]: " message
    problems++
}

function check_refs(file,    i, r) {
    for (i = 1; i <= nref; i++) {
        r = ref[i]
        if (r !~ /^#/) report(file, refline[i], "外部参照には対応していない: " r)
        else if (!(substr(r, 2) in node)) report(file, refline[i], "参照先がない: " substr(r, 2))
    }
}

# 空でない文字列でなければ示し、0 を返す。
function required(file, p, key, label) {
    if (blank(p "/" key)) {
        report(file, at(p), label key " は空でない文字列にする")
        return 0
    }
    return 1
}

function messaging(file,    version, ops, channels, i, id, op, action, cr, tok, ch, msgs, sel, j, r, key, seen, k, m) {
    version = value["/asyncapi"]
    if (version != "3.0.0" && version != "3.1.0") {
        report(file, at("/asyncapi"), "対応する AsyncAPI は 3.0.0 と 3.1.0")
        return
    }
    required(file, "/info", "title", "info.")
    required(file, "/info", "version", "info.")
    ops = "/operations"
    channels = "/channels"
    if (!(ops in node)) {
        if (nchild[channels] > 0) report(file, at(channels), "チャネルだけの定義は未対応。送受信操作を確認する")
        return
    }
    if (kind[ops] != "map") { report(file, at(ops), "operations はオブジェクトにする"); return }
    if (kind[channels] != "map") { report(file, at(channels), "channels はオブジェクトにする"); return }
    for (i = 1; i <= nchild[ops]; i++) {
        id = child[ops, i]
        op = resolve(ops "/" esc(id))
        if ((op "/traits") in node || (op "/reply") in node) {
            report(file, at(op), id ": 操作の traits と reply は未対応")
        }
        action = value[op "/action"]
        if (action != "send" && action != "receive") {
            report(file, at(op), id ": action は send または receive にする")
        }
        cr = value[op "/channel/$ref"]
        tok = cr
        if (!sub(/^#\/channels\//, "", tok) || tok ~ /\// || !(("/channels/" tok) in node)) {
            report(file, at(op "/channel"), id ": channel はルートの channels を参照する")
            continue
        }
        ch = resolve("/channels/" tok)
        msgs = ch "/messages"
        if (kind[msgs] != "map") {
            report(file, at(ch), id ": channel.messages がない")
            continue
        }
        split("", seen)
        sel = op "/messages"
        if (sel in node) {
            if (kind[sel] != "seq") { report(file, at(sel), id ": messages は配列にする"); continue }
            for (j = 1; j <= nchild[sel]; j++) {
                r = value[sel "/" child[sel, j] "/$ref"]
                key = r
                if (substr(key, 1, length(cr "/messages/")) != cr "/messages/") key = ""
                else key = substr(key, length(cr "/messages/") + 1)
                if (key == "" || !((msgs "/" key) in node)) {
                    report(file, at(sel "/" child[sel, j]), id ": チャネルのメッセージを参照する")
                    continue
                }
                if (key in seen) report(file, at(sel "/" child[sel, j]), id ": メッセージが重複している")
                seen[key] = 1
            }
        } else {
            for (j = 1; j <= nchild[msgs]; j++) seen[esc(child[msgs, j])] = 1
        }
        for (k in seen) {
            m = resolve(msgs "/" k)
            if ((m "/$ref") in node) continue
            if (kind[m] != "map") report(file, at(m), id ": メッセージがオブジェクトでない")
            else if ((m "/traits") in node) report(file, at(m "/traits"), id "/" k ": メッセージの traits は未対応")
        }
    }
}

function internal(file,    i, events, e, j, name, emitter, label, l, seen, listeners, v, k, p) {
    for (i = 1; i <= nchild[""]; i++) {
        if (child["", i] != "version" && child["", i] != "events") {
            report(file, at("/" esc(child["", i])), "内部イベントのルートには version と events を書く")
        }
    }
    if (!("/version" in node) || !("/events" in node)) {
        report(file, 1, "内部イベントのルートには version と events を書く")
        return
    }
    if (value["/version"] != "1") report(file, at("/version"), "内部イベントの version は 1 にする")
    events = "/events"
    if (kind[events] != "seq") { report(file, at(events), "events は配列にする"); return }
    split("", seen)
    for (i = 1; i <= nchild[events]; i++) {
        e = events "/" child[events, i]
        name = value[e "/name"]
        label = (name == "" ? "" : name ": ")
        k = required(file, e, "name", "")
        if (required(file, e, "emitter", "") && k) {
            emitter = value[e "/emitter"]
            if ((emitter SUBSEP name) in seen) report(file, at(e), "イベントが重複している: " emitter "/" name)
            seen[emitter, name] = 1
        }
        required(file, e, "summary", label)
        required(file, e, "trigger", label)
        if (required(file, e, "delivery", label)) {
            v = value[e "/delivery"]
            if (v != "synchronous" && v != "asynchronous" && v != "unknown") {
                report(file, at(e "/delivery"), "不明な delivery: " v)
            }
        }
        l = e "/listeners"
        if (kind[l] != "seq") {
            report(file, at(e), label "listeners は配列にする")
        } else {
            split("", listeners)
            for (j = 1; j <= nchild[l]; j++) {
                p = l "/" child[l, j]
                if (blank(p)) { report(file, at(p), label "listeners の要素は文字列にする"); continue }
                if (value[p] in listeners) report(file, at(p), label "listeners の受信先が重複している")
                listeners[value[p]] = 1
            }
            if (nchild[l] == 0 && blank(e "/description")) {
                report(file, at(e), label "受信者が不特定の場合は description に契約を書く")
            }
        }
        p = e "/payload"
        if (!(kind[p] == "map" || (kind[p] == "scalar" && value[p] ~ /^(true|false)$/))) {
            report(file, at(e), label "payload は JSON Schema にする")
        }
        for (k = 1; k <= 2; k++) {
            v = (k == 1) ? "cancelable" : "bubbles"
            p = e "/" v
            if ((p in node) && !(kind[p] == "scalar" && value[p] ~ /^(true|false)$/)) report(file, at(p), label v " は真偽値にする")
        }
        for (k = 1; k <= 2; k++) {
            v = (k == 1) ? "ordering" : "description"
            p = e "/" v
            if ((p in node) && kind[p] != "scalar") report(file, at(p), label v " は文字列にする")
        }
        for (j = 1; j <= nchild[e]; j++) {
            if (child[e, j] !~ /^(name|summary|emitter|listeners|trigger|payload|delivery|cancelable|bubbles|ordering|description)$/) {
                report(file, at(e "/" esc(child[e, j])), "未対応のイベント項目: " name)
            }
        }
    }
}

function check(file,    asyncapi) {
    parse_tree(file)
    asyncapi = ("/asyncapi" in node)
    if (asyncapi != (file !~ /\.events\.ya?ml$/)) {
        report(file, 1, "ファイルの種類と定義が一致しない")
        return
    }
    check_refs(file)
    if (asyncapi) messaging(file)
    else internal(file)
}

{ sub(/\r$/, ""); if ($0 != "") check($0) }

END { exit problems > 0 }

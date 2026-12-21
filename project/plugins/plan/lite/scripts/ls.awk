# 標準入力に、ファイル名の順に並べた docs/plans/<担当>/phase-*.md のパスを受け取り、早見表を出す。
# 着手できるのは、担当の中で最も早く、--after- で待つフェーズがもうないもの。形の違うファイル名は載せない。

function title(path,    line, t) {
    t = ""
    while ((getline line < path) > 0) {
        sub(/\r$/, "", line)
        if (line ~ /^# /) { t = substr(line, 3); break }
    }
    close(path)
    return t
}

{
    sub(/\r$/, "")
    path = $0
    n = split(path, parts, "/")
    who = parts[3]
    file = parts[4]
    stem = file
    sub(/\.md$/, "", stem)
    after = ""
    at = index(stem, "--after-")
    if (at > 0) {
        after = substr(stem, at + 8)
        stem = substr(stem, 1, at - 1)
    }
    if (stem !~ /^phase-[0-9]+[a-z]*-(auto|discussion|review)-[a-z0-9]+(-[a-z0-9]+)*$/) next
    rest = substr(stem, 7)
    number = rest
    sub(/-.*/, "", number)
    rest = substr(rest, length(number) + 2)
    kind = rest
    sub(/-.*/, "", kind)
    content = substr(rest, length(kind) + 2)
    if (!(who in seen)) { seen[who] = 1; order[++owners] = who }
    k = ++count[who]
    num[who, k] = number
    kinds[who, k] = kind
    t = title(path)
    titles[who, k] = (t != "" ? t : content)
    afters[who, k] = after
    exists[who, number] = 1
}

END {
    if (owners == 0) { print "作業計画のフェーズはない"; exit 0 }
    for (o = 1; o <= owners; o++) {
        who = order[o]
        if (o > 1) print ""
        print "## " who
        print ""
        print "| 番号 | 種類 | 内容 | 状態 | 待つもの |"
        print "|---|---|---|---|---|"
        for (k = 1; k <= count[who]; k++) {
            waits = ""
            if (k > 1) waits = num[who, k - 1]
            m = split(afters[who, k], items, "+")
            for (i = 1; i <= m; i++) {
                item = items[i]
                # 担当の名前はハイフンを含みうるので、番号は最後のハイフンの後ろ。
                if (!match(item, /-[0-9]+[a-z]*$/)) continue
                w = substr(item, 1, RSTART - 1)
                x = substr(item, RSTART + 1)
                if (w != who && ((w SUBSEP x) in exists)) waits = waits (waits != "" ? ", " : "") w "-" x
            }
            print "| " num[who, k] " | " kinds[who, k] " | " titles[who, k] " | " (waits == "" ? "着手できる" : "待ち") " | " waits " |"
        }
    }
}

# owldex-impl: lite.check
# 構成の文書に要る図を確かめる。すべての architecture.adoc に component、ルートの architecture.adoc に context。
# 標準入力に、リポジトリの直下からの architecture.adoc のパスを 1 行に 1 つずつ受け取る。

function has(file, kind,    line, fence, found, rest) {
    fence = ""
    found = 0
    while ((getline line < file) > 0) {
        sub(/\r$/, "", line)
        if (line ~ /^(----+|\.\.\.\.+|\/\/\/\/+|````*)[ \t]*$/) {
            if (fence == "") fence = line
            else if (line == fence) fence = ""
            continue
        }
        if (fence != "" || line ~ /^\/\//) continue
        rest = line
        gsub(/`[^`]*`/, "", rest)
        if (rest ~ ("image::?[^[ \t]*\\." kind "\\.(svg|d2)\\[")) found = 1
    }
    close(file)
    return found
}

{
    sub(/\r$/, "")
    if ($0 == "") next
    if (!has($0, "component")) {
        print $0 ":1: error[missing-diagram]: 構成要素とその依存の関係を描く component の図を、`<名前>.component.d2` に書き、SVG にして image:: で指す"
        problems++
    }
    if ($0 == "docs/specs/architecture.adoc" && !has($0, "context")) {
        print $0 ":1: error[missing-diagram]: システムと外部（利用者、外部のサービス）との関係を描く context の図を、`<名前>.context.d2` に書き、SVG にして image:: で指す"
        problems++
    }
}

END { exit problems > 0 }

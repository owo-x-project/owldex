package d2doc

import (
	"context"
	"errors"
	"path"
	"strings"
)

// Rules は検査の規則の名前と説明。
var Rules = [][2]string{
	{"invalid-diagram", "D2 のファイルを図に描けること（構文の誤り、読めない取り込みや画像がないこと）"},
	{"d2-warning", "D2 が警告する書き方（古い書き方など）がないこと"},
	{"missing-diagram", "構成の文書に要る図があること（すべての architecture.adoc に component、ルートの architecture.adoc に context）"},
}

// Finding は検査の結果の 1 つ。
type Finding struct {
	Path       string
	Line       int
	Column     int
	Suggestion bool
	Rule       string
	Message    string
}

// owldex-impl: plugins.diagram.naming
// IsDiagram は、worktree の直下からのパス p が、正本の中の `<名前>.<図の種類>.d2` かを返す。
func IsDiagram(p string) bool {
	if !strings.HasPrefix(p, "docs/specs/") {
		return false
	}
	name := path.Base(p)
	for _, k := range Kinds {
		if base, ok := strings.CutSuffix(name, "."+k+".d2"); ok && base != "" {
			return true
		}
	}
	return false
}

// ImageRef は、正本の文書が image:: で指した付随ファイル。
type ImageRef struct {
	// 文書のパス（worktree の直下から）
	Document string
	// 指した先のパス（worktree の直下から）。解決できなければ空
	Target string
}

// Check は、D2 のファイル diagrams を描いて誤りを集め、構成の文書 documents に足りない図を提案する。
func Check(ctx context.Context, files Files, diagrams, documents []string, images []ImageRef) []Finding {
	var out []Finding
	for _, d := range diagrams {
		_, warnings, err := Compile(ctx, files, d)
		if err != nil {
			out = append(out, findings(d, err)...)
		}
		for _, w := range warnings {
			out = append(out, Finding{
				Path:       w.Path,
				Line:       w.Line,
				Column:     w.Column,
				Suggestion: true,
				Rule:       "d2-warning",
				Message:    imported(d, w),
			})
		}
	}
	return append(out, Suggest(documents, images)...)
}

func findings(diagram string, err error) []Finding {
	var e *Error
	if !errors.As(err, &e) {
		return []Finding{{Path: diagram, Line: 1, Column: 1, Rule: "invalid-diagram", Message: err.Error()}}
	}
	out := make([]Finding, len(e.Problems))
	for i, p := range e.Problems {
		out[i] = Finding{Path: p.Path, Line: p.Line, Column: p.Column, Rule: "invalid-diagram", Message: imported(diagram, p)}
	}
	return out
}

// imported は、取り込んだファイルの中の問題に、どの図が取り込んだかを添える。
func imported(diagram string, p Problem) string {
	if p.Path != diagram {
		return p.Message + "（" + diagram + " が取り込む）"
	}
	return p.Message
}

// owldex-impl: plugins.diagram.suggest
// Suggest は、architecture.adoc が image:: で指していない図の種類を提案する。
func Suggest(documents []string, images []ImageRef) []Finding {
	var out []Finding
	for _, doc := range documents {
		if path.Base(doc) != "architecture.adoc" || !strings.HasPrefix(doc, "docs/specs/") {
			continue
		}
		want := []string{"component"}
		if doc == "docs/specs/architecture.adoc" {
			want = []string{"context", "component"}
		}
		for _, kind := range want {
			if hasKind(doc, kind, images) {
				continue
			}
			out = append(out, Finding{
				Path:       doc,
				Line:       1,
				Column:     1,
				Suggestion: true,
				Rule:       "missing-diagram",
				Message:    kindMessage[kind],
			})
		}
	}
	return out
}

var kindMessage = map[string]string{
	"context":   "システムと外部（利用者、外部のサービス）との関係を描く context の図を、`<名前>.context.d2` に書いて image:: で指す",
	"component": "構成要素とその依存の関係を描く component の図を、`<名前>.component.d2` に書いて image:: で指す",
}

func hasKind(doc, kind string, images []ImageRef) bool {
	for _, im := range images {
		if im.Document == doc && strings.HasSuffix(im.Target, "."+kind+".d2") {
			return true
		}
	}
	return false
}

// OutputFile は書き出す 1 つのファイル。
type OutputFile struct {
	Path string
	Data []byte
}

// owldex-impl: plugins.diagram.export
// Export は D2 のファイルを 1 つずつ SVG にし、docs/specs/ からのパスのまま `<名前>.<図の種類>.svg` として返す。
// 描けない図が 1 つでもあれば、すべての誤りを集めて返す。
func Export(ctx context.Context, files Files, diagrams []string) ([]OutputFile, error) {
	var out []OutputFile
	all := &Error{}
	for _, d := range diagrams {
		svg, err := Render(ctx, files, d)
		if err != nil {
			var e *Error
			if errors.As(err, &e) {
				all.Problems = append(all.Problems, e.Problems...)
			} else {
				all.Problems = append(all.Problems, Problem{Path: d, Line: 1, Column: 1, Message: err.Error()})
			}
			continue
		}
		rel := strings.TrimSuffix(strings.TrimPrefix(d, "docs/specs/"), ".d2") + ".svg"
		out = append(out, OutputFile{Path: rel, Data: svg})
	}
	if len(all.Problems) > 0 {
		return nil, all
	}
	return out, nil
}

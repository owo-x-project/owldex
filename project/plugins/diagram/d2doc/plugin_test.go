package d2doc

import (
	"context"
	"reflect"
	"testing"
)

func TestD2_の警告は文字の数で数えた桁を添えて提案にする(t *testing.T) {
	files := memFiles{"docs/specs/a/door.state.d2": "vars: {\n  d2-config: {\n    dark-theme-id: 201\n  }\n}\n開 -> 閉\n"}
	got := Check(context.Background(), files, []string{"docs/specs/a/door.state.d2"}, nil, nil)
	want := []Finding{{
		Path: "docs/specs/a/door.state.d2", Line: 3, Column: 5, Suggestion: true, Rule: "d2-warning",
		Message: `config key "dark-theme-id" is deprecated and will be removed in D2 1.0. Use "dark-theme" instead.`,
	}}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("%+v", got)
	}
}

// owldex-test: plugins.diagram.suggest
func Test構成の文書に足りない図を提案する(t *testing.T) {
	docs := []string{
		"docs/specs/architecture.adoc",
		"docs/specs/a/architecture.adoc",
		"docs/specs/b/architecture.adoc",
		"docs/specs/a/design.adoc",
	}
	images := []ImageRef{
		{Document: "docs/specs/architecture.adoc", Target: "docs/specs/system.context.d2"},
		{Document: "docs/specs/b/architecture.adoc", Target: "docs/specs/b/parts.component.d2"},
		// 別の文書が指していても、その文書の図にはならない
		{Document: "docs/specs/a/design.adoc", Target: "docs/specs/a/parts.component.d2"},
	}
	var got [][2]string
	for _, f := range Suggest(docs, images) {
		if !f.Suggestion || f.Rule != "missing-diagram" {
			t.Fatalf("%+v", f)
		}
		got = append(got, [2]string{f.Path, f.Message[:len(f.Message)/4]})
	}
	if len(got) != 2 || got[0][0] != "docs/specs/architecture.adoc" || got[1][0] != "docs/specs/a/architecture.adoc" {
		t.Fatalf("%v", got)
	}
}

// owldex-test: plugins.diagram.export
func Test書き出しは_docs_specs_からのパスのまま_svg_にする(t *testing.T) {
	files := memFiles{
		"docs/specs/system.context.d2": "a -> b\n",
		"docs/specs/a/b/order.flow.d2": "a -> b\n",
	}
	out, err := Export(context.Background(), files, []string{"docs/specs/system.context.d2", "docs/specs/a/b/order.flow.d2"})
	if err != nil {
		t.Fatal(err)
	}
	if len(out) != 2 || out[0].Path != "system.context.svg" || out[1].Path != "a/b/order.flow.svg" {
		t.Fatalf("%+v", out)
	}
}

// owldex-test: plugins.diagram.naming
// owldex-test: plugins.diagram.kinds
func Test図の種類の名前のファイルだけを図とする(t *testing.T) {
	for p, want := range map[string]bool{
		"docs/specs/a/order.flow.d2":    true,
		"docs/specs/system.context.d2":  true,
		"docs/specs/a/.flow.d2":         false,
		"docs/specs/a/order.d2":         false,
		"docs/specs/a/order.mindmap.d2": false,
		"docs/shared/order.flow.d2":     false,
	} {
		if IsDiagram(p) != want {
			t.Errorf("%s", p)
		}
	}
}

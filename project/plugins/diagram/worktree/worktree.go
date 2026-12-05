// Package worktree は、本体の host の関数で worktree を読み、d2doc に渡す形にする。
package worktree

import (
	"strings"

	"wit_component/d2doc"
	h "wit_component/owldex_plugin_host"
)

// Files は host の関数でファイルを読む。
type Files struct{}

func (Files) ReadFile(p string) ([]byte, error) {
	res := h.ReadFile(p)
	if res.IsErr() {
		if res.Err() == h.FileError_OutOfScope {
			return nil, d2doc.ErrOutOfScope
		}
		return nil, d2doc.ErrNotFound
	}
	return res.Ok(), nil
}

func specFiles() []string {
	res := h.ListFiles("docs/specs")
	if res.IsErr() {
		return nil
	}
	return res.Ok()
}

// Diagrams は正本の中の D2 のファイル。
func Diagrams() []string {
	var out []string
	for _, f := range specFiles() {
		if d2doc.IsDiagram(f) {
			out = append(out, f)
		}
	}
	return out
}

// Documents は正本の文書。
func Documents() []string {
	var out []string
	for _, f := range specFiles() {
		if strings.HasSuffix(f, ".adoc") {
			out = append(out, f)
		}
	}
	return out
}

// Images は正本の文書の image:: の参照。
func Images() []d2doc.ImageRef {
	var out []d2doc.ImageRef
	for _, r := range h.References() {
		if r.Kind != h.ReferenceKind_Image {
			continue
		}
		target := ""
		if r.ResolvedPath.IsSome() {
			target = r.ResolvedPath.Some()
		}
		out = append(out, d2doc.ImageRef{Document: r.Path, Target: target})
	}
	return out
}

// Package export_owldex_plugin_check は、描けない図と足りない図を検査する。
package export_owldex_plugin_check

import (
	"context"

	"wit_component/d2doc"
	c "wit_component/owldex_plugin_check"
	"wit_component/owldex_plugin_types"
	"wit_component/worktree"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

// Check は範囲の中の結果を全部返す。状態を持たないので、changed にかかわらずすべての図を描き直す。
func Check(changed []string) witTypes.Result[[]c.Finding, string] {
	found := d2doc.Check(context.Background(), worktree.Files{}, worktree.Diagrams(), worktree.Documents(), worktree.Images())
	out := make([]c.Finding, len(found))
	for i, f := range found {
		pos := owldex_plugin_types.Position{Line: uint32(f.Line), Column: uint32(f.Column)}
		severity := c.Severity_Error
		if f.Suggestion {
			severity = c.Severity_Suggestion
		}
		out[i] = c.Finding{
			Path:     f.Path,
			Span:     owldex_plugin_types.Span{Start: pos, End: pos},
			Severity: severity,
			Rule:     f.Rule,
			Message:  f.Message,
		}
	}
	return witTypes.Ok[[]c.Finding, string](out)
}

// Package export_owldex_plugin_render は、正本の image:: の位置に図を描く。
package export_owldex_plugin_render

import (
	"context"

	"wit_component/d2doc"
	r "wit_component/owldex_plugin_render"
	t "wit_component/owldex_plugin_types"
	"wit_component/worktree"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

type result = witTypes.Result[witTypes.Option[r.Fragment], string]

// owldex-impl: plugins.diagram.embed
func Render(target r.Target) result {
	if target.Tag() != r.Target_AttachedImage {
		return witTypes.Ok[witTypes.Option[r.Fragment], string](witTypes.None[r.Fragment]())
	}
	svg, err := d2doc.Render(context.Background(), worktree.Files{}, target.AttachedImage().Path)
	if err != nil {
		// 検査と同じ説明を図の位置に出す。
		return witTypes.Err[witTypes.Option[r.Fragment], string](err.Error())
	}
	return witTypes.Ok[witTypes.Option[r.Fragment], string](witTypes.Some(t.MakeFragmentDiagram(string(svg))))
}

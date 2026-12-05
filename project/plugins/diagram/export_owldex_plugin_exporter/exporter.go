// Package export_owldex_plugin_exporter は、図を SVG に書き出す。
package export_owldex_plugin_exporter

import (
	"context"

	"wit_component/d2doc"
	e "wit_component/owldex_plugin_exporter"
	"wit_component/worktree"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

func Build(format string, target witTypes.Option[string], against witTypes.Option[string]) witTypes.Result[[]e.OutputFile, string] {
	files, err := d2doc.Export(context.Background(), worktree.Files{}, worktree.Diagrams())
	if err != nil {
		return witTypes.Err[[]e.OutputFile, string]("図を描けない:\n" + err.Error())
	}
	out := make([]e.OutputFile, len(files))
	for i, f := range files {
		out[i] = e.OutputFile{Path: f.Path, Data: f.Data}
	}
	return witTypes.Ok[[]e.OutputFile, string](out)
}

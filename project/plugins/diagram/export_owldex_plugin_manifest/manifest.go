// Package export_owldex_plugin_manifest は、プラグインが何をするかを返す。
package export_owldex_plugin_manifest

import (
	"wit_component/d2doc"
	m "wit_component/owldex_plugin_manifest"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

// Version はプラグインの版。
const Version = "0.1.0"

func Get() m.Info {
	forms := make([]m.AttachedForm, len(d2doc.Kinds))
	for i, k := range d2doc.Kinds {
		forms[i] = m.AttachedForm{Kind: k, Extension: "d2"}
	}
	rules := make([]m.Rule, len(d2doc.Rules))
	for i, r := range d2doc.Rules {
		rules[i] = m.Rule{Name: r[0], Description: r[1]}
	}
	return m.Info{
		Name:          "diagram",
		Version:       Version,
		Directory:     witTypes.None[string](),
		AttachedForms: forms,
		Attributes:    []string{},
		// 付随ファイルの D2 と、足りない図を見る構成の文書
		CheckScope:  m.CheckScope_AttachedFiles | m.CheckScope_SpecDocuments,
		Rules:       rules,
		BlockMacros: []string{},
		ExportFormats: []m.ExportFormat{{
			Name:        "svg",
			Description: "D2 のファイルごとに、docs/specs/ からのパスのまま <名前>.<図の種類>.svg を書く",
		}},
		Commands:     []m.Command{},
		Ui:           m.Ui{Pages: []m.Page{}, CustomElements: []string{}},
		Instructions: witTypes.None[m.Instructions](),
	}
}

func Assets() []m.Asset { return []m.Asset{} }

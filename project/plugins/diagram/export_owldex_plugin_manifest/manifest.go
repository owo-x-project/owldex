// Package export_owldex_plugin_manifest は、プラグインが何をするかを返す。
package export_owldex_plugin_manifest

import (
	_ "embed"
	"strings"

	"wit_component/d2doc"
	m "wit_component/owldex_plugin_manifest"
	"wit_component/samples"

	witTypes "go.bytecodealliance.org/pkg/wit/types"
)

// Version はプラグインの版。
const Version = "0.1.0"

// tag::instructions[]
const summary = "D2 で描いた図を正本に付ける。"

// writing.txt は書き方 writing の中身。Go の生の文字列はバッククォートを含められないので、ファイルにして埋め込む。
// 正本が include で示すためのタグの行は、中身から除く。
//
//go:embed writing.txt
var writingFile string

var writing = untag(writingFile)

func untag(s string) string {
	lines := strings.Split(s, "\n")
	kept := lines[:0]
	for _, l := range lines {
		if l != "tag::writing[]" && l != "end::writing[]" {
			kept = append(kept, l)
		}
	}
	return strings.Join(kept, "\n")
}

func instructions() m.Instructions {
	guides := []m.Guide{{
		When:    "正本の構成・振る舞いを書くときと、図を描く・直すとき",
		Name:    "writing",
		Content: writing,
		Indexed: true,
	}}
	// サンプルはインデクスに載せず、書き方の案内の一覧から読ませる
	for _, s := range samples.All() {
		guides = append(guides, m.Guide{When: s.When, Name: s.Name, Content: s.Content, Indexed: false})
	}
	return m.Instructions{
		Summary: summary,
		Guides:  guides,
		Reads:   []m.Read{},
	}
}

// end::instructions[]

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
		// tag::tools[]
		ExportFormats: []m.ExportFormat{{
			Name:        "svg",
			Label:       "図（SVG）",
			Description: "D2 のファイルごとに、docs/specs/ からのパスのまま <名前>.<図の種類>.svg を書く",
			UsesTarget:  false,
			UsesAgainst: false,
		}},
		// end::tools[]
		Commands:     []m.Command{},
		Ui:           m.Ui{Pages: []m.Page{}, CustomElements: []string{}},
		Instructions: witTypes.Some(instructions()),
	}
}

func Assets() []m.Asset { return []m.Asset{} }

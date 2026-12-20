// Package samples は、AI に渡すよくある形の図のサンプルを持つ。
package samples

import (
	"embed"
	"strings"
)

//go:embed sample-*.txt
var files embed.FS

// Sample は、インデクスに載せない書き方として出すサンプル。
type Sample struct {
	// 何をするときに読むか
	When string
	// リソースの名前。ファイルの名前から .txt を除いたもの
	Name    string
	Content string
}

// 図の書き方の案内の一覧と同じ順に並べる。
var whens = [][2]string{
	{"sample-aws-web", "AWS の Web 3 層の構成図を描くとき"},
	{"sample-aws-serverless", "AWS のサーバーレスの構成図を描くとき"},
	{"sample-gcp-web", "GCP の Web 3 層の構成図を描くとき"},
	{"sample-gcp-serverless", "GCP のサーバーレスの構成図を描くとき"},
	{"sample-azure-web", "Azure の Web 3 層の構成図を描くとき"},
	{"sample-azure-serverless", "Azure のサーバーレスの構成図を描くとき"},
	{"sample-system", "システムの境界の図（context と component）を描くとき"},
}

// owldex-impl: plugins.diagram.samples
// All は、すべてのサンプルを返す。
func All() []Sample {
	out := make([]Sample, len(whens))
	for i, w := range whens {
		b, err := files.ReadFile(w[0] + ".txt")
		if err != nil {
			panic(err)
		}
		out[i] = Sample{When: w[1], Name: w[0], Content: strings.TrimRight(string(b), "\n")}
	}
	return out
}

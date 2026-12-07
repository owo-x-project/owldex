package d2doc

import (
	_ "embed"
	"strings"

	"github.com/d2lang/d2/d2target"
)

// owldex-impl: plugins.diagram.look
// lookD2 は、owldex の既定の見た目の、図形と線の形。D2 のファイルの頭に足し、D2 のファイルに書いた指定がこれに勝つ。
//
//go:embed look.d2
var lookD2 string

// lookLines は、D2 のファイルの頭に足す行の数。誤りの行の番号から引く。
var lookLines = strings.Count(lookD2, "\n")

// lookLight と lookDark は、owldex の既定の見た目の、明るい表示と暗い表示の色。
// D2 が図形と階層に応じて選ぶ色を使い、両方の表示で意味と明暗の関係を保つ。
// B は青と灰色、AA はデータを表す緑、AB は手順・文書を表す黄、N4 は分岐を表す紫。
var (
	lookLight = palette(map[string]string{
		"N1": "#172033", "N2": "#475569", "N3": "#94a3b8", "N4": "#e9d8fd", "N5": "#e9e2f8", "N6": "#eef1f7", "N7": "#f8fafc",
		"B1": "#475569", "B2": "#64748b", "B3": "#e2e8f0", "B4": "#dce6f4", "B5": "#eff6ff", "B6": "#dbeafe",
		"AA2": "#376e62", "AA4": "#ccece3", "AA5": "#def5ed", "AB4": "#f9e4b7", "AB5": "#fff1d1",
	})
	lookDark = palette(map[string]string{
		"N1": "#f1f5f9", "N2": "#cbd5e1", "N3": "#94a3b8", "N4": "#49365e", "N5": "#3b3451", "N6": "#293140", "N7": "#181c25",
		"B1": "#aabbd0", "B2": "#94a3b8", "B3": "#353f4d", "B4": "#26354c", "B5": "#304664", "B6": "#25476a",
		"AA2": "#82c7b5", "AA4": "#214c45", "AA5": "#28554c", "AB4": "#59432a", "AB5": "#513d2a",
	})
)

func palette(c map[string]string) *d2target.ThemeOverrides {
	p := func(k string) *string { v := c[k]; return &v }
	return &d2target.ThemeOverrides{
		N1: p("N1"), N2: p("N2"), N3: p("N3"), N4: p("N4"), N5: p("N5"), N6: p("N6"), N7: p("N7"),
		B1: p("B1"), B2: p("B2"), B3: p("B3"), B4: p("B4"), B5: p("B5"), B6: p("B6"),
		AA2: p("AA2"), AA4: p("AA4"), AA5: p("AA5"), AB4: p("AB4"), AB5: p("AB5"),
	}
}

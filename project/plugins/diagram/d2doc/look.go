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
// N1 は文字、N7 は図の背景、B1 は図形と線の枠、B4 は囲み、B5 と B6 は囲みの中と囲みでない図形の地。
// 図の背景はページの背景から少しずらし、図形の地は背景と違う色で塗る。
var (
	lookLight = palette(map[string]string{
		"N1": "#0a0a0a", "N2": "#525252", "N3": "#a3a3a3", "N4": "#e5e5e5", "N5": "#e5e5e5", "N6": "#ededed", "N7": "#f5f5f5",
		"B1": "#1f1f1f", "B2": "#737373", "B3": "#ffffff", "B4": "#e8e8e8", "B5": "#ffffff", "B6": "#ffffff",
		"AA2": "#525252", "AA4": "#ffffff", "AA5": "#ffffff", "AB4": "#ffffff", "AB5": "#ffffff",
	})
	lookDark = palette(map[string]string{
		"N1": "#ededed", "N2": "#b0b0b0", "N3": "#6b6b6b", "N4": "#333333", "N5": "#2a2a2a", "N6": "#222222", "N7": "#181818",
		"B1": "#d4d4d4", "B2": "#8f8f8f", "B3": "#2b2b2b", "B4": "#212121", "B5": "#2b2b2b", "B6": "#2b2b2b",
		"AA2": "#b0b0b0", "AA4": "#2b2b2b", "AA5": "#2b2b2b", "AB4": "#2b2b2b", "AB5": "#2b2b2b",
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

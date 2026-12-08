package d2doc

import (
	"context"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/d2lang/d2/d2compiler"
)

// dirFiles は、テスト用に OS のディレクトリを worktree として読む。ignored のパスは git が無視するものとする。
type dirFiles struct {
	root    string
	ignored map[string]bool
}

func (d dirFiles) ReadFile(p string) ([]byte, error) {
	if d.ignored[p] {
		return nil, ErrOutOfScope
	}
	data, err := os.ReadFile(filepath.Join(d.root, filepath.FromSlash(p)))
	if errors.Is(err, fs.ErrNotExist) {
		return nil, ErrNotFound
	}
	return data, err
}

func repo() dirFiles { return dirFiles{root: "testdata/repo"} }

// owldex-test: plugins.diagram.layout
// owldex-test: plugins.diagram.dark
// owldex-test: plugins.diagram.imports
// owldex-test: plugins.diagram.look
//
// testdata/want は、本家の D2 v0.10.1 の CLI で、layout-engine を書いていない図には --layout tala を付けて描いたもの。
// テーマを書いていない図は、頭に look.d2 と、当時の無彩色の色を書いた次の vars を足して描いた。
//
//	vars: {d2-config: {theme-overrides: {<lookLight>}; dark-theme-id: 200; dark-theme-overrides: {<lookDark>}}}
//
// テーマを書き、dark-theme を書いていない図には --dark-theme 200 を付ける。
// system.context のみ、旧 look.d2 の前置で変わっていた図形の順序を補正した。
// D2 は取り込み元と取り込み先のバイト位置を比較して並べるため、元のソースを
// 前置なしでコンパイルすると system が ai の前になる。重ならないこの 2 図形の
// SVG グループを入れ替えただけで、形状・座標・画像・線・文字は変更していない。
var (
	legacyLight = palette(map[string]string{
		"N1": "#0a0a0a", "N2": "#525252", "N3": "#a3a3a3", "N4": "#e5e5e5", "N5": "#e5e5e5", "N6": "#ededed", "N7": "#f5f5f5",
		"B1": "#1f1f1f", "B2": "#737373", "B3": "#ffffff", "B4": "#e8e8e8", "B5": "#ffffff", "B6": "#ffffff",
		"AA2": "#525252", "AA4": "#ffffff", "AA5": "#ffffff", "AB4": "#ffffff", "AB5": "#ffffff",
	})
	legacyDark = palette(map[string]string{
		"N1": "#ededed", "N2": "#b0b0b0", "N3": "#6b6b6b", "N4": "#333333", "N5": "#2a2a2a", "N6": "#222222", "N7": "#181818",
		"B1": "#d4d4d4", "B2": "#8f8f8f", "B3": "#2b2b2b", "B4": "#212121", "B5": "#2b2b2b", "B6": "#2b2b2b",
		"AA2": "#b0b0b0", "AA4": "#2b2b2b", "AA5": "#2b2b2b", "AB4": "#2b2b2b", "AB5": "#2b2b2b",
	})
)

// D2 は描画前の Diagram の JSON からハッシュを作り、SVG の名前空間に使う。
// 既定属性の指定方法によってハッシュが変わっても、図の形や配置が同じなら
// SVG の参照は同じ名前にそろえて比較できる。ハッシュ以外の内容は変更しない。
func normalizeDiagramID(t *testing.T, svg string) string {
	t.Helper()
	m := regexp.MustCompile(`class="d2-([0-9]+) d2-svg"`).FindStringSubmatch(svg)
	if len(m) != 2 {
		t.Fatal("D2 の SVG の名前空間がない")
	}
	return strings.NewReplacer("d2-"+m[1], "d2-DIAGRAM", "mk-"+m[1]+"-", "mk-DIAGRAM-").Replace(svg)
}

// CLI の SVG と、内部の名前空間を除いて完全一致することを確かめる。
// 明示テーマでは名前空間も含めて完全一致することを別のテストで確かめる。
func Test本家の_CLI_と同じ図を描く(t *testing.T) {
	names := []string{
		"order.flow",       // dagre を書いた図、日本語
		"layers.component", // ELK
		"net.deployment",   // TALA
		"call.sequence",    // シーケンス図
		"door.state",       // テーマを自分で書いた図、既定の TALA
		"system.context",   // docs/specs の外の取り込み、SVG と PNG の画像
	}
	for _, name := range names {
		t.Run(name, func(t *testing.T) {
			got, _, err := compileWithPalette(context.Background(), repo(), "docs/specs/a/"+name+".d2", legacyLight, legacyDark)
			if err != nil {
				t.Fatal(err)
			}
			want, err := os.ReadFile("testdata/want/" + name + ".svg")
			if err != nil {
				t.Fatal(err)
			}
			// 本家の CLI は、ファイルに書くときに末尾に改行を足す。
			g := string(got)
			w := strings.TrimSuffix(string(want), "\n")
			if name != "door.state" {
				g = normalizeDiagramID(t, g)
				w = normalizeDiagramID(t, w)
			}
			if g != w {
				os.WriteFile(filepath.Join(t.TempDir(), name+".svg"), got, 0o644)
				i := 0
				for i < len(g) && i < len(w) && g[i] == w[i] {
					i++
				}
				t.Fatalf("本家の CLI と違う（位置 %d）: got %q, want %q", i, g[i:min(i+160, len(g))], w[i:min(i+160, len(w))])
			}
		})
	}
}

// owldex-test: plugins.diagram.imports
// owldex-test: plugins.diagram.look
func Test取り込みのある図は既定の装飾で図形の順序を変えない(t *testing.T) {
	const p = "docs/specs/a/system.context.d2"
	files := repo()
	src, err := files.ReadFile(p)
	if err != nil {
		t.Fatal(err)
	}
	opts := &d2compiler.CompileOptions{FS: worktreeFS{files}}
	before, _, err := d2compiler.Compile(p, strings.NewReader(string(src)), opts)
	if err != nil {
		t.Fatal(err)
	}
	after, _, err := d2compiler.Compile(p, strings.NewReader(string(src)+lookDefaults(before)), opts)
	if err != nil {
		t.Fatal(err)
	}
	if len(before.Objects) != len(after.Objects) {
		t.Fatal("図形の数が変わった")
	}
	for i, obj := range before.Objects {
		if obj.AbsID() != after.Objects[i].AbsID() {
			t.Fatalf("図形の順序が変わった: %q != %q", obj.AbsID(), after.Objects[i].AbsID())
		}
	}
}

// owldex-test: plugins.diagram.look
// owldex-test: plugins.diagram.dark
func Test既定の配色で六種類の図を描く(t *testing.T) {
	for _, name := range []string{"order.flow", "layers.component", "net.deployment", "call.sequence", "door.state", "system.context"} {
		t.Run(name, func(t *testing.T) {
			got, err := Render(context.Background(), repo(), "docs/specs/a/"+name+".d2")
			if err != nil {
				t.Fatal(err)
			}
			s := string(got)
			if name == "door.state" {
				// 明示したテーマは従来の出力と完全一致する。
				want, err := os.ReadFile("testdata/want/" + name + ".svg")
				if err != nil {
					t.Fatal(err)
				}
				if s != strings.TrimSuffix(string(want), "\n") {
					t.Fatal("明示したテーマの出力が変わった")
				}
			} else {
				for _, color := range []string{"#172033", "#f8fafc", "#f1f5f9", "#181c25"} {
					if !strings.Contains(s, color) {
						t.Fatalf("既定の色 %s がない", color)
					}
				}
			}
			if dir := os.Getenv("OWLDEX_DIAGRAM_PREVIEW_DIR"); dir != "" {
				if err := os.MkdirAll(dir, 0o755); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(filepath.Join(dir, name+".svg"), got, 0o644); err != nil {
					t.Fatal(err)
				}
			}
		})
	}
}

func Test図形の役割に応じて色を使い分ける(t *testing.T) {
	files := memFiles{"docs/specs/a/colors.flow.d2": "api: API\ndb: Database {shape: cylinder}\ncheck: Check {shape: diamond}\nstep: Step {shape: step}\napi -> db -> check -> step\n"}
	got, err := Render(context.Background(), files, "docs/specs/a/colors.flow.d2")
	if err != nil {
		t.Fatal(err)
	}
	s := string(got)
	for _, css := range []string{
		"fill-B6{fill:#dbeafe}", "fill-AA4{fill:#ccece3}", "fill-N4{fill:#e9d8fd}", "fill-AB4{fill:#f9e4b7}",
		"fill-B6{fill:#25476a}", "fill-AA4{fill:#214c45}", "fill-N4{fill:#49365e}", "fill-AB4{fill:#59432a}",
	} {
		if !strings.Contains(s, css) {
			t.Fatalf("色の指定がない: %s", css)
		}
	}
}

// owldex-test: plugins.diagram.look
func TestD2_のファイルに書いた指定は既定の見た目に勝つ(t *testing.T) {
	files := memFiles{"docs/specs/a/x.flow.d2": "a: {icon: ../../shared/owl.svg; shape: person}\nb: {style.stroke-width: 3; style.fill: \"#123456\"}\na -> b\n"}
	files["docs/shared/owl.svg"] = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"/>`
	got, err := Render(context.Background(), files, "docs/specs/a/x.flow.d2")
	if err != nil {
		t.Fatal(err)
	}
	s := string(got)
	if !strings.Contains(s, "#123456") {
		t.Fatal("書いた色が残っていない")
	}
	if !strings.Contains(s, "stroke-width:3;") {
		t.Fatal("書いた線の太さが残っていない")
	}
	if !strings.Contains(s, `class="shape"><path`) {
		t.Fatal("書いた形（人）が残っていない")
	}
}

func TestURL_の画像は埋め込まずに残す(t *testing.T) {
	files := memFiles{"docs/specs/a/web.context.d2": "a: {icon: https://example.com/a.png}\n"}
	got, err := Render(context.Background(), files, "docs/specs/a/web.context.d2")
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(got), `href="https://example.com/a.png"`) {
		t.Fatal("URL の画像が残っていない")
	}
}

// owldex-test: plugins.diagram.errors
func TestD2_の誤りは行と文字の数で数えた桁を添える(t *testing.T) {
	files := memFiles{"docs/specs/a/bad.flow.d2": "受付 -> 発送\n受付: {style.opacity: 2}\n"}
	_, err := Render(context.Background(), files, "docs/specs/a/bad.flow.d2")
	var e *Error
	if !errors.As(err, &e) {
		t.Fatalf("誤りにならない: %v", err)
	}
	// 「2」は、文字で数えると 21 桁目、UTF-8 のバイトで数えると 25 桁目。
	// D2 がバイトで数えた位置を文の頭に付けていても、外して付け直す。
	want := `docs/specs/a/bad.flow.d2:2:21: expected "opacity" to be a number between 0.0 and 1.0`
	if got := e.Error(); got != want {
		t.Fatalf("%s", got)
	}
}

func Test取り込みの誤りは取り込んだファイルの位置で示す(t *testing.T) {
	files := memFiles{
		"docs/specs/a/x.flow.d2": "...@../../shared/part.d2\n",
		"docs/shared/part.d2":    "部品 -> \n",
	}
	_, err := Render(context.Background(), files, "docs/specs/a/x.flow.d2")
	var e *Error
	if !errors.As(err, &e) {
		t.Fatalf("誤りにならない: %v", err)
	}
	if e.Problems[0].Path != "docs/shared/part.d2" || e.Problems[0].Line != 1 {
		t.Fatalf("%+v", e.Problems)
	}
}

func Test_worktree_の外と無視されたファイルは読めない誤りにする(t *testing.T) {
	cases := map[string]string{
		"外の取り込み":    "...@../../../../outside.d2\n",
		"無視された取り込み": "...@../../shared/ignored.d2\n",
		"外の画像":      "a: {icon: ../../../../outside.png}\n",
		"絶対パスの画像":   "a: {icon: /etc/owl.png}\n",
		"無視された画像":   "a: {icon: ../../shared/ignored.png}\n",
		"ない画像":      "a: {icon: ../../shared/none.png}\n",
	}
	for name, src := range cases {
		t.Run(name, func(t *testing.T) {
			files := memFiles{"docs/specs/a/x.flow.d2": src}
			ignoring := ignoringFiles{files, map[string]bool{"docs/shared/ignored.d2": true, "docs/shared/ignored.png": true}}
			_, err := Render(context.Background(), ignoring, "docs/specs/a/x.flow.d2")
			var e *Error
			if !errors.As(err, &e) {
				t.Fatalf("誤りにならない: %v", err)
			}
			p := e.Problems[0]
			if p.Path != "docs/specs/a/x.flow.d2" || p.Line != 1 {
				t.Fatalf("%+v", p)
			}
		})
	}
}

type memFiles map[string]string

func (m memFiles) ReadFile(p string) ([]byte, error) {
	s, ok := m[path.Clean(p)]
	if !ok {
		return nil, ErrNotFound
	}
	return []byte(s), nil
}

type ignoringFiles struct {
	Files
	ignored map[string]bool
}

func (i ignoringFiles) ReadFile(p string) ([]byte, error) {
	if i.ignored[p] {
		return nil, ErrOutOfScope
	}
	return i.Files.ReadFile(p)
}

// owldex-test: plugins.diagram.look
func Test画像の寸法と辺がある図を描ける(t *testing.T) {
	const p = "docs/specs/a/image.flow.d2"
	for _, dimensions := range []string{"width: 96", "height: 64", "width: 96; height: 64"} {
		t.Run(dimensions, func(t *testing.T) {
			files := memFiles{
				p:                     "photo: {shape: image; icon: ../../shared/owl.svg; " + dimensions + "}\nphoto -> next\n",
				"docs/shared/owl.svg": "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"><rect width=\"1\" height=\"1\"/></svg>",
			}
			got, err := Render(context.Background(), files, p)
			if err != nil {
				t.Fatal(err)
			}
			for _, want := range []string{"<image", "data:image/svg+xml;base64,", "next", "#172033", "#f1f5f9"} {
				if !strings.Contains(string(got), want) {
					t.Fatalf("SVG に %q がない", want)
				}
			}
			for _, f := range Check(context.Background(), files, []string{p}, nil, nil) {
				if !f.Suggestion {
					t.Fatalf("検査の誤り: %+v", f)
				}
			}
		})
	}
}

func Test利用者の再帰的なglobの上限は緩めない(t *testing.T) {
	const p = "docs/specs/a/glob.flow.d2"
	files := memFiles{p: "**.a\n**.b\nx\n"}
	_, err := Render(context.Background(), files, p)
	if err == nil || !strings.Contains(err.Error(), "glob expansion exceeds limit of 65536 work units") {
		t.Fatalf("展開上限の誤りがない: %v", err)
	}
}

func Test既定の装飾はglobの展開予算を使わない(t *testing.T) {
	const p = "docs/specs/a/many.flow.d2"
	var src strings.Builder
	for i := 0; i < 300; i++ {
		fmt.Fprintf(&src, "photo%d: {shape: image; icon: https://example.com/icon.svg; width: 64; height: 64}\n", i)
		fmt.Fprintf(&src, "photo%d -> next%d\n", i, i)
	}
	g, _, err := d2compiler.Compile(p, strings.NewReader(src.String()), nil)
	if err != nil {
		t.Fatal(err)
	}
	got, _, err := d2compiler.Compile(p, strings.NewReader(src.String()+lookDefaults(g)), &d2compiler.CompileOptions{MaxGlobExpansion: 1})
	if err != nil {
		t.Fatal(err)
	}
	if len(got.Objects) != len(g.Objects) || len(got.Edges) != len(g.Edges) {
		t.Fatal("装飾が図形や辺を増やした")
	}
	for _, e := range got.Edges {
		if e.Style.StrokeWidth == nil || e.Style.StrokeWidth.Value != "1" {
			t.Fatal("辺の装飾が失われた")
		}
	}
}

func Test既定の装飾は明示指定と階層を保つ(t *testing.T) {
	const src = "box: {a: {style.bold: true; style.stroke-width: 3}; b}\nbox.a -> box.b: {style.italic: true}\n"
	g, _, err := d2compiler.Compile("test.d2", strings.NewReader(src), nil)
	if err != nil {
		t.Fatal(err)
	}
	got, _, err := d2compiler.Compile("test.d2", strings.NewReader(src+lookDefaults(g)), &d2compiler.CompileOptions{MaxGlobExpansion: 1})
	if err != nil {
		t.Fatal(err)
	}
	for _, obj := range got.Objects {
		if obj.IDVal == "a" && (obj.Style.Bold == nil || obj.Style.Bold.Value != "true" || obj.Style.StrokeWidth == nil || obj.Style.StrokeWidth.Value != "3") {
			t.Fatal("明示指定が失われた")
		}
		if obj.IDVal == "b" && (obj.Style.BorderRadius == nil || obj.Style.BorderRadius.Value != "8") {
			t.Fatal("既定の装飾が失われた")
		}
	}
	if len(got.Edges) != 1 || got.Edges[0].Style.Italic == nil || got.Edges[0].Style.Italic.Value != "true" {
		t.Fatal("辺の明示指定が失われた")
	}
}

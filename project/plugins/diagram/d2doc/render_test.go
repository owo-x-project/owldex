package d2doc

import (
	"context"
	"errors"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"strings"
	"testing"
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
//
// testdata/want は、本家の D2 v0.10.1 の CLI で、layout-engine を書いていない図には --layout tala を、
// dark-theme を書いていない図には --dark-theme 200 を付けて描いたもの。
func Test本家の_CLI_と同じ図を描く(t *testing.T) {
	names := []string{
		"order.flow",       // dagre を書いた図、日本語
		"layers.component", // ELK
		"net.deployment",   // TALA
		"call.sequence",    // シーケンス図
		"door.state",       // dark-theme-id を自分で書いた図、既定の TALA
		"system.context",   // docs/specs の外の取り込み、SVG と PNG の画像
	}
	for _, name := range names {
		t.Run(name, func(t *testing.T) {
			got, err := Render(context.Background(), repo(), "docs/specs/a/"+name+".d2")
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
			if g != w {
				os.WriteFile(filepath.Join(t.TempDir(), name+".svg"), got, 0o644)
				t.Fatalf("本家の CLI と違う（長さ %d と %d）", len(g), len(w))
			}
		})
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

package samples

import (
	"context"
	"os"
	"path"
	"regexp"
	"strings"
	"testing"

	"wit_component/d2doc"
)

type memFiles map[string][]byte

func (m memFiles) ReadFile(p string) ([]byte, error) {
	if b, ok := m[p]; ok {
		return b, nil
	}
	return nil, d2doc.ErrNotFound
}

var (
	block  = regexp.MustCompile("(?s)`(docs/[^`]+\\.d2)`\n\n```d2\n(.*?)\n```")
	icon   = regexp.MustCompile(`icon: (\S+\.svg)`)
	listed = regexp.MustCompile("→ `([a-z0-9-]+\\.svg)`")
)

// 置き先のパスの <ノード> と <名前> を、試しの名前に替える。
func place(p string) string {
	return strings.NewReplacer("<ノード>", "sample", "<名前>", "x").Replace(p)
}

const placeholder = `<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" fill="#888"/></svg>`

// owldex-test: plugins.diagram.samples
func TestサンプルのD2を描ける(t *testing.T) {
	for _, s := range All() {
		t.Run(s.Name, func(t *testing.T) {
			blocks := block.FindAllStringSubmatch(s.Content, -1)
			if len(blocks) == 0 {
				t.Fatal("D2 のファイルがない")
			}
			files := memFiles{}
			var diagrams []string
			for _, b := range blocks {
				p := place(b[1])
				files[p] = []byte(b[2] + "\n")
				if strings.HasPrefix(p, "docs/specs/") {
					diagrams = append(diagrams, p)
				}
				for _, m := range icon.FindAllStringSubmatch(b[2], -1) {
					files[path.Clean(path.Join(path.Dir(p), m[1]))] = []byte(placeholder)
				}
			}
			for _, d := range diagrams {
				if _, err := d2doc.Render(context.Background(), files, d); err != nil {
					t.Errorf("%s を描けない: %v", d, err)
				}
			}
		})
	}
}

// owldex-test: plugins.diagram.samples
func Testサンプルの図が使うアイコンを一覧に載せる(t *testing.T) {
	for _, s := range All() {
		used := map[string]bool{}
		for _, m := range icon.FindAllStringSubmatch(s.Content, -1) {
			used[path.Base(m[1])] = true
		}
		names := map[string]bool{}
		for _, m := range listed.FindAllStringSubmatch(s.Content, -1) {
			names[m[1]] = true
		}
		for n := range used {
			if !names[n] {
				t.Errorf("%s: %s を一覧に載せていない", s.Name, n)
			}
		}
		for n := range names {
			if !used[n] {
				t.Errorf("%s: 一覧の %s を図で使っていない", s.Name, n)
			}
		}
	}
}

// owldex-test: plugins.diagram.samples
func Test同じクラウドのサンプルは同じ枠のクラスを持つ(t *testing.T) {
	classes := map[string]string{}
	for _, s := range All() {
		for _, b := range block.FindAllStringSubmatch(s.Content, -1) {
			if !strings.HasPrefix(b[1], "docs/shared/") {
				continue
			}
			if c, ok := classes[b[1]]; ok && c != b[2] {
				t.Errorf("%s: %s の中身がほかのサンプルと違う", s.Name, b[1])
			}
			classes[b[1]] = b[2]
		}
	}
	if len(classes) != 3 {
		t.Errorf("枠のクラスのファイルは AWS、GCP、Azure の 3 つ: %v", len(classes))
	}
}

// owldex-test: plugins.diagram.samples
func Test図の書き方の案内からすべてのサンプルを指す(t *testing.T) {
	b, err := os.ReadFile("../export_owldex_plugin_manifest/writing.txt")
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range All() {
		if !strings.Contains(string(b), "`owldex://guide/diagram/"+s.Name+"`") {
			t.Errorf("図の書き方の案内が %s を指していない", s.Name)
		}
	}
}

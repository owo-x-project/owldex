// Package d2doc は、D2 のファイルを本家の D2 の CLI と同じ手順で SVG にする。
// ファイルは Files を通して worktree の中からだけ読み、WIT のバインディングには依存しない。
package d2doc

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io/fs"
	"path"
	"strings"
	"testing/fstest"

	"github.com/d2lang/d2/d2ast"
	"github.com/d2lang/d2/d2compiler"
	"github.com/d2lang/d2/d2graph"
	"github.com/d2lang/d2/d2layouts/d2dagrelayout"
	"github.com/d2lang/d2/d2layouts/d2elklayout"
	"github.com/d2lang/d2/d2layouts/d2talalayout"
	"github.com/d2lang/d2/d2lib"
	"github.com/d2lang/d2/d2renderers/d2svg"
	"github.com/d2lang/d2/d2target"
	"github.com/d2lang/d2/lib/textmeasure"
)

// owldex-impl: plugins.diagram.kinds
// Kinds は図の種類。
var Kinds = []string{"context", "component", "deployment", "sequence", "flow", "state"}

// DarkThemeID は、D2 のファイルが dark-theme-id を書いていないときに足す暗いテーマ（Dark Mauve）。
const DarkThemeID int64 = 200

// DefaultLayout は、D2 のファイルが layout-engine を書いていないときに使う配置の処理。
// 本家の CLI の既定（dagre）と違い、線を直角に引き、構成図を囲みごとに整えて並べる TALA にする。
const DefaultLayout = "tala"

// ErrNotFound と ErrOutOfScope は、Files がファイルを読めないときに返す。
var (
	ErrNotFound   = errors.New("ファイルがない")
	ErrOutOfScope = errors.New("worktree の外か、git が無視しているので読めない")
)

// Files は worktree の中のファイルを読む。パスは worktree の直下からの相対パスで、区切りは `/`。
type Files interface {
	ReadFile(path string) ([]byte, error)
}

// Render は、worktree の直下からのパス inputPath の D2 のファイルを SVG にする。
// D2 の誤りと、読めない取り込みや画像は *Error で返す。
func Render(ctx context.Context, files Files, inputPath string) ([]byte, error) {
	svg, _, err := Compile(ctx, files, inputPath)
	return svg, err
}

// Compile は Render と同じだが、D2 が出した警告（古い書き方など）も返す。
func Compile(ctx context.Context, files Files, inputPath string) ([]byte, []Problem, error) {
	return compileWithPalette(ctx, files, inputPath, lookLight, lookDark)
}

func compileWithPalette(ctx context.Context, files Files, inputPath string, light, dark *d2target.ThemeOverrides) ([]byte, []Problem, error) {
	src, err := files.ReadFile(inputPath)
	if err != nil {
		return nil, nil, &Error{Problems: []Problem{{Path: inputPath, Line: 1, Column: 1, Message: err.Error()}}}
	}
	// 警告は本番の処理でだけ集めるので、D2 のファイルの設定を先に調べる。
	config := readConfig(ctx, inputPath, src, worktreeFS{files})
	// owldex-impl: plugins.diagram.layout
	layout := DefaultLayout
	if config != nil && config.LayoutEngine != nil {
		layout = ""
	}
	// owldex-impl: plugins.diagram.look
	look := config == nil || config.ThemeID == nil && config.ThemeOverrides == nil
	warnings := &collected{files: files, inputPath: inputPath, src: string(src)}
	prefix := ""
	if look {
		prefix = lookD2
		warnings.offset = lookLines
	}
	ctx = d2compiler.WithWarningHandler(ctx, warnings.add)
	svg, err := compile(ctx, files, inputPath, src, layout, prefix, look, light, dark)
	// 既定の装飾用 glob と画像の寸法・辺の組み合わせで、D2 の展開上限に
	// 達することがある。上限は緩めず、利用者のソースだけで再試行する。
	// 配色・配置・明示された指定は保ち、再試行も失敗したらその診断を返す。
	if look && err != nil && strings.Contains(err.Error(), "glob expansion exceeds limit of") && ctx.Err() == nil {
		warnings.offset = 0
		warnings.problems = nil
		svg, err = compile(ctx, files, inputPath, src, layout, "", look, light, dark)
	}
	return svg, warnings.problems, err
}

// layout が空でなければ、その配置の処理を使う。prefix は既定の装飾、look は既定の配色を適用するかを示す。
func compile(ctx context.Context, files Files, inputPath string, src []byte, layout, prefix string, look bool, light, dark *d2target.ThemeOverrides) ([]byte, error) {
	ruler, err := textmeasure.NewRuler()
	if err != nil {
		return nil, err
	}
	compileOpts := &d2lib.CompileOptions{
		Ruler:          ruler,
		InputPath:      inputPath,
		FS:             worktreeFS{files},
		LayoutResolver: layoutResolver,
		RouterResolver: routerResolver,
		LayoutReuse:    true,
		LayoutContinuations: map[string]d2graph.LayoutContinuation{
			"tala": d2talalayout.ContinueBoard,
		},
	}
	if layout != "" {
		compileOpts.Layout = &layout
	}
	renderOpts := &d2svg.RenderOpts{}
	input, offset := prefix+string(src), strings.Count(prefix, "\n")
	if look {
		renderOpts.ThemeOverrides = light
	}
	diagram, _, err := d2lib.Compile(ctx, input, compileOpts, renderOpts)
	if err != nil {
		return nil, compileError(files, inputPath, string(src), offset, err)
	}
	if look {
		// 図の中身から作る名前（CSS のクラス）を、既定の見た目に合わせる。
		diagram.Config.ThemeOverrides = light
		if renderOpts.DarkThemeID == nil && renderOpts.DarkThemeOverrides == nil {
			id := DarkThemeID
			renderOpts.DarkThemeID = &id
			renderOpts.DarkThemeOverrides = dark
			diagram.Config.DarkThemeID = &id
			diagram.Config.DarkThemeOverrides = dark
		}
	}
	// owldex-impl: plugins.diagram.dark
	if renderOpts.DarkThemeID == nil {
		id := DarkThemeID
		renderOpts.DarkThemeID = &id
		// 図の中身から作る名前（CSS のクラス）を、暗い色を足した見た目に合わせる。
		diagram.Config.DarkThemeID = &id
	}
	images := newImages(files, inputPath)
	renderOpts.ImageSize = images.size
	svg, err := d2svg.RenderContext(ctx, diagram, renderOpts)
	if err != nil {
		return nil, err
	}
	return images.embed(ctx, svg, string(src))
}

// readConfig は、D2 のファイルが vars の d2-config に書いた設定を返す。
// 読めないファイルは何も書いていないとみなし、誤りは続く本番の処理で返す。
func readConfig(ctx context.Context, inputPath string, src []byte, fsys fs.FS) *d2target.Config {
	_, config, err := d2compiler.Compile(inputPath, bytes.NewReader(src), &d2compiler.CompileOptions{Context: ctx, FS: fsys})
	if err != nil {
		return nil
	}
	return config
}

func layoutResolver(engine string) (d2graph.LayoutGraph, error) {
	switch strings.ToLower(engine) {
	case "dagre":
		opts := d2dagrelayout.DefaultOpts
		return func(ctx context.Context, g *d2graph.Graph) error {
			return d2dagrelayout.Layout(ctx, g, &opts)
		}, nil
	case "elk":
		opts := d2elklayout.DefaultOpts
		return func(ctx context.Context, g *d2graph.Graph) error {
			return d2elklayout.Layout(ctx, g, &opts)
		}, nil
	case "tala":
		opts := d2talalayout.DefaultOptions()
		return func(ctx context.Context, g *d2graph.Graph) error {
			return d2talalayout.Layout(ctx, g, &opts)
		}, nil
	}
	return nil, fmt.Errorf("配置の処理 %q はない。dagre、elk、tala のどれかを選ぶ", engine)
}

func routerResolver(engine string) (d2graph.RouteEdges, error) {
	switch strings.ToLower(engine) {
	case "dagre", "elk":
		return nil, nil
	case "tala":
		return d2talalayout.RouteEdges, nil
	}
	return nil, fmt.Errorf("配置の処理 %q はない。dagre、elk、tala のどれかを選ぶ", engine)
}

// worktreeFS は、worktree の直下を根にして Files から読む fs.FS。D2 の @import が使う。
type worktreeFS struct{ files Files }

func (w worktreeFS) Open(name string) (fs.File, error) {
	if !fs.ValidPath(name) {
		return nil, &fs.PathError{Op: "open", Path: name, Err: ErrOutOfScope}
	}
	data, err := w.files.ReadFile(name)
	if err != nil {
		return nil, &fs.PathError{Op: "open", Path: name, Err: err}
	}
	return fstest.MapFS{name: &fstest.MapFile{Data: data}}.Open(name)
}

// Dir は worktree の直下からのパスのディレクトリ。直下なら空。
func dir(p string) string {
	d := path.Dir(p)
	if d == "." {
		return ""
	}
	return d
}

// collected は D2 の警告を集める。
type collected struct {
	files     Files
	inputPath string
	src       string
	// D2 のファイルの頭に足した行の数
	offset   int
	problems []Problem
}

func (c *collected) add(w d2ast.Error) {
	c.problems = append(c.problems, problems(c.files, c.inputPath, c.src, c.offset, []d2ast.Error{w})...)
}

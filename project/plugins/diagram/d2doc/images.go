package d2doc

import (
	"bytes"
	"context"
	"encoding/base64"
	"errors"
	"html"
	"mime"
	"net/url"
	"path"
	"regexp"
	"strings"

	"github.com/d2lang/d2/lib/imageasset"
	"github.com/d2lang/d2/lib/imgbundler"
	"github.com/d2lang/d2/lib/simplelog"
	"github.com/d2lang/d2/lib/svg"
)

var imageReference = regexp.MustCompile(svg.ImageReferencePattern)

// images は、D2 のファイルが指す手元の画像を worktree の中から読み、本家の CLI と同じく SVG に埋め込む。
// 本家の CLI は OS のファイルを読むので、読んだ中身を data URI にして D2 の画像の処理に渡す。
// URL の画像は、プラグインが通信できないのでそのまま残す。
//
// owldex-impl: plugins.diagram.imports
type images struct {
	files     Files
	inputPath string
	baseDir   string
	resolver  *imageasset.Resolver
	// 手元の画像の href ごとの、読んだ中身の data URI か、読めなかった理由
	loaded map[string]loaded
}

type loaded struct {
	dataURI string
	err     error
}

func newImages(files Files, inputPath string) *images {
	// D2 の CLI の、SVG に画像を埋め込むときの上限にそろえる。
	resolver, err := imageasset.NewDataOnly(imageasset.Limits{
		MaxFetchedBytes:           32 << 20,
		MaxEncodedBytes:           32 << 20,
		MaxDecompressedBytes:      32 << 20,
		MaxSVGBytes:               32 << 20,
		MaxDecodedWidth:           32_768,
		MaxDecodedHeight:          32_768,
		MaxDecodedPixels:          64 << 20,
		MaxAssets:                 4_096,
		MaxCumulativeEncodedBytes: 512 << 20,
		MaxCumulativeDecodedBytes: 512 << 20,
	})
	if err != nil {
		panic(err)
	}
	return &images{files: files, inputPath: inputPath, baseDir: dir(inputPath), resolver: resolver, loaded: map[string]loaded{}}
}

func isRemote(href string) bool {
	u, err := url.Parse(href)
	return err == nil && strings.HasPrefix(strings.ToLower(u.Scheme), "http")
}

func isData(href string) bool {
	return len(href) >= 5 && strings.EqualFold(href[:5], "data:")
}

// load は手元の画像 href（書かれたまま、HTML のエスケープを外したもの）を読み、data URI にする。
func (im *images) load(href string) loaded {
	if l, ok := im.loaded[href]; ok {
		return l
	}
	l := im.read(href)
	im.loaded[href] = l
	return l
}

func (im *images) read(href string) loaded {
	p := href
	if u, err := url.Parse(href); err == nil && u.Scheme == "" {
		p = u.Path
	}
	if path.IsAbs(p) {
		return loaded{err: ErrOutOfScope}
	}
	p = path.Join(im.baseDir, p)
	if p == ".." || strings.HasPrefix(p, "../") {
		return loaded{err: ErrOutOfScope}
	}
	data, err := im.files.ReadFile(p)
	if err != nil {
		return loaded{err: err}
	}
	media := mime.TypeByExtension(strings.ToLower(path.Ext(p)))
	if !strings.HasPrefix(media, "image/") {
		media = ""
	} else if i := strings.IndexByte(media, ';'); i >= 0 {
		media = media[:i]
	}
	return loaded{dataURI: "data:" + media + ";base64," + base64.StdEncoding.EncodeToString(data)}
}

// size は、図の中で画像を収めるための元の大きさを返す。D2 の CLI の svgBundleImageSize と同じ手順で、
// 手元の画像は読んだ中身から、URL の画像は読まずに分からないものとする。
func (im *images) size(ctx context.Context, source string) (float64, float64, bool) {
	if isRemote(source) || isData(source) {
		return 0, 0, false
	}
	l := im.load(source)
	if l.err != nil {
		return 0, 0, false
	}
	asset, err := im.resolver.ResolveReference(ctx, l.dataURI)
	if err != nil || asset == nil {
		return 0, 0, false
	}
	if asset.Kind() == imageasset.KindRaster {
		w, h := float64(asset.PixelWidth()), float64(asset.PixelHeight())
		return w, h, w > 0 && h > 0
	}
	data, err := asset.BytesContext(ctx)
	if err != nil {
		return 0, 0, false
	}
	return svg.IntrinsicSize(bytes.NewReader(data))
}

// embed は、SVG の中の手元の画像を data URI に置き換える。読めない画像があれば、
// D2 のファイルの中でその画像を書いた位置を添えて *Error で返す。
func (im *images) embed(ctx context.Context, out []byte, src string) ([]byte, error) {
	var problems []Problem
	replaced := map[string][]byte{}
	for _, m := range imageReference.FindAllSubmatch(out, -1) {
		raw := string(m[1])
		if _, ok := replaced[raw]; ok {
			continue
		}
		href := html.UnescapeString(raw)
		if isRemote(href) || isData(href) {
			continue
		}
		l := im.load(href)
		var uri []byte
		err := l.err
		if err == nil {
			var asset *imageasset.Resource
			asset, err = im.resolver.ResolveReference(ctx, l.dataURI)
			if err == nil {
				uri, err = asset.CompactDataURIContext(ctx)
			}
		}
		if err != nil {
			replaced[raw] = nil
			problems = append(problems, im.problem(src, href, err))
			continue
		}
		replaced[raw] = uri
	}
	if len(problems) > 0 {
		return nil, &Error{Problems: problems}
	}
	out = imageReference.ReplaceAllFunc(out, func(m []byte) []byte {
		sub := imageReference.FindSubmatchIndex(m)
		uri := replaced[string(m[sub[2]:sub[3]])]
		if uri == nil {
			return m
		}
		return append(append(append([]byte{}, m[:sub[2]]...), uri...), m[sub[3]:]...)
	})
	// D2 の CLI が埋め込みの最後にする処理（SVG の画像の代わりの絵を足す）を、手元の画像がないときも同じく通す。
	return imgbundler.BundleWithResolver(ctx, simplelog.Make(nil, nil, nil), out, imgbundler.BundleOptions{Resolver: im.resolver})
}

// problem は読めない画像の誤りを、D2 のファイルの中で href を書いた位置に置く。見つからなければ先頭に置く。
func (im *images) problem(src, href string, err error) Problem {
	msg := "画像 " + href + " を読めない: " + reason(err)
	line, col := 1, 1
	for _, needle := range []string{href, path.Base(href)} {
		if i := strings.Index(src, needle); i >= 0 {
			line, col = position(src, i)
			break
		}
	}
	return Problem{Path: im.inputPath, Line: line, Column: col, Message: msg}
}

func reason(err error) string {
	switch {
	case errors.Is(err, ErrOutOfScope):
		return ErrOutOfScope.Error()
	case errors.Is(err, ErrNotFound):
		return ErrNotFound.Error()
	}
	return err.Error()
}

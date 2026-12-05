package d2doc

import (
	"errors"
	"fmt"
	"strings"
	"unicode/utf8"

	"github.com/d2lang/d2/d2ast"
	"github.com/d2lang/d2/d2parser"
)

// Problem は図を描けない理由の 1 つ。行と桁は 1 から数え、桁は文字の数で数える。
type Problem struct {
	// worktree の直下からのパス
	Path    string
	Line    int
	Column  int
	Message string
}

func (p Problem) String() string {
	return fmt.Sprintf("%s:%d:%d: %s", p.Path, p.Line, p.Column, p.Message)
}

// Error は図を描けないときの誤り。
type Error struct {
	Problems []Problem
}

func (e *Error) Error() string {
	lines := make([]string, len(e.Problems))
	for i, p := range e.Problems {
		lines[i] = p.String()
	}
	return strings.Join(lines, "\n")
}

// owldex-impl: plugins.diagram.errors
// compileError は D2 の誤りを Problem に直す。D2 の桁は 0 から数えたバイトの数なので、
// その行の文字の数に数え直し、D2 が文の頭に付けた位置も外す。
// offset は、D2 のファイルの頭に足した行の数。
func compileError(files Files, inputPath, src string, offset int, err error) error {
	var pe *d2parser.ParseError
	if !errors.As(err, &pe) || len(pe.Errors) == 0 {
		var one d2ast.Error
		if errors.As(err, &one) {
			pe = &d2parser.ParseError{Errors: []d2ast.Error{one}}
		} else {
			return &Error{Problems: []Problem{{Path: inputPath, Line: 1, Column: 1, Message: err.Error()}}}
		}
	}
	return &Error{Problems: problems(files, inputPath, src, offset, pe.Errors)}
}

// problems は D2 の誤りや警告を Problem に直す。offset は、D2 のファイルの頭に足した行の数。
func problems(files Files, inputPath, src string, offset int, errs []d2ast.Error) []Problem {
	texts := map[string]string{inputPath: src}
	text := func(p string) string {
		if t, ok := texts[p]; ok {
			return t
		}
		data, err := files.ReadFile(p)
		if err != nil {
			texts[p] = ""
			return ""
		}
		texts[p] = string(data)
		return texts[p]
	}
	var out []Problem
	for _, e := range errs {
		p := e.Range.Path
		if p == "" {
			p = inputPath
		}
		start := e.Range.Start
		if p == inputPath {
			start.Line = max(start.Line-offset, 0)
		}
		msg := strings.TrimPrefix(e.Message, e.Range.String()+": ")
		out = append(out, Problem{
			Path:    p,
			Line:    start.Line + 1,
			Column:  charColumn(text(p), start.Line, start.Column),
			Message: msg,
		})
	}
	return out
}

// charColumn は、0 から数えた行 line の、0 から数えたバイトの位置 byteCol を、1 から数えた文字の桁にする。
func charColumn(text string, line, byteCol int) int {
	lines := strings.Split(text, "\n")
	if line < 0 || line >= len(lines) {
		return byteCol + 1
	}
	l := lines[line]
	if byteCol > len(l) {
		byteCol = len(l)
	}
	return utf8.RuneCountInString(l[:byteCol]) + 1
}

// position は text の中のバイトの位置 offset を、1 から数えた行と文字の桁にする。
func position(text string, offset int) (int, int) {
	before := text[:offset]
	line := strings.Count(before, "\n")
	start := strings.LastIndex(before, "\n") + 1
	return line + 1, utf8.RuneCountInString(before[start:]) + 1
}

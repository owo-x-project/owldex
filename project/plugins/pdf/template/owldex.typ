// owldex の正本を PDF に組むテンプレート。プラグインが文書モデルを JSON にして渡す。

#let accent = rgb("#1f4e79")
#let muted = luma(110)
#let rule-color = luma(190)
#let soft = rgb("#f3f5f8")

// ---- 文 ----

// 文の中のコード。箱に入れると行の途中で折り返せないので、背景は highlight で付ける。
// brk なら、区切りの字の後ろに幅のない空白を入れて折り返せるようにする（表の狭い列のため）。
#let code(s, brk: false) = highlight(
  fill: soft,
  extent: 1.5pt,
  text(
    font: ("DejaVu Sans Mono", "Noto Sans JP"),
    size: 0.92em,
    if brk { s.replace(regex("([/.:<_-])"), m => m.text + "\u{200B}") } else { s },
  ),
)

#let run(r) = if "note" in r { footnote(r.note.map(run).join()) } else {
  let body = if r.at("c", default: false) { code(r.s, brk: r.at("brk", default: false)) } else { r.s }
  if r.at("b", default: false) { body = strong(body) }
  if r.at("i", default: false) { body = emph(body) }
  if r.at("m", default: false) { body = highlight(body) }
  if r.at("sup", default: false) { body = super(body) }
  if r.at("sub", default: false) { body = sub(body) }
  if "url" in r { body = link(r.url, body) }
  if "label" in r { body = link(label(r.label), body) }
  body
}

#let runs(rs) = rs.map(run).join()

#let caption(title) = if title.len() > 0 {
  block(below: 0.5em, sticky: true, text(size: 0.9em, weight: "bold", fill: muted, runs(title)))
}

// ---- ブロック ----

#let fitted(src) = layout(size => {
  let img = image(src)
  let m = measure(img)
  let limit = 20cm
  let scale = calc.min(1, size.width / m.width, limit / m.height)
  align(center, image(src, width: m.width * scale))
})

#let view-table(t) = {
  for line in t.lead { par(line) }
  let n = t.columns.len()
  let al(i) = if t.columns.at(i).numeric { right } else { left }
  let cells = ()
  for (i, c) in t.columns.enumerate() {
    cells.push(table.cell(align: al(i), fill: soft, strong(c.heading)))
  }
  for r in t.rows {
    if r.kind == "group" {
      cells.push(table.cell(colspan: n, fill: soft.darken(3%), strong(r.cells.at(0))))
    } else {
      for i in range(n) {
        let v = r.cells.at(i, default: "")
        let body = if r.kind == "row" { v } else { strong(v) }
        let fill = if r.kind == "subtotal" { soft } else if r.kind == "total" { soft.darken(5%) } else { none }
        cells.push(table.cell(align: al(i), fill: fill, body))
      }
    }
  }
  table(columns: n, stroke: 0.5pt + rule-color, inset: (x: 6pt, y: 4pt), ..cells)
}

#let place-box(color, label, text-body, place) = block(
  width: 100%,
  inset: 8pt,
  radius: 3pt,
  stroke: 0.6pt + color,
  fill: color.lighten(92%),
  {
    text(size: 0.85em, weight: "bold", fill: color, label)
    h(0.6em)
    text(size: 0.85em, fill: muted, code(place))
    if text-body != "" {
      block(above: 0.5em, text(size: 0.85em, raw(text-body, block: true)))
    }
  },
)

#let blk(b) = {
  let kids(bs) = bs.map(blk).join()
  let t = b.t
  if t == "section" {
    [#heading(level: b.level + 1, runs(b.title))#label(b.label)]
    kids(b.blocks)
  } else if t == "para" {
    par(runs(b.runs))
  } else if t == "ulist" {
    list(..b.items.map(i => kids(i)))
  } else if t == "olist" {
    enum(..b.items.map(i => kids(i)))
  } else if t == "dlist" {
    for item in b.items {
      let head = block(sticky: true, below: 0.45em, text(weight: "bold", runs(item.term)))
      if "label" in item { [#head#label(item.label)] } else { head }
      pad(left: 1.2em, kids(item.blocks))
    }
  } else if t == "code" {
    caption(b.title)
    let lang = b.at("lang", default: none)
    block(
      width: 100%,
      inset: 8pt,
      radius: 3pt,
      fill: soft,
      text(size: 0.85em, raw(b.text, lang: lang, block: true)),
    )
  } else if t == "table" {
    caption(b.title)
    let n = b.cols.len()
    let cells = ()
    for (ri, row) in b.rows.enumerate() {
      for c in row {
        let fill = if b.header and ri == 0 { soft } else { none }
        let body = kids(c)
        cells.push(table.cell(fill: fill, if b.header and ri == 0 { strong(body) } else { body }))
      }
    }
    table(
      columns: b.cols.map(w => w * 1fr),
      stroke: 0.5pt + rule-color,
      inset: (x: 6pt, y: 5pt),
      ..cells,
    )
  } else if t == "image" or t == "diagram" {
    figure(fitted(b.src), caption: if b.title.len() > 0 { runs(b.title) } else { none }, supplement: none, numbering: none)
  } else if t == "vtable" {
    caption(b.title)
    view-table(b.table)
  } else if t == "note" {
    place-box(muted, b.text, "", b.place)
  } else if t == "error" {
    place-box(rgb("#b42318"), "表示できない", b.text, b.place)
  } else if t == "admonition" {
    block(width: 100%, inset: (left: 10pt, y: 6pt), stroke: (left: 2pt + accent), {
      text(weight: "bold", fill: accent, b.label)
      kids(b.blocks)
    })
  } else if t == "box" {
    if b.style == "open" {
      caption(b.title)
      kids(b.blocks)
    } else {
      block(width: 100%, inset: 8pt, radius: 3pt, stroke: 0.5pt + rule-color, {
        caption(b.title)
        kids(b.blocks)
      })
    }
  } else if t == "hr" {
    line(length: 100%, stroke: 0.5pt + rule-color)
  } else if t == "pagebreak" {
    pagebreak(weak: true)
  }
}

#let blocks(bs) = bs.map(blk).join()

// ---- 全体 ----

#let render(model) = {
  set document(title: model.cover.title)
  set text(font: "Noto Sans JP", size: 10pt, lang: "ja", region: "jp")
  set par(justify: true, leading: 0.9em, spacing: 1.1em)
  show raw: set text(font: ("DejaVu Sans Mono", "Noto Sans JP"))
  show link: set text(fill: accent)
  show footnote.entry: set text(size: 8pt)
  set list(indent: 0.4em, body-indent: 0.6em)
  set enum(indent: 0.4em, body-indent: 0.6em)
  set table(align: left + top)
  show table: set par(justify: false)
  show table: set text(size: 9pt)
  show heading: set text(fill: accent)
  show heading.where(level: 1): it => {
    set text(size: 18pt)
    block(below: 1.2em, {
      it.body
      v(0.3em)
      line(length: 100%, stroke: 1pt + accent)
    })
  }
  show heading.where(level: 2): set text(size: 14pt)
  show heading.where(level: 2): set block(above: 1.8em, below: 0.9em)
  show heading.where(level: 3): set text(size: 12pt)
  show heading.where(level: 3): set block(above: 1.5em, below: 0.8em)
  show heading.where(level: 4): set text(size: 11pt)

  set page(paper: "a4", margin: (x: 22mm, top: 25mm, bottom: 22mm))

  // 表紙
  page(numbering: none, {
    v(30%)
    text(size: 26pt, weight: "bold", fill: accent, model.cover.title)
    v(0.8em)
    line(length: 100%, stroke: 1.2pt + accent)
    v(0.8em)
    text(size: 12pt, fill: muted, model.cover.description)
  })

  // 目次
  counter(page).update(1)
  page(numbering: "i", {
    show outline.entry.where(level: 1): it => {
      v(0.6em, weak: true)
      strong(it)
    }
    outline(title: "目次", depth: 2, indent: 1.2em)
  })

  // 本文
  counter(page).update(1)
  for d in model.docs {
    page(
      numbering: "1",
      header: context {
        set text(size: 8pt, fill: muted)
        align(right, d.title)
        v(-0.4em)
        line(length: 100%, stroke: 0.4pt + rule-color)
      },
      {
        [#heading(level: 1, d.title)#label(d.label)]
        blocks(d.blocks)
      },
    )
  }
}

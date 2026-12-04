//! 比べるための正規化。NFKC をかけ、小文字にそろえ、正規化した後の位置から元の位置に戻せるようにする。

use icu_normalizer::ComposingNormalizerBorrowed;

/// 正規化した文字列と、元の文字列の位置への対応。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Normalized {
    pub text: String,
    /// 正規化した文字列のバイトごとの、元の文字列のかたまりの番号。
    seg_of: Vec<u32>,
    /// 元の文字列のかたまりのバイトの範囲。1 つのかたまりは、まとめて正規化した文字の並び。
    segs: Vec<(u32, u32)>,
}

impl Normalized {
    /// 正規化した文字列のバイトの範囲を、元の文字列のバイトの範囲に戻す。
    pub fn original(&self, start: usize, end: usize) -> (usize, usize) {
        let first = self.segs[self.seg_of[start] as usize];
        let last = self.segs[self.seg_of[end - 1] as usize];
        (first.0 as usize, last.1 as usize)
    }
}

/// 比べるための形にする。位置の対応を作らない。
pub fn fold(s: &str) -> String {
    lower(&nfkc().normalize(s))
}

/// 比べるための形にし、元の位置への対応を作る。
///
/// NFKC は文字ごとにかけたものと文字列にかけたものが食い違うことがある（結合文字、半角の濁点など）。
/// そこで、前の文字とまとめて正規化したときに結果が変わる文字を前のかたまりに含め、
/// かたまりごとに正規化する。
pub fn normalize(s: &str) -> Normalized {
    let n = nfkc();
    let mut out = Normalized::default();
    let mut bounds: Vec<(usize, usize)> = vec![];
    for (i, c) in s.char_indices() {
        let end = i + c.len_utf8();
        if let Some(last) = bounds.last_mut()
            && !c.is_ascii()
            && joins(&n, &s[last.0..i], &s[i..end])
        {
            last.1 = end;
            continue;
        }
        bounds.push((i, end));
    }
    for (start, end) in bounds {
        let seg = &s[start..end];
        let folded = if seg.is_ascii() {
            seg.to_ascii_lowercase()
        } else {
            lower(&n.normalize(seg))
        };
        let index = out.segs.len() as u32;
        out.segs.push((start as u32, end as u32));
        out.seg_of.extend(std::iter::repeat_n(index, folded.len()));
        out.text.push_str(&folded);
    }
    out
}

fn nfkc() -> ComposingNormalizerBorrowed<'static> {
    ComposingNormalizerBorrowed::new_nfkc()
}

/// `next` を前のかたまりとまとめて正規化すると、別々に正規化したものと変わるか。
fn joins(n: &ComposingNormalizerBorrowed<'static>, prev: &str, next: &str) -> bool {
    let both = format!("{prev}{next}");
    let together = n.normalize(&both);
    let apart_prev = n.normalize(prev);
    let apart_next = n.normalize(next);
    together.len() != apart_prev.len() + apart_next.len()
        || !together.starts_with(apart_prev.as_ref())
        || !together.ends_with(apart_next.as_ref())
}

/// 小文字にする。文脈で形の変わる文字（語末のシグマなど）も、語と本文で同じになるよう 1 文字ずつ変える。
fn lower(s: &str) -> String {
    if s.is_ascii() {
        s.to_ascii_lowercase()
    } else {
        s.chars().flat_map(char::to_lowercase).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn かたまりごとの正規化は文字列全体の正規化と同じになる() {
        for s in [
            "ｶﾞｷﾞｸﾞ",
            "㌔ﬁ①Ａｂｃ",
            "e\u{301}\u{323}x",
            "\u{1100}\u{1161}\u{11a8}",
            "正本の差分ｳﾞ",
            "ΟΔΟΣ",
        ] {
            assert_eq!(normalize(s).text, fold(s), "{s}");
        }
    }

    #[test]
    fn 半角の濁点は前の文字とまとめて元の位置に戻す() {
        let s = "aｶﾞb";
        let n = normalize(s);
        let start = n.text.find('ガ').unwrap();
        let (a, b) = n.original(start, start + 'ガ'.len_utf8());
        assert_eq!(&s[a..b], "ｶﾞ");
    }

    #[test]
    fn 一文字が複数の文字になったものは元の一文字に戻す() {
        let s = "x㌔y";
        let n = normalize(s);
        let start = n.text.find("キロ").unwrap();
        assert_eq!(n.original(start, start + 3), (1, 1 + '㌔'.len_utf8()));
        let (a, b) = n.original(start + 3, start + 6);
        assert_eq!(&s[a..b], "㌔");
    }
}

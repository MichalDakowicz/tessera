#[derive(Debug, PartialEq)]
pub(super) enum Found {
    Lnk(String),
    Aumid(String),
}

/// Printable-ASCII runs of at least `min` characters, with their byte offset.
/// UTF-16 text is found by looking at both byte alignments.
fn runs(b: &[u8], min: usize) -> Vec<(usize, String, bool)> {
    let mut out = vec![];
    // Single-byte text.
    let mut start = None;
    for i in 0..=b.len() {
        let ok = i < b.len() && (0x20..0x7F).contains(&b[i]);
        match (ok, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= min {
                    out.push((s, String::from_utf8_lossy(&b[s..i]).into_owned(), false));
                }
                start = None;
            }
            _ => {}
        }
    }
    // UTF-16LE text, at either alignment.
    for parity in 0..2 {
        let mut s: Option<usize> = None;
        let mut text = String::new();
        let mut i = parity;
        while i < b.len() {
            let ok = i + 1 < b.len() && b[i + 1] == 0 && (0x20..0x7F).contains(&b[i]);
            if ok {
                if s.is_none() {
                    s = Some(i);
                    text.clear();
                }
                text.push(b[i] as char);
            } else if let Some(st) = s.take() {
                if text.len() >= min {
                    out.push((st, text.clone(), true));
                }
            }
            i += 2;
        }
    }
    out
}

fn is_aumid(s: &str) -> bool {
    s.contains('!')
        && s.contains('_')
        && !s.contains(' ')
        && !s.contains('\\')
        && !s.contains('/')
        && s.len() <= 130
        && !s.to_lowercase().ends_with(".png")
}

/// Pins found in a `Favorites` blob, in order of first appearance.
pub(super) fn parse_favorites(b: &[u8], dir_has: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let mut hits: Vec<(usize, Found)> = vec![];
    for (off, s, utf16) in runs(b, 6) {
        let lower = s.to_lowercase();
        if lower.ends_with(".lnk") && !s.contains('\\') && dir_has(&s) {
            hits.push((off, Found::Lnk(s)));
        } else if utf16 && is_aumid(&s) {
            hits.push((off, Found::Aumid(s)));
        }
    }
    hits.sort_by_key(|h| h.0);
    let mut seen = std::collections::HashSet::new();
    hits.into_iter()
        .filter_map(|(_, f)| {
            let key = match &f {
                Found::Lnk(s) | Found::Aumid(s) => s.to_lowercase(),
            };
            seen.insert(key).then_some(f)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect()
    }

    #[test]
    fn keeps_order_and_dedupes() {
        let mut b = vec![0u8, 0x6E, 1, 0];
        b.extend(b"Discord.lnk");
        b.extend([0, 0, 0xFF]);
        b.extend(utf16("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        b.extend([0, 0]);
        b.extend(utf16("Visual Studio Code.lnk"));
        b.extend([0, 0]);
        b.extend(utf16("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"));
        b.extend(utf16("Assets\\Square44x44Logo.png"));
        let got = parse_favorites(&b, &|n: &str| n != "Missing.lnk");
        assert_eq!(
            got,
            vec![
                Found::Lnk("Discord.lnk".into()),
                Found::Aumid("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into()),
                Found::Lnk("Visual Studio Code.lnk".into()),
            ]
        );
    }

    #[test]
    fn ignores_shortcuts_that_are_not_pinned() {
        let mut b = vec![];
        b.extend(b"COMET(~1.LNK");
        let got = parse_favorites(&b, &|_n: &str| false);
        assert!(got.is_empty());
    }
}

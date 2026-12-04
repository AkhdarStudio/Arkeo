//! Display-only bidi boundaries for mixed-script UI phrases. Never add these controls to stored
//! paths, queries or clipboard text. Text alignment alone does not set a shaper's reading order.

/// An explicitly RTL display phrase. DirectWrite versions used by supported Windows builds
/// honor embedding controls even when they do not honor the newer Unicode isolate controls.
pub fn rtl_phrase(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    format!("\u{202b}{text}\u{202c}")
}

/// Keep a trailing Latin keyboard hint separate from a Latin folder name. Otherwise both
/// form one LTR run and the shortcut, rather than the folder, sits next to the Arabic verb.
pub fn rtl_hint(text: &str) -> String {
    if let Some((phrase, shortcut)) = text.rsplit_once(" (")
        && shortcut.ends_with(')')
        && shortcut.is_ascii()
        && shortcut.contains('+')
    {
        // A strong RTL boundary prevents the Latin folder and shortcut from merging into
        // one LTR run when explicit embedding controls are removed by bidi rule X9.
        return rtl_phrase(&format!("{phrase}\u{200f} \u{202a}({shortcut}\u{202c}"));
    }
    rtl_phrase(text)
}

/// A status summary whose independently directed phrases are separated by a middle dot.
/// Each count with an Arabic label reads RTL while a size such as `1.2 MB` stays LTR.
pub fn rtl_summary(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let parts = text
        .split(" · ")
        .map(|part| {
            let direction = if crate::text_input::text_is_rtl(part) {
                '\u{202b}'
            } else {
                '\u{202a}'
            };
            format!("{direction}{part}\u{202c}")
        })
        .collect::<Vec<_>>()
        .join(" · ");
    rtl_phrase(&parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_summary_preserves_numbers_and_isolates_each_phrase() {
        let text = "106 عناصر · 22 عناصر مخفية (Ctrl+H للإظهار)";
        let display = rtl_summary(text);
        assert_eq!(display.matches('\u{202b}').count(), 3);
        assert_eq!(display.matches('\u{202c}').count(), 3);
        assert_eq!(
            display
                .chars()
                .filter(|c| !matches!(c, '\u{202b}' | '\u{202a}' | '\u{202c}'))
                .collect::<String>(),
            text
        );
        assert!(rtl_summary("").is_empty());
        assert!(rtl_phrase("").is_empty());
    }

    // The default GPUI test context uses NoopTextSystem: it places every character LTR and
    // cannot test bidi geometry. Exercise the same DirectWrite shaper as the Windows app.
    #[cfg(windows)]
    #[test]
    fn arabic_search_and_status_shape_in_reading_order() {
        let text_system = gpui::WindowTextSystem::new(std::sync::Arc::new(gpui::TextSystem::new(
            gpui_windows::test_text_system().expect("DirectWrite text system"),
        )));
        {
            let shape = |text: &str| {
                text_system.shape_line(
                    text.to_owned().into(),
                    gpui::px(14.),
                    &[gpui::TextRun {
                        len: text.len(),
                        font: gpui::Font {
                            family: "Segoe UI".into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    }],
                    None,
                )
            };
            let x = |line: &gpui::ShapedLine, index| {
                line.runs
                    .iter()
                    .flat_map(|r| &r.glyphs)
                    .find(|g| g.index == index)
                    .expect("glyph for the first character")
                    .position
                    .x
            };
            let hint = rtl_hint("بحث في mohmd (Ctrl+F)");
            let line = shape(&hint);
            assert!(
                x(&line, hint.find('ب').unwrap()) > x(&line, hint.find("mohmd").unwrap()),
                "Arabic search verb on the right of the folder name"
            );
            assert!(
                x(&line, hint.find("mohmd").unwrap()) > x(&line, hint.find("Ctrl").unwrap()),
                "folder follows Arabic verb, with shortcut further left: folder={:?}, shortcut={:?}",
                x(&line, hint.find("mohmd").unwrap()),
                x(&line, hint.find("Ctrl").unwrap())
            );
            let summary = rtl_summary("106 عناصر · 22 عناصر مخفية");
            let line = shape(&summary);
            let count = summary.find("106").unwrap();
            assert!(
                x(&line, count) > x(&line, summary.find("22").unwrap()),
                "item count precedes hidden count from the right"
            );
            assert!(x(&line, count) < x(&line, count + 1));
            assert!(
                x(&line, count + 1) < x(&line, count + 2),
                "digits are never reversed"
            );
        }
    }
}

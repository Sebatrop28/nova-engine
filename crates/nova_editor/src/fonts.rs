use egui::{FontData, FontDefinitions, FontFamily};
use nova_editor::i18n::Locale;

const SC_NAME: &str = "NovaEditorCJKSC-Regular";
const JP_NAME: &str = "NovaEditorCJKJP-Regular";
const SC_FONT: &[u8] = include_bytes!("../assets/fonts/NovaEditorCJKSC-Regular.otf");
const JP_FONT: &[u8] = include_bytes!("../assets/fonts/NovaEditorCJKJP-Regular.otf");
const FAMILIES: [FontFamily; 2] = [FontFamily::Proportional, FontFamily::Monospace];

pub(crate) fn prefers_japanese(locale: Locale) -> bool {
    locale == Locale::Ja
}

pub(crate) fn definitions(locale: Locale) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, data) in [(SC_NAME, SC_FONT), (JP_NAME, JP_FONT)] {
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_static(data).into());
    }
    let order = if prefers_japanese(locale) {
        [JP_NAME, SC_NAME]
    } else {
        [SC_NAME, JP_NAME]
    };
    for family in FAMILIES {
        fonts
            .families
            .get_mut(&family)
            .expect("egui default family")
            .extend(order.map(str::to_owned));
    }
    fonts
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, FontId, RawInput};
    use nova_editor::i18n::{tr, TextKey};

    #[test]
    fn egui_loads_both_fallbacks_after_the_default_fonts_in_locale_order() {
        let ctx = Context::default();
        let defaults = FontDefinitions::default();
        for locale in [Locale::En, Locale::Zh, Locale::Ja, Locale::En] {
            ctx.set_fonts(definitions(locale));
            let order = match locale {
                Locale::Ja => [JP_NAME, SC_NAME],
                _ => [SC_NAME, JP_NAME],
            };
            let _ = ctx.run(RawInput::default(), |ctx| {
                ctx.fonts(|fonts| {
                    for family in FAMILIES {
                        let fonts = &fonts.definitions().families[&family];
                        let defaults = &defaults.families[&family];
                        assert_eq!(&fonts[..defaults.len()], defaults);
                        assert_eq!(&fonts[defaults.len()..], order);
                    }
                });
            });
        }
    }

    #[test]
    fn egui_has_glyphs_for_both_catalogs_and_all_language_names() {
        let ctx = Context::default();
        for locale in [Locale::En, Locale::Ja] {
            ctx.set_fonts(definitions(locale));
            let _ = ctx.run(RawInput::default(), |ctx| {
                ctx.fonts_mut(|fonts| {
                    for family in FAMILIES {
                        let font = FontId::new(14.0, family);
                        let mut check = |text: &str| {
                            for c in text.chars().filter(|c| !c.is_whitespace()) {
                                assert!(
                                    fonts.has_glyph(&font, c),
                                    "missing glyph {c:?} in {text:?} ({locale:?}, {font:?})"
                                );
                            }
                        };
                        for language in Locale::ALL {
                            check(language.native_name());
                        }
                        for &key in TextKey::ALL {
                            check(tr(Locale::Zh, key));
                            check(tr(Locale::Ja, key));
                        }
                    }
                });
            });
        }
    }
}

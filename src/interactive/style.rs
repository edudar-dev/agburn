use std::env;

#[derive(Clone, Copy)]
pub(super) struct Theme(Option<Palette>);

#[derive(Clone, Copy)]
struct Palette {
    background: &'static str,
    surface: &'static str,
    text: &'static str,
    accent: &'static str,
    selection: &'static str,
}

// sRGB equivalents of the brand's 35° OKLCH palette.
const LIGHT: Palette = Palette {
    background: "253;245;242",
    surface: "255;255;255",
    text: "35;23;20",
    accent: "139;55;34",
    selection: "255;231;223",
};
const DARK: Palette = Palette {
    background: "15;10;8",
    surface: "27;20;18",
    text: "240;229;226",
    accent: "248;145;119",
    selection: "54;32;26",
};

impl Theme {
    /// Avoid guessing RGB support on limited-color terminals.
    pub(super) fn terminal() -> Self {
        let rgb = env::var("COLORTERM").is_ok_and(|value| {
            value.eq_ignore_ascii_case("truecolor") || value.eq_ignore_ascii_case("24bit")
        });
        if !rgb
            || env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
            || env::var("TERM").is_ok_and(|value| value == "dumb")
        {
            return Self(None);
        }
        #[cfg(windows)]
        if !crossterm::ansi_support::supports_ansi() {
            return Self(None);
        }
        let light = env::var("COLORFGBG").is_ok_and(|value| {
            matches!(
                value
                    .rsplit(';')
                    .next()
                    .and_then(|bg| bg.parse::<u8>().ok()),
                Some(7 | 9..=15)
            )
        });
        Self(Some(if light { LIGHT } else { DARK }))
    }

    pub(super) fn background(self) -> String {
        self.0.map_or_else(String::new, |palette| {
            format!("\x1b[48;2;{}m", palette.background)
        })
    }

    /// Keep the spinner's position independent of the wordmark.
    pub(super) fn banner(self, line: &str, status: &str) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        let rest = line.strip_prefix(status).unwrap_or_default();
        let status = &line[..line.len() - rest.len()];
        format!(
            "\x1b[48;2;{}m\x1b[38;2;{}m{status}\x1b[38;2;{}m{rest}\x1b[0m",
            palette.surface, palette.accent, palette.text
        )
    }

    pub(super) fn row(self, line: &str, selected: bool) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        if selected && !line.is_empty() {
            let (marker, rest) = line.split_at(1);
            format!(
                "\x1b[48;2;{}m\x1b[38;2;{}m{marker}\x1b[38;2;{}m{rest}\x1b[0m",
                palette.selection, palette.accent, palette.text
            )
        } else {
            format!(
                "\x1b[48;2;{}m\x1b[38;2;{}m{line}\x1b[0m",
                palette.background, palette.text
            )
        }
    }
}

use agburn::render::{WatchList, clip};
use std::{env, fmt::Write};

#[derive(Clone, Copy)]
pub(super) struct Theme(Option<Palette>);

#[derive(Clone, Copy)]
struct Palette {
    background: &'static str,
    surface: &'static str,
    text: &'static str,
    accent: &'static str,
    selection: &'static str,
    ink: u8,
    bar: u8,
}

// sRGB equivalents of the brand's 35° OKLCH palette.
const LIGHT: Palette = Palette {
    background: "253;245;242",
    surface: "255;255;255",
    text: "35;23;20",
    accent: "139;55;34",
    selection: "255;231;223",
    ink: 28,
    bar: 202,
};
const DARK: Palette = Palette {
    background: "15;10;8",
    surface: "27;20;18",
    text: "240;229;226",
    accent: "248;145;119",
    selection: "54;32;26",
    ink: 188,
    bar: 45,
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

    /// Paint the already clipped body using the same columns as the table.
    pub(super) fn session(self, line: &str, list: &WatchList, name: &str, share: f64) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        let selected = line.starts_with("> ");
        let base = if selected {
            palette.selection
        } else {
            palette.background
        };
        let ink = rgb(name, palette.ink, INK_CHROMA);
        let mut out = format!("\x1b[48;2;{base}m\x1b[38;2;{}m", palette.accent);
        let (marker, body) = line.split_at(clip(line, 2).len());
        out.push_str(marker);
        let label = if body.starts_with(name) {
            0..list.agent_width
        } else {
            list.model.clone()
        };
        let prefix = clip(body, label.start);
        let end = clip(body, label.end);
        let _ = write!(
            out,
            "\x1b[38;2;{}m{prefix}\x1b[38;2;{ink}m{}",
            palette.text,
            &end[prefix.len()..]
        );
        let before = clip(body, list.total.start);
        let total = clip(body, list.total.end);
        let amount = &total[before.len()..];
        let filled = (list.total.len() as f64 * share).round() as usize;
        let (bar, tail) = amount.split_at(clip(amount, filled).len());
        let _ = write!(
            out,
            "\x1b[38;2;{}m{}\x1b[38;2;{ink}m",
            palette.text,
            &before[end.len()..]
        );
        if !bar.is_empty() {
            let _ = write!(
                out,
                "\x1b[48;2;{}m{bar}\x1b[48;2;{base}m",
                rgb(name, palette.bar, BAR_CHROMA)
            );
        }
        let _ = write!(
            out,
            "{tail}\x1b[38;2;{}m{}\x1b[0m",
            palette.text,
            &body[total.len()..]
        );
        out
    }

    pub(super) fn details(self, name: &'static str) -> impl Fn(String, bool) -> String {
        move |line, agent| {
            let Some(palette) = self.0 else { return line };
            let ink = if agent {
                rgb(name, palette.ink, INK_CHROMA)
            } else {
                palette.text.to_owned()
            };
            format!(
                "\x1b[48;2;{}m\x1b[38;2;{ink}m{line}\x1b[0m",
                palette.surface
            )
        }
    }

    pub(super) fn row(self, line: &str) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        format!(
            "\x1b[48;2;{}m\x1b[38;2;{}m{line}\x1b[0m",
            palette.background, palette.text
        )
    }
}

fn hue(name: &str) -> u32 {
    const FNV_OFFSET: u32 = 2_166_136_261;
    const FNV_PRIME: u32 = 16_777_619;
    let hash = name
        .trim()
        .to_lowercase()
        .bytes()
        .fold(FNV_OFFSET, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(FNV_PRIME)
        });
    (60 + hash % 310) % 360
}

// Equal channel ranges preserve hue across themes. Bound the brightest light
// ink and darkest dark ink so even yellow and blue contrast with the bars.
const INK_CHROMA: u8 = 60;
const BAR_CHROMA: u8 = 32;

fn rgb(name: &str, base: u8, chroma: u8) -> String {
    let angle = hue(name);
    let high = base + chroma;
    let step = ((angle % 60) * u32::from(chroma) / 60) as u8;
    let rise = base + step;
    let fall = high - step;
    let (r, g, b) = match angle / 60 {
        0 => (high, rise, base),
        1 => (fall, high, base),
        2 => (base, high, rise),
        3 => (base, fall, high),
        4 => (rise, base, high),
        _ => (high, base, fall),
    };
    format!("{r};{g};{b}")
}

#[test]
fn canonical_names_have_stable_hues() {
    for (name, expected) in [
        ("codex", 236),
        ("claude", 353),
        ("antigravity", 67),
        (" UNFamiliar ", 201),
        ("测试", 101),
    ] {
        assert_eq!(hue(name), expected);
    }
}

#[test]
fn total_fill_scales_to_the_full_list_and_ignores_zero() {
    let theme = Theme(Some(DARK));
    let list = WatchList {
        agent_width: 5,
        total: 8..14,
        ..WatchList::default()
    };
    let line = "> codex   $12.00";
    let half = theme.session(line, &list, "codex", 0.5);
    assert!(half.contains("$12\x1b[48;2;"), "{half}");
    let empty = theme.session(line, &list, "codex", 0.0);
    assert!(empty.contains("$12.00"));
}

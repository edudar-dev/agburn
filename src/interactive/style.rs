use agburn::render::{Emphasis, WatchList, clip};
use std::{env, fmt::Write};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy)]
pub(super) struct Theme(Option<Palette>);

#[derive(Clone, Copy)]
struct Palette {
    background: &'static str,
    surface: &'static str,
    text: &'static str,
    accent: &'static str,
    selection: &'static str,
    muted: &'static str,
    track: &'static str,
    ink: u8,
    bar: u8,
}

// sRGB equivalents of the brand's 35° OKLCH palette.
const LIGHT: Palette = Palette {
    background: "255;244;241",
    surface: "255;255;255",
    text: "33;24;22",
    accent: "144;49;26",
    selection: "239;210;202",
    muted: "88;78;75",
    track: "209;197;194",
    ink: 28,
    bar: 202,
};
const DARK: Palette = Palette {
    background: "16;9;8",
    surface: "28;20;18",
    text: "238;230;228",
    accent: "240;150;127",
    selection: "47;29;25",
    muted: "168;160;158",
    track: "51;43;42",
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
        let bg = env::var("COLORFGBG")
            .ok()
            .and_then(|value| value.rsplit(';').next()?.parse().ok());
        let light = matches!(bg, Some(7 | 9..=15));
        Self(Some(if light { LIGHT } else { DARK }))
    }

    pub(super) fn background(self) -> String {
        self.0.map_or_else(String::new, |palette| {
            format!("\x1b[48;2;{}m", palette.background)
        })
    }

    /// Paint unused list cells with the same background as unselected sessions.
    pub(super) fn empty_list_row(self, width: usize) -> String {
        let spaces = " ".repeat(width);
        if self.0.is_none() {
            return spaces;
        }
        format!("{}{spaces}\x1b[0m", self.background())
    }

    /// Preserve the divider's cell spacing and let the two surfaces mark the boundary.
    pub(super) fn divider(self) -> String {
        let Some(palette) = self.0 else {
            return super::DIVIDER.to_owned();
        };
        format!(
            "{}\x1b[38;2;{}m │\x1b[48;2;{}m ",
            self.background(),
            palette.background,
            palette.surface
        )
    }

    /// Keep the spinner's position independent of the wordmark.
    pub(super) fn banner(self, line: &str, status: &str) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        let rest = line.strip_prefix(status).unwrap_or("");
        let status = &line[..line.len() - rest.len()];
        format!(
            "\x1b[48;2;{}m\x1b[38;2;{}m{status}\x1b[38;2;{}m{rest}\x1b[0m",
            palette.surface, palette.accent, palette.text
        )
    }

    /// Paint the animated cell with the same style as the surrounding status.
    pub(super) fn status(self, text: &str) -> String {
        let Some(palette) = self.0 else {
            return text.to_owned();
        };
        format!("{}\x1b[1;38;2;{}m{text}", self.background(), palette.accent)
    }

    pub(super) fn active_tab(self, tab: &str) -> String {
        if self.0.is_some() {
            format!(" {tab} ")
        } else {
            format!("[{tab}]")
        }
    }

    pub(super) fn tabs(self, line: &str, status: &str, tab: &str) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        let Some(labels) = line.strip_prefix(status) else {
            return self.banner(line, status);
        };
        let Some((inactive, after)) = labels.split_once(&self.active_tab(tab)) else {
            return format!(
                "{}\x1b[22;38;2;{}m{labels}\x1b[0m",
                self.status(status),
                palette.muted
            );
        };
        let (after, clock) = after
            .rsplit_once("  ")
            .filter(|(_, clock)| clock.contains(':'))
            .unwrap_or((after, ""));
        let active = format!(
            "\x1b[1;48;2;{}m\x1b[38;2;{}m {tab} \x1b[0m",
            palette.accent, palette.background
        );
        format!(
            "{}\x1b[22;38;2;{}m{inactive}{active}{}\x1b[38;2;{}m{after}{}\x1b[38;2;{}m{clock}\x1b[0m",
            self.status(status),
            palette.muted,
            self.background(),
            palette.muted,
            if clock.is_empty() { "" } else { "  " },
            palette.accent
        )
    }

    /// Highlight the spend and recency marker independently of the range.
    pub(super) fn summary(self, line: &str) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        let (amount, rest) = line.split_once(' ').unwrap_or((line, ""));
        let muted = palette.muted;
        let accent = palette.accent;
        let rest = rest.replace('●', &format!("\x1b[1;38;2;{accent}m●\x1b[22;38;2;{muted}m"));
        format!(
            "{}\x1b[1;38;2;{accent}m{amount}\x1b[22;38;2;{muted}m {rest}\x1b[0m",
            self.background()
        )
    }

    /// Keep action keys visible against the footer surface.
    pub(super) fn actions(self, line: &str, width: usize) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        let mut out = format!("\x1b[48;2;{}m", palette.surface);
        let line = line.replace("Enter Details", "↵ Details");
        for (index, action) in line.split("  ").enumerate() {
            if index != 0 {
                out.push_str("  ");
            }
            if action == "q Quit" {
                out.push_str(action);
                continue;
            }
            let (key, label) = action.split_once(' ').unwrap_or((action, ""));
            let _ = write!(
                out,
                "\x1b[1;38;2;{}m{key}\x1b[22;38;2;{}m{}{}",
                palette.accent,
                palette.text,
                if label.is_empty() { "" } else { " " },
                label
            );
        }
        out.push_str(&" ".repeat(width.saturating_sub(line.width())));
        out.push_str("\x1b[0m");
        out
    }

    /// Highlight the active sort column without interpreting user-supplied titles.
    pub(super) fn report_header(self, line: &str) -> String {
        let Some(palette) = self.0 else {
            return line.to_owned();
        };
        let mut out = format!("\x1b[1;48;2;{}m", palette.surface);
        for (index, field) in line.split('│').enumerate() {
            if index > 0 {
                let _ = write!(out, "\x1b[38;2;{}m│", palette.track);
            }
            let color = if field.contains('↓') {
                palette.accent
            } else {
                palette.muted
            };
            let _ = write!(out, "\x1b[38;2;{color}m{field}");
        }
        out.push_str("\x1b[0m");
        out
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
        let [ink, normal, picked] = agent_colors(name, palette);
        let mut out = format!("\x1b[48;2;{base}m\x1b[38;2;{}m", palette.accent);
        let (marker, body) = line.split_at(clip(line, 2).len());
        if selected && list.numbers.is_some() && marker.width() == 2 {
            out.push_str("▸ ");
            out.push_str("\x1b[1m");
        } else {
            out.push_str(marker);
        }
        let label = if body.starts_with(name) {
            0..list.agent_width
        } else {
            list.model.clone()
        };
        let prefix = clip(body, label.start);
        let end = clip(body, label.end);
        let before = clip(body, list.total.start);
        let total = clip(body, list.total.end);
        let amount = &total[before.len()..];
        let filled = (list.total.len() as f64 * share).round() as usize;
        let (bar, tail) = amount.split_at(clip(amount, filled).len());
        let text = palette.text;
        let label = &end[prefix.len()..];
        let gap = &before[end.len()..];
        let rest = &body[total.len()..];
        let _ = write!(out, "\x1b[38;2;{text}m{prefix}\x1b[1;38;2;{ink}m{label}");
        if !selected {
            out.push_str("\x1b[22m");
        }
        let _ = write!(out, "\x1b[38;2;{text}m");
        if let Some(start) = list.numbers {
            let title = clip(gap, start.saturating_sub(end.width()));
            out.push_str(title);
            for field in gap[title.len()..].split('│').skip(1) {
                let _ = write!(out, "\x1b[38;2;{}m│", palette.track);
                let color = if field.contains('+') {
                    palette.accent
                } else {
                    palette.muted
                };
                let field = field.replace(
                    '●',
                    &format!("\x1b[38;2;{}m●\x1b[38;2;{color}m", palette.accent),
                );
                let _ = write!(out, "\x1b[38;2;{color}m{field}");
            }
        } else {
            out.push_str(gap);
        }
        let _ = write!(out, "\x1b[38;2;{ink}m");
        if !bar.is_empty() {
            let fill = if selected { picked } else { normal };
            let _ = write!(out, "\x1b[48;2;{fill}m{bar}\x1b[48;2;{base}m");
        }
        let _ = write!(out, "{tail}\x1b[38;2;{text}m{rest}\x1b[0m");
        out
    }

    pub(super) fn inspector(self, name: &'static str) -> impl Fn(&str, Emphasis) -> String {
        let ink = self.0.map(|palette| agent_colors(name, palette)[0].clone());
        move |text, style| {
            let Some(palette) = self.0 else {
                return text.to_owned();
            };
            let color = match style {
                Emphasis::Muted => palette.muted,
                Emphasis::Track => palette.track,
                Emphasis::Agent => ink.as_deref().unwrap_or(palette.text),
                Emphasis::Accent | Emphasis::Action => palette.accent,
                Emphasis::Text | Emphasis::Bold => palette.text,
            };
            let track;
            let text = if matches!(style, Emphasis::Track) {
                track = text.replace('░', "█");
                &track
            } else {
                text
            };
            let weight = if matches!(style, Emphasis::Bold | Emphasis::Action) {
                "1;"
            } else {
                ""
            };
            format!(
                "\x1b[48;2;{}m\x1b[{weight}38;2;{color}m{text}\x1b[0m",
                palette.surface
            )
        }
    }

    pub(super) fn details(self, name: &'static str) -> impl Fn(String, bool) -> String {
        move |line, agent| {
            let Some(palette) = self.0 else { return line };
            if !agent {
                return self.banner(&line, "");
            }
            let [ink, ..] = agent_colors(name, palette);
            format!(
                "\x1b[48;2;{}m\x1b[38;2;{ink}m{line}\x1b[0m",
                palette.surface
            )
        }
    }
}

fn hue(name: &str) -> u32 {
    const FNV_OFFSET: u32 = 2_166_136_261;
    const FNV_PRIME: u32 = 16_777_619;
    let mut hash = FNV_OFFSET;
    for byte in name.trim().to_lowercase().bytes() {
        hash = (hash ^ u32::from(byte)).wrapping_mul(FNV_PRIME);
    }
    (60 + hash % 310) % 360
}

// Equal channel ranges preserve hue across themes. Bound the brightest light
// ink and darkest dark ink so even yellow and blue contrast with the bars.
const INK_CHROMA: u8 = 60;
const BAR_CHROMA: u8 = 32;

fn rgb(angle: u32, base: u8, chroma: u8) -> String {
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

/// Map the approved agent hue to the terminal ink and its two tinted tracks.
fn agent_colors(name: &str, palette: Palette) -> [String; 3] {
    // The supported hues use the reference's sRGB swatches. The two fills
    // composite 19% ink over the base and selection colors respectively.
    let angle = hue(name);
    let swatches = match (angle, palette.ink == DARK.ink) {
        (236, true) => ["129;199;242", "37;45;52", "63;61;66"],
        (236, false) => ["0;89;128", "207;215;220", "194;187;188"],
        (353, true) => ["237;165;195", "58;39;44", "83;55;57"],
        (353, false) => ["122;58;87", "230;209;212", "217;181;180"],
        (67, true) => ["230;178;124", "57;41;30", "82;57;44"],
        (67, false) => ["117;70;3", "229;211;196", "216;183;164"],
        _ => {
            let ink = rgb(angle, palette.ink, INK_CHROMA);
            let bar = rgb(angle, palette.bar, BAR_CHROMA);
            return [ink, bar.clone(), bar];
        }
    };
    swatches.map(str::to_owned)
}

#[test]
fn agent_colors_match_the_terracotta_palette() {
    assert_eq!(
        agent_colors("codex", DARK),
        ["129;199;242", "37;45;52", "63;61;66"]
    );
    assert_eq!(
        agent_colors("codex", LIGHT),
        ["0;89;128", "207;215;220", "194;187;188"]
    );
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

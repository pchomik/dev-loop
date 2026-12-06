use iced::theme::Palette;
use iced::widget::{button, container, pick_list, text_editor, text_input};
use iced::{Background, Border, Color, Theme};

/// Colors from the Dev Loop mockup, light and dark.
#[derive(Clone, Copy)]
pub struct Colors {
    pub bg: Color,
    pub card: Color,
    pub hover: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub danger: Color,
    pub disabled: Color,
}

pub fn hex(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn colors(dark: bool) -> Colors {
    if dark {
        Colors {
            bg: hex(0x141416),
            card: hex(0x1C1C1F),
            hover: hex(0x222225),
            border: hex(0x3F3F44),
            text: hex(0xE5E5E7),
            muted: hex(0xC8C5CB),
            accent: hex(0xC7C5D0),
            on_accent: hex(0x1C1B20),
            danger: hex(0xFFB4AB),
            disabled: hex(0x2A2A2E),
        }
    } else {
        Colors {
            bg: hex(0xF7F7F8),
            card: hex(0xFFFFFF),
            hover: hex(0xF3F3F5),
            border: hex(0xC8C5CB),
            text: hex(0x1C1B1C),
            muted: hex(0x47464B),
            accent: hex(0x3B3B44),
            on_accent: hex(0xFFFFFF),
            danger: hex(0xBA1A1A),
            disabled: hex(0xE5E5E8),
        }
    }
}

pub fn theme(dark: bool) -> Theme {
    let c = colors(dark);
    let name = if dark {
        "Dev Loop Dark"
    } else {
        "Dev Loop Light"
    };
    Theme::custom(
        name,
        Palette {
            background: c.bg,
            text: c.text,
            primary: c.accent,
            success: hex(0x16A34A),
            warning: hex(0xEA580C),
            danger: c.danger,
        },
    )
}

/// Filled box with optional border. Used for cards, bars and tags.
pub fn boxed(bg: Color, edge: Option<Color>, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: edge.unwrap_or(bg),
            width: if edge.is_some() { 1.0 } else { 0.0 },
            radius: radius.into(),
        },
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Primary,
    Secondary,
    Danger,
}

pub fn btn(c: Colors, kind: Btn) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (bg, fg, edge) = match (kind, status) {
            (_, button::Status::Disabled) => (c.disabled, c.muted, c.border),
            (Btn::Primary, _) => (c.accent, c.on_accent, c.accent),
            (Btn::Secondary, _) if hovered => (c.hover, c.text, c.border),
            (Btn::Secondary, _) => (c.card, c.text, c.border),
            (Btn::Danger, _) if hovered => (
                Color {
                    a: 0.15,
                    ..c.danger
                },
                c.danger,
                c.danger,
            ),
            (Btn::Danger, _) => (c.card, c.danger, c.border),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: edge,
                width: 1.0,
                radius: 6.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input(c: Colors) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, _| text_input::Style {
        background: Background::Color(c.card),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: 6.0.into(),
        },
        icon: c.muted,
        placeholder: c.muted,
        value: c.text,
        selection: Color { a: 0.3, ..c.accent },
    }
}

pub fn editor(c: Colors) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_, _| text_editor::Style {
        background: Background::Color(c.card),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: 6.0.into(),
        },
        placeholder: c.muted,
        value: c.text,
        selection: Color { a: 0.3, ..c.accent },
    }
}

pub fn pick(c: Colors) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, _| pick_list::Style {
        text_color: c.text,
        placeholder_color: c.muted,
        handle_color: c.muted,
        background: Background::Color(c.card),
        border: Border {
            color: c.border,
            width: 1.0,
            radius: 6.0.into(),
        },
    }
}

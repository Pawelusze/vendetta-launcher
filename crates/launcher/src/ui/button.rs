use gpui::{
    App, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, rgba,
};

use crate::theme;
use crate::ui::icon::icon;

type ClickHandler = Box<dyn Fn(&mut Window, &mut App)>;

enum Kind {
    Primary(SharedString),
    Outline(SharedString),
    Circle {
        icon: &'static str,
        icon_size: Pixels,
        size: Pixels,
    },
}

struct Colors {
    bg: Hsla,
    border: Hsla,
    text: Hsla,
    hover_bg: Hsla,
    hover_border: Hsla,
    hover_text: Hsla,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    kind: Kind,
    small: bool,
    danger: bool,
    armed: bool,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Button {
    fn new(id: impl Into<ElementId>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            kind,
            small: false,
            danger: false,
            armed: false,
            disabled: false,
            on_click: None,
        }
    }

    pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, Kind::Primary(label.into()))
    }

    pub fn outline(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, Kind::Outline(label.into()))
    }

    pub fn circle(
        id: impl Into<ElementId>,
        icon: &'static str,
        icon_size: Pixels,
        size: Pixels,
    ) -> Self {
        Self::new(
            id,
            Kind::Circle {
                icon,
                icon_size,
                size,
            },
        )
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn danger(mut self, armed: bool) -> Self {
        self.danger = true;
        self.armed = armed;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    fn colors(&self) -> Colors {
        let disabled = self.disabled;
        match self.kind {
            Kind::Primary(_) => Colors {
                bg: if disabled {
                    theme::raised()
                } else {
                    theme::primary()
                },
                border: theme::edge(),
                text: theme::on_primary(),
                hover_bg: theme::primary_hover(),
                hover_border: theme::edge(),
                hover_text: theme::on_primary(),
            },
            Kind::Outline(_) if self.danger => {
                let armed_bg = rgba(0xf871712e).into();
                let armed_border = rgba(0xf87171bf).into();
                Colors {
                    bg: if self.armed {
                        armed_bg
                    } else {
                        gpui::transparent_black()
                    },
                    border: if self.armed {
                        armed_border
                    } else {
                        rgba(0xf8717159).into()
                    },
                    text: theme::danger(),
                    hover_bg: if self.armed {
                        armed_bg
                    } else {
                        rgba(0xf871711a).into()
                    },
                    hover_border: if self.armed {
                        armed_border
                    } else {
                        rgba(0xf871718c).into()
                    },
                    hover_text: theme::danger(),
                }
            }
            Kind::Outline(_) => Colors {
                bg: gpui::transparent_black(),
                border: theme::edge_strong(),
                text: theme::text(),
                hover_bg: theme::raised(),
                hover_border: theme::edge_focus(),
                hover_text: theme::text(),
            },
            Kind::Circle { .. } => Colors {
                bg: theme::raised(),
                border: theme::edge(),
                text: if self.armed {
                    theme::danger()
                } else {
                    theme::soft()
                },
                hover_bg: theme::raised_hover(),
                hover_border: theme::edge(),
                hover_text: if self.danger {
                    theme::danger()
                } else {
                    theme::text()
                },
            },
        }
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let colors = self.colors();
        let disabled = self.disabled;
        let bordered = disabled || !matches!(self.kind, Kind::Primary(_));
        let dimmed = disabled && matches!(self.kind, Kind::Outline(_));
        let (height, padding, text_size) = if self.small {
            (28.0, 12.0, theme::SIZE_SM)
        } else {
            (36.0, 18.0, theme::SIZE_MD)
        };
        let base = div()
            .id(self.id)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme::r_pill())
            .bg(colors.bg)
            .when(bordered, |el| el.border_1().border_color(colors.border))
            .when(dimmed, |el| el.opacity(0.45))
            .text_color(if disabled {
                theme::faint()
            } else {
                colors.text
            });
        let el = match self.kind {
            Kind::Circle {
                icon: path,
                icon_size,
                size,
            } => base.size(size).child(icon(path, icon_size)),
            Kind::Primary(label) | Kind::Outline(label) => base
                .h(px(height))
                .px(px(padding))
                .gap(px(8.0))
                .font_family(theme::FONT_DISPLAY)
                .text_size(px(text_size))
                .font_weight(if self.armed {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .whitespace_nowrap()
                .child(label),
        };
        el.when(!disabled, |el| {
            el.hover(|s| {
                s.bg(colors.hover_bg)
                    .border_color(colors.hover_border)
                    .text_color(colors.hover_text)
            })
            .when_some(self.on_click, |el, handler| {
                el.on_click(move |_, window, cx| handler(window, cx))
            })
        })
    }
}

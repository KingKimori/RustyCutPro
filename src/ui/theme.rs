use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Style, Vec2, Visuals};

// Rusty Liquid Glass Surface Palette
pub const BG_DEEP: Color32 = Color32::from_rgb(17, 15, 16);
pub const BG_PANEL: Color32 = Color32::from_rgb(26, 23, 24);
pub const BG_PANEL_ALT: Color32 = Color32::from_rgb(35, 30, 31);
pub const BG_TOOLBAR: Color32 = Color32::from_rgb(39, 33, 33);
pub const BG_WELL: Color32 = Color32::from_rgb(14, 12, 13);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(66, 48, 42);
pub const GLASS_RIM: Color32 = Color32::from_rgb(86, 56, 46);

// Rusty Copper-Orange Liquid Glass Accents
pub const FCP_BLUE: Color32 = Color32::from_rgb(229, 107, 56);
pub const FCP_BLUE_DARK: Color32 = Color32::from_rgb(122, 48, 24);
pub const FCP_CARD_INDIGO: Color32 = Color32::from_rgb(44, 27, 23);
pub const FCP_EMPTY_CIRCLE_BG: Color32 = Color32::from_rgb(66, 42, 34);
pub const FCP_EMPTY_CIRCLE_FG: Color32 = Color32::from_rgb(208, 122, 84);

pub const FCP_GREEN: Color32 = Color32::from_rgb(52, 199, 89);
pub const FCP_GREEN_DARK: Color32 = Color32::from_rgb(32, 118, 56);
pub const FCP_PURPLE: Color32 = Color32::from_rgb(196, 110, 80);
pub const FCP_PURPLE_DARK: Color32 = Color32::from_rgb(108, 52, 36);
pub const FCP_AMBER: Color32 = Color32::from_rgb(255, 179, 64);
pub const FCP_RED: Color32 = Color32::from_rgb(255, 69, 58);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 236, 233);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(168, 154, 148);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(116, 104, 98);

pub fn apply_fcp_theme(ctx: &egui::Context) {
    apply_custom_theme(ctx, [26, 23, 24], [229, 107, 56], false);
}

pub fn apply_custom_theme(
    ctx: &egui::Context,
    bg_rgb: [u8; 3],
    accent_rgb: [u8; 3],
    is_oled: bool,
) {
    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    let accent = Color32::from_rgb(accent_rgb[0], accent_rgb[1], accent_rgb[2]);
    let accent_light = lerp_color(accent, Color32::WHITE, 0.35);

    let panel_fill = if is_oled {
        Color32::BLACK
    } else {
        Color32::from_rgb(bg_rgb[0], bg_rgb[1], bg_rgb[2])
    };
    let well_fill = if is_oled {
        Color32::BLACK
    } else {
        Color32::from_rgb(
            bg_rgb[0].saturating_sub(12),
            bg_rgb[1].saturating_sub(11),
            bg_rgb[2].saturating_sub(11),
        )
    };
    let panel_alt = if is_oled {
        Color32::from_rgb(12, 12, 14)
    } else {
        Color32::from_rgb(
            bg_rgb[0].saturating_add(9),
            bg_rgb[1].saturating_add(7),
            bg_rgb[2].saturating_add(7),
        )
    };
    let win_fill = if is_oled {
        Color32::from_rgba_unmultiplied(6, 6, 8, 248)
    } else {
        Color32::from_rgba_unmultiplied(
            bg_rgb[0].saturating_add(7),
            bg_rgb[1].saturating_add(4),
            bg_rgb[2].saturating_add(4),
            244,
        )
    };
    let border = if is_oled {
        Color32::from_rgb(38, 38, 42)
    } else {
        lerp_color(panel_alt, accent, 0.16)
    };
    let rim = if is_oled {
        Color32::from_rgb(54, 54, 60)
    } else {
        lerp_color(panel_alt, accent, 0.28)
    };
    let widget_idle = if is_oled {
        Color32::from_rgba_unmultiplied(22, 22, 26, 220)
    } else {
        Color32::from_rgba_unmultiplied(
            bg_rgb[0].saturating_add(28),
            bg_rgb[1].saturating_add(20),
            bg_rgb[2].saturating_add(16),
            210,
        )
    };
    let widget_hov = lerp_color(widget_idle, accent, 0.26);

    visuals.window_fill = win_fill;
    visuals.panel_fill = panel_fill;
    visuals.extreme_bg_color = well_fill;
    visuals.faint_bg_color = panel_alt;
    visuals.window_stroke = Stroke::new(
        1.0,
        Color32::from_rgba_unmultiplied(accent_rgb[0], accent_rgb[1], accent_rgb[2], 85),
    );
    visuals.window_corner_radius = CornerRadius::same(12);

    visuals.widgets.noninteractive.bg_fill = panel_fill;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);

    visuals.widgets.inactive.bg_fill = widget_idle;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, rim);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = widget_hov;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent_light);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals.selection.bg_fill = accent;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    style.visuals = visuals;
    style.animation_time = 0.18;
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    ctx.set_style(style);
}

pub fn smooth_window_center(ctx: &egui::Context, w: f32, h: f32) -> Pos2 {
    let screen = ctx.screen_rect();
    Pos2::new(
        (screen.center().x - w * 0.5).max(16.0),
        (screen.center().y - h * 0.5).max(44.0),
    )
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8,
    )
}

/// Smooth macOS-style pill toggle switch with animated thumb and track color.
pub fn apple_toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let desired_size = Vec2::new(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
        let hover_t = ui.ctx().animate_bool_responsive(response.id.with("hov"), response.hovered());
        let radius = 0.5 * rect.height();
        let bg = lerp_color(
            Color32::from_rgb(62, 52, 50),
            FCP_BLUE,
            how_on,
        );
        let stroke_col = lerp_color(
            Color32::from_rgba_unmultiplied(120, 96, 88, 120),
            Color32::from_rgb(255, 174, 128),
            (how_on * 0.7 + hover_t * 0.3).min(1.0),
        );
        ui.painter().rect(
            rect,
            radius,
            bg,
            Stroke::new(1.0, stroke_col),
            egui::StrokeKind::Inside,
        );
        let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = Pos2::new(circle_x, rect.center().y);
        let knob_r = radius - 2.2 + hover_t * 0.4;
        ui.painter().circle_filled(
            center + Vec2::new(0.0, 0.8),
            knob_r,
            Color32::from_rgba_unmultiplied(0, 0, 0, 70),
        );
        ui.painter().circle_filled(center, knob_r, Color32::WHITE);
    }
    response
}

#[derive(Clone, Copy)]
pub enum AppleIcon {
    Import,
    Keyer,
    Tasks,
    Share,
    Settings,
    Help,
    Inspector,
    Timeline,
    Browser,
    PopOut,
    SnapBack,
    Play,
    Pause,
    JumpStart,
    Fit,
    Transform,
    Filmstrip,
    List,
    Libraries,
    Music,
    TitleIcon,
    Effects,
    Transitions,
}

/// Crisp Apple-style vector toolbar icon button with smooth hover & active animation.
pub fn apple_icon_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: AppleIcon,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let size = Vec2::new(28.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let hover_t = ui
            .ctx()
            .animate_bool_responsive(ui.id().with(id_salt).with("hov"), response.hovered());
        let active_t = ui
            .ctx()
            .animate_bool_responsive(ui.id().with(id_salt).with("act"), active);

        let bg = lerp_color(
            Color32::TRANSPARENT,
            Color32::from_rgba_unmultiplied(229, 107, 56, if active { 56 } else { 32 }),
            (hover_t * 0.65 + active_t * 0.85).min(1.0),
        );
        let rim = lerp_color(
            Color32::TRANSPARENT,
            Color32::from_rgba_unmultiplied(229, 107, 56, 150),
            (hover_t * 0.5 + active_t).min(1.0),
        );
        ui.painter().rect(
            rect,
            CornerRadius::same(7),
            bg,
            Stroke::new(1.0, rim),
            egui::StrokeKind::Inside,
        );

        let fg = lerp_color(
            TEXT_SECONDARY,
            if active { FCP_BLUE } else { Color32::WHITE },
            (hover_t * 0.8 + active_t).min(1.0),
        );
        let c = rect.center();
        let p = ui.painter();
        let st = Stroke::new(1.55, fg);

        match icon {
            AppleIcon::Import => {
                p.line_segment([Pos2::new(c.x, c.y - 5.5), Pos2::new(c.x, c.y + 2.5)], st);
                p.line_segment([Pos2::new(c.x - 3.5, c.y - 0.5), Pos2::new(c.x, c.y + 3.0)], st);
                p.line_segment([Pos2::new(c.x + 3.5, c.y - 0.5), Pos2::new(c.x, c.y + 3.0)], st);
                p.line_segment([Pos2::new(c.x - 5.5, c.y + 5.5), Pos2::new(c.x + 5.5, c.y + 5.5)], st);
            }
            AppleIcon::Keyer => {
                p.circle_stroke(Pos2::new(c.x - 2.5, c.y), 3.3, st);
                p.line_segment([Pos2::new(c.x + 0.8, c.y), Pos2::new(c.x + 6.0, c.y)], st);
                p.line_segment([Pos2::new(c.x + 4.2, c.y), Pos2::new(c.x + 4.2, c.y + 2.5)], st);
                p.line_segment([Pos2::new(c.x + 6.0, c.y), Pos2::new(c.x + 6.0, c.y + 2.0)], st);
            }
            AppleIcon::Tasks => {
                p.circle_stroke(c, 6.2, Stroke::new(1.3, fg));
                p.line_segment([Pos2::new(c.x - 2.8, c.y + 0.3), Pos2::new(c.x - 0.5, c.y + 2.6)], st);
                p.line_segment([Pos2::new(c.x - 0.5, c.y + 2.6), Pos2::new(c.x + 3.2, c.y - 2.2)], st);
            }
            AppleIcon::Share => {
                p.line_segment([Pos2::new(c.x, c.y + 2.0), Pos2::new(c.x, c.y - 5.5)], st);
                p.line_segment([Pos2::new(c.x - 3.2, c.y - 2.5), Pos2::new(c.x, c.y - 5.8)], st);
                p.line_segment([Pos2::new(c.x + 3.2, c.y - 2.5), Pos2::new(c.x, c.y - 5.8)], st);
                p.rect_stroke(
                    Rect::from_center_size(Pos2::new(c.x, c.y + 2.2), Vec2::new(10.5, 7.0)),
                    CornerRadius::same(2),
                    st,
                    egui::StrokeKind::Inside,
                );
            }
            AppleIcon::Settings => {
                p.circle_stroke(c, 2.5, st);
                for i in 0..8 {
                    let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                    let r1 = 4.3;
                    let r2 = 6.2;
                    p.line_segment(
                        [
                            Pos2::new(c.x + ang.cos() * r1, c.y + ang.sin() * r1),
                            Pos2::new(c.x + ang.cos() * r2, c.y + ang.sin() * r2),
                        ],
                        st,
                    );
                }
            }
            AppleIcon::Help => {
                p.circle_stroke(c, 6.4, Stroke::new(1.35, fg));
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "?",
                    egui::FontId::proportional(11.0),
                    fg,
                );
            }
            AppleIcon::Inspector => {
                for (dy, kx) in [(-3.6, 2.2), (0.0, -2.0), (3.6, 1.4)] {
                    p.line_segment([Pos2::new(c.x - 5.5, c.y + dy), Pos2::new(c.x + 5.5, c.y + dy)], Stroke::new(1.3, fg));
                    p.circle_filled(Pos2::new(c.x + kx, c.y + dy), 1.9, fg);
                }
            }
            AppleIcon::Timeline => {
                p.rect_stroke(
                    Rect::from_center_size(c, Vec2::new(13.0, 9.5)),
                    CornerRadius::same(2),
                    Stroke::new(1.3, fg),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(c.x - 4.8, c.y - 2.6), Vec2::new(5.0, 2.4)),
                    CornerRadius::same(1),
                    fg,
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(c.x + 0.6, c.y + 0.2), Vec2::new(4.4, 2.4)),
                    CornerRadius::same(1),
                    fg,
                );
            }
            AppleIcon::Browser => {
                p.rect_stroke(
                    Rect::from_center_size(c, Vec2::new(13.0, 10.0)),
                    CornerRadius::same(2),
                    Stroke::new(1.3, fg),
                    egui::StrokeKind::Inside,
                );
                p.line_segment([Pos2::new(c.x - 2.0, c.y - 4.5), Pos2::new(c.x - 2.0, c.y + 4.5)], Stroke::new(1.3, fg));
            }
            AppleIcon::PopOut => {
                p.rect_stroke(
                    Rect::from_min_size(Pos2::new(c.x - 5.5, c.y - 2.5), Vec2::new(8.0, 8.0)),
                    CornerRadius::same(2),
                    Stroke::new(1.3, fg),
                    egui::StrokeKind::Inside,
                );
                p.line_segment([Pos2::new(c.x - 0.5, c.y + 0.5), Pos2::new(c.x + 5.5, c.y - 5.5)], st);
                p.line_segment([Pos2::new(c.x + 1.5, c.y - 5.5), Pos2::new(c.x + 5.5, c.y - 5.5)], st);
                p.line_segment([Pos2::new(c.x + 5.5, c.y - 5.5), Pos2::new(c.x + 5.5, c.y - 1.5)], st);
            }
            AppleIcon::SnapBack => {
                p.rect_stroke(
                    Rect::from_min_size(Pos2::new(c.x - 5.5, c.y - 2.5), Vec2::new(8.0, 8.0)),
                    CornerRadius::same(2),
                    Stroke::new(1.3, fg),
                    egui::StrokeKind::Inside,
                );
                p.line_segment([Pos2::new(c.x + 5.5, c.y - 5.5), Pos2::new(c.x - 0.5, c.y + 0.5)], st);
                p.line_segment([Pos2::new(c.x - 0.5, c.y + 0.5), Pos2::new(c.x + 3.0, c.y + 0.5)], st);
                p.line_segment([Pos2::new(c.x - 0.5, c.y + 0.5), Pos2::new(c.x - 0.5, c.y - 3.0)], st);
            }
            AppleIcon::Play => {
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(c.x - 3.5, c.y - 5.2),
                        Pos2::new(c.x + 5.2, c.y),
                        Pos2::new(c.x - 3.5, c.y + 5.2),
                    ],
                    fg,
                    Stroke::NONE,
                ));
            }
            AppleIcon::Pause => {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(c.x - 4.2, c.y - 5.0), Vec2::new(3.0, 10.0)),
                    CornerRadius::same(1),
                    fg,
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(c.x + 1.2, c.y - 5.0), Vec2::new(3.0, 10.0)),
                    CornerRadius::same(1),
                    fg,
                );
            }
            AppleIcon::JumpStart => {
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(c.x - 5.2, c.y - 4.8), Vec2::new(2.2, 9.6)),
                    CornerRadius::same(1),
                    fg,
                );
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(c.x + 4.8, c.y - 4.8),
                        Pos2::new(c.x - 2.0, c.y),
                        Pos2::new(c.x + 4.8, c.y + 4.8),
                    ],
                    fg,
                    Stroke::NONE,
                ));
            }
            AppleIcon::Fit => {
                p.line_segment([Pos2::new(c.x - 5.5, c.y - 2.0), Pos2::new(c.x - 5.5, c.y - 5.5)], st);
                p.line_segment([Pos2::new(c.x - 5.5, c.y - 5.5), Pos2::new(c.x - 2.0, c.y - 5.5)], st);
                p.line_segment([Pos2::new(c.x + 2.0, c.y - 5.5), Pos2::new(c.x + 5.5, c.y - 5.5)], st);
                p.line_segment([Pos2::new(c.x + 5.5, c.y - 5.5), Pos2::new(c.x + 5.5, c.y - 2.0)], st);
                p.line_segment([Pos2::new(c.x - 5.5, c.y + 2.0), Pos2::new(c.x - 5.5, c.y + 5.5)], st);
                p.line_segment([Pos2::new(c.x - 5.5, c.y + 5.5), Pos2::new(c.x - 2.0, c.y + 5.5)], st);
                p.line_segment([Pos2::new(c.x + 2.0, c.y + 5.5), Pos2::new(c.x + 5.5, c.y + 5.5)], st);
                p.line_segment([Pos2::new(c.x + 5.5, c.y + 5.5), Pos2::new(c.x + 5.5, c.y + 2.0)], st);
            }
            AppleIcon::Transform => {
                p.rect_stroke(
                    Rect::from_center_size(c, Vec2::new(10.0, 8.0)),
                    CornerRadius::same(1),
                    Stroke::new(1.2, fg),
                    egui::StrokeKind::Inside,
                );
                for pt in [
                    Pos2::new(c.x - 5.0, c.y - 4.0),
                    Pos2::new(c.x + 5.0, c.y - 4.0),
                    Pos2::new(c.x - 5.0, c.y + 4.0),
                    Pos2::new(c.x + 5.0, c.y + 4.0),
                ] {
                    p.circle_filled(pt, 1.8, fg);
                }
            }
            AppleIcon::Filmstrip => {
                p.rect_stroke(
                    Rect::from_center_size(c, Vec2::new(13.0, 9.5)),
                    CornerRadius::same(2),
                    Stroke::new(1.3, fg),
                    egui::StrokeKind::Inside,
                );
                p.line_segment([Pos2::new(c.x - 2.2, c.y - 4.5), Pos2::new(c.x - 2.2, c.y + 4.5)], Stroke::new(1.1, fg));
                p.line_segment([Pos2::new(c.x + 2.2, c.y - 4.5), Pos2::new(c.x + 2.2, c.y + 4.5)], Stroke::new(1.1, fg));
            }
            AppleIcon::List => {
                for dy in [-3.5, 0.0, 3.5] {
                    p.circle_filled(Pos2::new(c.x - 4.8, c.y + dy), 1.1, fg);
                    p.line_segment([Pos2::new(c.x - 2.0, c.y + dy), Pos2::new(c.x + 5.5, c.y + dy)], Stroke::new(1.4, fg));
                }
            }
            AppleIcon::Libraries => {
                p.rect_stroke(
                    Rect::from_center_size(c, Vec2::new(12.5, 9.5)),
                    CornerRadius::same(2),
                    Stroke::new(1.3, fg),
                    egui::StrokeKind::Inside,
                );
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(c.x - 2.0, c.y - 2.8),
                        Pos2::new(c.x + 3.0, c.y),
                        Pos2::new(c.x - 2.0, c.y + 2.8),
                    ],
                    fg,
                    Stroke::NONE,
                ));
            }
            AppleIcon::Music => {
                p.circle_filled(Pos2::new(c.x - 2.8, c.y + 3.5), 2.1, fg);
                p.circle_filled(Pos2::new(c.x + 3.2, c.y + 2.3), 2.1, fg);
                p.line_segment([Pos2::new(c.x - 1.0, c.y + 3.2), Pos2::new(c.x - 1.0, c.y - 4.2)], st);
                p.line_segment([Pos2::new(c.x + 5.0, c.y + 2.0), Pos2::new(c.x + 5.0, c.y - 5.2)], st);
                p.line_segment([Pos2::new(c.x - 1.0, c.y - 4.2), Pos2::new(c.x + 5.0, c.y - 5.2)], Stroke::new(2.0, fg));
            }
            AppleIcon::TitleIcon => {
                p.line_segment([Pos2::new(c.x - 5.0, c.y - 4.5), Pos2::new(c.x + 5.0, c.y - 4.5)], Stroke::new(1.8, fg));
                p.line_segment([Pos2::new(c.x, c.y - 4.5), Pos2::new(c.x, c.y + 5.2)], Stroke::new(1.8, fg));
            }
            AppleIcon::Effects => {
                p.rect_stroke(
                    Rect::from_min_size(Pos2::new(c.x - 5.5, c.y - 4.5), Vec2::new(7.5, 7.5)),
                    CornerRadius::same(1),
                    Stroke::new(1.2, fg),
                    egui::StrokeKind::Inside,
                );
                p.rect_filled(
                    Rect::from_min_size(Pos2::new(c.x - 1.5, c.y - 1.0), Vec2::new(7.0, 6.5)),
                    CornerRadius::same(1),
                    fg.gamma_multiply(0.75),
                );
            }
            AppleIcon::Transitions => {
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(c.x - 5.5, c.y - 4.2),
                        Pos2::new(c.x, c.y),
                        Pos2::new(c.x - 5.5, c.y + 4.2),
                    ],
                    fg,
                    Stroke::NONE,
                ));
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(c.x + 5.5, c.y - 4.2),
                        Pos2::new(c.x, c.y),
                        Pos2::new(c.x + 5.5, c.y + 4.2),
                    ],
                    fg,
                    Stroke::NONE,
                ));
            }
        }
    }
    response.on_hover_text(tooltip)
}

pub struct PanelHeaderAction {
    pub toggle_popout: bool,
    pub drag_started: bool,
    pub move_to_slot: Option<crate::model::DockSlot>,
}

/// Consistent Apple-style panel header with drag-to-dock grip, quick Move menu, and Pop-Out / Snap-Back button.
pub fn panel_header_bar(
    ui: &mut egui::Ui,
    id_salt: &str,
    title: &str,
    is_popped_out: bool,
    current_slot: Option<crate::model::DockSlot>,
) -> PanelHeaderAction {
    let mut action = PanelHeaderAction {
        toggle_popout: false,
        drag_started: false,
        move_to_slot: None,
    };
    ui.horizontal(|ui| {
        if !is_popped_out {
            let grip_text = egui::RichText::new(":: ")
                .size(12.0)
                .color(TEXT_MUTED);
            let title_text = egui::RichText::new(title)
                .size(11.5)
                .strong()
                .color(TEXT_SECONDARY);
            let drag_resp = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let r1 = ui.add(egui::Label::new(grip_text).sense(Sense::drag()));
                    let r2 = ui.add(egui::Label::new(title_text).sense(Sense::drag()));
                    r1.union(r2)
                })
                .inner
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text("Drag to snap this panel to Top, Bottom, Left, Right, or Center");
            if drag_resp.drag_started() {
                action.drag_started = true;
            }
        } else {
            ui.label(
                egui::RichText::new(title)
                    .size(11.5)
                    .strong()
                    .color(TEXT_SECONDARY),
            );
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (icon, tip) = if is_popped_out {
                (AppleIcon::SnapBack, "Snap back into main Rusty Cut Pro window")
            } else {
                (AppleIcon::PopOut, "Pop out into a separate window (drag to any monitor)")
            };
            if apple_icon_button(ui, id_salt, icon, is_popped_out, tip).clicked() {
                action.toggle_popout = true;
            }
            if !is_popped_out {
                let slot_label = current_slot.map(|s| s.label()).unwrap_or("Dock");
                let menu_resp = ui.menu_button(
                    egui::RichText::new(format!("{} v", slot_label)).size(10.5).color(TEXT_SECONDARY),
                    |ui| {
                        ui.label(egui::RichText::new("Dock Panel Position").size(10.5).strong().color(TEXT_MUTED));
                        ui.separator();
                        for &slot in crate::model::DockSlot::all() {
                            let selected = current_slot == Some(slot);
                            let btn = ui
                                .selectable_label(selected, format!("Snap to {}", slot.label()))
                                .on_hover_text(format!("Move {} to the {} dock zone", title, slot.label()));
                            if btn.clicked() {
                                action.move_to_slot = Some(slot);
                                ui.close_menu();
                            }
                        }
                    },
                );
                menu_resp.response.on_hover_text("Quickly snap this panel to Top, Left, Center, Right, or Bottom");
            }
        });
    });
    ui.separator();
    action
}

/// Apple Liquid Glass translucent card with subtle specular top-rim highlight.
pub fn apple_glass_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    let resp = egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(34, 28, 30, 224))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 26)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::same(14))
        .show(ui, add_contents);

    let r = resp.response.rect;
    if ui.is_rect_visible(r) && r.width() > 32.0 {
        ui.painter().line_segment(
            [
                Pos2::new(r.left() + 14.0, r.top() + 1.0),
                Pos2::new(r.right() - 14.0, r.top() + 1.0),
            ],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 38)),
        );
    }
}

/// Compact rounded telemetry pill for live CPU, RAM, Disk, and Auto status.
pub fn apple_telemetry_pill(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    egui::Frame::new()
        .fill(accent.gamma_multiply(0.16))
        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.65)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(egui::RichText::new(label).size(10.5).color(TEXT_SECONDARY));
                ui.label(egui::RichText::new(value).size(11.0).strong().color(accent));
            });
        });
}


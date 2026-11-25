#![forbid(unsafe_code)]

//! Cohesive Lucide/Tabler-inspired 1.5px vector icon painter for Dorex Engine.
//! Zero emojis, zero bitmap icons, consistent stroke weight at every scale.

use crate::theme::AurexPalette;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    // Brand
    DorexMark,
    // Navigation & Project Manager
    Home,
    Clock,
    FolderKanban,
    LayoutTemplate,
    Package,
    Puzzle,
    BookOpen,
    Settings,
    Plus,
    FolderOpen,
    Folder,
    Upload,
    Copy,
    Edit,
    Trash,
    Search,
    Filter,
    ArrowUpDown,
    Grid,
    List,
    ChevronRight,
    ChevronDown,
    MoreHorizontal,
    Check,
    X,
    ArrowLeft,
    ArrowRight,
    // Scene Toolbar & Viewport
    MousePointer,
    Move,
    RotateCw,
    Scale,
    Globe,
    Cube,
    Magnet,
    Compass,
    Camera,
    Eye,
    EyeOff,
    Lock,
    Unlock,
    Play,
    Pause,
    Stop,
    StepForward,
    Activity,
    Maximize,
    Minimize,
    Layers,
    Lightbulb,
    Sparkles,
    Bell,
    // Engine Domains & File Types
    Mountain,
    Palette,
    Film,
    User,
    Users,
    Brain,
    Bug,
    Map,
    Gamepad,
    GitBranch,
    Layout,
    Volume,
    Flame,
    Cpu,
    Terminal,
    FileCode,
    Image,
    AlertTriangle,
    AlertCircle,
    CheckCircle,
    Info,
    Save,
    Undo,
    Redo,
    Hammer,
    Sliders,
    Shield,
    Database,
    Wifi,
    RefreshCw,
}

/// Allocates a crisp vector icon widget inline inside an `egui::Ui`.
pub fn icon_widget(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect.center(), size, icon, color);
    resp
}

/// Paints the minimal geometric Dorex Engine studio emblem (crisp hexagon + geometric D).
pub fn paint_dorex_mark(painter: &Painter, center: Pos2, size: f32, pal: &AurexPalette) {
    let r = size * 0.46;
    let hex: Vec<Pos2> = (0..6)
        .map(|i| {
            let a = std::f32::consts::FRAC_PI_6 + (i as f32) * std::f32::consts::FRAC_PI_3;
            Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
        })
        .collect();
    painter.add(Shape::convex_polygon(
        hex.clone(),
        pal.accent_muted,
        Stroke::new((size * 0.065).clamp(1.2, 2.0), pal.accent),
    ));
    let dx = r * 0.34;
    let dy = r * 0.44;
    let d_pts = vec![
        Pos2::new(center.x - dx * 0.85, center.y - dy),
        Pos2::new(center.x + dx * 0.25, center.y - dy),
        Pos2::new(center.x + dx * 0.95, center.y - dy * 0.42),
        Pos2::new(center.x + dx * 0.95, center.y + dy * 0.42),
        Pos2::new(center.x + dx * 0.25, center.y + dy),
        Pos2::new(center.x - dx * 0.85, center.y + dy),
    ];
    painter.add(Shape::closed_line(
        d_pts,
        Stroke::new((size * 0.08).clamp(1.4, 2.2), pal.text_primary),
    ));
}

/// Paints any `Icon` centered at `c` with uniform Lucide-style stroke weight.
#[allow(clippy::too_many_lines)]
pub fn paint_icon(painter: &Painter, c: Pos2, size: f32, icon: Icon, color: Color32) {
    let s = size * 0.42;
    let sw = (size * 0.095).clamp(1.25, 2.0);
    let st = Stroke::new(sw, color);
    let p = |x: f32, y: f32| Pos2::new(c.x + x * s, c.y + y * s);

    match icon {
        Icon::DorexMark => {
            let hex: Vec<Pos2> = (0..6)
                .map(|i| {
                    let a = std::f32::consts::FRAC_PI_6 + (i as f32) * std::f32::consts::FRAC_PI_3;
                    Pos2::new(c.x + s * a.cos(), c.y + s * a.sin())
                })
                .collect();
            painter.add(Shape::closed_line(hex, st));
            painter.add(Shape::closed_line(
                vec![
                    p(-0.32, -0.45),
                    p(0.15, -0.45),
                    p(0.42, -0.18),
                    p(0.42, 0.18),
                    p(0.15, 0.45),
                    p(-0.32, 0.45),
                ],
                st,
            ));
        }
        Icon::Home => {
            painter.add(Shape::line(
                vec![p(-0.85, -0.05), p(0.0, -0.85), p(0.85, -0.05)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.62, -0.2), p(-0.62, 0.82), p(0.62, 0.82), p(0.62, -0.2)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.18, 0.82), p(-0.18, 0.25), p(0.18, 0.25), p(0.18, 0.82)],
                st,
            ));
        }
        Icon::Clock => {
            painter.circle_stroke(c, s * 0.86, st);
            painter.add(Shape::line(vec![p(0.0, -0.48), c, p(0.38, 0.22)], st));
        }
        Icon::FolderKanban => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.85, -0.75), p(0.85, 0.75)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(-0.32, -0.4), p(-0.32, 0.4)], st);
            painter.line_segment([p(0.0, -0.4), p(0.0, 0.1)], st);
            painter.line_segment([p(0.32, -0.4), p(0.32, 0.28)], st);
        }
        Icon::LayoutTemplate | Icon::Layout => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.85, -0.78), p(0.85, 0.78)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(-0.85, -0.24), p(0.85, -0.24)], st);
            painter.line_segment([p(-0.22, -0.24), p(-0.22, 0.78)], st);
        }
        Icon::Package | Icon::Cube => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.0, -0.9),
                    p(0.8, -0.45),
                    p(0.8, 0.45),
                    p(0.0, 0.9),
                    p(-0.8, 0.45),
                    p(-0.8, -0.45),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.8, -0.45), p(0.0, 0.0), p(0.8, -0.45)],
                st,
            ));
            painter.line_segment([p(0.0, 0.0), p(0.0, 0.9)], st);
        }
        Icon::Puzzle => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.7, -0.7), p(0.7, 0.7)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(0.0, -0.7), p(0.0, 0.7)], st);
            painter.line_segment([p(-0.7, 0.0), p(0.7, 0.0)], st);
        }
        Icon::BookOpen => {
            painter.add(Shape::line(
                vec![
                    p(-0.85, -0.6),
                    p(-0.08, -0.45),
                    p(-0.08, 0.72),
                    p(-0.85, 0.58),
                    p(-0.85, -0.6),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![
                    p(0.85, -0.6),
                    p(0.08, -0.45),
                    p(0.08, 0.72),
                    p(0.85, 0.58),
                    p(0.85, -0.6),
                ],
                st,
            ));
        }
        Icon::Settings => {
            painter.circle_stroke(c, s * 0.34, st);
            painter.circle_stroke(c, s * 0.76, Stroke::new(sw * 0.9, color));
            for i in 0..4 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dx = a.cos();
                let dy = a.sin();
                painter.line_segment([p(dx * 0.72, dy * 0.72), p(dx * 0.96, dy * 0.96)], st);
                painter.line_segment([p(-dx * 0.72, -dy * 0.72), p(-dx * 0.96, -dy * 0.96)], st);
            }
        }
        Icon::Plus => {
            painter.line_segment([p(-0.72, 0.0), p(0.72, 0.0)], st);
            painter.line_segment([p(0.0, -0.72), p(0.0, 0.72)], st);
        }
        Icon::Folder | Icon::FolderOpen => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.86, -0.68),
                    p(-0.2, -0.68),
                    p(0.0, -0.44),
                    p(0.86, -0.44),
                    p(0.86, 0.72),
                    p(-0.86, 0.72),
                ],
                st,
            ));
            if icon == Icon::FolderOpen {
                painter.line_segment([p(-0.72, 0.05), p(0.72, 0.05)], st);
            }
        }
        Icon::Upload => {
            painter.add(Shape::line(
                vec![p(-0.8, 0.3), p(-0.8, 0.8), p(0.8, 0.8), p(0.8, 0.3)],
                st,
            ));
            painter.line_segment([p(0.0, 0.35), p(0.0, -0.78)], st);
            painter.add(Shape::line(
                vec![p(-0.42, -0.36), p(0.0, -0.78), p(0.42, -0.36)],
                st,
            ));
        }
        Icon::Copy => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.3, -0.3), p(0.78, 0.78)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.add(Shape::line(
                vec![
                    p(-0.3, 0.32),
                    p(-0.78, 0.32),
                    p(-0.78, -0.78),
                    p(0.32, -0.78),
                    p(0.32, -0.3),
                ],
                st,
            ));
        }
        Icon::Edit => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.75, 0.75),
                    p(-0.62, 0.2),
                    p(0.42, -0.82),
                    p(0.82, -0.42),
                    p(-0.2, 0.62),
                ],
                st,
            ));
        }
        Icon::Trash => {
            painter.line_segment([p(-0.78, -0.52), p(0.78, -0.52)], st);
            painter.add(Shape::line(
                vec![
                    p(-0.28, -0.52),
                    p(-0.28, -0.82),
                    p(0.28, -0.82),
                    p(0.28, -0.52),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![
                    p(-0.58, -0.52),
                    p(-0.48, 0.82),
                    p(0.48, 0.82),
                    p(0.58, -0.52),
                ],
                st,
            ));
        }
        Icon::Search => {
            painter.circle_stroke(p(-0.14, -0.14), s * 0.62, st);
            painter.line_segment([p(0.32, 0.32), p(0.82, 0.82)], st);
        }
        Icon::Filter => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.84, -0.74),
                    p(0.84, -0.74),
                    p(0.2, 0.05),
                    p(0.2, 0.76),
                    p(-0.2, 0.54),
                    p(-0.2, 0.05),
                ],
                st,
            ));
        }
        Icon::ArrowUpDown => {
            painter.line_segment([p(-0.38, -0.75), p(-0.38, 0.75)], st);
            painter.add(Shape::line(
                vec![p(-0.68, -0.42), p(-0.38, -0.75), p(-0.08, -0.42)],
                st,
            ));
            painter.line_segment([p(0.38, -0.75), p(0.38, 0.75)], st);
            painter.add(Shape::line(
                vec![p(0.08, 0.42), p(0.38, 0.75), p(0.68, 0.42)],
                st,
            ));
        }
        Icon::Grid => {
            for (x0, y0) in [(-0.78, -0.78), (0.14, -0.78), (-0.78, 0.14), (0.14, 0.14)] {
                painter.rect_stroke(
                    Rect::from_min_max(p(x0, y0), p(x0 + 0.64, y0 + 0.64)),
                    CornerRadius::same(1),
                    st,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Icon::List => {
            for y in [-0.55, 0.0, 0.55] {
                painter.line_segment([p(-0.78, y), p(-0.62, y)], st);
                painter.line_segment([p(-0.32, y), p(0.82, y)], st);
            }
        }
        Icon::ChevronRight => {
            painter.add(Shape::line(
                vec![p(-0.28, -0.58), p(0.32, 0.0), p(-0.28, 0.58)],
                st,
            ));
        }
        Icon::ChevronDown => {
            painter.add(Shape::line(
                vec![p(-0.58, -0.28), p(0.0, 0.32), p(0.58, -0.28)],
                st,
            ));
        }
        Icon::MoreHorizontal => {
            for x in [-0.55, 0.0, 0.55] {
                painter.circle_filled(p(x, 0.0), sw * 0.8, color);
            }
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![p(-0.72, 0.04), p(-0.18, 0.58), p(0.78, -0.54)],
                st,
            ));
        }
        Icon::X => {
            painter.line_segment([p(-0.6, -0.6), p(0.6, 0.6)], st);
            painter.line_segment([p(0.6, -0.6), p(-0.6, 0.6)], st);
        }
        Icon::ArrowLeft => {
            painter.line_segment([p(0.75, 0.0), p(-0.75, 0.0)], st);
            painter.add(Shape::line(
                vec![p(-0.25, -0.5), p(-0.75, 0.0), p(-0.25, 0.5)],
                st,
            ));
        }
        Icon::ArrowRight => {
            painter.line_segment([p(-0.75, 0.0), p(0.75, 0.0)], st);
            painter.add(Shape::line(
                vec![p(0.25, -0.5), p(0.75, 0.0), p(0.25, 0.5)],
                st,
            ));
        }
        Icon::MousePointer => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.55, -0.82),
                    p(0.68, 0.14),
                    p(0.12, 0.24),
                    p(-0.18, 0.82),
                ],
                st,
            ));
        }
        Icon::Move => {
            painter.line_segment([p(-0.85, 0.0), p(0.85, 0.0)], st);
            painter.line_segment([p(0.0, -0.85), p(0.0, 0.85)], st);
            painter.add(Shape::line(
                vec![p(-0.55, -0.26), p(-0.85, 0.0), p(-0.55, 0.26)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(0.55, -0.26), p(0.85, 0.0), p(0.55, 0.26)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.26, -0.55), p(0.0, -0.85), p(0.26, -0.55)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.26, 0.55), p(0.0, 0.85), p(0.26, 0.55)],
                st,
            ));
        }
        Icon::RotateCw | Icon::RefreshCw => {
            let pts: Vec<Pos2> = (0..=14)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_4
                        + (i as f32 / 14.0) * std::f32::consts::PI * 1.55;
                    Pos2::new(c.x + s * 0.78 * a.cos(), c.y + s * 0.78 * a.sin())
                })
                .collect();
            painter.add(Shape::line(pts, st));
            painter.add(Shape::line(
                vec![p(0.25, -0.85), p(0.66, -0.54), p(0.32, -0.22)],
                st,
            ));
        }
        Icon::Scale => {
            painter.line_segment([p(-0.74, 0.74), p(0.74, -0.74)], st);
            painter.add(Shape::line(
                vec![p(0.16, -0.74), p(0.74, -0.74), p(0.74, -0.16)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.16, 0.74), p(-0.74, 0.74), p(-0.74, 0.16)],
                st,
            ));
        }
        Icon::Globe => {
            painter.circle_stroke(c, s * 0.82, st);
            painter.line_segment([p(-0.82, 0.0), p(0.82, 0.0)], st);
            painter.line_segment([p(0.0, -0.82), p(0.0, 0.82)], st);
        }
        Icon::Magnet => {
            painter.add(Shape::line(
                vec![
                    p(-0.62, -0.74),
                    p(-0.62, 0.2),
                    p(-0.3, 0.75),
                    p(0.3, 0.75),
                    p(0.62, 0.2),
                    p(0.62, -0.74),
                ],
                st,
            ));
            painter.line_segment([p(-0.82, -0.35), p(-0.42, -0.35)], st);
            painter.line_segment([p(0.42, -0.35), p(0.82, -0.35)], st);
        }
        Icon::Compass => {
            painter.circle_stroke(c, s * 0.84, st);
            painter.add(Shape::closed_line(
                vec![
                    p(0.38, -0.38),
                    p(0.12, 0.12),
                    p(-0.38, 0.38),
                    p(-0.12, -0.12),
                ],
                st,
            ));
        }
        Icon::Camera => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.86, -0.45), p(0.34, 0.55)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.add(Shape::closed_line(
                vec![p(0.34, -0.1), p(0.88, -0.44), p(0.88, 0.54), p(0.34, 0.2)],
                st,
            ));
        }
        Icon::Eye => {
            painter.add(Shape::line(
                vec![p(-0.88, 0.0), p(-0.35, -0.52), p(0.35, -0.52), p(0.88, 0.0)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.88, 0.0), p(-0.35, 0.52), p(0.35, 0.52), p(0.88, 0.0)],
                st,
            ));
            painter.circle_stroke(c, s * 0.25, st);
        }
        Icon::EyeOff => {
            painter.add(Shape::line(
                vec![p(-0.82, 0.0), p(-0.3, -0.45), p(0.3, -0.45), p(0.82, 0.0)],
                st,
            ));
            painter.line_segment([p(-0.72, -0.72), p(0.72, 0.72)], st);
        }
        Icon::Lock => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.64, -0.05), p(0.64, 0.82)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.add(Shape::line(
                vec![
                    p(-0.38, -0.05),
                    p(-0.38, -0.56),
                    p(0.0, -0.8),
                    p(0.38, -0.56),
                    p(0.38, -0.05),
                ],
                st,
            ));
        }
        Icon::Unlock => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.64, -0.05), p(0.64, 0.82)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.add(Shape::line(
                vec![
                    p(-0.38, -0.05),
                    p(-0.38, -0.56),
                    p(0.0, -0.8),
                    p(0.38, -0.56),
                ],
                st,
            ));
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(-0.5, -0.74), p(0.78, 0.0), p(-0.5, 0.74)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            painter.rect_filled(
                Rect::from_min_max(p(-0.6, -0.72), p(-0.18, 0.72)),
                CornerRadius::same(1),
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(p(0.18, -0.72), p(0.6, 0.72)),
                CornerRadius::same(1),
                color,
            );
        }
        Icon::Stop => {
            painter.rect_filled(
                Rect::from_min_max(p(-0.62, -0.62), p(0.62, 0.62)),
                CornerRadius::same(2),
                color,
            );
        }
        Icon::StepForward => {
            painter.add(Shape::convex_polygon(
                vec![p(-0.68, -0.65), p(0.28, 0.0), p(-0.68, 0.65)],
                color,
                Stroke::NONE,
            ));
            painter.line_segment([p(0.56, -0.65), p(0.56, 0.65)], st);
        }
        Icon::Activity => {
            painter.add(Shape::line(
                vec![
                    p(-0.9, 0.0),
                    p(-0.45, 0.0),
                    p(-0.18, -0.72),
                    p(0.22, 0.72),
                    p(0.48, 0.0),
                    p(0.9, 0.0),
                ],
                st,
            ));
        }
        Icon::Maximize => {
            painter.add(Shape::line(
                vec![p(-0.78, -0.25), p(-0.78, -0.78), p(-0.25, -0.78)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(0.25, -0.78), p(0.78, -0.78), p(0.78, -0.25)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.78, 0.25), p(-0.78, 0.78), p(-0.25, 0.78)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(0.25, 0.78), p(0.78, 0.78), p(0.78, 0.25)],
                st,
            ));
        }
        Icon::Minimize => {
            painter.line_segment([p(-0.68, 0.48), p(0.68, 0.48)], st);
        }
        Icon::Layers => {
            painter.add(Shape::closed_line(
                vec![p(0.0, -0.82), p(0.84, -0.36), p(0.0, 0.1), p(-0.84, -0.36)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.84, 0.12), p(0.0, 0.56), p(0.84, 0.12)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.84, 0.5), p(0.0, 0.92), p(0.84, 0.5)],
                st,
            ));
        }
        Icon::Lightbulb => {
            painter.circle_stroke(p(0.0, -0.22), s * 0.54, st);
            painter.line_segment([p(-0.28, 0.52), p(0.28, 0.52)], st);
            painter.line_segment([p(-0.2, 0.8), p(0.2, 0.8)], st);
        }
        Icon::Sparkles => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.0, -0.88),
                    p(0.22, -0.22),
                    p(0.88, 0.0),
                    p(0.22, 0.22),
                    p(0.0, 0.88),
                    p(-0.22, 0.22),
                    p(-0.88, 0.0),
                    p(-0.22, -0.22),
                ],
                st,
            ));
        }
        Icon::Bell => {
            painter.add(Shape::line(
                vec![
                    p(-0.65, 0.45),
                    p(-0.5, -0.4),
                    p(0.0, -0.78),
                    p(0.5, -0.4),
                    p(0.65, 0.45),
                    p(-0.65, 0.45),
                ],
                st,
            ));
            painter.line_segment([p(-0.2, 0.76), p(0.2, 0.76)], st);
        }
        Icon::Mountain => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.88, 0.72),
                    p(-0.18, -0.68),
                    p(0.22, 0.12),
                    p(0.48, -0.26),
                    p(0.88, 0.72),
                ],
                st,
            ));
        }
        Icon::Palette => {
            painter.circle_stroke(c, s * 0.82, st);
            for (x, y) in [(-0.34, -0.25), (0.05, -0.42), (0.38, -0.12), (0.22, 0.34)] {
                painter.circle_filled(p(x, y), sw * 0.75, color);
            }
        }
        Icon::Film => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.82, -0.72), p(0.82, 0.72)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(-0.42, -0.72), p(-0.42, 0.72)], st);
            painter.line_segment([p(0.42, -0.72), p(0.42, 0.72)], st);
            painter.line_segment([p(-0.82, 0.0), p(0.82, 0.0)], st);
        }
        Icon::User => {
            painter.circle_stroke(p(0.0, -0.38), s * 0.36, st);
            painter.add(Shape::line(
                vec![p(-0.68, 0.82), p(-0.5, 0.32), p(0.5, 0.32), p(0.68, 0.82)],
                st,
            ));
        }
        Icon::Users => {
            painter.circle_stroke(p(-0.25, -0.36), s * 0.32, st);
            painter.add(Shape::line(
                vec![p(-0.82, 0.78), p(-0.62, 0.32), p(0.12, 0.32), p(0.32, 0.78)],
                st,
            ));
            painter.circle_stroke(p(0.44, -0.28), s * 0.25, st);
            painter.add(Shape::line(
                vec![p(0.42, 0.32), p(0.74, 0.32), p(0.88, 0.76)],
                st,
            ));
        }
        Icon::Brain => {
            painter.circle_stroke(p(-0.32, -0.18), s * 0.42, st);
            painter.circle_stroke(p(0.32, -0.18), s * 0.42, st);
            painter.circle_stroke(p(-0.28, 0.32), s * 0.36, st);
            painter.circle_stroke(p(0.28, 0.32), s * 0.36, st);
        }
        Icon::Bug => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.44, -0.45), p(0.44, 0.68)),
                CornerRadius::same(5),
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(-0.82, -0.12), p(-0.44, -0.12)], st);
            painter.line_segment([p(0.44, -0.12), p(0.82, -0.12)], st);
            painter.line_segment([p(-0.82, 0.32), p(-0.44, 0.32)], st);
            painter.line_segment([p(0.44, 0.32), p(0.82, 0.32)], st);
        }
        Icon::Map => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.84, -0.56),
                    p(-0.28, -0.78),
                    p(0.28, -0.52),
                    p(0.84, -0.74),
                    p(0.84, 0.56),
                    p(0.28, 0.78),
                    p(-0.28, 0.52),
                    p(-0.84, 0.74),
                ],
                st,
            ));
            painter.line_segment([p(-0.28, -0.78), p(-0.28, 0.52)], st);
            painter.line_segment([p(0.28, -0.52), p(0.28, 0.78)], st);
        }
        Icon::Gamepad => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.88, -0.48), p(0.88, 0.48)),
                CornerRadius::same(4),
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(-0.56, 0.0), p(-0.24, 0.0)], st);
            painter.line_segment([p(-0.4, -0.16), p(-0.4, 0.16)], st);
            painter.circle_filled(p(0.32, -0.1), sw * 0.75, color);
            painter.circle_filled(p(0.56, 0.12), sw * 0.75, color);
        }
        Icon::GitBranch => {
            painter.circle_stroke(p(-0.45, -0.62), s * 0.22, st);
            painter.circle_stroke(p(-0.45, 0.62), s * 0.22, st);
            painter.circle_stroke(p(0.48, -0.18), s * 0.22, st);
            painter.line_segment([p(-0.45, -0.4), p(-0.45, 0.4)], st);
            painter.add(Shape::line(
                vec![p(-0.45, 0.2), p(0.48, 0.2), p(0.48, 0.04)],
                st,
            ));
        }
        Icon::Volume => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.82, -0.28),
                    p(-0.42, -0.28),
                    p(0.05, -0.72),
                    p(0.05, 0.72),
                    p(-0.42, 0.28),
                    p(-0.82, 0.28),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![p(0.36, -0.32), p(0.52, 0.0), p(0.36, 0.32)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(0.64, -0.56), p(0.84, 0.0), p(0.64, 0.56)],
                st,
            ));
        }
        Icon::Flame => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.0, -0.88),
                    p(0.58, -0.05),
                    p(0.46, 0.65),
                    p(0.0, 0.85),
                    p(-0.46, 0.65),
                    p(-0.58, -0.05),
                ],
                st,
            ));
        }
        Icon::Cpu => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.54, -0.54), p(0.54, 0.54)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            for offset in [-0.24, 0.24] {
                painter.line_segment([p(offset, -0.84), p(offset, -0.54)], st);
                painter.line_segment([p(offset, 0.54), p(offset, 0.84)], st);
                painter.line_segment([p(-0.84, offset), p(-0.54, offset)], st);
                painter.line_segment([p(0.54, offset), p(0.84, offset)], st);
            }
        }
        Icon::Terminal => {
            painter.add(Shape::line(
                vec![p(-0.76, -0.45), p(-0.22, 0.0), p(-0.76, 0.45)],
                st,
            ));
            painter.line_segment([p(0.05, 0.45), p(0.78, 0.45)], st);
        }
        Icon::FileCode => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.62, -0.84),
                    p(0.24, -0.84),
                    p(0.62, -0.46),
                    p(0.62, 0.84),
                    p(-0.62, 0.84),
                ],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.22, -0.05), p(-0.4, 0.16), p(-0.22, 0.36)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(0.22, -0.05), p(0.4, 0.16), p(0.22, 0.36)],
                st,
            ));
        }
        Icon::Image => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.82, -0.68), p(0.82, 0.68)),
                CornerRadius::same(2),
                st,
                egui::StrokeKind::Middle,
            );
            painter.circle_filled(p(-0.36, -0.24), sw * 0.9, color);
            painter.add(Shape::line(
                vec![
                    p(-0.72, 0.56),
                    p(-0.18, 0.02),
                    p(0.2, 0.32),
                    p(0.5, 0.06),
                    p(0.76, 0.56),
                ],
                st,
            ));
        }
        Icon::AlertTriangle => {
            painter.add(Shape::closed_line(
                vec![p(0.0, -0.82), p(0.84, 0.72), p(-0.84, 0.72)],
                st,
            ));
            painter.line_segment([p(0.0, -0.25), p(0.0, 0.24)], st);
            painter.circle_filled(p(0.0, 0.48), sw * 0.75, color);
        }
        Icon::AlertCircle => {
            painter.circle_stroke(c, s * 0.82, st);
            painter.line_segment([p(0.0, -0.38), p(0.0, 0.15)], st);
            painter.circle_filled(p(0.0, 0.44), sw * 0.75, color);
        }
        Icon::CheckCircle => {
            painter.circle_stroke(c, s * 0.82, st);
            painter.add(Shape::line(
                vec![p(-0.38, 0.04), p(-0.08, 0.36), p(0.42, -0.28)],
                st,
            ));
        }
        Icon::Info => {
            painter.circle_stroke(c, s * 0.82, st);
            painter.circle_filled(p(0.0, -0.38), sw * 0.75, color);
            painter.line_segment([p(0.0, -0.08), p(0.0, 0.44)], st);
        }
        Icon::Save => {
            painter.add(Shape::closed_line(
                vec![
                    p(-0.78, -0.78),
                    p(0.48, -0.78),
                    p(0.78, -0.48),
                    p(0.78, 0.78),
                    p(-0.78, 0.78),
                ],
                st,
            ));
            painter.rect_stroke(
                Rect::from_min_max(p(-0.42, -0.78), p(0.28, -0.22)),
                CornerRadius::ZERO,
                st,
                egui::StrokeKind::Middle,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(-0.44, 0.18), p(0.44, 0.78)),
                CornerRadius::ZERO,
                st,
                egui::StrokeKind::Middle,
            );
        }
        Icon::Undo => {
            painter.add(Shape::line(
                vec![p(-0.3, -0.68), p(-0.78, -0.24), p(-0.3, 0.2)],
                st,
            ));
            painter.add(Shape::line(
                vec![
                    p(-0.74, -0.24),
                    p(0.32, -0.24),
                    p(0.74, 0.16),
                    p(0.74, 0.56),
                    p(0.32, 0.72),
                ],
                st,
            ));
        }
        Icon::Redo => {
            painter.add(Shape::line(
                vec![p(0.3, -0.68), p(0.78, -0.24), p(0.3, 0.2)],
                st,
            ));
            painter.add(Shape::line(
                vec![
                    p(0.74, -0.24),
                    p(-0.32, -0.24),
                    p(-0.74, 0.16),
                    p(-0.74, 0.56),
                    p(-0.32, 0.72),
                ],
                st,
            ));
        }
        Icon::Hammer => {
            painter.line_segment([p(-0.72, 0.72), p(0.22, -0.22)], st);
            painter.add(Shape::closed_line(
                vec![p(-0.1, -0.54), p(0.32, -0.84), p(0.84, -0.32), p(0.54, 0.1)],
                st,
            ));
        }
        Icon::Sliders => {
            for (y, x_knob) in [(-0.54, -0.22), (0.0, 0.34), (0.54, -0.1)] {
                painter.line_segment([p(-0.82, y), p(0.82, y)], st);
                painter.circle_filled(p(x_knob, y), sw * 1.4, color);
            }
        }
        Icon::Shield => {
            painter.add(Shape::closed_line(
                vec![
                    p(0.0, -0.84),
                    p(0.72, -0.54),
                    p(0.62, 0.24),
                    p(0.0, 0.86),
                    p(-0.62, 0.24),
                    p(-0.72, -0.54),
                ],
                st,
            ));
        }
        Icon::Database => {
            painter.rect_stroke(
                Rect::from_min_max(p(-0.68, -0.78), p(0.68, 0.78)),
                CornerRadius::same(4),
                st,
                egui::StrokeKind::Middle,
            );
            painter.line_segment([p(-0.68, -0.26), p(0.68, -0.26)], st);
            painter.line_segment([p(-0.68, 0.26), p(0.68, 0.26)], st);
        }
        Icon::Wifi => {
            painter.add(Shape::line(
                vec![p(-0.82, -0.25), p(0.0, -0.68), p(0.82, -0.25)],
                st,
            ));
            painter.add(Shape::line(
                vec![p(-0.5, 0.14), p(0.0, -0.18), p(0.5, 0.14)],
                st,
            ));
            painter.circle_filled(p(0.0, 0.56), sw * 1.0, color);
        }
    }
}

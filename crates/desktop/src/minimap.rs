use std::sync::Arc;

use eframe::egui::{
    Align, Align2, Area, Button, Color32, Frame, Id, Layout, Mesh, Order as Layer, PointerButton,
    Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role,
    vec2,
};
use sim::Hex;

use crate::app::Action;
use crate::atlas::Land;
use crate::camera::{Projection, SIDES, Sheet};
use crate::claims::{Claims, Owner};
use crate::desk::View;
use crate::theme;

const MARGIN: Vec2 = vec2(10.0, 14.0);
const SHARE_OF_THE_MAP: f32 = 0.3;
const NARROWEST: f32 = 200.0;
const WIDEST: f32 = 360.0;
const TALLEST_FOR_ITS_WIDTH: f32 = 0.7;
const OWN_TINT: f32 = 0.8;
const FOREIGN_TINT: f32 = 0.15;
const OVERLAP: f32 = 1.04;
const INNER_EDGE: f32 = 0.35;
const DASH: f32 = 0.5;

pub(crate) struct Minimap {
    is_open: bool,
    is_on_the_left: bool,
    is_pressed: bool,
    pressed_at: Option<Hex>,
    drawn: Option<Drawing>,
}

struct Drawing {
    view: Arc<View>,
    area: Rect,
    land: Arc<Mesh>,
}

impl Default for Minimap {
    fn default() -> Self {
        Self {
            is_open: true,
            is_on_the_left: false,
            is_pressed: false,
            pressed_at: None,
            drawn: None,
        }
    }
}

impl Minimap {
    pub(crate) fn toggle(&mut self) {
        self.is_open = !self.is_open;
        self.is_pressed = false;
        self.pressed_at = None;
        self.drawn = None;
    }

    pub(crate) fn show(
        &mut self,
        view: &Arc<View>,
        place: &Projection,
        cursor: Hex,
        ui: &Ui,
        actions: &mut Vec<Action>,
    ) {
        let id = Id::unique(("minimap", self.is_open));
        self.step_aside(id, place, cursor, ui);
        let (pivot, corner, align) = if self.is_on_the_left {
            let corner = place.area.left_bottom() + vec2(MARGIN.x, -MARGIN.y);
            (Align2::LEFT_BOTTOM, corner, Align::Min)
        } else {
            (Align2::RIGHT_BOTTOM, usual_corner(place), Align::Max)
        };
        let width = (place.area.width() * SHARE_OF_THE_MAP).clamp(NARROWEST, WIDEST);
        Area::new(id)
            .order(Layer::Middle)
            .pivot(pivot)
            .fixed_pos(corner)
            .show(ui.ctx(), |ui| {
                ui.set_max_width(width);
                ui.with_layout(Layout::top_down(align), |ui| {
                    if self.is_open {
                        self.world(view, place, cursor, ui, actions);
                    }
                    let (label, name) = if self.is_open {
                        ("Hide", "Hide the minimap")
                    } else {
                        ("Minimap", "Show the minimap")
                    };
                    let button = Button::new(RichText::new(label).size(13.0))
                        .fill(theme::PAPER)
                        .min_size(Vec2::ZERO);
                    let button = ui.add(button).on_hover_text(format!("{name} (V)"));
                    if button.accessible_name(name).clicked() {
                        actions.push(Action::ToggleMinimap);
                    }
                });
            });
    }

    fn step_aside(&mut self, id: Id, place: &Projection, cursor: Hex, ui: &Ui) {
        let Some(rect) = ui.ctx().memory(|memory| memory.area_rect(id)) else {
            return;
        };
        if self.pressed_at != Some(cursor) {
            self.pressed_at = None;
        }
        if !self.is_pressed && self.pressed_at.is_none() {
            let corner = usual_corner(place);
            let on_the_right = Rect::from_min_max(corner - rect.size(), corner);
            self.is_on_the_left = on_the_right.intersects(place.bounds_of(cursor));
        }
    }

    fn world(
        &mut self,
        view: &Arc<View>,
        place: &Projection,
        cursor: Hex,
        ui: &mut Ui,
        actions: &mut Vec<Action>,
    ) {
        let size = view.observation.map.size;
        let frame = Frame::new()
            .fill(theme::PAPER)
            .stroke(Stroke::new(1.0, theme::INK))
            .inner_margin(2);
        frame.show(ui, |ui| {
            let widest = ui.available_width();
            let room = vec2(widest, widest * TALLEST_FOR_ITS_WIDTH);
            let area = Rect::from_min_size(Pos2::ZERO, room);
            let (area, response) =
                ui.allocate_exact_size(Sheet { area, size }.miniature_size(), Sense::DRAG);
            response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Minimap"));
            let miniature = Sheet { area, size }.miniature();
            let painter = ui.painter_at(area);
            painter.rect_filled(area, 0.0, theme::UNCHARTED);
            painter.add(Shape::Mesh(self.land(view, &miniature)));
            let in_view = miniature.frame_of(place).intersect(area.shrink(1.0));
            for (width, color) in [(4.0, theme::PAPER), (2.0, theme::INK)] {
                let line = Stroke::new(width, color);
                painter.rect_stroke(in_view, 0.0, line, StrokeKind::Middle);
            }

            self.is_pressed = response.dragged_by(PointerButton::Primary);
            if self.is_pressed
                && let Some(at) = response.interact_pointer_pos()
            {
                let hex = miniature.nearest_hex(at, size);
                if response.drag_started() || hex != cursor {
                    actions.push(Action::Jump(hex));
                }
                self.pressed_at = Some(hex);
            } else if !response.contains_pointer() {
                self.pressed_at = None;
            }
        });
    }

    fn land(&mut self, view: &Arc<View>, miniature: &Projection) -> Arc<Mesh> {
        let area = miniature.area;
        let is_current = |drawn: &&Drawing| Arc::ptr_eq(&drawn.view, view) && drawn.area == area;
        if let Some(drawn) = self.drawn.as_ref().filter(is_current) {
            return drawn.land.clone();
        }
        let land = Arc::new(draw(view, miniature));
        self.drawn = Some(Drawing {
            view: view.clone(),
            area,
            land: land.clone(),
        });
        land
    }
}

fn usual_corner(place: &Projection) -> Pos2 {
    place.area.right_bottom() - MARGIN
}

fn draw(view: &View, miniature: &Projection) -> Mesh {
    let mut mesh = Mesh::default();
    let claims = Claims::known_to(view);
    let tiles = &view.observation.map.tiles;
    for (&hex, seen) in tiles {
        let land = theme::land(Land::of(&seen.tile));
        let color = match claims.owner(hex) {
            Owner::Nobody => land,
            Owner::Player => land.lerp_to_gamma(theme::OWN, OWN_TINT),
            Owner::Rival(_) => land.lerp_to_gamma(theme::FOREIGN_LAND, FOREIGN_TINT),
        };
        fill(&mut mesh, &miniature.corners_scaled(hex, OVERLAP), color);
    }
    for &hex in tiles.keys() {
        let owner = claims.owner(hex);
        let (color, length) = match owner {
            Owner::Nobody => continue,
            Owner::Player => (theme::OWN, 1.0),
            Owner::Rival(_) => (theme::FOREIGN, DASH),
        };
        let outer = miniature.corners(hex);
        let inner = miniature.corners_scaled(hex, INNER_EDGE);
        for side in claims.outer_sides(hex, owner) {
            let next = (side + 1) % SIDES;
            let line = [
                outer[side],
                outer[side].lerp(outer[next], length),
                inner[side].lerp(inner[next], length),
                inner[side],
            ];
            fill(&mut mesh, &line, color);
        }
    }
    mesh
}

fn fill(mesh: &mut Mesh, corners: &[Pos2], color: Color32) {
    let first = mesh.vertices.len() as u32;
    for &corner in corners {
        mesh.colored_vertex(corner, color);
    }
    for corner in 2..corners.len() as u32 {
        mesh.add_triangle(first, first + corner - 1, first + corner);
    }
}

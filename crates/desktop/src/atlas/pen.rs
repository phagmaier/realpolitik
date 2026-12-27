use std::f32::consts::TAU;

use eframe::egui::epaint::{Mesh, PathShape, TessellationOptions, Tessellator};
use eframe::egui::{Color32, Pos2, Shape, Stroke, Vec2, vec2};

use super::GLYPHS_FROM;
use crate::theme;

pub(super) type Point = (f32, f32);

const WASH: f32 = 0.5;
const RIDGE: f32 = 0.9;
const WIDEST_RIDGE: f32 = 2.0;

pub(super) struct Pen {
    tessellator: Tessellator,
    inker: Tessellator,
    inked: f32,
    mesh: Mesh,
    radius: f32,
    at: Vec2,
    size: f32,
    veil: Color32,
    veiled: f32,
}

impl Pen {
    pub(super) fn new(radius: f32, pixels_per_point: f32) -> Self {
        let with_edges_of = |pixels: f32| {
            let options = TessellationOptions {
                coarse_tessellation_culling: false,
                prerasterized_discs: false,
                round_line_segments_to_pixels: false,
                feathering_size_in_pixels: pixels,
                ..TessellationOptions::default()
            };
            Tessellator::new(pixels_per_point, options, [1, 1], Vec::new())
        };
        let ink = ink_width(radius) * pixels_per_point;
        let is_ridge = (1.0..=WIDEST_RIDGE).contains(&ink);
        Self {
            tessellator: with_edges_of(1.0),
            inker: with_edges_of(if is_ridge { ink } else { 1.0 }),
            inked: if is_ridge { RIDGE } else { 1.0 },
            mesh: Mesh::default(),
            radius,
            at: Vec2::ZERO,
            size: 1.0,
            veil: Color32::WHITE,
            veiled: 0.0,
        }
    }

    pub(super) fn is_close(&self) -> bool {
        self.radius >= GLYPHS_FROM
    }

    pub(super) fn width(&self, share: f32, least: f32) -> f32 {
        (self.radius * share).max(least)
    }

    pub(super) fn fine(&self, color: Color32) -> Stroke {
        Stroke::new(ink_width(self.radius), color)
    }

    pub(super) fn finished(&mut self) -> Mesh {
        std::mem::take(&mut self.mesh)
    }

    pub(super) fn veil(&mut self, color: Color32, share: f32) {
        self.veil = color;
        self.veiled = share;
    }

    pub(super) fn stand(&mut self, at: Vec2, size: f32) {
        self.at = at;
        self.size = size;
    }

    pub(super) fn vertex(&mut self, at: Vec2, color: Color32) -> u32 {
        self.mesh
            .colored_vertex((at * self.radius).to_pos2(), color);
        self.mesh.vertices.len() as u32 - 1
    }

    pub(super) fn triangle(&mut self, corners: [u32; 3]) {
        let [a, b, c] = corners;
        self.mesh.add_triangle(a, b, c);
    }

    pub(super) fn trace(&mut self, line: &[Vec2], stroke: Stroke) {
        let points = self.scaled(line);
        self.draw(PathShape::line(points, stroke));
    }

    pub(super) fn trace_past_its_ends(&mut self, line: &[Vec2], stroke: Stroke, share: f32) {
        let mut points = self.scaled(line);
        let last = points.len() - 1;
        for (end, before) in [(0, 1), (last, last - 1)] {
            let way = (points[end] - points[before]).normalized();
            points[end] += way * stroke.width * share;
        }
        self.draw(PathShape::line(points, stroke));
    }

    pub(super) fn trace_dashed(&mut self, line: &[Vec2], stroke: Stroke, dash: f32) {
        let points = self.scaled(line);
        let dash = dash * self.radius;
        for shape in Shape::dashed_line(&points, stroke, dash, dash) {
            self.tessellator.tessellate_shape(shape, &mut self.mesh);
        }
    }

    pub(super) fn dot(&mut self, at: Vec2, radius: f32, color: Color32) {
        let points = round((at * self.radius).to_pos2(), radius);
        self.path(PathShape::convex_polygon(points, color, Stroke::NONE));
    }

    fn scaled(&self, line: &[Vec2]) -> Vec<Pos2> {
        line.iter()
            .map(|&at| (at * self.radius).to_pos2())
            .collect()
    }

    fn path(&mut self, path: PathShape) {
        self.tessellator.tessellate_path(&path, &mut self.mesh);
    }

    fn place(&self, (x, y): Point) -> Pos2 {
        ((self.at + vec2(x, y) * self.size) * self.radius).to_pos2()
    }

    fn placed(&self, points: &[Point]) -> Vec<Pos2> {
        points.iter().map(|&at| self.place(at)).collect()
    }

    fn washed(&self, color: Color32) -> Color32 {
        self.veiled(color.lerp_to_gamma(theme::PAPER, WASH))
    }

    fn veiled(&self, color: Color32) -> Color32 {
        color.lerp_to_gamma(self.veil, self.veiled)
    }

    fn outline(&self) -> Stroke {
        self.fine(self.veiled(theme::SEPIA))
    }

    pub(super) fn fill(&mut self, points: &[Point], color: Color32) {
        let points = self.placed(points);
        let color = self.washed(color);
        self.path(PathShape::convex_polygon(points, color, Stroke::NONE));
    }

    pub(super) fn dark(&mut self, points: &[Point]) {
        let points = self.placed(points);
        let color = self.veiled(theme::SEPIA);
        self.path(PathShape::convex_polygon(points, color, Stroke::NONE));
    }

    pub(super) fn shape(&mut self, points: &[Point], color: Color32) {
        let points = self.placed(points);
        self.outlined(points, color);
    }

    fn outlined(&mut self, points: Vec<Pos2>, color: Color32) {
        let color = self.washed(color);
        let first = self.mesh.vertices.len() as u32;
        for &point in &points {
            self.mesh.colored_vertex(point, color);
        }
        for corner in 2..points.len() as u32 {
            self.mesh
                .add_triangle(first, first + corner - 1, first + corner);
        }
        self.draw(PathShape::closed_line(points, self.outline()));
    }

    fn draw(&mut self, mut line: PathShape) {
        if line.stroke.width <= ink_width(self.radius) {
            line.stroke.width *= self.inked;
            self.inker.tessellate_path(&line, &mut self.mesh);
        } else {
            self.path(line);
        }
    }

    pub(super) fn ink(&mut self, points: &[Point]) {
        let points = self.placed(points);
        self.draw(PathShape::line(points, self.outline()));
    }

    pub(super) fn bold(&mut self, points: &[Point], width: f32) {
        self.brush(points, width, theme::SEPIA);
    }

    pub(super) fn brush(&mut self, points: &[Point], width: f32, color: Color32) {
        let points = self.placed(points);
        let width = self.width(width * self.size, self.outline().width * 0.8);
        self.draw(PathShape::line(
            points,
            Stroke::new(width, self.veiled(color)),
        ));
    }

    pub(super) fn disc(&mut self, at: Point, radius: f32, color: Color32) {
        let points = round(self.place(at), radius * self.size * self.radius);
        self.outlined(points, color);
    }

    pub(super) fn spot(&mut self, at: Point, radius: f32) {
        let points = round(self.place(at), radius * self.size * self.radius);
        let color = self.veiled(theme::SEPIA);
        self.path(PathShape::convex_polygon(points, color, Stroke::NONE));
    }
}

fn ink_width(radius: f32) -> f32 {
    (radius * 0.024).max(0.7)
}

fn round(at: Pos2, radius: f32) -> Vec<Pos2> {
    let corners = (5.0 + radius * 1.3).clamp(7.0, 28.0) as usize;
    let turn = TAU / corners as f32;
    (0..corners)
        .map(|corner| at + Vec2::angled(turn * corner as f32) * radius)
        .collect()
}

pub(super) fn dome(width: f32, height: f32, steps: usize) -> Vec<Point> {
    arc(width, height, 1.0, steps)
}

pub(super) fn arc(width: f32, height: f32, share: f32, steps: usize) -> Vec<Point> {
    let turn = TAU / 2.0 * share;
    (0..=steps)
        .map(|step| {
            let angle = turn * (1.0 - step as f32 / steps as f32);
            (angle.cos() * width, -angle.sin() * height)
        })
        .collect()
}

pub(super) fn oval(width: f32, height: f32, steps: usize) -> Vec<Point> {
    let turn = TAU / steps as f32;
    (0..steps)
        .map(|step| {
            let angle = turn * step as f32;
            (angle.cos() * width, angle.sin() * height)
        })
        .collect()
}

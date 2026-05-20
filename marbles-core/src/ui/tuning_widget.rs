//! Live physics tuning panel.
//!
//! One `DragValue` per `PhysicsTuning` field. Changes write back to
//! `GameModel.tuning` on the next frame and the physics tick picks them
//! up. Designed to be dropped into a `Window` (typically with
//! `.with_live_content(true)` so any inline edits redraw immediately).

use std::sync::Arc;

use agg_gui::text::Font;
use agg_gui::widgets::{DragValue, FlexColumn, FlexRow, Label};
use agg_gui::Widget;

use crate::ui::game_model::SharedModel;

struct Row {
    label: &'static str,
    min: f64,
    max: f64,
    step: f64,
    speed: f64,
    decimals: usize,
    get: fn(&SharedModel) -> f64,
    set: fn(&SharedModel, f64),
}

const ROWS: &[Row] = &[
    Row {
        label: "tilt_force_scale",
        min: 0.0,
        max: 2.0,
        step: 0.01,
        speed: 0.005,
        decimals: 3,
        get: |m| m.borrow().tuning.tilt_force_scale as f64,
        set: |m, v| m.borrow_mut().tuning.tilt_force_scale = v as f32,
    },
    Row {
        label: "control_dead_zone_radius",
        min: 0.0,
        max: 2.0,
        step: 0.01,
        speed: 0.005,
        decimals: 3,
        get: |m| m.borrow().tuning.control_dead_zone_radius as f64,
        set: |m, v| m.borrow_mut().tuning.control_dead_zone_radius = v as f32,
    },
    Row {
        label: "linear_damping",
        min: 0.0,
        max: 10.0,
        step: 0.05,
        speed: 0.02,
        decimals: 2,
        get: |m| m.borrow().tuning.linear_damping as f64,
        set: |m, v| m.borrow_mut().tuning.linear_damping = v as f32,
    },
    Row {
        label: "angular_damping",
        min: 0.0,
        max: 10.0,
        step: 0.05,
        speed: 0.02,
        decimals: 2,
        get: |m| m.borrow().tuning.angular_damping as f64,
        set: |m, v| m.borrow_mut().tuning.angular_damping = v as f32,
    },
    Row {
        label: "ground_friction",
        min: 0.0,
        max: 2.0,
        step: 0.01,
        speed: 0.005,
        decimals: 2,
        get: |m| m.borrow().tuning.ground_friction as f64,
        set: |m, v| m.borrow_mut().tuning.ground_friction = v as f32,
    },
    Row {
        label: "ball_friction",
        min: 0.0,
        max: 2.0,
        step: 0.01,
        speed: 0.005,
        decimals: 2,
        get: |m| m.borrow().tuning.ball_friction as f64,
        set: |m, v| m.borrow_mut().tuning.ball_friction = v as f32,
    },
    Row {
        label: "ground_restitution",
        min: 0.0,
        max: 1.0,
        step: 0.01,
        speed: 0.005,
        decimals: 2,
        get: |m| m.borrow().tuning.ground_restitution as f64,
        set: |m, v| m.borrow_mut().tuning.ground_restitution = v as f32,
    },
    Row {
        label: "ball_restitution",
        min: 0.0,
        max: 1.0,
        step: 0.01,
        speed: 0.005,
        decimals: 2,
        get: |m| m.borrow().tuning.ball_restitution as f64,
        set: |m, v| m.borrow_mut().tuning.ball_restitution = v as f32,
    },
    Row {
        label: "max_speed_m_s",
        min: 0.0,
        max: 20.0,
        step: 0.1,
        speed: 0.05,
        decimals: 2,
        get: |m| m.borrow().tuning.max_speed_m_s as f64,
        set: |m, v| m.borrow_mut().tuning.max_speed_m_s = v as f32,
    },
    Row {
        label: "gravity_m_s2",
        min: 0.0,
        max: 30.0,
        step: 0.1,
        speed: 0.05,
        decimals: 2,
        get: |m| m.borrow().tuning.gravity_m_s2 as f64,
        set: |m, v| m.borrow_mut().tuning.gravity_m_s2 = v as f32,
    },
];

pub fn build_tuning_panel(model: SharedModel, font: Arc<Font>) -> Box<dyn Widget> {
    let mut col = FlexColumn::new().with_gap(4.0).with_padding(8.0);
    for row in ROWS {
        let label = Label::new(row.label, font.clone()).with_font_size(12.0);
        let current = (row.get)(&model);
        let model_for_cb = model.clone();
        let setter = row.set;
        let drag = DragValue::new(current, row.min, row.max, font.clone())
            .with_step(row.step)
            .with_speed(row.speed)
            .with_decimals(row.decimals)
            .on_change(move |v| setter(&model_for_cb, v));
        let r = FlexRow::new()
            .with_gap(8.0)
            .add_flex(Box::new(label), 1.0)
            .add_flex(Box::new(drag), 1.0);
        col = col.add(Box::new(r));
    }
    Box::new(col)
}

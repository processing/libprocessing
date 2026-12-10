use bevy::prelude::*;
use lyon::{geom::Point, path::Path};

use crate::render::primitive::{PathSink, StrokeConfig, TessellationMode};

/// Draw a standalone cubic bezier curve.
pub fn bezier(
    sink: &mut dyn PathSink,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    x3: f32,
    y3: f32,
    x4: f32,
    y4: f32,
    color: Color,
    weight: f32,
    stroke_config: &StrokeConfig,
) {
    let mut builder = Path::builder();
    builder.begin(Point::new(x1, y1));
    builder.cubic_bezier_to(Point::new(x2, y2), Point::new(x3, y3), Point::new(x4, y4));
    builder.end(false);
    let path = builder.build();
    sink.path(
        &path,
        color,
        TessellationMode::Stroke(weight),
        stroke_config,
    );
}

/// How far a curve's bezier handles reach along the chord between a point's neighbors:
/// a sixth for Catmull-Rom (tightness 0), nothing at tightness 1 (straight segments).
pub fn curve_handle(tightness: f32) -> f32 {
    (1.0 - tightness) / 6.0
}

/// Draw a standalone Catmull-Rom curve segment.
pub fn curve(
    sink: &mut dyn PathSink,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    x3: f32,
    y3: f32,
    x4: f32,
    y4: f32,
    tightness: f32,
    color: Color,
    weight: f32,
    stroke_config: &StrokeConfig,
) {
    // see https://en.wikipedia.org/wiki/Catmull%E2%80%93Rom_spline#Converting_to_B%C3%A9zier_curve
    let handle = curve_handle(tightness);
    let cp1x = x2 + (x3 - x1) * handle;
    let cp1y = y2 + (y3 - y1) * handle;
    let cp2x = x3 - (x4 - x2) * handle;
    let cp2y = y3 - (y4 - y2) * handle;

    let mut builder = Path::builder();
    builder.begin(Point::new(x2, y2));
    builder.cubic_bezier_to(
        Point::new(cp1x, cp1y),
        Point::new(cp2x, cp2y),
        Point::new(x3, y3),
    );
    builder.end(false);
    let path = builder.build();
    sink.path(
        &path,
        color,
        TessellationMode::Stroke(weight),
        stroke_config,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Processing's curve basis for tightness `s`, evaluated between `b` and `c`.
    fn processing_curve(s: f32, [a, b, c, d]: [f32; 4], t: f32) -> f32 {
        let t3 = ((s - 1.0) * a + (s + 3.0) * b - (s + 3.0) * c + (1.0 - s) * d) / 2.0;
        let t2 = (1.0 - s) * a - (s + 5.0) * b / 2.0 + (s + 2.0) * c + (s - 1.0) * d / 2.0;
        let t1 = (1.0 - s) * (c - a) / 2.0;
        t3 * t * t * t + t2 * t * t + t1 * t + b
    }

    #[test]
    fn curve_handles_draw_processings_curve_at_any_tightness() {
        let points = [3.0, 10.0, 20.0, 100.0];
        let [a, b, c, d] = points;
        for tightness in [0.0, 0.5, 1.0, -2.0] {
            let handle = curve_handle(tightness);
            let (c1, c2) = (b + (c - a) * handle, c - (d - b) * handle);
            for t in [0.0, 0.25, 0.5, 0.9, 1.0] {
                let u = 1.0 - t;
                let bezier =
                    b * u * u * u + 3.0 * c1 * u * u * t + 3.0 * c2 * u * t * t + c * t * t * t;
                let expected = processing_curve(tightness, points, t);
                assert!((bezier - expected).abs() < 1e-4, "{tightness} {t}");
            }
        }
    }
}

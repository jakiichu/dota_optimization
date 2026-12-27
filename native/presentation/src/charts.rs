use gpui::{prelude::*, *};
use gpui_component::plot::{StrokeStyle, shape::Line};

fn points(values: &[Option<f64>], slots: usize, max: f64, smooth: bool) -> Vec<Option<(f32, f32)>> {
    let offset = slots.saturating_sub(values.len());
    let mut previous = [None; 2];
    values
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let Some(v) = value.filter(|v| v.is_finite()) else {
                previous = [None; 2];
                return None;
            };
            let y = if smooth {
                (v + previous.iter().flatten().sum::<f64>())
                    / (1 + previous.iter().flatten().count()) as f64
            } else {
                v
            };
            previous = [Some(v), previous[0]];
            let x = if slots <= 1 {
                1.
            } else {
                (offset + i) as f32 / (slots - 1) as f32
            };
            Some((x, 1. - (y / max.max(f64::EPSILON)).clamp(0., 1.) as f32))
        })
        .collect()
}

pub fn load(values: &[Option<f64>], slots: usize, height: f32) -> Div {
    plot(points(values, slots, 100., true), height)
}

pub fn peaks(values: &[f64], max: f64) -> Div {
    let samples = values.iter().copied().map(Some).collect::<Vec<_>>();
    plot(points(&samples, values.len(), max, false), 84.)
}

fn plot(data: Vec<Option<(f32, f32)>>, height: f32) -> Div {
    div()
        .w_full()
        .h(px(height))
        .flex_none()
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let width = (f32::from(bounds.size.width) - 6.).max(0.);
                    let height = (f32::from(bounds.size.height) - 6.).max(0.);
                    for fraction in [0., 0.5, 1.] {
                        window.paint_quad(fill(
                            Bounds::new(
                                bounds.origin + point(px(3.), px(3. + fraction * height)),
                                size(px(width), px(1.)),
                            ),
                            rgb(0x2a2a2a),
                        ));
                    }
                    for segment in data.split(Option::is_none).filter(|s| !s.is_empty()) {
                        let line = Line::new()
                            .data(segment.iter().flatten().copied())
                            .x(move |p| Some(3. + p.0 * width))
                            .y(move |p| Some(3. + p.1 * height))
                            .stroke(rgb(0xffffff))
                            .stroke_width(px(2.))
                            .stroke_style(StrokeStyle::Linear);
                        if segment.len() == 1 {
                            line.dot()
                                .dot_fill_color(rgb(0xffffff))
                                .paint(&bounds, window);
                        } else {
                            line.paint(&bounds, window);
                        }
                    }
                },
            )
            .size_full(),
        )
}

#[cfg(test)]
mod tests {
    use super::points;
    #[test]
    fn stable_scale_and_gaps() {
        let data = points(&[Some(0.), Some(100.), None, Some(25.)], 5, 100., true);
        assert_eq!(
            data,
            [Some((0.25, 1.)), Some((0.5, 0.5)), None, Some((1., 0.75))]
        );
        assert_eq!(
            points(&[Some(0.), Some(60.)], 2, 60., false)[1],
            Some((1., 0.))
        );
    }
}

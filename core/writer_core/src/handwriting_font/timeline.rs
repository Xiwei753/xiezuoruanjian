//! A time query reveals the captured stroke prefix without regenerating the
//! author's pressure, tilt, order, or speed from nominal font metrics.
use serde::{Deserialize, Serialize};

/// Point in font units, with Y increasing upwards from the native baseline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Horizontal position in font units.
    pub x: f64,
    /// Vertical position in font units.
    pub y: f64,
}
impl Point {
    fn from_xy([x, y]: [f64; 2]) -> Self {
        Self { x, y }
    }
    fn mix(a: [f64; 2], b: [f64; 2], t: f64) -> Self {
        Self {
            x: a[0] + (b[0] - a[0]) * t,
            y: a[1] + (b[1] - a[1]) * t,
        }
    }
}

/// Shared wire payload, using the original SJHW property names in JSON.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Glyph {
    /// Milliseconds from the first pen contact to the final sample.
    pub duration_ms: f64,
    /// Captured pen strokes in writing order.
    pub strokes: Vec<Stroke>,
}

/// One pen stroke: chronological samples, their boundary pairs and final ink.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stroke {
    /// Time of the first sample relative to the glyph origin (milliseconds).
    pub start_ms: f64,
    /// Time of the last sample relative to the glyph origin (milliseconds).
    pub end_ms: f64,
    /// Final (ink and hole) contours in the static font's coordinate space.
    pub contours: Vec<Vec<[f64; 2]>>,
    /// Original-time samples, encoded as [x, y, ms, radius].
    pub samples: Vec<[f64; 4]>,
    /// Left boundary positions corresponding to the samples.
    #[serde(default)]
    pub left: Vec<[f64; 2]>,
    /// Right boundary positions corresponding to the samples.
    #[serde(default)]
    pub right: Vec<[f64; 2]>,
    /// Closed nib shape at the start of the stroke, when provided.
    #[serde(default)]
    pub start_cap: Vec<[f64; 2]>,
    /// Closed nib shape at the end of the stroke, when provided.
    #[serde(default)]
    pub end_cap: Vec<[f64; 2]>,
}

impl Glyph {
    pub(super) fn validate(&self) -> bool {
        let mut previous_end = 0.0;
        self.duration_ms.is_finite()
            && self.duration_ms >= 0.0
            && !self.strokes.is_empty()
            && self.strokes.iter().all(|stroke| {
                let valid = stroke.start_ms >= previous_end
                    && stroke.end_ms <= self.duration_ms
                    && stroke.validate();
                previous_end = stroke.end_ms;
                valid
            })
    }

    /// Returns filled contours for ink visible at the specified source time.
    /// Consumers use a nonzero winding fill. At the end of playback the
    /// platform should draw the original shaped glyph rather than this overlay.
    pub fn outline_at(&self, time_ms: f64) -> Vec<Vec<Point>> {
        let mut out = Vec::new();
        if !time_ms.is_finite() {
            return out;
        }
        for stroke in &self.strokes {
            if time_ms < stroke.start_ms {
                break;
            }
            if time_ms >= stroke.end_ms {
                out.extend(stroke.contours.iter().map(|c| points(c)));
            } else {
                stroke.partial(time_ms, &mut out);
            }
        }
        out
    }
}

fn points(xy: &[[f64; 2]]) -> Vec<Point> {
    xy.iter().copied().map(Point::from_xy).collect()
}

impl Stroke {
    fn validate(&self) -> bool {
        let cap_valid = |p: &[[f64; 2]]| p.is_empty() || p.len() >= 3;
        let paired = (self.left.is_empty() && self.right.is_empty())
            || (self.left.len() == self.samples.len() && self.right.len() == self.samples.len());
        self.start_ms.is_finite()
            && self.end_ms.is_finite()
            && self.start_ms <= self.end_ms
            && paired
            && cap_valid(&self.start_cap)
            && cap_valid(&self.end_cap)
            && !self.contours.is_empty()
            && self.contours.iter().all(|c| c.len() >= 3)
            && self.samples.first().is_some_and(|s| s[2] == self.start_ms)
            && self.samples.last().is_some_and(|s| s[2] == self.end_ms)
            && self.samples.iter().all(|s| s[3] >= 0.0)
            && self.samples.windows(2).all(|s| s[0][2] <= s[1][2])
    }

    fn partial(&self, time: f64, out: &mut Vec<Vec<Point>>) {
        let n = crate::ink_timeline::prefix_len(&self.samples, time);
        if n == 0 || n == self.samples.len() {
            return;
        }
        if !self.start_cap.is_empty() {
            out.push(points(&self.start_cap));
        }
        let before = self.samples[n - 1];
        let after = self.samples[n];
        let f = (time - before[2]) / (after[2] - before[2]);
        let left_at = |i| self.boundary(i, true);
        let right_at = |i| self.boundary(i, false);
        let mut ribbon: Vec<_> = (0..n).map(|i| Point::from_xy(left_at(i))).collect();
        ribbon.push(Point::mix(left_at(n - 1), left_at(n), f));
        ribbon.push(Point::mix(right_at(n - 1), right_at(n), f));
        ribbon.extend((0..n).rev().map(|i| Point::from_xy(right_at(i))));
        clockwise(&mut ribbon);
        out.push(ribbon);
        if !self.end_cap.is_empty() {
            // Reveal a nib-shaped moving tip using the prepared final cap and
            // the recorded interpolated size, with no guessed stylus angles.
            let last = self.samples[self.samples.len() - 1];
            if last[3] > 0.0 {
                let center = Point::mix([before[0], before[1]], [after[0], after[1]], f);
                let scale = (before[3] + (after[3] - before[3]) * f) / last[3];
                out.push(
                    self.end_cap
                        .iter()
                        .map(|point| Point {
                            x: center.x + (point[0] - last[0]) * scale,
                            y: center.y + (point[1] - last[1]) * scale,
                        })
                        .collect(),
                );
            }
        }
    }

    fn boundary(&self, sample_index: usize, left: bool) -> [f64; 2] {
        if !self.left.is_empty() {
            return if left {
                self.left[sample_index]
            } else {
                self.right[sample_index]
            };
        }
        // The spec permits circular strokes to omit boundary pairs.
        let [center_x, center_y, _, radius] = self.samples[sample_index];
        let previous = self.samples[sample_index.saturating_sub(1)];
        let next = self.samples[(sample_index + 1).min(self.samples.len() - 1)];
        let (delta_x, delta_y) = (next[0] - previous[0], next[1] - previous[1]);
        let length = delta_x.hypot(delta_y);
        let direction = if left { 1.0 } else { -1.0 };
        if length == 0.0 {
            [center_x, center_y + direction * radius]
        } else {
            [
                center_x - direction * radius * delta_y / length,
                center_y + direction * radius * delta_x / length,
            ]
        }
    }
}

fn clockwise(contour: &mut [Point]) {
    let area: f64 = contour
        .iter()
        .zip(contour.iter().cycle().skip(1))
        .map(|(previous, next)| previous.x * next.y - next.x * previous.y)
        .sum();
    if area > 0.0 {
        contour.reverse();
    }
}

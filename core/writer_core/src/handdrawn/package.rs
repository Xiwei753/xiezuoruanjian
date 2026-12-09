use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ink_timeline::prefix_len;

pub(super) const MAX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_RESOURCES: usize = 128;
const MAX_SAMPLES: usize = 100_000;
const MAX_CANVAS: f32 = 8192.0;
const MAX_TIME_MS: f32 = 120_000.0;

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("Unable to read theme: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid theme JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Unsupported hand-drawn theme version {0}")]
    UnsupportedVersion(u32),
    #[error("Malformed hand-drawn theme: {0}")]
    Invalid(&'static str),
    #[error("Invalid resource {id}: {reason}")]
    Resource { id: String, reason: &'static str },
    #[error("Unable to save theme: {0}")]
    Save(#[from] crate::Error),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ResourceKind {
    Icon,
    Decoration,
    Animation,
    Component,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ColorRole {
    Foreground,
    Accent,
    Fixed,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Color {
    pub role: ColorRole,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rgba: Option<[u8; 4]>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResourceInfo {
    pub id: String,
    pub kind: ResourceKind,
    pub animated: bool,
    pub duration_ms: f32,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct FrameStroke {
    /// Filled discs plus segment ribbons, represented as [x, y, radius].
    pub points: Vec<[f32; 3]>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    pub width: f32,
    pub height: f32,
    pub duration_ms: f32,
    pub color: Color,
    pub strokes: Vec<FrameStroke>,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Package {
    format: String,
    version: u32,
    pub(super) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<String>,
    pub(super) resources: Vec<Resource>,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Resource {
    id: String,
    kind: ResourceKind,
    canvas: Canvas,
    color: Color,
    animated: bool,
    strokes: Vec<Stroke>,
}

#[derive(Debug, Deserialize, Serialize)]
struct Canvas {
    width: f32,
    height: f32,
}

#[derive(Debug, Deserialize, Serialize)]
struct Stroke {
    points: Vec<[f32; 4]>,
}

impl Package {
    pub(super) fn validate(&self) -> Result<HashMap<String, usize>, ThemeError> {
        if self.format != "sujian.handdrawn" {
            return Err(ThemeError::Invalid("unrecognized format"));
        }
        if self.version != 1 {
            return Err(ThemeError::UnsupportedVersion(self.version));
        }
        if self.name.trim().is_empty() {
            return Err(ThemeError::Invalid("blank package name"));
        }
        if self.resources.is_empty() || self.resources.len() > MAX_RESOURCES {
            return Err(ThemeError::Invalid("resource count is out of range"));
        }

        let mut index = HashMap::with_capacity(self.resources.len());
        let mut samples = 0;
        for (position, resource) in self.resources.iter().enumerate() {
            samples += resource.validate()?;
            if samples > MAX_SAMPLES {
                return Err(ThemeError::Invalid("too many ink samples"));
            }
            if index.insert(resource.id.clone(), position).is_some() {
                return Err(resource.invalid("duplicate semantic ID"));
            }
        }
        Ok(index)
    }
}

fn valid_id(id: &str) -> bool {
    id.contains('.')
        && id.len() <= 128
        && id.split('.').all(|segment| {
            segment
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_lowercase)
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
}

impl Resource {
    fn invalid(&self, reason: &'static str) -> ThemeError {
        ThemeError::Resource {
            id: self.id.clone(),
            reason,
        }
    }

    fn validate(&self) -> Result<usize, ThemeError> {
        if !valid_id(&self.id) {
            return Err(self.invalid("malformed semantic ID"));
        }
        let extent_valid = |value: f32| value.is_finite() && value > 0.0 && value <= MAX_CANVAS;
        if !extent_valid(self.canvas.width) || !extent_valid(self.canvas.height) {
            return Err(self.invalid("canvas dimensions are out of range"));
        }
        if (self.color.role == ColorRole::Fixed) != self.color.rgba.is_some() {
            return Err(self.invalid("RGBA is required only for fixed color"));
        }
        if self.strokes.is_empty() {
            return Err(self.invalid("missing strokes"));
        }

        let mut previous_time = 0.0;
        let mut total = 0;
        for stroke in &self.strokes {
            previous_time = self.validate_stroke(stroke, previous_time)?;
            total += stroke.points.len();
        }
        Ok(total)
    }

    fn validate_stroke(&self, stroke: &Stroke, mut previous_time: f32) -> Result<f32, ThemeError> {
        if stroke.points.is_empty() {
            return Err(self.invalid("empty stroke"));
        }
        for &[x, y, time, radius] in &stroke.points {
            if !self.canvas.contains_ink(x, y, radius) {
                return Err(self.invalid("ink goes outside the canvas"));
            }
            if !time.is_finite() || time < previous_time || time > MAX_TIME_MS {
                return Err(self.invalid("invalid or unsequenced time"));
            }
            previous_time = time;
        }
        Ok(previous_time)
    }

    fn duration_ms(&self) -> f32 {
        self.strokes
            .last()
            .and_then(|stroke| stroke.points.last())
            .map_or(0.0, |point| point[2])
    }

    pub(super) fn info(&self) -> ResourceInfo {
        ResourceInfo {
            id: self.id.clone(),
            kind: self.kind,
            animated: self.animated,
            duration_ms: if self.animated {
                self.duration_ms()
            } else {
                0.0
            },
        }
    }

    pub(super) fn frame(&self, time_ms: Option<f32>) -> Frame {
        let duration = self.duration_ms();
        let limit = time_ms.filter(|time| self.animated && time.is_finite() && *time < duration);
        let strokes = self
            .strokes
            .iter()
            .map_while(|stroke| stroke.visible(limit))
            .collect();
        Frame {
            width: self.canvas.width,
            height: self.canvas.height,
            duration_ms: if self.animated { duration } else { 0.0 },
            color: self.color,
            strokes,
        }
    }
}

impl Canvas {
    fn contains_ink(&self, x: f32, y: f32, radius: f32) -> bool {
        x.is_finite()
            && y.is_finite()
            && radius.is_finite()
            && radius > 0.0
            && x >= radius
            && y >= radius
            && x + radius <= self.width
            && y + radius <= self.height
    }
}

impl Stroke {
    fn visible(&self, limit: Option<f32>) -> Option<FrameStroke> {
        let count = limit.map_or(self.points.len(), |time| prefix_len(&self.points, time));
        if count == 0 {
            return None;
        }

        let mut points: Vec<_> = self.points[..count]
            .iter()
            .map(|&[x, y, _, radius]| [x, y, radius])
            .collect();
        if let (Some(time), Some(&next)) = (limit, self.points.get(count)) {
            let last = self.points[count - 1];
            if time > last[2] {
                let part = (time - last[2]) / (next[2] - last[2]);
                let blend = |index: usize| last[index] + part * (next[index] - last[index]);
                points.push([blend(0), blend(1), blend(3)]);
            }
        }
        Some(FrameStroke { points })
    }
}

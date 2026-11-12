use serde::{Deserialize, Serialize};

use crate::wallframe::scheduler::CompositionConfig;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FillMode {
    Stretched,
    PreserveAspectFit,
    #[default]
    PreserveAspectCrop,
    Centered,
}

/// Buffer-side rotation, expressed as a clockwise turn of the displayed
/// image. Wire-mapped onto `wl_output.transform` 0..3.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
    #[default]
    Normal,
    Cw90,
    Cw180,
    Cw270,
}

impl Rotation {
    /// `wl_output.transform` value matching this rotation. The
    /// compositor reads this from `set_buffer_transform`.
    pub fn to_wl_transform(self) -> u32 {
        match self {
            Rotation::Normal => 0,
            Rotation::Cw90 => 1,
            Rotation::Cw180 => 2,
            Rotation::Cw270 => 3,
        }
    }
}

/// Mirroring along the post-rotation display axes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Flip {
    #[default]
    None,
    Horizontal,
    Vertical,
    Both,
}

impl Flip {
    pub fn horizontal(self) -> bool {
        matches!(self, Self::Horizontal | Self::Both)
    }

    pub fn vertical(self) -> bool {
        matches!(self, Self::Vertical | Self::Both)
    }

    pub fn transform(self, rotation: Rotation) -> u32 {
        let rotation = rotation.to_wl_transform();
        match self {
            Self::None => rotation,
            Self::Horizontal => 4 + rotation,
            Self::Vertical => 4 + (rotation + 2) % 4,
            Self::Both => (rotation + 2) % 4,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Align {
    fn h_factor(self) -> f32 {
        match self {
            Align::TopLeft | Align::Left | Align::BottomLeft => 0.0,
            Align::Top | Align::Center | Align::Bottom => 0.5,
            Align::TopRight | Align::Right | Align::BottomRight => 1.0,
        }
    }
    fn v_factor(self) -> f32 {
        match self {
            Align::TopLeft | Align::Top | Align::TopRight => 0.0,
            Align::Left | Align::Center | Align::Right => 0.5,
            Align::BottomLeft | Align::Bottom | Align::BottomRight => 1.0,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Location {
    pub x: u8,
    pub y: u8,
}

impl Default for Location {
    fn default() -> Self {
        Self { x: 50, y: 50 }
    }
}

impl Location {
    pub fn new(x: u8, y: u8) -> Self {
        Self {
            x: x.min(100),
            y: y.min(100),
        }
    }

    pub fn from_align(align: Align) -> Self {
        Self::new(
            (align.h_factor() * 100.0).round() as u8,
            (align.v_factor() * 100.0).round() as u8,
        )
    }

    pub fn to_align(self) -> Align {
        fn bucket(v: u8) -> u8 {
            if v <= 25 {
                0
            } else if v >= 75 {
                2
            } else {
                1
            }
        }
        match (bucket(self.x), bucket(self.y)) {
            (0, 0) => Align::TopLeft,
            (1, 0) => Align::Top,
            (2, 0) => Align::TopRight,
            (0, 1) => Align::Left,
            (1, 1) => Align::Center,
            (2, 1) => Align::Right,
            (0, 2) => Align::BottomLeft,
            (1, 2) => Align::Bottom,
            (2, 2) => Align::BottomRight,
            _ => Align::Center,
        }
    }

    fn h_factor(self) -> f32 {
        f32::from(self.x.min(100)) / 100.0
    }

    fn v_factor(self) -> f32 {
        f32::from(self.y.min(100)) / 100.0
    }
}

#[derive(Copy, Clone, Debug)]
pub struct LayoutInput {
    pub tex_w: f32,
    pub tex_h: f32,
    pub disp_w: f32,
    pub disp_h: f32,
    pub fillmode: FillMode,
    pub location: Location,
    pub clear_rgba: [f32; 4],
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct LayoutOutput {
    /// Source rect in texture pixels: (x, y, w, h).
    pub source: (f32, f32, f32, f32),
    /// Destination rect in display pixels: (x, y, w, h).
    pub dest: (f32, f32, f32, f32),
    /// Background fill color (RGBA, sRGB straight alpha).
    pub clear_rgba: [f32; 4],
}

/// Resolve one layout. Pure; never panics. Degenerate inputs
/// collapse to a Stretched output with clamped non-negative dimensions.
pub fn compute(i: LayoutInput) -> LayoutOutput {
    if i.tex_w <= 0.0 || i.tex_h <= 0.0 || i.disp_w <= 0.0 || i.disp_h <= 0.0 {
        return LayoutOutput {
            source: (0.0, 0.0, i.tex_w.max(0.0), i.tex_h.max(0.0)),
            dest: (0.0, 0.0, i.disp_w.max(0.0), i.disp_h.max(0.0)),
            clear_rgba: i.clear_rgba,
        };
    }

    match i.fillmode {
        FillMode::Stretched => LayoutOutput {
            source: (0.0, 0.0, i.tex_w, i.tex_h),
            dest: (0.0, 0.0, i.disp_w, i.disp_h),
            clear_rgba: i.clear_rgba,
        },

        FillMode::PreserveAspectFit => {
            let scale = (i.disp_w / i.tex_w).min(i.disp_h / i.tex_h);
            let dw = i.tex_w * scale;
            let dh = i.tex_h * scale;
            let dx = (i.disp_w - dw) * i.location.h_factor();
            let dy = (i.disp_h - dh) * i.location.v_factor();
            LayoutOutput {
                source: (0.0, 0.0, i.tex_w, i.tex_h),
                dest: (dx, dy, dw, dh),
                clear_rgba: i.clear_rgba,
            }
        }

        FillMode::PreserveAspectCrop => {
            // Pick a source rect that preserves aspect when stretched
            // to the full display.
            let scale = (i.disp_w / i.tex_w).max(i.disp_h / i.tex_h);
            let sw = i.disp_w / scale;
            let sh = i.disp_h / scale;
            let sx = (i.tex_w - sw) * i.location.h_factor();
            let sy = (i.tex_h - sh) * i.location.v_factor();
            LayoutOutput {
                source: (sx, sy, sw, sh),
                dest: (0.0, 0.0, i.disp_w, i.disp_h),
                clear_rgba: i.clear_rgba,
            }
        }

        FillMode::Centered => {
            // Display texture pixels 1:1, centering or cropping per axis
            // according to the requested location.
            let (sx, sw, dx, dw) = axis_centered(i.tex_w, i.disp_w, i.location.h_factor());
            let (sy, sh, dy, dh) = axis_centered(i.tex_h, i.disp_h, i.location.v_factor());
            LayoutOutput {
                source: (sx, sy, sw, sh),
                dest: (dx, dy, dw, dh),
                clear_rgba: i.clear_rgba,
            }
        }
    }
}

/// Map an actual display-surface point to renderer-texture-local pixels.
/// Motion outside the displayed picture is a leave sample, rather than an
/// event to discard: otherwise the renderer keeps the last pointer forever.
pub fn display_motion_to_texture(x: f32, y: f32, cfg: &CompositionConfig) -> (f32, f32) {
    if !(0.0..cfg.display_w).contains(&x) || !(0.0..cfg.display_h).contains(&y) {
        return (-1.0, -1.0);
    }
    display_point_to_texture(x, y, cfg).unwrap_or((-1.0, -1.0))
}

/// Map an actual display-surface point to renderer-texture-local pixels.
/// The destination rectangle is in pre-transform display space, so the
/// surface point must be transformed back before applying that rectangle.
pub fn display_point_to_texture(
    disp_x: f32,
    disp_y: f32,
    cfg: &CompositionConfig,
) -> Option<(f32, f32)> {
    map_point(disp_x, disp_y, cfg, Bounds::Reject)
}

/// Like [`display_point_to_texture`], but a point outside the displayed picture is pinned to its
/// nearest edge instead of rejected: a held button keeps dragging past the picture.
pub fn display_point_to_texture_clamped(
    disp_x: f32,
    disp_y: f32,
    cfg: &CompositionConfig,
) -> Option<(f32, f32)> {
    map_point(disp_x, disp_y, cfg, Bounds::Clamp)
}

/// Like [`display_point_to_texture`], but the mapping simply carries on past the picture and the
/// display: an infinite drag keeps the pointer's position, which the wallpaper sees as unbounded.
pub fn display_point_to_texture_unbounded(
    disp_x: f32,
    disp_y: f32,
    cfg: &CompositionConfig,
) -> Option<(f32, f32)> {
    map_point(disp_x, disp_y, cfg, Bounds::Unbounded)
}

#[derive(Clone, Copy, PartialEq)]
enum Bounds {
    Reject,
    Clamp,
    Unbounded,
}

fn map_point(disp_x: f32, disp_y: f32, cfg: &CompositionConfig, bounds: Bounds) -> Option<(f32, f32)> {
    if cfg.display_w <= 0.0 || cfg.display_h <= 0.0 || cfg.dest_w <= 0.0 || cfg.dest_h <= 0.0 {
        return None;
    }

    let mut display_u = disp_x / cfg.display_w;
    let mut display_v = disp_y / cfg.display_h;
    if bounds == Bounds::Clamp {
        display_u = display_u.clamp(0.0, 1.0);
        display_v = display_v.clamp(0.0, 1.0);
    }
    if bounds != Bounds::Unbounded
        && (!(0.0..=1.0).contains(&display_u) || !(0.0..=1.0).contains(&display_v))
    {
        return None;
    }

    let (pre_u, pre_v) = match cfg.transform {
        0 => (display_u, display_v),
        1 => (display_v, 1.0 - display_u),
        2 => (1.0 - display_u, 1.0 - display_v),
        3 => (1.0 - display_v, display_u),
        4 => (1.0 - display_u, display_v),
        5 => (display_v, display_u),
        6 => (display_u, 1.0 - display_v),
        7 => (1.0 - display_v, 1.0 - display_u),
        _ => (display_u, display_v),
    };

    let swaps_dimensions = matches!(cfg.transform, 1 | 3 | 5 | 7);
    let (pre_w, pre_h) = if swaps_dimensions {
        (cfg.display_h, cfg.display_w)
    } else {
        (cfg.display_w, cfg.display_h)
    };
    let pre_x = pre_u * pre_w;
    let pre_y = pre_v * pre_h;
    let mut source_u = (pre_x - cfg.dest_x) / cfg.dest_w;
    let mut source_v = (pre_y - cfg.dest_y) / cfg.dest_h;
    if bounds == Bounds::Clamp {
        source_u = source_u.clamp(0.0, 1.0);
        source_v = source_v.clamp(0.0, 1.0);
    }
    if bounds != Bounds::Unbounded
        && (!(0.0..=1.0).contains(&source_u) || !(0.0..=1.0).contains(&source_v))
    {
        return None;
    }

    Some((
        cfg.source_x + source_u * cfg.source_w,
        cfg.source_y + source_v * cfg.source_h,
    ))
}

/// One axis of `Centered`. Returns `(source_off, source_len, dest_off, dest_len)`.
fn axis_centered(tex: f32, disp: f32, factor: f32) -> (f32, f32, f32, f32) {
    if tex <= disp {
        // Texture fits — place fully inside the display.
        let dest_len = tex;
        let dest_off = (disp - tex) * factor;
        (0.0, tex, dest_off, dest_len)
    } else {
        // Texture is larger than display — crop a viewport of `disp`
        // pixels out of the texture, positioned by `factor`.
        let src_off = (tex - disp) * factor;
        (src_off, disp, 0.0, disp)
    }
}

// ---------------------------------------------------------------------------
// Tests

/// The buttons a display has pressed inside the picture. Their release always arrives, so a
/// renderer never keeps a drag the user ended outside the picture.
#[derive(Default)]
pub struct Drag {
    held: Vec<u32>,
    /// Set once a drag has left the display: only an infinite-drag display reports such positions,
    /// and from then on the whole drag is unbounded.
    unbounded: bool,
}

impl Drag {
    pub fn held(&self) -> Vec<u32> {
        self.held.clone()
    }

    pub fn clear(&mut self) {
        self.held.clear();
        self.unbounded = false;
    }

    /// Pointer motion on the display (or, in an infinite drag, past it), pinned to the picture's edge outside it so a wallpaper that
    /// follows the pointer keeps working beside the picture; off the display it is a leave.
    pub fn motion(&mut self, x: f32, y: f32, cfg: &CompositionConfig) -> (f32, f32) {
        let on_display = (0.0..cfg.display_w).contains(&x) && (0.0..cfg.display_h).contains(&y);
        if !on_display && !self.held.is_empty() {
            self.unbounded = true;
        }
        if self.unbounded {
            return display_point_to_texture_unbounded(x, y, cfg).unwrap_or((-1.0, -1.0));
        }
        if !on_display {
            return (-1.0, -1.0);
        }
        display_point_to_texture_clamped(x, y, cfg).unwrap_or((-1.0, -1.0))
    }

    /// The texture point of a press inside the picture; a press outside it starts no drag.
    pub fn press(&mut self, button: u32, x: f32, y: f32, cfg: &CompositionConfig) -> Option<(f32, f32)> {
        let point = display_point_to_texture(x, y, cfg)?;
        if !self.held.contains(&button) {
            self.held.push(button);
        }
        Some(point)
    }

    /// The texture point of a release: always for a held button, wherever the pointer is.
    pub fn release(&mut self, button: u32, x: f32, y: f32, cfg: &CompositionConfig) -> Option<(f32, f32)> {
        match self.held.iter().position(|b| *b == button) {
            Some(index) => {
                self.held.remove(index);
                let point = if self.unbounded {
                    display_point_to_texture_unbounded(x, y, cfg)
                } else {
                    display_point_to_texture_clamped(x, y, cfg)
                };
                if self.held.is_empty() {
                    self.unbounded = false;
                }
                point
            }
            None => display_point_to_texture(x, y, cfg),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(tex: (f32, f32), disp: (f32, f32), fillmode: FillMode, align: Align) -> LayoutInput {
        LayoutInput {
            tex_w: tex.0,
            tex_h: tex.1,
            disp_w: disp.0,
            disp_h: disp.1,
            fillmode,
            location: Location::from_align(align),
            clear_rgba: [0.0, 0.0, 0.0, 1.0],
        }
    }

    fn input_at(
        tex: (f32, f32),
        disp: (f32, f32),
        fillmode: FillMode,
        location: Location,
    ) -> LayoutInput {
        LayoutInput {
            tex_w: tex.0,
            tex_h: tex.1,
            disp_w: disp.0,
            disp_h: disp.1,
            fillmode,
            location,
            clear_rgba: [0.0, 0.0, 0.0, 1.0],
        }
    }

    #[test]
    fn stretched_is_identity_regardless_of_align() {
        let out = compute(input(
            (1920.0, 1080.0),
            (1280.0, 720.0),
            FillMode::Stretched,
            Align::TopLeft,
        ));
        assert_eq!(out.source, (0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(out.dest, (0.0, 0.0, 1280.0, 720.0));
        let out2 = compute(input(
            (1920.0, 1080.0),
            (1280.0, 720.0),
            FillMode::Stretched,
            Align::BottomRight,
        ));
        assert_eq!(out, out2);
    }

    #[test]
    fn fit_wider_texture_letterboxes_top_bottom() {
        // 16:9 texture into 4:3 display => bars top/bottom, dest_w == disp_w
        let out = compute(input(
            (1920.0, 1080.0),
            (800.0, 600.0),
            FillMode::PreserveAspectFit,
            Align::Center,
        ));
        assert_eq!(out.source, (0.0, 0.0, 1920.0, 1080.0));
        // scale = min(800/1920, 600/1080) = min(0.4167, 0.5556) = 0.4167
        // dest_w = 1920 * 0.4167 = 800; dest_h = 1080 * 0.4167 = 450
        assert!((out.dest.0 - 0.0).abs() < 1e-3);
        assert!((out.dest.1 - 75.0).abs() < 1e-3);
        assert!((out.dest.2 - 800.0).abs() < 1e-3);
        assert!((out.dest.3 - 450.0).abs() < 1e-3);
    }

    #[test]
    fn fit_top_left_align_pins_to_corner() {
        let out = compute(input(
            (1920.0, 1080.0),
            (800.0, 600.0),
            FillMode::PreserveAspectFit,
            Align::TopLeft,
        ));
        assert!((out.dest.0 - 0.0).abs() < 1e-3);
        assert!((out.dest.1 - 0.0).abs() < 1e-3);
    }

    #[test]
    fn crop_wider_texture_crops_horizontally() {
        // 16:9 tex into 4:3 disp: scale = max(800/1920, 600/1080) = max(0.417, 0.556) = 0.556
        // sw = 800/0.556 = 1440, sh = 600/0.556 = 1080
        let out = compute(input(
            (1920.0, 1080.0),
            (800.0, 600.0),
            FillMode::PreserveAspectCrop,
            Align::Center,
        ));
        assert!((out.source.0 - 240.0).abs() < 1e-3);
        assert!((out.source.1 - 0.0).abs() < 1e-3);
        assert!((out.source.2 - 1440.0).abs() < 1e-3);
        assert!((out.source.3 - 1080.0).abs() < 1e-3);
        assert_eq!(out.dest, (0.0, 0.0, 800.0, 600.0));
    }

    #[test]
    fn crop_top_left_align_keeps_top_left_of_texture() {
        let out = compute(input(
            (1920.0, 1080.0),
            (800.0, 600.0),
            FillMode::PreserveAspectCrop,
            Align::TopLeft,
        ));
        assert!((out.source.0 - 0.0).abs() < 1e-3);
        assert!((out.source.1 - 0.0).abs() < 1e-3);
    }

    #[test]
    fn crop_fine_location_positions_visible_window() {
        let out = compute(input_at(
            (1920.0, 1080.0),
            (800.0, 600.0),
            FillMode::PreserveAspectCrop,
            Location::new(25, 50),
        ));
        assert!((out.source.0 - 120.0).abs() < 1e-3);
        assert!((out.source.1 - 0.0).abs() < 1e-3);
    }

    #[test]
    fn centered_smaller_texture_letterboxes_around_native_size() {
        // 800x600 tex into 1920x1080 disp, Center align.
        // dest_x = (1920-800)*0.5 = 560, dest_y = (1080-600)*0.5 = 240
        let out = compute(input(
            (800.0, 600.0),
            (1920.0, 1080.0),
            FillMode::Centered,
            Align::Center,
        ));
        assert_eq!(out.source, (0.0, 0.0, 800.0, 600.0));
        assert!((out.dest.0 - 560.0).abs() < 1e-3);
        assert!((out.dest.1 - 240.0).abs() < 1e-3);
        assert!((out.dest.2 - 800.0).abs() < 1e-3);
        assert!((out.dest.3 - 600.0).abs() < 1e-3);
    }

    #[test]
    fn centered_larger_texture_crops_to_display_pixel_for_pixel() {
        // 4000x3000 tex into 1920x1080 disp, Center align.
        // sx = (4000-1920)*0.5 = 1040, sy = (3000-1080)*0.5 = 960, sw=1920, sh=1080
        let out = compute(input(
            (4000.0, 3000.0),
            (1920.0, 1080.0),
            FillMode::Centered,
            Align::Center,
        ));
        assert!((out.source.0 - 1040.0).abs() < 1e-3);
        assert!((out.source.1 - 960.0).abs() < 1e-3);
        assert!((out.source.2 - 1920.0).abs() < 1e-3);
        assert!((out.source.3 - 1080.0).abs() < 1e-3);
        assert_eq!(out.dest, (0.0, 0.0, 1920.0, 1080.0));
    }

    #[test]
    fn centered_top_left_pins_smaller_texture_to_corner() {
        let out = compute(input(
            (800.0, 600.0),
            (1920.0, 1080.0),
            FillMode::Centered,
            Align::TopLeft,
        ));
        assert_eq!(out.dest, (0.0, 0.0, 800.0, 600.0));
    }

    #[test]
    fn degenerate_zero_input_does_not_panic() {
        let out = compute(input(
            (0.0, 0.0),
            (1920.0, 1080.0),
            FillMode::PreserveAspectFit,
            Align::Center,
        ));
        assert_eq!(out.dest, (0.0, 0.0, 1920.0, 1080.0));
        let out = compute(input(
            (1920.0, 1080.0),
            (0.0, 0.0),
            FillMode::PreserveAspectFit,
            Align::Center,
        ));
        assert_eq!(out.source, (0.0, 0.0, 1920.0, 1080.0));
    }

    #[test]
    fn equal_aspect_fit_and_crop_match_stretched() {
        // 16:9 into 16:9: identity for all three modes
        let s = compute(input(
            (1920.0, 1080.0),
            (3840.0, 2160.0),
            FillMode::Stretched,
            Align::Center,
        ));
        let f = compute(input(
            (1920.0, 1080.0),
            (3840.0, 2160.0),
            FillMode::PreserveAspectFit,
            Align::Center,
        ));
        let c = compute(input(
            (1920.0, 1080.0),
            (3840.0, 2160.0),
            FillMode::PreserveAspectCrop,
            Align::Center,
        ));
        assert_eq!(s.dest, f.dest);
        assert_eq!(s.dest, c.dest);
        assert_eq!(s.source, f.source);
        assert_eq!(s.source, c.source);
    }

    // -----------------------------------------------------------------
    // display_point_to_texture

    fn cfg(
        source: (f32, f32, f32, f32),
        dest: (f32, f32, f32, f32),
        transform: u32,
    ) -> CompositionConfig {
        cfg_with_display(source, dest, (dest.0 + dest.2, dest.1 + dest.3), transform)
    }

    fn cfg_with_display(
        source: (f32, f32, f32, f32),
        dest: (f32, f32, f32, f32),
        display: (f32, f32),
        transform: u32,
    ) -> CompositionConfig {
        CompositionConfig {
            generation: 1,
            buffer_generation: 1,
            display_w: display.0,
            display_h: display.1,
            source_x: source.0,
            source_y: source.1,
            source_w: source.2,
            source_h: source.3,
            dest_x: dest.0,
            dest_y: dest.1,
            dest_w: dest.2,
            dest_h: dest.3,
            transform,
            clear_rgba: [0.0, 0.0, 0.0, 1.0],
        }
    }

    fn approx(a: (f32, f32), b: (f32, f32)) {
        let eps = 1e-3;
        assert!(
            (a.0 - b.0).abs() < eps && (a.1 - b.1).abs() < eps,
            "expected {b:?}, got {a:?}",
        );
    }

    #[test]
    fn point_identity_stretched_same_size() {
        let c = cfg((0.0, 0.0, 1920.0, 1080.0), (0.0, 0.0, 1920.0, 1080.0), 0);
        approx(
            display_point_to_texture(100.0, 50.0, &c).unwrap(),
            (100.0, 50.0),
        );
        approx(display_point_to_texture(0.0, 0.0, &c).unwrap(), (0.0, 0.0));
        approx(
            display_point_to_texture(1920.0, 1080.0, &c).unwrap(),
            (1920.0, 1080.0),
        );
    }

    #[test]
    fn pointer_motion_preserves_leave_across_crop_and_rotation() {
        for transform in 0..8 {
            let c = cfg_with_display(
                (400.0, 200.0, 800.0, 600.0),
                (0.0, 0.0, 800.0, 600.0),
                (800.0, 600.0),
                transform,
            );
            for (x, y) in [(-1.0, -1.0), (-0.1, 100.0), (800.0, 100.0), (100.0, 600.0)] {
                assert_eq!(display_motion_to_texture(x, y, &c), (-1.0, -1.0));
            }
            assert_ne!(display_motion_to_texture(400.0, 300.0, &c), (-1.0, -1.0));
        }
        let c = cfg((0.0, 0.0, 1920.0, 1080.0), (0.0, 75.0, 800.0, 450.0), 0);
        assert_eq!(display_motion_to_texture(400.0, 10.0, &c), (-1.0, -1.0));
    }

    #[test]
    fn point_stretched_4k_to_1080p() {
        // 4K texture stretched onto a 1080p display.
        let c = cfg((0.0, 0.0, 3840.0, 2160.0), (0.0, 0.0, 1920.0, 1080.0), 0);
        approx(
            display_point_to_texture(960.0, 540.0, &c).unwrap(),
            (1920.0, 1080.0),
        );
        approx(display_point_to_texture(0.0, 0.0, &c).unwrap(), (0.0, 0.0));
    }

    #[test]
    fn point_aspect_fit_letterbox_drops_in_bar() {
        // 1920x1080 texture into 800x600 display, fit -> dest (0, 75, 800, 450).
        let layout = compute(input(
            (1920.0, 1080.0),
            (800.0, 600.0),
            FillMode::PreserveAspectFit,
            Align::Center,
        ));
        let c = cfg(layout.source, layout.dest, 0);
        // Inside picture: center maps to texture center.
        approx(
            display_point_to_texture(400.0, 300.0, &c).unwrap(),
            (960.0, 540.0),
        );
        // Top-left of the visible picture (0, 75) maps to texture (0, 0).
        approx(display_point_to_texture(0.0, 75.0, &c).unwrap(), (0.0, 0.0));
        // In the top letterbox bar -> dropped.
        assert!(display_point_to_texture(400.0, 10.0, &c).is_none());
        // In the bottom letterbox bar -> dropped.
        assert!(display_point_to_texture(400.0, 590.0, &c).is_none());
    }

    #[test]
    fn point_aspect_crop_maps_into_visible_window() {
        // 1920x1080 tex into 800x600 disp, crop center -> source (240, 0, 1440, 1080),
        // dest (0, 0, 800, 600).
        let layout = compute(input(
            (1920.0, 1080.0),
            (800.0, 600.0),
            FillMode::PreserveAspectCrop,
            Align::Center,
        ));
        let c = cfg(layout.source, layout.dest, 0);
        // Display center maps to texture center.
        approx(
            display_point_to_texture(400.0, 300.0, &c).unwrap(),
            (960.0, 540.0),
        );
        // Top-left of display maps to top-left of the cropped source rect.
        approx(
            display_point_to_texture(0.0, 0.0, &c).unwrap(),
            (240.0, 0.0),
        );
    }

    #[test]
    fn point_outside_dest_rect_returns_none() {
        // Dest offset by (100, 50), 200x100 wide.
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        assert!(display_point_to_texture(50.0, 75.0, &c).is_none()); // left of dest
        assert!(display_point_to_texture(150.0, 25.0, &c).is_none()); // above dest
        assert!(display_point_to_texture(350.0, 75.0, &c).is_none()); // right of dest
        assert!(display_point_to_texture(150.0, 200.0, &c).is_none()); // below dest
        assert!(display_point_to_texture(150.0, 100.0, &c).is_some()); // inside dest
    }

    #[test]
    fn unbounded_point_extends_past_the_picture_and_the_display() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        approx(display_point_to_texture_unbounded(50.0, 75.0, &c).unwrap(), (-25.0, 25.0));
        approx(display_point_to_texture_unbounded(400.0, 300.0, &c).unwrap(), (150.0, 250.0));
        approx(display_point_to_texture_unbounded(-100.0, -50.0, &c).unwrap(), (-100.0, -100.0));
        approx(display_point_to_texture_unbounded(200.0, 100.0, &c).unwrap(), (50.0, 50.0));
    }

    #[test]
    fn a_drag_past_the_display_keeps_going_instead_of_leaving() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        drag.press(0x110, 150.0, 100.0, &c);
        approx(drag.motion(400.0, 300.0, &c), (150.0, 250.0));
        approx(drag.motion(-100.0, -50.0, &c), (-100.0, -100.0));
    }

    #[test]
    fn once_a_drag_leaves_the_display_it_is_unbounded_until_released() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        drag.press(0x110, 150.0, 100.0, &c);
        approx(drag.motion(50.0, 75.0, &c), (0.0, 25.0));
        drag.motion(400.0, 100.0, &c);
        approx(drag.motion(50.0, 75.0, &c), (-25.0, 25.0));
        approx(drag.release(0x110, 50.0, 75.0, &c).unwrap(), (-25.0, 25.0));
        approx(drag.motion(50.0, 75.0, &c), (0.0, 25.0));
        assert_eq!(drag.motion(400.0, 100.0, &c), (-1.0, -1.0));
    }

    #[test]
    fn without_a_drag_the_display_edge_is_still_a_leave() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        assert_eq!(drag.motion(400.0, 300.0, &c), (-1.0, -1.0));
    }

    #[test]
    fn clearing_the_drag_ends_the_unbounded_run() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        drag.press(0x110, 150.0, 100.0, &c);
        drag.motion(400.0, 100.0, &c);
        drag.clear();
        drag.press(0x110, 150.0, 100.0, &c);
        approx(drag.motion(50.0, 75.0, &c), (0.0, 25.0));
    }

    #[test]
    fn clamped_point_pins_to_the_picture_edge() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        approx(display_point_to_texture_clamped(50.0, 75.0, &c).unwrap(), (0.0, 25.0));
        approx(display_point_to_texture_clamped(1000.0, 400.0, &c).unwrap(), (100.0, 100.0));
        approx(display_point_to_texture_clamped(-5.0, -5.0, &c).unwrap(), (0.0, 0.0));
        approx(display_point_to_texture_clamped(200.0, 100.0, &c).unwrap(), (50.0, 50.0));
    }

    #[test]
    fn motion_outside_the_picture_is_pinned_to_its_edge_while_on_the_display() {
        // The picture covers only the middle of the display (an ultrawide showing a 16:9 scene).
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        approx(drag.motion(50.0, 75.0, &c), (0.0, 25.0));
        approx(drag.motion(150.0, 10.0, &c), (25.0, 0.0));
        approx(drag.motion(150.0, 100.0, &c), (25.0, 50.0));
        assert_eq!(drag.motion(-1.0, 75.0, &c), (-1.0, -1.0), "off the display is a leave");
        assert_eq!(drag.motion(301.0, 75.0, &c), (-1.0, -1.0));
    }

    #[test]
    fn drag_started_inside_is_released_outside() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        assert!(drag.press(0x110, 150.0, 100.0, &c).is_some());
        approx(drag.release(0x110, 50.0, 75.0, &c).unwrap(), (0.0, 25.0));
        assert!(drag.release(0x110, 50.0, 75.0, &c).is_none(), "a release without a press outside the picture is dropped");
    }

    #[test]
    fn press_outside_the_picture_is_not_a_drag() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        assert!(drag.press(0x110, 50.0, 75.0, &c).is_none());
        assert!(drag.held().is_empty());
    }

    #[test]
    fn each_button_releases_on_its_own() {
        let c = cfg((0.0, 0.0, 100.0, 100.0), (100.0, 50.0, 200.0, 100.0), 0);
        let mut drag = Drag::default();
        drag.press(0x110, 150.0, 100.0, &c);
        drag.press(0x111, 150.0, 100.0, &c);
        assert!(drag.release(0x110, 0.0, 0.0, &c).is_some());
        assert_eq!(drag.held(), vec![0x111]);
    }

    #[test]
    fn point_transforms_apply_inverse_mapping() {
        let swapped = (
            (0.0, 0.0, 100.0, 200.0),
            (0.0, 0.0, 200.0, 100.0),
            (100.0, 200.0),
        );
        let hd = ((0.0, 0.0, 1920.0, 1080.0), (0.0, 0.0, 1920.0, 1080.0));
        let cases = [
            (swapped, 1, (0.0, 0.0), (0.0, 200.0)),
            (swapped, 1, (100.0, 0.0), (0.0, 0.0)),
            (swapped, 1, (100.0, 200.0), (100.0, 0.0)),
            (swapped, 1, (0.0, 200.0), (100.0, 200.0)),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                2,
                (0.0, 0.0),
                (1920.0, 1080.0),
            ),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                2,
                (1920.0, 1080.0),
                (0.0, 0.0),
            ),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                2,
                (960.0, 540.0),
                (960.0, 540.0),
            ),
            (swapped, 3, (0.0, 0.0), (100.0, 0.0)),
            (swapped, 3, (100.0, 0.0), (100.0, 200.0)),
            (swapped, 3, (100.0, 200.0), (0.0, 200.0)),
            (swapped, 3, (0.0, 200.0), (0.0, 0.0)),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                4,
                (0.0, 100.0),
                (1920.0, 100.0),
            ),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                4,
                (1920.0, 100.0),
                (0.0, 100.0),
            ),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                4,
                (960.0, 540.0),
                (960.0, 540.0),
            ),
            (swapped, 5, (0.0, 0.0), (0.0, 0.0)),
            (swapped, 5, (50.0, 100.0), (50.0, 100.0)),
            (swapped, 5, (100.0, 200.0), (100.0, 200.0)),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                6,
                (100.0, 0.0),
                (100.0, 1080.0),
            ),
            (
                (hd.0, hd.1, (1920.0, 1080.0)),
                6,
                (100.0, 1080.0),
                (100.0, 0.0),
            ),
            (swapped, 7, (0.0, 0.0), (100.0, 200.0)),
            (swapped, 7, (50.0, 100.0), (50.0, 100.0)),
            (swapped, 7, (100.0, 200.0), (0.0, 0.0)),
        ];

        for ((source, dest, display), transform, point, expected) in cases {
            let c = cfg_with_display(source, dest, display, transform);
            approx(
                display_point_to_texture(point.0, point.1, &c).unwrap(),
                expected,
            );
        }
    }

    #[test]
    fn flip_composes_after_rotation_and_roundtrips_pointer() {
        let rotations = [
            Rotation::Normal,
            Rotation::Cw90,
            Rotation::Cw180,
            Rotation::Cw270,
        ];
        let flips = [Flip::None, Flip::Horizontal, Flip::Vertical, Flip::Both];
        let expected = [[0, 4, 6, 2], [1, 5, 7, 3], [2, 6, 4, 0], [3, 7, 5, 1]];
        for (i, rotation) in rotations.into_iter().enumerate() {
            for (j, flip) in flips.into_iter().enumerate() {
                let transform = flip.transform(rotation);
                assert_eq!(transform, expected[i][j]);
                let (mut u, mut v) = match rotation {
                    Rotation::Normal => (0.2, 0.7),
                    Rotation::Cw90 => (0.3, 0.2),
                    Rotation::Cw180 => (0.8, 0.3),
                    Rotation::Cw270 => (0.7, 0.8),
                };
                if flip.horizontal() {
                    u = 1.0 - u;
                }
                if flip.vertical() {
                    v = 1.0 - v;
                }
                let (w, h) = if i % 2 == 0 {
                    (400.0, 200.0)
                } else {
                    (200.0, 400.0)
                };
                let config = cfg_with_display(
                    (0.0, 0.0, 400.0, 200.0),
                    (0.0, 0.0, w, h),
                    (400.0, 200.0),
                    transform,
                );
                approx(
                    display_point_to_texture(u * 400.0, v * 200.0, &config).unwrap(),
                    (80.0, 140.0),
                );
            }
        }
    }

    #[test]
    fn point_cw90_maps_actual_portrait_display_domain() {
        let c = cfg_with_display(
            (0.0, 0.0, 1920.0, 1080.0),
            (0.0, 0.0, 1920.0, 1080.0),
            (1080.0, 1920.0),
            1,
        );
        approx(
            display_point_to_texture(540.0, 960.0, &c).unwrap(),
            (960.0, 540.0),
        );
        approx(
            display_point_to_texture(540.0, 1500.0, &c).unwrap(),
            (1500.0, 540.0),
        );
    }

    #[test]
    fn point_cw90_drops_rotated_letterbox_bar() {
        let c = cfg_with_display(
            (0.0, 0.0, 200.0, 100.0),
            (0.0, 25.0, 200.0, 50.0),
            (100.0, 200.0),
            1,
        );
        approx(
            display_point_to_texture(50.0, 100.0, &c).unwrap(),
            (100.0, 50.0),
        );
        assert!(display_point_to_texture(10.0, 100.0, &c).is_none());
        assert!(display_point_to_texture(90.0, 100.0, &c).is_none());
    }

    #[test]
    fn point_unknown_transform_falls_back_to_identity() {
        // Defensive: unknown transform shouldn't panic.
        let c = cfg((0.0, 0.0, 1920.0, 1080.0), (0.0, 0.0, 1920.0, 1080.0), 99);
        approx(
            display_point_to_texture(100.0, 50.0, &c).unwrap(),
            (100.0, 50.0),
        );
    }

    #[test]
    fn point_zero_dest_rect_returns_none() {
        let c = cfg((0.0, 0.0, 1920.0, 1080.0), (0.0, 0.0, 0.0, 0.0), 0);
        assert!(display_point_to_texture(0.0, 0.0, &c).is_none());
    }
}

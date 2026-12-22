use super::{AnimFloat, AnimVector, BadNote, BpmList, Effect, GifFrames, JudgeLine, JudgeLineKind, Matrix, Resource, UIElement, Vector};
use crate::{
    core::Object,
    ext::{chart_texture_gpu_size, SafeTexture},
    fs::FileSystem,
    judge::JudgeStatus,
    ui::Ui,
};

use anyhow::{Context, Result};
use macroquad::prelude::*;
use nalgebra::Rotation2;
use sasa::AudioClip;
use std::{cell::RefCell, collections::HashMap};

#[derive(Default)]
pub struct ChartExtra {
    pub effects: Vec<Effect>,
    pub global_effects: Vec<Effect>,
    #[cfg(feature = "video")]
    pub videos: Vec<(super::Video, Option<super::VideoAttach>)>,
}

pub struct ChartSettings {
    pub pe_alpha_extension: bool,
    pub hold_partial_cover: bool,
    pub line_reference_y_axis: bool,
    pub line_length_scale: f32,
}

impl Default for ChartSettings {
    fn default() -> Self {
        Self {
            pe_alpha_extension: false,
            hold_partial_cover: false,
            line_reference_y_axis: false,
            line_length_scale: 1.0,
        }
    }
}

pub type HitSoundMap = HashMap<String, AudioClip>;

pub struct ChartFrameCache {
    pub time: f64,
    pub aspect_ratio: f32,
    pub positions: Vec<Vector>,
    pub transforms: Vec<Matrix>,
    pub rotations: Vec<f32>,
    pub line_heights: Vec<f64>,
    states: Vec<u8>,
}

impl Default for ChartFrameCache {
    fn default() -> Self {
        Self {
            time: f64::NAN,
            aspect_ratio: 0.0,
            positions: Vec::new(),
            transforms: Vec::new(),
            rotations: Vec::new(),
            line_heights: Vec::new(),
            states: Vec::new(),
        }
    }
}

impl ChartFrameCache {
    fn resize(&mut self, len: usize) {
        self.positions.resize(len, Vector::default());
        self.transforms.resize(len, Matrix::identity());
        self.rotations.resize(len, 0.0);
        self.line_heights.resize(len, 0.0);
        self.states.resize(len, 0);
        self.states.fill(0);
    }
}

pub struct Chart {
    pub offset: f32,
    pub lines: Vec<JudgeLine>,
    pub bpm_list: RefCell<BpmList>,

    pub settings: ChartSettings,
    pub extra: ChartExtra,

    /// Line order according to z-index, lines with attach_ui will be removed from this list
    ///
    /// Store the index of the line in z-index ascending order
    pub order: Vec<usize>,
    /// TODO: docs from RPE
    pub attach_ui: [Option<usize>; 7],

    pub hitsounds: HitSoundMap,
    pub frame_cache: RefCell<ChartFrameCache>,
}

impl Chart {
    pub fn new(offset: f32, lines: Vec<JudgeLine>, bpm_list: BpmList, settings: ChartSettings, extra: ChartExtra, hitsounds: HitSoundMap) -> Self {
        let mut attach_ui = [None; 7];
        let mut order = (0..lines.len())
            .filter(|it| {
                if let Some(element) = lines[*it].attach_ui {
                    attach_ui[element as usize - 1] = Some(*it);
                    false
                } else {
                    true
                }
            })
            .collect::<Vec<_>>();
        order.sort_by_key(|it| (lines[*it].z_index, *it));
        Self {
            offset,
            lines,
            bpm_list: RefCell::new(bpm_list),
            settings,
            extra,

            order,
            attach_ui,

            hitsounds,
            frame_cache: RefCell::default(),
        }
    }

    pub fn prepare_frame_cache(&self, res: &Resource) {
        let mut cache = self.frame_cache.borrow_mut();
        if cache.time == res.time && cache.aspect_ratio == res.aspect_ratio && cache.positions.len() == self.lines.len() {
            return;
        }
        cache.resize(self.lines.len());
        cache.time = res.time;
        cache.aspect_ratio = res.aspect_ratio;
        for id in 0..self.lines.len() {
            prepare_line_frame_cache(id, &self.lines, res, &mut cache);
        }
    }

    #[inline]
    pub fn has_attach_ui(&self, element: UIElement) -> bool {
        self.attach_ui[element as usize - 1].is_some()
    }

    #[inline]
    pub fn has_active_effects(&self) -> bool {
        self.extra.effects.iter().any(Effect::is_active)
    }

    fn attached_ui_rotation(&self, id: usize, rotation_point: Vector) -> Matrix {
        let rotation = self.lines[id].fetch_rot(&self.lines);
        Object::new_rotation_wrt_point(Rotation2::new(-rotation.to_radians()), rotation_point)
    }

    #[inline]
    pub fn with_element<R>(
        &self,
        ui: &mut Ui,
        res: &Resource,
        element: UIElement,
        scale_point: Option<(f32, f32)>,
        rotation_point: (f32, f32),
        f: impl FnOnce(&mut Ui, Color) -> R,
    ) -> R {
        let scale_point = scale_point.unwrap_or(rotation_point);
        if let Some(id) = self.attach_ui[element as usize - 1] {
            let lines = &self.lines;
            let line = &lines[id];
            let obj = &line.object;
            let cache = self.frame_cache.borrow();
            let mut tr = if cache.time == res.time && cache.aspect_ratio == res.aspect_ratio {
                cache.positions.get(id).copied().unwrap_or_else(|| line.fetch_pos(res, lines))
            } else {
                line.fetch_pos(res, lines)
            };
            drop(cache);
            tr.y = -tr.y;
            let color = self.lines[id].color.now_opt().unwrap_or(WHITE);
            let scale = obj.now_scale(Vector::new(scale_point.0, scale_point.1));
            let ro = self.attached_ui_rotation(id, Vector::new(rotation_point.0, rotation_point.1));
            ui.with(Matrix::new_translation(&tr) * ro * scale, |ui| ui.alpha(obj.now_alpha().max(0.), |ui| f(ui, color)))
        } else {
            f(ui, WHITE)
        }
    }

    pub async fn load_textures(&mut self, fs: &mut dyn FileSystem, max_edge: u32) -> Result<()> {
        let playfield = texture_playfield_px();
        let mut png_need: HashMap<String, (f32, f32)> = HashMap::new();
        let mut gif_need: HashMap<String, (f32, f32)> = HashMap::new();
        for line in &self.lines {
            match &line.kind {
                JudgeLineKind::Texture(_, path) => merge_texture_need(&mut png_need, path, &line.object.scale, playfield),
                JudgeLineKind::TextureGif(_, _, path) => merge_texture_need(&mut gif_need, path, &line.object.scale, playfield),
                _ => {}
            }
        }

        let mut pngs = HashMap::new();
        for (path, (fx, fy)) in png_need {
            let image = image::load_from_memory(&fs.load_file(&path).await.with_context(|| format!("failed to load illustration {path}"))?)?;
            let (tw, th) = chart_texture_gpu_size(image.width(), image.height(), image.width() as f32 * fx, image.height() as f32 * fy, max_edge);
            pngs.insert(path, SafeTexture::from_chart_image(image, tw, th));
        }
        let mut gifs = HashMap::new();
        for (path, (fx, fy)) in gif_need {
            let data = fs.load_file(&path).await.with_context(|| format!("failed to load illustration {path}"))?;
            gifs.insert(path, decode_gif_frames(&data, fx, fy, max_edge)?);
        }

        for line in &mut self.lines {
            match &mut line.kind {
                JudgeLineKind::Texture(tex, path) => {
                    if let Some(loaded) = pngs.get(path) {
                        *tex = loaded.clone();
                    }
                }
                JudgeLineKind::TextureGif(_, frames, path) => {
                    if let Some(loaded) = gifs.get(path) {
                        *frames = loaded.clone();
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub fn reset(&mut self) {
        self.frame_cache.borrow_mut().time = f64::NAN;
        self.lines
            .iter_mut()
            .flat_map(|it| it.notes.iter_mut())
            .for_each(|note| note.judge = JudgeStatus::NotJudged);
        for line in &mut self.lines {
            line.cache.reset(&mut line.notes);
        }
        #[cfg(feature = "video")]
        for (video, _) in &mut self.extra.videos {
            if let Err(err) = video.reset() {
                use crate::parse::{ptl, L10N_LOCAL};
                crate::scene::show_error(err.context(ptl!("video-load-failed", "path" => video.video_file.path().to_string_lossy())));
            }
        }
    }

    pub fn update(&mut self, res: &mut Resource) {
        let cache_ready = {
            let cache = self.frame_cache.borrow();
            cache.time == res.time && cache.aspect_ratio == res.aspect_ratio && cache.positions.len() == self.lines.len()
        };
        if !cache_ready {
            for line in &mut self.lines {
                line.object.set_time(res.time);
                line.height.set_time(res.time);
            }
            self.frame_cache.borrow_mut().time = f64::NAN;
            self.prepare_frame_cache(res);
        }
        let cache = self.frame_cache.borrow();
        for (id, line) in self.lines.iter_mut().enumerate() {
            line.update(res, cache.transforms[id], cache.rotations[id], cache.line_heights[id]);
        }
        for effect in &mut self.extra.effects {
            effect.update(res);
        }
        #[cfg(feature = "video")]
        for (video, _) in &mut self.extra.videos {
            if let Err(err) = video.update(res.time) {
                tracing::warn!("video error: {err:?}");
            }
        }
    }

    fn note_screen_transform(flip_x: bool) -> Matrix {
        Matrix::identity().append_nonuniform_scaling(&Vector::new(if flip_x { -1. } else { 1. }, -1.))
    }

    pub fn render(&self, ui: &mut Ui, res: &mut Resource, bad_notes: &mut Vec<BadNote>) {
        res.note_buffer.borrow_mut().begin_frame();
        self.prepare_frame_cache(res);
        res.apply_model_of(&Self::note_screen_transform(res.config.flip_x()), |res| {
            #[cfg(feature = "video")]
            for (video, attach) in &self.extra.videos {
                if let Some(attach) = attach {
                    let line = &self.lines[attach.line];
                    let color = line.color.now_opt().unwrap_or(res.judge_line_color);
                    let line_scale = line.object.scale.now_with_def(1.0, 1.0);
                    let tr = line
                        .fetch_pos(res, &self.lines)
                        .component_mul(&Vector::new(attach.position_x_factor, attach.position_y_factor));
                    let mat = Rotation2::new(line.fetch_rot(&self.lines).to_radians() * attach.rotation_factor)
                        .to_homogeneous()
                        .append_nonuniform_scaling(&Vector::new(1., -1.))
                        .append_translation(&tr);
                    res.apply_model_of(&mat, |res| {
                        video.render(res.time, res.aspect_ratio, color, Some((line_scale.x, line_scale.y, attach.scale_x_mode, attach.scale_y_mode)));
                    });
                } else {
                    res.apply_model_of(&Matrix::identity().append_nonuniform_scaling(&Vector::new(1., -1.)), |res| {
                        video.render(res.time, res.aspect_ratio, WHITE, None);
                    });
                }
            }
            let mut guard = self.bpm_list.borrow_mut();
            let cache = self.frame_cache.borrow();
            for id in &self.order {
                self.lines[*id].render(ui, res, &mut guard, &self.settings, *id, cache.transforms[*id], cache.line_heights[*id]);
            }
            drop(guard);
            bad_notes.retain(|note| note.render(res));
            res.note_buffer.borrow_mut().flush();
            if res.config.sample_count > 1 {
                unsafe { get_internal_gl() }.flush();
                if let Some(target) = &res.chart_target {
                    target.blit();
                }
            }
        });
    }

    pub fn render_effects(&self, res: &mut Resource) {
        if res.no_effect {
            return;
        }
        res.apply_model_of(&Self::note_screen_transform(false), |res| {
            for effect in &self.extra.effects {
                effect.render(res);
            }
        });
    }
}

fn compose_line_transform(parent: Option<(Vector, f32)>, own_translation: Vector, own_rotation: f32, rot_with_parent: bool) -> (Vector, f32) {
    if let Some((parent_position, parent_rotation)) = parent {
        let translated = if parent_rotation == 0. {
            parent_position + own_translation
        } else {
            let (s, c) = parent_rotation.to_radians().sin_cos();
            Vector::new(
                parent_position.x + c * own_translation.x - s * own_translation.y,
                parent_position.y + s * own_translation.x + c * own_translation.y,
            )
        };
        (translated, own_rotation + if rot_with_parent { parent_rotation } else { 0. })
    } else {
        (own_translation, own_rotation)
    }
}

fn prepare_line_frame_cache(id: usize, lines: &[JudgeLine], res: &Resource, cache: &mut ChartFrameCache) {
    if cache.states[id] == 2 {
        return;
    }
    if cache.states[id] == 1 {
        tracing::warn!(line = id, "cycle detected in judge line parent graph");
        return;
    }

    cache.states[id] = 1;
    let line = &lines[id];
    let parent = line.parent.filter(|parent| *parent < lines.len());
    let parent_ready = if let Some(parent) = parent {
        prepare_line_frame_cache(parent, lines, res, cache);
        cache.states[parent] == 2
    } else {
        false
    };

    let own_rotation = line.object.rotation.now();
    let own_translation = line.object.now_translation(res);
    let parent_transform = parent
        .filter(|_| parent_ready)
        .map(|parent| (cache.positions[parent], cache.rotations[parent]));
    let (position, rotation) = compose_line_transform(parent_transform, own_translation, own_rotation, line.rot_with_parent);

    cache.positions[id] = position;
    cache.rotations[id] = rotation;
    cache.transforms[id] = if rotation == 0. {
        Matrix::new(1., 0., position.x, 0., 1., position.y, 0., 0., 1.)
    } else {
        let (s, c) = rotation.to_radians().sin_cos();
        Matrix::new(c, -s, position.x, s, c, position.y, 0., 0., 1.)
    };
    cache.line_heights[id] = line.height.now() as f64;
    cache.states[id] = 2;
}

fn texture_playfield_px() -> (f32, f32) {
    let w = screen_width();
    let h = screen_height();
    if w > 1. && h > 1. {
        (w, h)
    } else {
        (2560., 1440.)
    }
}

fn axis_max_scale(anim: &AnimFloat) -> f32 {
    if anim.is_default() {
        1.0
    } else {
        anim.max_abs().max(1e-6)
    }
}

fn merge_texture_need(needs: &mut HashMap<String, (f32, f32)>, path: &str, scale: &AnimVector, playfield: (f32, f32)) {
    let fx = axis_max_scale(&scale.0) * playfield.0 / 2.;
    let fy = axis_max_scale(&scale.1) * playfield.1 / 2.;
    let entry = needs.entry(path.to_owned()).or_insert((0., 0.));
    entry.0 = entry.0.max(fx);
    entry.1 = entry.1.max(fy);
}

fn decode_gif_frames(data: &[u8], fx: f32, fy: f32, max_edge: u32) -> Result<GifFrames> {
    use image::{codecs::gif::GifDecoder, AnimationDecoder};
    use std::io::Cursor;
    use std::time::Duration;

    let decoder = GifDecoder::new(Cursor::new(data))?;
    let frames = decoder
        .into_frames()
        .collect::<std::result::Result<Vec<_>, _>>()?
        .into_iter()
        .map(|frame| {
            let delay: Duration = frame.delay().into();
            let image = image::DynamicImage::ImageRgba8(frame.into_buffer());
            let (tw, th) = chart_texture_gpu_size(image.width(), image.height(), image.width() as f32 * fx, image.height() as f32 * fy, max_edge);
            (delay.as_millis(), SafeTexture::from_chart_image(image, tw, th))
        })
        .collect();
    Ok(GifFrames::new(frames))
}

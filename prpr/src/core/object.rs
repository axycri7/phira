use super::{AnimFloat, AnimVector, Color, Matrix, Resource, Vector};
use macroquad::prelude::*;
use nalgebra::Rotation2;

/// Describes the animation of an in-game object's local coordinate system in the parent coordinate system
#[derive(Default)]
pub struct Object {
    pub alpha: AnimFloat,
    pub scale: AnimVector,
    /// Rotation in degrees
    pub rotation: AnimFloat,
    pub translation: AnimVector,
}

impl Object {
    pub fn is_default(&self) -> bool {
        self.alpha.is_default()
            && self.scale.0.is_default()
            && self.scale.1.is_default()
            && self.rotation.is_default()
            && self.translation.0.is_default()
            && self.translation.1.is_default()
    }

    pub fn set_time(&mut self, time: f64) {
        self.alpha.set_time(time);
        self.scale.0.set_time(time);
        self.scale.1.set_time(time);
        self.rotation.set_time(time);
        self.translation.0.set_time(time);
        self.translation.1.set_time(time);
    }

    pub fn dead(&self) -> bool {
        self.alpha.dead()
            && self.scale.0.dead()
            && self.scale.1.dead()
            && self.rotation.dead()
            && self.translation.0.dead()
            && self.translation.1.dead()
    }

    pub fn now(&self, res: &Resource) -> Matrix {
        let tr = self.now_translation(res);
        let rot = self.rotation.now();
        if rot == 0. {
            Matrix::new(1., 0., tr.x, 0., 1., tr.y, 0., 0., 1.)
        } else {
            let (s, c) = rot.to_radians().sin_cos();
            Matrix::new(c, -s, tr.x, s, c, tr.y, 0., 0., 1.)
        }
    }

    #[inline]
    pub fn now_rotation(&self) -> Matrix {
        let rot = self.rotation.now();
        if rot == 0. {
            Matrix::identity()
        } else {
            Rotation2::new(rot.to_radians()).to_homogeneous()
        }
    }

    #[inline]
    pub fn now_translation(&self, res: &Resource) -> Vector {
        let mut tr = self.translation.now();
        tr.y /= res.aspect_ratio;
        tr
    }

    pub fn new_rotation_wrt_point(rot: Rotation2<f32>, pt: Vector) -> Matrix {
        let m = rot.matrix();
        let c = m[(0, 0)];
        let s = m[(1, 0)];
        Matrix::new(c, -s, pt.x - c * pt.x + s * pt.y, s, c, pt.y - s * pt.x - c * pt.y, 0., 0., 1.)
    }

    #[inline]
    pub fn now_alpha(&self) -> f32 {
        self.alpha.now_opt().unwrap_or(1.0).max(0.)
    }

    #[inline]
    pub fn now_color(&self) -> Color {
        Color::new(1.0, 1.0, 1.0, self.now_alpha())
    }

    #[inline]
    pub fn now_scale(&self, ct: Vector) -> Matrix {
        let scale = self.scale.now_with_def(1.0, 1.0);
        Matrix::new(scale.x, 0., ct.x * (1. - scale.x), 0., scale.y, ct.y * (1. - scale.y), 0., 0., 1.)
    }
}

/// Describes the animation of an in-game object in its local coordinate system
#[derive(Default, Clone)]
pub struct CtrlObject {
    pub alpha: AnimFloat,
    pub size: AnimFloat,
    pub pos: AnimFloat,
    pub y: AnimFloat,
}

impl CtrlObject {
    #[inline]
    pub fn is_default(&self) -> bool {
        self.alpha.is_default() && self.size.is_default() && self.pos.is_default() && self.y.is_default()
    }

    pub fn set_height(&mut self, height: f64) {
        self.alpha.set_time(height);
        self.size.set_time(height);
        self.pos.set_time(height);
        self.y.set_time(height);
    }
}

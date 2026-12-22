use macroquad::{
    prelude::{DrawMode, Vertex},
    texture::{RenderTarget, Texture2D},
    window::get_internal_gl,
};
use miniquad::{gl::GLuint, FilterMode, RenderPass, Texture, TextureFormat};

use super::resource::MAX_SIZE;

// TODO: doc
pub struct MSRenderTarget {
    logical_dim: (u32, u32),
    texture_dim: (u32, u32),
    samples: u32,
    fbo: GLuint,
    rbo: GLuint,
    dummy: RenderTarget,
    output: [Option<RenderTarget>; 2],
}

pub fn copy_fbo(src: GLuint, dst: GLuint, dim: (u32, u32)) -> bool {
    copy_fbo_filtered(src, dst, dim, dim, miniquad::gl::GL_NEAREST)
}

pub fn copy_fbo_filtered(src: GLuint, dst: GLuint, src_dim: (u32, u32), dst_dim: (u32, u32), filter: u32) -> bool {
    unsafe {
        use miniquad::gl::*;
        glBindFramebuffer(GL_READ_FRAMEBUFFER, src);
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, dst);
        glBlitFramebuffer(0, 0, src_dim.0 as i32, src_dim.1 as i32, 0, 0, dst_dim.0 as i32, dst_dim.1 as i32, GL_COLOR_BUFFER_BIT, filter);
        glGetError() == GL_NO_ERROR
    }
}

pub fn internal_id(target: RenderTarget) -> GLuint {
    target.render_pass.gl_internal_id(unsafe { get_internal_gl() }.quad_context)
}

impl MSRenderTarget {
    pub fn new(dim: (u32, u32), samples: u32) -> Self {
        Self::new_scaled(dim, dim, samples)
    }

    pub fn new_scaled(logical_dim: (u32, u32), texture_dim: (u32, u32), samples: u32) -> Self {
        let texture_dim = (texture_dim.0.max(1), texture_dim.1.max(1));
        let mut fbo = 0;
        let mut rbo = 0;
        unsafe {
            use miniquad::gl::*;
            glGenRenderbuffers(1, &mut rbo as *mut _);
            glBindRenderbuffer(GL_RENDERBUFFER, rbo);
            glRenderbufferStorageMultisample(GL_RENDERBUFFER, samples as _, GL_RGB8, texture_dim.0 as _, texture_dim.1 as _);
            glGenFramebuffers(1, &mut fbo as *mut _);
            glBindFramebuffer(GL_FRAMEBUFFER, fbo);
            glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, rbo);
        }
        let gl = unsafe { get_internal_gl() };
        let texture = Texture::new_render_texture(
            gl.quad_context,
            miniquad::TextureParams {
                width: texture_dim.0,
                height: texture_dim.1,
                format: TextureFormat::RGB8,
                filter: FilterMode::Linear,
                ..Default::default()
            },
        );
        let render_pass = RenderPass::new(gl.quad_context, texture, None);
        let dummy_render_pass = RenderPass::from_raw(gl.quad_context, fbo, texture);
        Self {
            logical_dim,
            texture_dim,
            samples,
            fbo,
            rbo,
            dummy: RenderTarget {
                texture: Texture2D::from_miniquad_texture(texture),
                render_pass: dummy_render_pass,
            },
            output: [
                Some(RenderTarget {
                    texture: Texture2D::from_miniquad_texture(texture),
                    render_pass,
                }),
                None,
            ],
        }
    }

    pub fn blit(&self) {
        copy_fbo(self.fbo, internal_id(self.output[0].unwrap()), self.texture_dim);
    }

    pub fn swap(&mut self) {
        self.output.swap(0, 1);
        if self.output[0].is_none() {
            let gl = unsafe { get_internal_gl() };
            let texture = miniquad::Texture::new_render_texture(
                gl.quad_context,
                miniquad::TextureParams {
                    width: self.texture_dim.0,
                    height: self.texture_dim.1,
                    format: TextureFormat::RGB8,
                    filter: FilterMode::Linear,
                    ..Default::default()
                },
            );
            let render_pass = RenderPass::new(gl.quad_context, texture, None);
            self.output[0] = Some(RenderTarget {
                texture: Texture2D::from_miniquad_texture(texture),
                render_pass,
            });
            copy_fbo(internal_id(self.output[1].unwrap()), internal_id(self.output[0].unwrap()), self.texture_dim);
        }
    }

    pub fn texture_dim(&self) -> (u32, u32) {
        self.texture_dim
    }

    pub fn samples(&self) -> u32 {
        self.samples
    }

    pub fn map_viewport(&self, (x, y, w, h): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        let sx = self.texture_dim.0 as f32 / self.logical_dim.0 as f32;
        let sy = self.texture_dim.1 as f32 / self.logical_dim.1 as f32;
        (
            (x as f32 * sx).round() as i32,
            (y as f32 * sy).round() as i32,
            (w as f32 * sx).round().max(1.) as i32,
            (h as f32 * sy).round().max(1.) as i32,
        )
    }

    pub fn input(&self) -> RenderTarget {
        self.dummy
    }

    pub fn output(&self) -> RenderTarget {
        self.output[0].unwrap()
    }

    pub fn old(&self) -> RenderTarget {
        self.output[1].unwrap()
    }
}

impl Drop for MSRenderTarget {
    fn drop(&mut self) {
        unsafe {
            use miniquad::gl::*;
            glDeleteRenderbuffers(1, &self.rbo as *const _);
            glDeleteFramebuffers(1, &self.fbo as *const _);
        }
        for target in self.output.iter().flatten() {
            target.delete();
        }
    }
}

const QUAD_INDICES: [u16; MAX_SIZE * 6] = {
    let mut indices = [0u16; MAX_SIZE * 6];
    let mut i = 0;
    while i < MAX_SIZE {
        let v = (i * 4) as u16;
        let o = i * 6;
        indices[o] = v;
        indices[o + 1] = v + 1;
        indices[o + 2] = v + 2;
        indices[o + 3] = v;
        indices[o + 4] = v + 2;
        indices[o + 5] = v + 3;
        i += 1;
    }
    indices
};

struct NoteBatchMesh {
    vertices: Vec<Vertex>,
}

impl NoteBatchMesh {
    fn new() -> Self {
        Self {
            vertices: Vec::with_capacity(MAX_SIZE * 4),
        }
    }

    fn clear(&mut self) {
        self.vertices.clear();
    }

    fn is_full(&self) -> bool {
        self.vertices.len() + 4 > MAX_SIZE * 4
    }

    fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    fn push_quad(&mut self, vertices: [Vertex; 4]) {
        self.vertices.extend_from_slice(&vertices);
    }
}

type NoteBatchEntry = ((i8, GLuint), Vec<NoteBatchMesh>);

/// Reusable note quad batcher.
///
/// Keeps per-order/texture buffers in a flat sorted slice with a 1-slot hot
/// cache and shares a static quad index table across all batches.
#[derive(Default)]
pub struct NoteBuffer {
    batches: Vec<NoteBatchEntry>,
    last_key: Option<(i8, GLuint)>,
    last_idx: usize,
}

impl NoteBuffer {
    pub fn begin_frame(&mut self) {
        for (_, meshes) in &mut self.batches {
            for mesh in meshes {
                mesh.clear();
            }
        }
    }

    pub fn push_quad(&mut self, key: (i8, GLuint), vertices: [Vertex; 4]) {
        let idx = if self.last_key == Some(key) {
            self.last_idx
        } else {
            let idx = match self.batches.binary_search_by_key(&key, |(k, _)| *k) {
                Ok(idx) => idx,
                Err(idx) => {
                    self.batches.insert(idx, (key, Vec::new()));
                    idx
                }
            };
            self.last_key = Some(key);
            self.last_idx = idx;
            idx
        };
        let meshes = &mut self.batches[idx].1;
        if meshes.last().is_none_or(NoteBatchMesh::is_full) {
            meshes.push(NoteBatchMesh::new());
        }
        meshes.last_mut().unwrap().push_quad(vertices);
    }

    pub fn flush(&mut self) {
        let mut gl = unsafe { get_internal_gl() };
        gl.flush();
        let gl = gl.quad_gl;
        gl.draw_mode(DrawMode::Triangles);
        for ((_, tex_id), meshes) in &mut self.batches {
            if meshes.iter().all(NoteBatchMesh::is_empty) {
                continue;
            }
            gl.texture(Some(Texture2D::from_miniquad_texture(unsafe { Texture::from_raw_id(*tex_id, miniquad::TextureFormat::RGBA8) })));
            for mesh in meshes.iter() {
                if !mesh.is_empty() {
                    let index_count = (mesh.vertices.len() / 4) * 6;
                    gl.geometry(&mesh.vertices, &QUAD_INDICES[..index_count]);
                }
            }
        }
    }
}

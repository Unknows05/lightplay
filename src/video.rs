//! Video panel: mpv draws into an off-screen framebuffer, which is copied into the window.

use crate::mpv::Mpv;
use eframe::egui;
use eframe::glow::{self, HasContext};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Target {
    fbo: Option<glow::Framebuffer>,
    texture: Option<glow::Texture>,
    size: (i32, i32),
}

#[derive(Clone, Default)]
pub struct Video {
    target: Arc<Mutex<Target>>,
}

impl Target {
    unsafe fn resize(&mut self, gl: &glow::Context, w: i32, h: i32) -> Option<()> {
        if self.size == (w, h) && self.fbo.is_some() {
            return Some(());
        }
        self.delete(gl);
        let texture = gl.create_texture().ok()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA,
            glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        let fbo = gl.create_framebuffer().ok()?;
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
        *self = Target { fbo: Some(fbo), texture: Some(texture), size: (w, h) };
        Some(())
    }

    unsafe fn delete(&mut self, gl: &glow::Context) {
        if let Some(f) = self.fbo.take() {
            gl.delete_framebuffer(f);
        }
        if let Some(t) = self.texture.take() {
            gl.delete_texture(t);
        }
    }
}

impl Video {
    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect, mpv: Arc<Mpv>) {
        let target = self.target.clone();
        let callback = eframe::egui_glow::CallbackFn::new(move |info, painter| {
            let view = info.viewport_in_pixels();
            let (w, h) = (view.width_px, view.height_px);
            if w <= 0 || h <= 0 {
                return;
            }
            let gl = painter.gl();
            let mut target = target.lock().unwrap();
            unsafe {
                if target.resize(gl, w, h).is_none() {
                    return;
                }
                let fbo = target.fbo.unwrap();
                gl.disable(glow::SCISSOR_TEST);
                // mpv expects the default GL state; egui leaves its own behind.
                gl.disable(glow::BLEND);
                gl.blend_func(glow::ONE, glow::ZERO);
                gl.blend_equation(glow::FUNC_ADD);
                gl.use_program(None);
                gl.bind_vertex_array(None);
                gl.bind_buffer(glow::ARRAY_BUFFER, None);
                gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, None);
                gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
                gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
                mpv.render(fbo.0.get(), w, h);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(fbo));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, painter.intermediate_fbo());
                gl.disable(glow::SCISSOR_TEST);
                let (x, y) = (view.left_px, view.from_bottom_px);
                gl.blit_framebuffer(0, 0, w, h, x, y, x + w, y + h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
                gl.bind_framebuffer(glow::FRAMEBUFFER, painter.intermediate_fbo());
                gl.enable(glow::SCISSOR_TEST);
            }
        });
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
    }

    pub fn destroy(&self, gl: &glow::Context) {
        unsafe { self.target.lock().unwrap().delete(gl) }
    }
}

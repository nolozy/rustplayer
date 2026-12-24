use std::sync::{Arc, Mutex};

use eframe::glow::{self, HasContext};

use crate::mpv_engine::MpvEngine;

const FULLSCREEN_VERT: &str = r#"#version 330 core
out vec2 v_uv;
void main() {
    const vec2 pos[4] = vec2[](
        vec2(-1.0,  1.0),
        vec2(-1.0, -1.0),
        vec2( 1.0,  1.0),
        vec2( 1.0, -1.0)
    );
    const vec2 uv[4] = vec2[](
        vec2(0.0, 0.0),
        vec2(0.0, 1.0),
        vec2(1.0, 0.0),
        vec2(1.0, 1.0)
    );
    v_uv = uv[gl_VertexID];
    gl_Position = vec4(pos[gl_VertexID], 0.0, 1.0);
}
"#;

const BLIT_FRAG: &str = r#"#version 330 core
in vec2 v_uv;
uniform sampler2D u_tex;
out vec4 frag_color;
void main() {
    frag_color = vec4(texture(u_tex, v_uv).rgb, 1.0);
}
"#;

/// Minimal zero-copy OpenGL FBO presenter for libmpv (zero blur/glass overhead).
pub struct MpvGlPresenter {
    vao: glow::VertexArray,
    blit_prog: glow::Program,
    u_blit_tex: Option<glow::UniformLocation>,
    video_fbo: glow::Framebuffer,
    video_tex: glow::Texture,
    video_fbo_w: i32,
    video_fbo_h: i32,
    has_video_frame: bool,
    max_tex: i32,
}

impl MpvGlPresenter {
    pub fn new(gl: &glow::Context) -> Result<Arc<Mutex<Self>>, String> {
        unsafe {
            let vao = gl.create_vertex_array().map_err(|e| e.to_string())?;
            let blit_prog = link_program(gl, FULLSCREEN_VERT, BLIT_FRAG)?;
            let u_blit_tex = gl.get_uniform_location(blit_prog, "u_tex");

            let video_fbo = gl.create_framebuffer().map_err(|e| e.to_string())?;
            let video_tex = gl.create_texture().map_err(|e| e.to_string())?;
            gl.bind_texture(glow::TEXTURE_2D, Some(video_tex));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                16,
                16,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_S,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_WRAP_T,
                glow::CLAMP_TO_EDGE as i32,
            );
            gl.bind_texture(glow::TEXTURE_2D, None);

            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(video_fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(video_tex),
                0,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);

            Ok(Arc::new(Mutex::new(Self {
                vao,
                blit_prog,
                u_blit_tex,
                video_fbo,
                video_tex,
                video_fbo_w: 16,
                video_fbo_h: 16,
                has_video_frame: false,
                max_tex: gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE).clamp(4096, 16384),
            })))
        }
    }

    #[cfg(feature = "uitest")]
    pub fn fbo_size(&self) -> (i32, i32) {
        (self.video_fbo_w, self.video_fbo_h)
    }

    pub fn clear_video(&mut self) {
        self.has_video_frame = false;
    }

    pub fn render_video_stage(
        &mut self,
        gl: &glow::Context,
        mpv: &MpvEngine,
        target_w: i32,
        target_h: i32,
    ) {
        // Exactly the stage size in physical pixels. (A fixed 3840x2160 cap used to squash the
        // picture on portrait 4K and 5K+ monitors.)
        let w = target_w.clamp(16, self.max_tex);
        let h = target_h.clamp(16, self.max_tex);

        unsafe {
            let prev_fbo = gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING);
            let mut prev_vp = [0i32; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut prev_vp);
            let mut prev_sc = [0i32; 4];
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut prev_sc);
            let prev_scissor_enabled = gl.is_enabled(glow::SCISSOR_TEST);

            let resized = self.video_fbo_w != w || self.video_fbo_h != h;
            if resized {
                gl.bind_texture(glow::TEXTURE_2D, Some(self.video_tex));
                gl.tex_image_2d(
                    glow::TEXTURE_2D,
                    0,
                    glow::RGBA8 as i32,
                    w,
                    h,
                    0,
                    glow::RGBA,
                    glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(None),
                );
                gl.bind_texture(glow::TEXTURE_2D, None);
                self.video_fbo_w = w;
                self.video_fbo_h = h;
            }

            let raw_fbo_id = self.video_fbo.0.get() as i32;
            if mpv.render_into_fbo_if_needed(raw_fbo_id, w, h, resized || !self.has_video_frame) {
                self.has_video_frame = true;
            }

            let restore_fbo =
                std::num::NonZeroU32::new(prev_fbo as u32).map(glow::NativeFramebuffer);
            gl.bind_framebuffer(glow::FRAMEBUFFER, restore_fbo);
            gl.viewport(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
            if prev_scissor_enabled {
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(prev_sc[0], prev_sc[1], prev_sc[2], prev_sc[3]);
            } else {
                gl.disable(glow::SCISSOR_TEST);
            }

            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.disable(glow::BLEND);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.use_program(Some(self.blit_prog));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.video_tex));
            if let Some(loc) = self.u_blit_tex.as_ref() {
                gl.uniform_1_i32(Some(loc), 0);
            }
            gl.bind_vertex_array(Some(self.vao));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);

            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        }
    }

    pub fn destroy(&mut self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.video_fbo);
            gl.delete_texture(self.video_tex);
            gl.delete_vertex_array(self.vao);
            gl.delete_program(self.blit_prog);
        }
    }
}

unsafe fn compile_shader(
    gl: &glow::Context,
    shader_type: u32,
    src: &str,
) -> Result<glow::Shader, String> {
    let shader = gl.create_shader(shader_type).map_err(|e| e.to_string())?;
    gl.shader_source(shader, src);
    gl.compile_shader(shader);
    if !gl.get_shader_compile_status(shader) {
        let log = gl.get_shader_info_log(shader);
        gl.delete_shader(shader);
        return Err(format!("GL shader compile error: {log}"));
    }
    Ok(shader)
}

unsafe fn link_program(
    gl: &glow::Context,
    vert_src: &str,
    frag_src: &str,
) -> Result<glow::Program, String> {
    let prog = gl.create_program().map_err(|e| e.to_string())?;
    let v = compile_shader(gl, glow::VERTEX_SHADER, vert_src)?;
    let f = compile_shader(gl, glow::FRAGMENT_SHADER, frag_src)?;
    gl.attach_shader(prog, v);
    gl.attach_shader(prog, f);
    gl.link_program(prog);
    if !gl.get_program_link_status(prog) {
        let log = gl.get_program_info_log(prog);
        gl.delete_shader(v);
        gl.delete_shader(f);
        gl.delete_program(prog);
        return Err(format!("GL program link error: {log}"));
    }
    gl.detach_shader(prog, v);
    gl.detach_shader(prog, f);
    gl.delete_shader(v);
    gl.delete_shader(f);
    Ok(prog)
}

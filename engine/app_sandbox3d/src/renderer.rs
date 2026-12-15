//! The render side: the device resources built from the lit shader asset, and one `draw` per
//! frame that writes the object blocks of a [`MeshScene`], orders the draws, records the frame
//! graph's one pass (cleared, with depth) and submits it. The device is passed in
//! (`&mut dyn IRenderDevice`), so the same code runs on the Null device in tests and on the
//! OpenGL device in the window. After `new`, `draw` allocates nothing on its own.

use crate::error::Error;
use crate::mesh::{MeshData, scenery_meshes, unit_meshes};
use crate::model::Model;
use crate::sandbox::Draw;
use app_sprite_sample::sample::create_buffer;
use app_sprite_sample::scene::{CHECKER_SIDE, checker_pixels};
use assets::dshd::{Module, Program, Stage};
use base::math::Mat4;
use render::desc::{
    AddressMode, BlendMode, BufferDesc, BufferUsage, DepthState, Filter, PassDesc, PipelineDesc,
    Rect, RenderTarget, SamplerDesc, ShaderDesc, ShaderStage, SubmitStats, TextureDesc,
    TextureFormat,
};
use render::device::IRenderDevice;
use render::ids::{BufferId, PipelineId, SamplerId, ShaderId, SurfaceId, TextureId};
use render::lit::{
    LIGHT_BLOCK_BYTES, LitBindings, LitDraw, LitQueue, OBJECT_BLOCK_BYTES, SLOT_LIGHT, SLOT_OBJECT,
    object_block,
};
use render::mesh::{MESH_VERTEX_STRIDE, mesh_vertex_attributes};
use render::mesh_scene::{MeshInstance, MeshScene};
use render::mips::{level_count, level_size, mip_chain};
use render::stream::CommandStream;

/// The lit shader asset as GLSL text, for the OpenGL device.
pub const LIT_GLSL: &[u8] = include_bytes!("../assets/lit.dshd");
/// The lit shader asset as SPIR-V, for the Vulkan device.
pub const LIT_SPIRV: &[u8] = include_bytes!("../assets/lit.spv.dshd");
/// The sRGB twin of [`LIT_GLSL`] (card 9-25): it lights in linear light and writes sRGB codes, for
/// textures of format `Rgba8Srgb` and colours given in linear light. The other lit assets are not
/// changed.
pub const LIT_SRGB_GLSL: &[u8] = include_bytes!("../assets/lit_srgb.dshd");
/// The sRGB twin of [`LIT_SPIRV`], for the Vulkan device.
pub const LIT_SRGB_SPIRV: &[u8] = include_bytes!("../assets/lit_srgb.spv.dshd");

/// Objects one frame can draw.
pub const MAX_OBJECTS: usize = 160;
/// The colour the frame is cleared to.
const CLEAR: [f32; 4] = [0.05, 0.07, 0.12, 1.0];
/// The depth the frame is cleared to (the far plane).
const CLEAR_DEPTH: f32 = 1.0;
/// Bytes the command stream starts with (it does not grow in a frame of this size).
const STREAM_BYTES: usize = 32 * 1024;
/// Command stream bytes one object needs (a draw and its bindings); a scene of more than the
/// default [`MAX_OBJECTS`] gets a stream of this many per object (card 9-144).
const STREAM_BYTES_PER_OBJECT: usize = 256;

/// The one texel of the overlay's texture: white, so a colour is drawn as it is.
const WHITE_TEXEL: [u8; 4] = [255; 4];

/// Depth test and write: what the scene is drawn with.
const SOLID: DepthState = DepthState {
    test: true,
    write: true,
};
/// No depth test, no depth write: what the overlay is drawn with, over whatever is there.
const OVER: DepthState = DepthState {
    test: false,
    write: false,
};

/// A mesh on the device.
#[derive(Clone, Copy, Debug)]
struct GpuMesh {
    vertices: BufferId,
    indices: BufferId,
    index_count: u32,
}

/// The vertex and fragment modules, after checking that the asset's reflection matches what the
/// renderer feeds it: position (vec3), normal (vec3) and uv (vec2), the object block in the
/// vertex stage and the light block and the texture in the fragment stage, on the slots the
/// stream binds.
fn check_asset<'a>(program: &Program<'a>) -> Result<(Module<'a>, Module<'a>), Error> {
    let bad = |text: &str| Error::Render(format!("the lit shader asset: {text}"));
    let (Some(vertex), Some(fragment)) = (
        program.module_for(Stage::Vertex),
        program.module_for(Stage::Fragment),
    ) else {
        return Err(bad("a vertex and a fragment module are needed"));
    };
    let layout: Vec<(u8, u8)> = vertex
        .inputs()
        .map(|i| (i.location, i.components))
        .collect();
    if layout != [(0, 3), (1, 3), (2, 2)] {
        return Err(bad(
            "vertex inputs must be position, normal (vec3) and uv (vec2)",
        ));
    }
    let object_ok = vertex.uniform().is_some_and(|block| {
        u32::from(block.binding) == SLOT_OBJECT && block.size as usize >= OBJECT_BLOCK_BYTES
    });
    if !object_ok {
        return Err(bad(
            "the object block must be in the vertex stage at binding 0",
        ));
    }
    let light_ok = fragment.uniform().is_some_and(|block| {
        u32::from(block.binding) == SLOT_LIGHT && block.size as usize >= LIGHT_BLOCK_BYTES
    });
    if !light_ok {
        return Err(bad(
            "the light block must be in the fragment stage at binding 1",
        ));
    }
    if fragment.texture_binding() != Some(0) {
        return Err(bad("the texture must be at binding 0"));
    }
    Ok((vertex, fragment))
}

fn create_shader(
    device: &mut dyn IRenderDevice,
    stage: ShaderStage,
    module: &Module<'_>,
) -> Result<ShaderId, Error> {
    Ok(device.create_shader(ShaderDesc {
        stage,
        // A SPIR-V module carries a binary and no text; a GLSL module the other way round.
        code: module.spirv().unwrap_or_else(|| module.code().as_bytes()),
        entry: "main",
    })?)
}

/// The lit pipeline: opaque, `Depth32F`, with the depth state asked for.
fn create_pipeline(
    device: &mut dyn IRenderDevice,
    (vertex, fragment): (&Module<'_>, &Module<'_>),
    depth: DepthState,
) -> Result<PipelineId, Error> {
    let vertex_shader = create_shader(device, ShaderStage::Vertex, vertex)?;
    let fragment_shader = create_shader(device, ShaderStage::Fragment, fragment)?;
    Ok(device.create_pipeline(PipelineDesc {
        vertex_shader,
        fragment_shader,
        vertex_stride: MESH_VERTEX_STRIDE,
        attributes: &mesh_vertex_attributes(),
        blend: BlendMode::Opaque,
        depth,
        color_format: TextureFormat::Rgba8,
        depth_format: Some(TextureFormat::Depth32F),
    })?)
}

/// An RGBA8 texture of `side` by `side` texels with its whole chain of mip levels, each level the
/// average of the 2x2 texels above it, so a surface seen from afar shows the mean colour of the
/// pattern and not an aliased pick of its texels.
fn create_mipmapped_texture(
    device: &mut dyn IRenderDevice,
    side: u32,
    pixels: &[u8],
) -> Result<TextureId, Error> {
    let chain = mip_chain(pixels, side, side)
        .ok_or_else(|| Error::Render("the texture pixels do not fit its size".to_owned()))?;
    let texture = device.create_texture(TextureDesc {
        width: side,
        height: side,
        mip_count: level_count(side, side),
        format: TextureFormat::Rgba8,
    })?;
    for (level, texels) in (0..).zip(&chain) {
        let (width, height) = level_size(side, side, level);
        let area = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        device.write_texture_level(texture, level, area, texels)?;
    }
    Ok(texture)
}

/// A depth texture of the size of the view.
fn depth_texture(device: &mut dyn IRenderDevice, size: (u32, u32)) -> Result<TextureId, Error> {
    Ok(device.create_texture(TextureDesc {
        width: size.0,
        height: size.1,
        mip_count: 1,
        format: TextureFormat::Depth32F,
    })?)
}

/// The vertex and index buffers of `mesh`.
fn upload_mesh(device: &mut dyn IRenderDevice, mesh: &MeshData) -> Result<GpuMesh, Error> {
    let vertex_bytes = mesh
        .vertex_bytes()
        .ok_or_else(|| Error::Render("a mesh cannot be encoded".to_owned()))?;
    Ok(GpuMesh {
        vertices: create_buffer(device, BufferUsage::Vertex, &vertex_bytes)?,
        indices: create_buffer(device, BufferUsage::Index, &mesh.index_bytes())?,
        index_count: u32::try_from(mesh.indices.len()).unwrap_or(u32::MAX),
    })
}

/// A uniform buffer of `size` bytes.
fn uniform_buffer(device: &mut dyn IRenderDevice, size: usize) -> Result<BufferId, Error> {
    Ok(device.create_buffer(BufferDesc {
        size: u32::try_from(size).unwrap_or(u32::MAX),
        usage: BufferUsage::Uniform,
    })?)
}

/// Writes `block` to `buffer` unless `slot` says it holds exactly that; true when it wrote.
fn write_block(
    device: &mut dyn IRenderDevice,
    slot: &mut Option<[u8; OBJECT_BLOCK_BYTES]>,
    buffer: BufferId,
    block: [u8; OBJECT_BLOCK_BYTES],
) -> Result<bool, Error> {
    if *slot == Some(block) {
        return Ok(false);
    }
    device.write_buffer(buffer, 0, &block)?;
    *slot = Some(block);
    Ok(true)
}

/// The device resources and the buffers of a frame.
pub struct Renderer {
    surface: SurfaceId,
    size: (u32, u32),
    depth: TextureId,
    target: RenderTarget,
    pipeline: PipelineId,
    texture: TextureId,
    sampler: SamplerId,
    light: BufferId,
    meshes: Vec<GpuMesh>,
    objects: Vec<BufferId>,
    /// The block last written to each object buffer: a block that has not changed is not written
    /// again (card 9-144: the Vulkan device waits for every write, and a tower asleep changes nothing).
    written: Vec<Option<[u8; OBJECT_BLOCK_BYTES]>>,
    /// Object buffers written in the last frame.
    uploads: u32,
    queue: LitQueue,
    stream: CommandStream,
    stats: SubmitStats,
    overlay: Option<Overlay>,
    /// The colour the frame is cleared to (the sky).
    clear: [f32; 4],
}

/// What is drawn over the scene (card 9-20): flat draws of its own pipeline (no depth test), its
/// own light, white texture and object buffers, in the same pass after the scene.
struct Overlay {
    pipeline: PipelineId,
    light: BufferId,
    texture: TextureId,
    objects: Vec<BufferId>,
    written: Vec<Option<[u8; OBJECT_BLOCK_BYTES]>>,
    uploads: u32,
    queue: LitQueue,
}

impl Renderer {
    /// Builds the pipeline, meshes, buffers, texture and sampler on `device`, for a view of
    /// `size` pixels on `surface`.
    ///
    /// # Errors
    /// [`Error::Render`] when the shader asset does not fit the lit mesh layout or the device
    /// refuses something, [`Error::NoView`] for a zero side.
    pub fn new(
        device: &mut dyn IRenderDevice,
        program: &Program<'_>,
        surface: SurfaceId,
        size: (u32, u32),
    ) -> Result<Self, Error> {
        Self::with_model(device, program, surface, size, None)
    }

    /// [`Renderer::new`], and the mesh of `model` uploaded after the scenery as mesh `MODEL`.
    ///
    /// # Errors
    /// As [`Renderer::new`].
    pub fn with_model(
        device: &mut dyn IRenderDevice,
        program: &Program<'_>,
        surface: SurfaceId,
        size: (u32, u32),
        model: Option<&Model>,
    ) -> Result<Self, Error> {
        Self::with_capacity(device, program, (surface, size), model, MAX_OBJECTS)
    }

    /// [`Renderer::with_model`] for a scene of up to `objects` instances (card 9-144: a game with
    /// more objects than the sandbox). Instances past the capacity are not drawn.
    ///
    /// # Errors
    /// As [`Renderer::new`].
    pub fn with_capacity(
        device: &mut dyn IRenderDevice,
        program: &Program<'_>,
        (surface, size): (SurfaceId, (u32, u32)),
        model: Option<&Model>,
        objects: usize,
    ) -> Result<Self, Error> {
        if size.0 == 0 || size.1 == 0 {
            return Err(Error::NoView);
        }
        let (vertex, fragment) = check_asset(program)?;
        let pipeline = create_pipeline(device, (&vertex, &fragment), SOLID)?;
        let [sphere, cuboid, capsule] =
            unit_meshes().ok_or_else(|| Error::Render("a mesh cannot be made".to_owned()))?;
        let scenery = scenery_meshes();
        let mut meshes = Vec::with_capacity(4 + scenery.len());
        let extra = model.map(|m| &m.mesh);
        for mesh in [&sphere, &cuboid, &capsule]
            .into_iter()
            .chain(&scenery)
            .chain(extra)
        {
            meshes.push(upload_mesh(device, mesh)?);
        }
        let mut object_buffers = Vec::with_capacity(objects);
        for _ in 0..objects {
            object_buffers.push(uniform_buffer(device, OBJECT_BLOCK_BYTES)?);
        }
        Ok(Self {
            surface,
            size,
            depth: depth_texture(device, size)?,
            target: RenderTarget::Backbuffer,
            pipeline,
            texture: create_mipmapped_texture(device, CHECKER_SIDE, &checker_pixels())?,
            sampler: device.create_sampler(SamplerDesc {
                // Averaging when a face is far (card 8-31), crisp squares when it is near; the
                // scenery repeats the texture every few metres.
                min_filter: Filter::Linear,
                mag_filter: Filter::Nearest,
                address: AddressMode::Repeat,
            })?,
            light: uniform_buffer(device, LIGHT_BLOCK_BYTES)?,
            meshes,
            objects: object_buffers,
            written: vec![None; objects],
            uploads: 0,
            queue: LitQueue::new(objects),
            stream: CommandStream::with_capacity(
                STREAM_BYTES.max(objects * STREAM_BYTES_PER_OBJECT),
            ),
            stats: SubmitStats::default(),
            overlay: None,
            clear: CLEAR,
        })
    }

    /// Makes room for an overlay of up to `capacity` instances and uploads `meshes` for it; returns
    /// the [`MeshRef`](render::mesh_scene::MeshRef) number of `meshes[0]` (the others follow). The
    /// overlay is flat (its own light, which the scene given to [`Self::set_overlay`] decides) and
    /// is drawn over the scene, whatever the depth.
    ///
    /// # Errors
    /// [`Error::Render`] when the shader asset does not fit or a mesh cannot be encoded, or the
    /// device's error.
    pub fn enable_overlay(
        &mut self,
        device: &mut dyn IRenderDevice,
        program: &Program<'_>,
        meshes: &[MeshData],
        capacity: usize,
    ) -> Result<u32, Error> {
        if self.overlay.is_some() {
            return Err(Error::Render("the overlay is already enabled".to_owned()));
        }
        let (vertex, fragment) = check_asset(program)?;
        let pipeline = create_pipeline(device, (&vertex, &fragment), OVER)?;
        let first = u32::try_from(self.meshes.len())
            .map_err(|_| Error::Render("too many meshes".to_owned()))?;
        for mesh in meshes {
            self.meshes.push(upload_mesh(device, mesh)?);
        }
        let mut objects = Vec::with_capacity(capacity);
        for _ in 0..capacity {
            objects.push(uniform_buffer(device, OBJECT_BLOCK_BYTES)?);
        }
        let texture = device.create_texture(TextureDesc {
            width: 1,
            height: 1,
            mip_count: 1,
            format: TextureFormat::Rgba8,
        })?;
        let area = Rect {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        };
        device.write_texture_level(texture, 0, area, &WHITE_TEXEL)?;
        self.stream = CommandStream::with_capacity(
            STREAM_BYTES.max((self.objects.len() + capacity) * STREAM_BYTES_PER_OBJECT),
        );
        self.overlay = Some(Overlay {
            pipeline,
            light: uniform_buffer(device, LIGHT_BLOCK_BYTES)?,
            texture,
            objects,
            written: vec![None; capacity],
            uploads: 0,
            queue: LitQueue::new(capacity),
        });
        Ok(first)
    }

    /// Writes the block of overlay `instance` number `index` unless it is as it was, and queues its
    /// draw; an instance with no block is left out.
    fn queue_overlay_one(
        &self,
        device: &mut dyn IRenderDevice,
        overlay: &mut Overlay,
        (index, instance): (usize, &MeshInstance),
        view_projection: &Mat4,
    ) -> Result<(), Error> {
        let (Some(object), Some(slot)) = (
            overlay.objects.get(index).copied(),
            overlay.written.get_mut(index),
        ) else {
            return Ok(());
        };
        let flat = (overlay.pipeline, overlay.light);
        let Some((draw, block)) = self.object_draw(flat, instance, object, view_projection) else {
            return Ok(());
        };
        if write_block(device, slot, object, block)? {
            overlay.uploads += 1;
        }
        overlay
            .queue
            .push(draw)
            .map_err(|_| Error::Render("more overlay draws than objects".to_owned()))
    }

    /// The texture an overlay instance is drawn with (one white texel); `None` before
    /// [`Self::enable_overlay`].
    #[must_use]
    pub fn overlay_texture(&self) -> Option<TextureId> {
        self.overlay.as_ref().map(|o| o.texture)
    }

    /// Overlay object buffers written by the last [`Self::set_overlay`].
    #[must_use]
    pub fn overlay_uploads(&self) -> u32 {
        self.overlay.as_ref().map_or(0, |o| o.uploads)
    }

    /// Takes `scene` as the overlay of the frames from now on: its light and camera and the
    /// blocks of its instances are written (an unchanged block is not), and every following
    /// [`Self::draw`] draws it over the scene until the next call. Instances past the capacity are
    /// not drawn.
    ///
    /// # Errors
    /// [`Error::Render`] when no overlay was enabled or the camera cannot look, or the device's
    /// error.
    pub fn set_overlay(
        &mut self,
        device: &mut dyn IRenderDevice,
        scene: &MeshScene,
    ) -> Result<(), Error> {
        let view_projection = scene
            .view_projection()
            .ok_or_else(|| Error::Render("the overlay camera cannot look".to_owned()))?;
        let light = scene
            .light()
            .block_bytes()
            .ok_or_else(|| Error::Render("the overlay light has no direction".to_owned()))?;
        let Some(mut overlay) = self.overlay.take() else {
            return Err(Error::Render("no overlay was enabled".to_owned()));
        };
        let result = self.stage_overlay(device, &mut overlay, scene, (&view_projection, &light));
        if result.is_err() {
            // A half-staged overlay is not drawn.
            overlay.queue.clear();
        }
        self.overlay = Some(overlay);
        result
    }

    /// Writes the blocks of the overlay `scene` and queues its draws.
    fn stage_overlay(
        &self,
        device: &mut dyn IRenderDevice,
        overlay: &mut Overlay,
        scene: &MeshScene,
        (view_projection, light): (&Mat4, &[u8]),
    ) -> Result<(), Error> {
        device.write_buffer(overlay.light, 0, light)?;
        overlay.queue.clear();
        overlay.uploads = 0;
        for (index, instance) in scene
            .instances()
            .iter()
            .take(overlay.objects.len())
            .enumerate()
        {
            self.queue_overlay_one(device, overlay, (index, instance), view_projection)?;
        }
        overlay.queue.sort();
        Ok(())
    }

    /// Clears the frame to `colour` (red, green, blue, alpha) from now on; the default is the
    /// dark blue `CLEAR`.
    pub fn set_clear_colour(&mut self, colour: [f32; 4]) {
        self.clear = colour;
    }

    /// The texture the objects are drawn with.
    #[must_use]
    pub fn texture(&self) -> TextureId {
        self.texture
    }

    /// Draws into `texture` (an `Rgba8` texture of the view's size) from now on, instead of the
    /// back buffer; the image test reads it back.
    pub fn set_target(&mut self, texture: TextureId) {
        self.target = RenderTarget::Texture(texture);
    }

    /// The view size in pixels.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The command stream of the last frame.
    #[must_use]
    pub fn stream(&self) -> &CommandStream {
        &self.stream
    }

    /// Object buffers written in the last frame (an object whose block did not change is not
    /// written again).
    #[must_use]
    pub fn uploads(&self) -> u32 {
        self.uploads
    }

    /// What the device reported for the last frame's stream.
    #[must_use]
    pub fn stats(&self) -> SubmitStats {
        self.stats
    }

    /// Follows a window resize: the surface and the depth texture get the new size.
    ///
    /// # Errors
    /// [`Error::NoView`] for a zero side (nothing changes), or the device's error.
    pub fn resize(
        &mut self,
        device: &mut dyn IRenderDevice,
        size: (u32, u32),
    ) -> Result<(), Error> {
        if size.0 == 0 || size.1 == 0 {
            return Err(Error::NoView);
        }
        let depth = depth_texture(device, size)?;
        device.resize_surface(self.surface, size.0, size.1)?;
        device.destroy_texture(self.depth);
        self.depth = depth;
        self.size = size;
        Ok(())
    }

    /// The draw of `instance` through the buffer `object`, and the block to write into it; `None`
    /// when the mesh is unknown or the instance has no block.
    fn object_draw(
        &self,
        (pipeline, light): (PipelineId, BufferId),
        instance: &MeshInstance,
        object: BufferId,
        view_projection: &Mat4,
    ) -> Option<(LitDraw, [u8; OBJECT_BLOCK_BYTES])> {
        let mesh = self.meshes.get(instance.mesh.0 as usize)?;
        let mvp = *view_projection * instance.model;
        let block = object_block(&mvp, &instance.model, &instance.material)?;
        let draw = LitDraw {
            bindings: LitBindings {
                pipeline,
                vertices: mesh.vertices,
                indices: mesh.indices,
                object,
                light,
                texture: instance.texture,
                sampler: self.sampler,
            },
            index_count: mesh.index_count,
        };
        Some((draw, block))
    }

    /// Writes the light and the object blocks of `scene` and queues one draw per object that has
    /// a block.
    fn upload(&mut self, device: &mut dyn IRenderDevice, scene: &MeshScene) -> Result<(), Error> {
        let light = scene
            .light()
            .block_bytes()
            .ok_or_else(|| Error::Render("the light has no direction".to_owned()))?;
        device.write_buffer(self.light, 0, &light)?;
        let view_projection = scene
            .view_projection()
            .ok_or_else(|| Error::Render("the camera cannot look".to_owned()))?;
        self.queue.clear();
        self.uploads = 0;
        for (index, instance) in scene
            .instances()
            .iter()
            .take(self.objects.len())
            .enumerate()
        {
            self.queue_one(device, instance, index, &view_projection)?;
        }
        self.queue.sort();
        Ok(())
    }

    /// Writes `block` to the buffer of object `index` unless it already holds exactly that.
    fn write_object(
        &mut self,
        device: &mut dyn IRenderDevice,
        index: usize,
        object: BufferId,
        block: [u8; OBJECT_BLOCK_BYTES],
    ) -> Result<(), Error> {
        let Some(slot) = self.written.get_mut(index) else {
            return Ok(());
        };
        if write_block(device, slot, object, block)? {
            self.uploads += 1;
        }
        Ok(())
    }

    /// Writes the block of `instance` into the buffer of object `index` and queues its draw; an
    /// instance that has no block is left out.
    fn queue_one(
        &mut self,
        device: &mut dyn IRenderDevice,
        instance: &MeshInstance,
        index: usize,
        view_projection: &Mat4,
    ) -> Result<(), Error> {
        let Some(object) = self.objects.get(index).copied() else {
            return Ok(());
        };
        let flat = (self.pipeline, self.light);
        let Some((draw, block)) = self.object_draw(flat, instance, object, view_projection) else {
            return Ok(());
        };
        self.write_object(device, index, object, block)?;
        // The queue and the object buffers are as large as each other, so this cannot be full.
        self.queue
            .push(draw)
            .map_err(|_| Error::Render("more draws than objects".to_owned()))
    }

    /// Records the frame: one cleared pass with depth into the backbuffer, the queued draws.
    fn record(&mut self) {
        self.stream.clear();
        self.stream.begin_pass(PassDesc {
            target: self.target,
            clear_color: Some(self.clear),
            clear_depth: Some(CLEAR_DEPTH),
            depth: Some(self.depth),
        });
        self.stream.set_viewport(Rect {
            x: 0,
            y: 0,
            width: self.size.0,
            height: self.size.1,
        });
        self.queue.record(&mut self.stream);
        if let Some(overlay) = &self.overlay {
            overlay.queue.record(&mut self.stream);
        }
        self.stream.end_pass();
    }

    /// Draws one frame of `scene` on `device` and presents it.
    ///
    /// # Errors
    /// The first error of staging, recording or the device (a lost surface included).
    pub fn draw(&mut self, device: &mut dyn IRenderDevice, scene: &MeshScene) -> Result<(), Error> {
        self.upload(device, scene)?;
        self.record();
        let id = device.begin_frame(self.surface)?;
        let submitted = device.submit(id, &self.stream);
        let ended = device.end_frame(id);
        self.stats = submitted?;
        ended?;
        Ok(())
    }
}

/// A renderer and its device, as the target of the render phase.
pub struct Target<'a> {
    /// The device.
    pub device: &'a mut dyn IRenderDevice,
    /// The renderer.
    pub renderer: &'a mut Renderer,
}

impl Draw for Target<'_> {
    fn draw(&mut self, scene: &MeshScene) -> Result<(), Error> {
        self.renderer.draw(self.device, scene)
    }

    fn overlay(&mut self, overlay: &MeshScene) -> Result<(), Error> {
        self.renderer.set_overlay(self.device, overlay)
    }
}

#[cfg(test)]
mod tests;

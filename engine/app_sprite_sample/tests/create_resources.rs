//! Card 9-41: `create_buffer` and `create_texture` of the shared sample code destroy what they created
//! when the write that follows fails, so a failed call leaves no resource behind. A wrapper counts the
//! live buffers and textures of a Null device and can make every write fail.

use app_sprite_sample::sample::{create_buffer, create_texture};
use render::caps::RenderCaps;
use render::desc::{
    BufferDesc, BufferUsage, PipelineDesc, Rect, SamplerDesc, ShaderDesc, SubmitStats, SurfaceDesc,
    TextureDesc,
};
use render::device::IRenderDevice;
use render::error::RenderError;
use render::ids::{BufferId, FrameId, PipelineId, SamplerId, ShaderId, SurfaceId, TextureId};
use render::null::NullDevice;
use render::stream::CommandStream;

/// A Null device that counts live buffers and textures and can refuse every write.
struct Counting {
    inner: NullDevice,
    fail_writes: bool,
    buffers: i32,
    textures: i32,
}

impl Counting {
    fn new(fail_writes: bool) -> Self {
        Self {
            inner: NullDevice::new(),
            fail_writes,
            buffers: 0,
            textures: 0,
        }
    }
}

impl IRenderDevice for Counting {
    fn caps(&self) -> RenderCaps {
        self.inner.caps()
    }
    fn create_surface(&mut self, desc: SurfaceDesc) -> Result<SurfaceId, RenderError> {
        self.inner.create_surface(desc)
    }
    fn resize_surface(
        &mut self,
        surface: SurfaceId,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        self.inner.resize_surface(surface, width, height)
    }
    fn destroy_surface(&mut self, surface: SurfaceId) {
        self.inner.destroy_surface(surface);
    }
    fn create_buffer(&mut self, desc: BufferDesc) -> Result<BufferId, RenderError> {
        let id = self.inner.create_buffer(desc)?;
        self.buffers += 1;
        Ok(id)
    }
    fn create_texture(&mut self, desc: TextureDesc) -> Result<TextureId, RenderError> {
        let id = self.inner.create_texture(desc)?;
        self.textures += 1;
        Ok(id)
    }
    fn create_sampler(&mut self, desc: SamplerDesc) -> Result<SamplerId, RenderError> {
        self.inner.create_sampler(desc)
    }
    fn create_shader(&mut self, desc: ShaderDesc<'_>) -> Result<ShaderId, RenderError> {
        self.inner.create_shader(desc)
    }
    fn create_pipeline(&mut self, desc: PipelineDesc<'_>) -> Result<PipelineId, RenderError> {
        self.inner.create_pipeline(desc)
    }
    fn write_buffer(
        &mut self,
        buffer: BufferId,
        offset: u32,
        bytes: &[u8],
    ) -> Result<(), RenderError> {
        if self.fail_writes {
            return Err(RenderError::InvalidDescription);
        }
        self.inner.write_buffer(buffer, offset, bytes)
    }
    fn write_texture_level(
        &mut self,
        texture: TextureId,
        level: u32,
        region: Rect,
        bytes: &[u8],
    ) -> Result<(), RenderError> {
        if self.fail_writes {
            return Err(RenderError::InvalidDescription);
        }
        self.inner
            .write_texture_level(texture, level, region, bytes)
    }
    fn destroy_buffer(&mut self, buffer: BufferId) {
        self.buffers -= 1;
        self.inner.destroy_buffer(buffer);
    }
    fn destroy_texture(&mut self, texture: TextureId) {
        self.textures -= 1;
        self.inner.destroy_texture(texture);
    }
    fn destroy_shader(&mut self, shader: ShaderId) {
        self.inner.destroy_shader(shader);
    }
    fn destroy_sampler(&mut self, sampler: SamplerId) {
        self.inner.destroy_sampler(sampler);
    }
    fn destroy_pipeline(&mut self, pipeline: PipelineId) {
        self.inner.destroy_pipeline(pipeline);
    }
    fn begin_frame(&mut self, surface: SurfaceId) -> Result<FrameId, RenderError> {
        self.inner.begin_frame(surface)
    }
    fn submit(
        &mut self,
        frame: FrameId,
        stream: &CommandStream,
    ) -> Result<SubmitStats, RenderError> {
        self.inner.submit(frame, stream)
    }
    fn end_frame(&mut self, frame: FrameId) -> Result<(), RenderError> {
        self.inner.end_frame(frame)
    }
    fn read_back(&mut self, texture: TextureId, out: &mut [u8]) -> Result<(), RenderError> {
        self.inner.read_back(texture, out)
    }
}

#[test]
fn a_buffer_whose_write_fails_is_destroyed() {
    let mut device = Counting::new(true);
    let result = create_buffer(&mut device, BufferUsage::Vertex, &[1, 2, 3, 4]);
    assert!(result.is_err());
    assert_eq!(device.buffers, 0);
}

#[test]
fn a_texture_whose_write_fails_is_destroyed() {
    let mut device = Counting::new(true);
    let result = create_texture(&mut device, 2, &[0; 16]);
    assert!(result.is_err());
    assert_eq!(device.textures, 0);
}

#[test]
fn a_buffer_and_a_texture_that_are_written_stay() {
    let mut device = Counting::new(false);
    assert!(create_buffer(&mut device, BufferUsage::Index, &[1, 2]).is_ok());
    assert!(create_texture(&mut device, 2, &[0; 16]).is_ok());
    assert_eq!((device.buffers, device.textures), (1, 1));
}

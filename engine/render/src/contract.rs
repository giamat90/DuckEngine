//! The generic contract suite of the render port: one function takes the device under test, so the
//! Null device and every adapter run the same checks (design: `wiki/architecture/render-port-v0.md`
//! section 9). A device is accepted when the suite passes unchanged. Checks that need a rasteriser
//! (a triangle's pixels) are not here: the Null device cannot pass them, they belong to the image
//! test of the GPU adapters.

use crate::desc::{
    BufferDesc, BufferUsage, PassDesc, Rect, RenderTarget, ResourceState, SubmitStats, SurfaceDesc,
    TextureDesc, TextureFormat,
};
use crate::device::IRenderDevice;
use crate::error::RenderError;
use crate::ids::{SurfaceId, TextureId};
use crate::lit::{LIGHT_BLOCK_BYTES, OBJECT_BLOCK_BYTES, SLOT_LIGHT, SLOT_OBJECT};
use crate::stream::CommandStream;

const INVALID_HANDLE: Result<(), RenderError> = Err(RenderError::InvalidHandle);
const INVALID_DESC: Result<(), RenderError> = Err(RenderError::InvalidDescription);

/// Runs every check of the port contract against `device`. A device that draws asynchronously must
/// make `read_back` wait for the work submitted before it.
/// `surface` describes a surface the device
/// can create (for a GPU device, a real window token).
///
/// # Panics
/// When the device breaks the contract (this is test code).
pub fn render_device_contract(device: &mut dyn IRenderDevice, surface: SurfaceDesc) {
    caps_contract(device);
    buffer_contract(device);
    texture_contract(device);
    mip_level_contract(device);
    surface_contract(device, surface);
    clear_contract(device, surface);
    stream_rules_contract(device, surface);
    depth_contract(device, surface);
    lit_block_contract(device, surface);
    srgb_texture_contract(device, surface);
}

fn rgba(width: u32, height: u32) -> TextureDesc {
    TextureDesc {
        width,
        height,
        mip_count: 1,
        format: TextureFormat::Rgba8,
    }
}

fn make_texture(device: &mut dyn IRenderDevice, width: u32, height: u32) -> TextureId {
    let made = device.create_texture(rgba(width, height));
    assert!(
        made.is_ok(),
        "create_texture {width}x{height} failed: {made:?}"
    );
    made.unwrap_or_else(|_| unreachable!())
}

fn make_surface(device: &mut dyn IRenderDevice, desc: SurfaceDesc) -> SurfaceId {
    let made = device.create_surface(desc);
    assert!(made.is_ok(), "create_surface failed: {made:?}");
    made.unwrap_or_else(|_| unreachable!())
}

/// Submits `stream` in a fresh frame on `surface` and ends the frame.
fn submit_in_frame(
    device: &mut dyn IRenderDevice,
    surface: SurfaceId,
    stream: &CommandStream,
) -> Result<SubmitStats, RenderError> {
    let frame = device.begin_frame(surface)?;
    let result = device.submit(frame, stream);
    assert_eq!(device.end_frame(frame), Ok(()), "end_frame after submit");
    result
}

fn caps_contract(device: &dyn IRenderDevice) {
    let caps = device.caps();
    assert!(
        caps.max_texture_size >= 1,
        "max_texture_size must be at least 1"
    );
    assert!(
        caps.uniform_buffer_alignment >= 1,
        "uniform alignment must be at least 1"
    );
    assert!(
        caps.index_u16 || caps.index_u32,
        "a device must support some index type"
    );
    assert!(!caps.device_name.is_empty(), "the device must name itself");
}

fn buffer_contract(device: &mut dyn IRenderDevice) {
    let desc = BufferDesc {
        size: 16,
        usage: BufferUsage::Vertex,
    };
    let buffer = device.create_buffer(desc);
    assert!(buffer.is_ok(), "create_buffer failed: {buffer:?}");
    let buffer = buffer.unwrap_or_else(|_| unreachable!());
    assert_eq!(
        device.write_buffer(buffer, 0, &[0; 16]),
        Ok(()),
        "write the whole buffer"
    );
    assert_eq!(
        device.write_buffer(buffer, 8, &[0; 9]),
        INVALID_DESC,
        "write past the end"
    );
    let empty = BufferDesc {
        size: 0,
        usage: BufferUsage::Index,
    };
    assert_eq!(
        device.create_buffer(empty).map(|_| ()),
        INVALID_DESC,
        "zero-size buffer"
    );
    device.destroy_buffer(buffer);
    let reused = device.create_buffer(desc);
    assert!(
        reused.is_ok(),
        "create_buffer after destroy failed: {reused:?}"
    );
    assert_ne!(
        reused,
        Ok(buffer),
        "a reused slot must get a new generation"
    );
    assert_eq!(
        device.write_buffer(buffer, 0, &[0]),
        INVALID_HANDLE,
        "write to a destroyed buffer"
    );
    device.destroy_buffer(buffer);
    if let Ok(reused) = reused {
        device.destroy_buffer(reused);
    }
}

fn texture_contract(device: &mut dyn IRenderDevice) {
    let texture = make_texture(device, 4, 2);
    let whole = Rect {
        x: 0,
        y: 0,
        width: 4,
        height: 2,
    };
    let pixels: Vec<u8> = (0..32).collect();
    assert_eq!(
        device.write_texture(texture, whole, &pixels),
        Ok(()),
        "upload"
    );
    let mut out = vec![0; 32];
    assert_eq!(device.read_back(texture, &mut out), Ok(()), "read back");
    assert_eq!(out, pixels, "upload then read back must be equal");
    assert_eq!(
        device.write_texture(texture, whole, &pixels[..31]),
        INVALID_DESC,
        "short upload"
    );
    assert_eq!(
        device.read_back(texture, &mut out[..31]),
        INVALID_DESC,
        "short read-back buffer"
    );
    let outside = Rect {
        x: 3,
        y: 0,
        width: 2,
        height: 1,
    };
    assert_eq!(
        device.write_texture(texture, outside, &[0; 8]),
        INVALID_DESC,
        "region outside"
    );
    assert_eq!(
        device.create_texture(rgba(0, 4)).map(|_| ()),
        INVALID_DESC,
        "zero-width texture"
    );
    device.destroy_texture(texture);
    assert_eq!(
        device.read_back(texture, &mut out),
        INVALID_HANDLE,
        "read back a destroyed texture"
    );
    assert_eq!(
        device.write_texture(texture, whole, &pixels),
        INVALID_HANDLE,
        "write a destroyed texture"
    );
}

/// A 4x4 texture with three mip levels (4x4, 2x2, 1x1).
fn mip_texture(device: &mut dyn IRenderDevice) -> TextureId {
    let made = device.create_texture(TextureDesc {
        width: 4,
        height: 4,
        mip_count: 3,
        format: TextureFormat::Rgba8,
    });
    assert!(
        made.is_ok(),
        "create a texture with three mip levels: {made:?}"
    );
    made.unwrap_or_else(|_| unreachable!())
}

const LEVEL_0: Rect = Rect {
    x: 0,
    y: 0,
    width: 4,
    height: 4,
};
const LEVEL_1: Rect = Rect {
    x: 0,
    y: 0,
    width: 2,
    height: 2,
};
const LEVEL_2: Rect = Rect {
    x: 0,
    y: 0,
    width: 1,
    height: 1,
};

/// Card 8-35: a texture with a chain of mip levels takes its texels level by level. A write to
/// level 1 or 2 changes nothing of level 0 (`read_back` reads level 0), and a level written
/// through the level call reads back like one written through `write_texture`.
fn mip_level_contract(device: &mut dyn IRenderDevice) {
    let texture = mip_texture(device);
    let level0: Vec<u8> = (0..64).collect();
    assert_eq!(
        device.write_texture(texture, LEVEL_0, &level0),
        Ok(()),
        "level 0"
    );
    assert_eq!(
        device.write_texture_level(texture, 1, LEVEL_1, &[200; 16]),
        Ok(()),
        "level 1 is 2x2"
    );
    assert_eq!(
        device.write_texture_level(texture, 2, LEVEL_2, &[100; 4]),
        Ok(()),
        "level 2 is 1x1"
    );
    let mut out = vec![0; 64];
    assert_eq!(
        device.read_back(texture, &mut out),
        Ok(()),
        "read back level 0"
    );
    assert_eq!(
        out, level0,
        "a write to level 1 or 2 must not touch level 0"
    );
    let other: Vec<u8> = (100..164).collect();
    assert_eq!(
        device.write_texture_level(texture, 0, LEVEL_0, &other),
        Ok(()),
        "level 0 through the level call"
    );
    assert_eq!(
        device.read_back(texture, &mut out),
        Ok(()),
        "read back again"
    );
    assert_eq!(
        out, other,
        "level 0 through the level call reads back equal"
    );
    device.destroy_texture(texture);
    assert_eq!(
        device.write_texture_level(texture, 1, LEVEL_1, &[0; 16]),
        INVALID_HANDLE,
        "write a level of a destroyed texture"
    );
    mip_level_refusals(device);
    single_level_refusals(device);
}

/// A texture with one level has no level 1, and a huge level is refused, not wrapped.
fn single_level_refusals(device: &mut dyn IRenderDevice) {
    let made = device.create_texture(TextureDesc {
        width: 2,
        height: 2,
        mip_count: 1,
        format: TextureFormat::Rgba8,
    });
    assert!(made.is_ok(), "create a texture with one level: {made:?}");
    let texture = made.unwrap_or_else(|_| unreachable!());
    assert_eq!(
        device.write_texture_level(texture, 1, LEVEL_2, &[0; 4]),
        INVALID_DESC,
        "level 1 of a texture with one level"
    );
    assert_eq!(
        device.write_texture_level(texture, u32::MAX, LEVEL_2, &[0; 4]),
        INVALID_DESC,
        "the largest level number"
    );
    device.destroy_texture(texture);
}

/// The level, the region and the byte count of a level write are checked against the level.
fn mip_level_refusals(device: &mut dyn IRenderDevice) {
    let texture = mip_texture(device);
    assert_eq!(
        device.write_texture_level(texture, 3, LEVEL_2, &[0; 4]),
        INVALID_DESC,
        "a level beyond the chain"
    );
    assert_eq!(
        device.write_texture_level(texture, 1, LEVEL_0, &[0; 64]),
        INVALID_DESC,
        "a region of level 0 size in level 1"
    );
    assert_eq!(
        device.write_texture_level(texture, 1, LEVEL_1, &[0; 15]),
        INVALID_DESC,
        "a short upload to level 1"
    );
    let edge = Rect {
        x: 1,
        y: 1,
        width: 2,
        height: 1,
    };
    assert_eq!(
        device.write_texture_level(texture, 1, edge, &[0; 8]),
        INVALID_DESC,
        "a region leaving level 1"
    );
    device.destroy_texture(texture);
}

fn surface_contract(device: &mut dyn IRenderDevice, desc: SurfaceDesc) {
    let surface = make_surface(device, desc);
    assert_eq!(
        device.resize_surface(surface, desc.width, desc.height),
        Ok(()),
        "resize"
    );
    assert_eq!(
        device.resize_surface(surface, 0, desc.height),
        INVALID_DESC,
        "resize to zero"
    );
    let frame = device.begin_frame(surface);
    assert!(frame.is_ok(), "begin_frame failed: {frame:?}");
    let frame = frame.unwrap_or_else(|_| unreachable!());
    assert!(device.begin_frame(surface).is_err(), "one frame at a time");
    assert_eq!(device.end_frame(frame), Ok(()), "end_frame");
    assert_eq!(device.end_frame(frame), INVALID_HANDLE, "a frame ends once");
    device.destroy_surface(surface);
    assert_eq!(
        device.begin_frame(surface).map(|_| ()),
        INVALID_HANDLE,
        "frame on a destroyed surface"
    );
    assert_eq!(
        device.resize_surface(surface, 4, 4),
        INVALID_HANDLE,
        "resize a destroyed surface"
    );
}

fn clear_contract(device: &mut dyn IRenderDevice, desc: SurfaceDesc) {
    let surface = make_surface(device, desc);
    let target = make_texture(device, 4, 4);
    for (color, texel) in [
        ([1.0, 0.0, 0.0, 1.0], [255, 0, 0, 255]),
        ([0.0, 1.0, 0.0, 1.0], [0, 255, 0, 255]),
    ] {
        let mut stream = CommandStream::new();
        let pass = PassDesc {
            target: RenderTarget::Texture(target),
            clear_color: Some(color),
            clear_depth: None,
            depth: None,
        };
        stream.begin_pass(pass);
        stream.end_pass();
        assert_eq!(
            submit_in_frame(device, surface, &stream).map(|stats| stats.draws),
            Ok(0),
            "clear pass"
        );
        let mut out = vec![0; 64];
        assert_eq!(
            device.read_back(target, &mut out),
            Ok(()),
            "read back the cleared texture"
        );
        assert!(
            out.chunks_exact(4).all(|px| px == texel),
            "every texel must be {texel:?}, got {out:?}"
        );
    }
    let mut rejected = CommandStream::new();
    let blue = [0.0, 0.0, 1.0, 1.0];
    rejected.begin_pass(PassDesc {
        target: RenderTarget::Texture(target),
        clear_color: Some(blue),
        clear_depth: None,
        depth: None,
    });
    let result = submit_in_frame(device, surface, &rejected);
    assert_eq!(result.map(|_| ()), INVALID_DESC, "unclosed clear pass");
    let mut out = vec![0; 64];
    assert_eq!(
        device.read_back(target, &mut out),
        Ok(()),
        "read back after a rejected stream"
    );
    assert!(
        out.chunks_exact(4).all(|px| px == [0, 255, 0, 255]),
        "a rejected stream must change nothing"
    );
    device.destroy_texture(target);
    device.destroy_surface(surface);
}

fn depth_texture(device: &mut dyn IRenderDevice, size: u32) -> TextureId {
    let made = device.create_texture(TextureDesc {
        width: size,
        height: size,
        mip_count: 1,
        format: TextureFormat::Depth32F,
    });
    assert!(made.is_ok(), "create a depth texture failed: {made:?}");
    made.unwrap_or_else(|_| unreachable!())
}

fn depth_pass(colour: TextureId, depth: TextureId) -> CommandStream {
    let mut stream = CommandStream::new();
    stream.begin_pass(PassDesc {
        target: RenderTarget::Texture(colour),
        clear_color: Some([0.0, 0.0, 0.0, 1.0]),
        clear_depth: Some(1.0),
        depth: Some(depth),
    });
    stream.end_pass();
    stream
}

/// A pass may carry a depth attachment of the colour size; a wrong one is refused, and the
/// depth states of a barrier belong to depth textures (port revision of card 6-2).
fn depth_contract(device: &mut dyn IRenderDevice, desc: SurfaceDesc) {
    let surface = make_surface(device, desc);
    let colour = make_texture(device, 4, 4);
    let depth = depth_texture(device, 4);
    let small = depth_texture(device, 2);
    let stale = depth_texture(device, 4);
    device.destroy_texture(stale);
    let result = submit_in_frame(device, surface, &depth_pass(colour, depth));
    assert_eq!(result.map(|_| ()), Ok(()), "a pass with a depth attachment");
    let result = submit_in_frame(device, surface, &depth_pass(colour, small));
    assert_eq!(result.map(|_| ()), INVALID_DESC, "depth of another size");
    let result = submit_in_frame(device, surface, &depth_pass(colour, colour));
    assert_eq!(
        result.map(|_| ()),
        INVALID_DESC,
        "a colour texture as depth"
    );
    let result = submit_in_frame(device, surface, &depth_pass(colour, stale));
    assert_eq!(
        result.map(|_| ()),
        INVALID_HANDLE,
        "a destroyed depth texture"
    );
    for (name, target, to, expected) in [
        (
            "depth state on depth",
            depth,
            ResourceState::DepthTarget,
            Ok(()),
        ),
        (
            "depth state on colour",
            colour,
            ResourceState::DepthTarget,
            INVALID_DESC,
        ),
        (
            "colour state on depth",
            depth,
            ResourceState::ColorTarget,
            INVALID_DESC,
        ),
    ] {
        let mut stream = CommandStream::new();
        stream.barrier(RenderTarget::Texture(target), ResourceState::Undefined, to);
        let result = submit_in_frame(device, surface, &stream);
        assert_eq!(result.map(|_| ()), expected, "barrier: {name}");
    }
    device.destroy_texture(small);
    device.destroy_texture(depth);
    device.destroy_texture(colour);
    device.destroy_surface(surface);
}

/// What the lit mesh frontend asks of the port (card 8-9): two uniform buffers of the sizes of
/// its blocks, each written whole and refused one byte over, bound to two slots in one pass.
fn lit_block_contract(device: &mut dyn IRenderDevice, desc: SurfaceDesc) {
    let surface = make_surface(device, desc);
    let sizes = [
        (SLOT_OBJECT, OBJECT_BLOCK_BYTES),
        (SLOT_LIGHT, LIGHT_BLOCK_BYTES),
    ];
    let mut pass = CommandStream::new();
    pass.begin_pass(PassDesc {
        target: RenderTarget::Backbuffer,
        clear_color: None,
        clear_depth: None,
        depth: None,
    });
    let mut buffers = Vec::new();
    for (slot, size) in sizes {
        let size = u32::try_from(size).unwrap_or(u32::MAX);
        let made = device.create_buffer(BufferDesc {
            size,
            usage: BufferUsage::Uniform,
        });
        assert!(
            made.is_ok(),
            "uniform buffer of the lit object block: {made:?}"
        );
        let buffer = made.unwrap_or_else(|_| unreachable!());
        let whole = vec![0u8; size as usize];
        assert_eq!(
            device.write_buffer(buffer, 0, &whole),
            Ok(()),
            "write a whole block"
        );
        let over = vec![0u8; size as usize + 1];
        assert_eq!(
            device.write_buffer(buffer, 0, &over),
            INVALID_DESC,
            "write a block plus one byte"
        );
        pass.bind_uniforms(slot, buffer);
        buffers.push(buffer);
    }
    pass.end_pass();
    let result = submit_in_frame(device, surface, &pass);
    assert_eq!(result.map(|_| ()), Ok(()), "two uniform slots in one pass");
    for buffer in buffers {
        device.destroy_buffer(buffer);
    }
    device.destroy_surface(surface);
}

fn stream_rules_contract(device: &mut dyn IRenderDevice, desc: SurfaceDesc) {
    let surface = make_surface(device, desc);
    let backbuffer = PassDesc {
        target: RenderTarget::Backbuffer,
        clear_color: None,
        clear_depth: None,
        depth: None,
    };
    let mut unclosed = CommandStream::new();
    unclosed.begin_pass(backbuffer);
    let mut end_alone = CommandStream::new();
    end_alone.end_pass();
    let mut no_pipeline = CommandStream::new();
    no_pipeline.begin_pass(backbuffer);
    no_pipeline.draw(3, 1);
    no_pipeline.end_pass();
    for (name, stream) in [
        ("unclosed pass", &unclosed),
        ("end without begin", &end_alone),
        ("draw without pipeline", &no_pipeline),
    ] {
        let result = submit_in_frame(device, surface, stream);
        assert_eq!(result.map(|_| ()), INVALID_DESC, "{name}");
    }
    let buffer = device.create_buffer(BufferDesc {
        size: 16,
        usage: BufferUsage::Uniform,
    });
    assert!(buffer.is_ok(), "create_buffer failed: {buffer:?}");
    let buffer = buffer.unwrap_or_else(|_| unreachable!());
    let mut bad_slot = CommandStream::new();
    bad_slot.begin_pass(backbuffer);
    bad_slot.bind_uniforms(u32::MAX, buffer);
    bad_slot.end_pass();
    assert_eq!(
        submit_in_frame(device, surface, &bad_slot).map(|_| ()),
        INVALID_DESC,
        "uniform slot out of range"
    );
    device.destroy_buffer(buffer);
    let mut stale = CommandStream::new();
    stale.begin_pass(backbuffer);
    stale.bind_uniforms(0, buffer);
    stale.end_pass();
    assert_eq!(
        submit_in_frame(device, surface, &stale).map(|_| ()),
        INVALID_HANDLE,
        "stale buffer in a stream"
    );
    let frame = device.begin_frame(surface);
    assert!(frame.is_ok(), "begin_frame failed: {frame:?}");
    let frame = frame.unwrap_or_else(|_| unreachable!());
    assert_eq!(device.end_frame(frame), Ok(()));
    assert_eq!(
        device.submit(frame, &CommandStream::new()).map(|_| ()),
        INVALID_HANDLE,
        "submit to an ended frame"
    );
    device.destroy_surface(surface);
}

/// An sRGB texture (card 9-25) is a sampled texture: its bytes are sRGB codes, kept and read back
/// exactly as written (a texel is never converted on upload or read-back), at every mip level; it
/// cannot be drawn into, because writing to it would encode on some devices and not on others.
/// What a shader reads from it (the linear value) needs a rasteriser: the image tests of the GPU
/// adapters check that.
fn srgb_texture_contract(device: &mut dyn IRenderDevice, surface: SurfaceDesc) {
    let desc = TextureDesc {
        width: 2,
        height: 2,
        mip_count: 2,
        format: TextureFormat::Rgba8Srgb,
    };
    let made = device.create_texture(desc);
    assert!(made.is_ok(), "create an sRGB texture: {made:?}");
    let texture = made.unwrap_or_else(|_| unreachable!());
    let whole = Rect {
        x: 0,
        y: 0,
        width: 2,
        height: 2,
    };
    let codes: Vec<u8> = vec![
        0, 1, 127, 255, 128, 129, 200, 255, 10, 20, 30, 255, 250, 251, 252, 253,
    ];
    assert_eq!(
        device.write_texture(texture, whole, &codes),
        Ok(()),
        "upload"
    );
    let mut out = vec![0; 16];
    assert_eq!(device.read_back(texture, &mut out), Ok(()), "read back");
    assert_eq!(out, codes, "sRGB codes must come back as written");
    let one = Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    assert_eq!(
        device.write_texture_level(texture, 1, one, &[90, 91, 92, 255]),
        Ok(()),
        "level 1 of an sRGB texture"
    );
    assert_eq!(
        device.read_back(texture, &mut out),
        Ok(()),
        "read back again"
    );
    assert_eq!(out, codes, "a level 1 write leaves level 0 alone");
    let into = make_surface(device, surface);
    let mut draw = CommandStream::new();
    draw.begin_pass(PassDesc {
        target: RenderTarget::Texture(texture),
        clear_color: Some([1.0, 0.0, 0.0, 1.0]),
        clear_depth: None,
        depth: None,
    });
    draw.end_pass();
    assert_eq!(
        submit_in_frame(device, into, &draw).map(|_| ()),
        INVALID_DESC,
        "an sRGB texture is not a render target"
    );
    device.destroy_surface(into);
    device.destroy_texture(texture);
}

#[cfg(test)]
mod tests;

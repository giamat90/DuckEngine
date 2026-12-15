//! Card 9-181 (S8d): the map files. A real map is a `dtex` made by `tools/imagery`; the game reads
//! `<dir>/<body>.dtex` for the Earth, the Moon and Mars, uses the file when it is good and keeps
//! the test picture when it is missing or bad. Nothing here needs a real image: the files are made
//! in a temporary folder.

use app_sandbox3d::renderer::LIT_GLSL;
use app_space_courier::app::{Job, run_null_job};
use app_space_courier::bodies::Body;
use app_space_courier::cli::{Args, ArgsError, USAGE};
use app_space_courier::imagery::{EAST_MARK, MAX_MAP_BYTES, Texels, graticule, read_map};
use app_space_courier::session::{Session, Source};
use assets::dshd::Program;
use assets::dtex::{TextureSpec, encode_into, encoded_len};
use render::desc::SurfaceDesc;
use render::device::IRenderDevice;
use render::mips::{level_count, mip_chain};
use render::null::NullDevice;
use std::fmt::Debug;
use std::path::{Path, PathBuf};

const VIEW: (u32, u32) = (800, 450);

fn ok<T, E: Debug>(result: Result<T, E>) -> Result<T, String> {
    result.map_err(|e| format!("{e:?}"))
}

/// The bytes of a `dtex` of `texels` with its whole chain of mip levels, as `assetc` writes it.
fn dtex_bytes(texels: &Texels, srgb: bool) -> Result<Vec<u8>, String> {
    let chain = mip_chain(texels.rgba(), texels.width(), texels.height()).ok_or("no chain")?;
    let levels: Vec<&[u8]> = chain.iter().map(Vec::as_slice).collect();
    let spec = TextureSpec {
        width: texels.width(),
        height: texels.height(),
        srgb,
    };
    let count = level_count(texels.width(), texels.height());
    let mut out = vec![0; ok(encoded_len(spec, count))?];
    let written = ok(encode_into(&mut out, spec, &levels))?;
    out.truncate(written);
    Ok(out)
}

fn folder() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!(
        "maps-files-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    ));
    ok(std::fs::create_dir_all(&dir))?;
    Ok(dir)
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    ok(std::fs::write(dir.join(name), bytes))
}

fn session(device: &mut NullDevice) -> Result<Session, String> {
    let surface = ok(device.create_surface(SurfaceDesc {
        native_token: 1,
        width: VIEW.0,
        height: VIEW.1,
    }))?;
    let program = ok(Program::parse(LIT_GLSL))?;
    ok(Session::new(
        device,
        &program,
        (surface, VIEW),
        Source::Delivery,
    ))
}

// ---- reading a file ----

#[test]
fn a_missing_file_is_nothing_not_an_error() -> Result<(), String> {
    let dir = folder()?;
    assert!(read_map(&dir, Body::Moon).is_none());
    Ok(())
}

#[test]
fn a_good_file_gives_the_picture_it_was_made_from() -> Result<(), String> {
    let dir = folder()?;
    let map = graticule([0.5, 0.5, 0.5, 1.0]);
    write(&dir, "moon.dtex", &dtex_bytes(&map, true)?)?;
    let read = ok(read_map(&dir, Body::Moon).ok_or("no file read")?)?;
    assert_eq!(read, map);
    // The marks the orientation tests look for are still where they were.
    assert_eq!(read.texel(map.width() * 3 / 4, map.height() / 4), EAST_MARK);
    Ok(())
}

#[test]
fn the_file_is_named_after_the_body_in_lower_case() -> Result<(), String> {
    let dir = folder()?;
    let map = graticule([0.5, 0.5, 0.5, 1.0]);
    write(&dir, "mars.dtex", &dtex_bytes(&map, true)?)?;
    assert!(read_map(&dir, Body::Mars).is_some());
    assert!(read_map(&dir, Body::Moon).is_none());
    assert!(read_map(&dir, Body::Earth).is_none());
    Ok(())
}

#[test]
fn a_file_that_is_not_a_dtex_is_an_error() -> Result<(), String> {
    let dir = folder()?;
    write(&dir, "moon.dtex", b"this is not a texture at all")?;
    assert!(read_map(&dir, Body::Moon).ok_or("nothing")?.is_err());
    write(&dir, "moon.dtex", b"")?;
    assert!(read_map(&dir, Body::Moon).ok_or("nothing")?.is_err());
    Ok(())
}

#[test]
fn a_truncated_file_is_an_error() -> Result<(), String> {
    let dir = folder()?;
    let bytes = dtex_bytes(&graticule([0.5, 0.5, 0.5, 1.0]), true)?;
    write(&dir, "moon.dtex", &bytes[..bytes.len() / 2])?;
    assert!(read_map(&dir, Body::Moon).ok_or("nothing")?.is_err());
    Ok(())
}

#[test]
fn a_file_larger_than_the_limit_is_refused_without_being_read() -> Result<(), String> {
    let dir = folder()?;
    let file = ok(std::fs::File::create(dir.join("moon.dtex")))?;
    ok(file.set_len(MAX_MAP_BYTES + 1))?;
    let refused = read_map(&dir, Body::Moon).ok_or("nothing")?;
    // Not just "not a dtex" (a file of zeros is that too): the limit itself is what refuses it.
    let reason = format!("{:?}", refused.err().ok_or("accepted")?);
    assert!(reason.contains("limit"), "{reason}");
    Ok(())
}

#[test]
fn a_picture_wider_than_the_texture_limit_is_refused() -> Result<(), String> {
    let dir = folder()?;
    let wide = ok(Texels::from_rgba(4097, 1, vec![0; 4097 * 4]).ok_or("no picture"))?;
    write(&dir, "moon.dtex", &dtex_bytes(&wide, true)?)?;
    assert!(read_map(&dir, Body::Moon).ok_or("nothing")?.is_err());
    Ok(())
}

#[test]
fn a_folder_with_the_name_of_the_file_is_an_error_not_a_panic() -> Result<(), String> {
    let dir = folder()?;
    ok(std::fs::create_dir(dir.join("moon.dtex")))?;
    assert!(read_map(&dir, Body::Moon).ok_or("nothing")?.is_err());
    Ok(())
}

// ---- the session ----

#[test]
fn a_good_file_replaces_the_test_picture_of_that_body_only() -> Result<(), String> {
    let dir = folder()?;
    write(
        &dir,
        "moon.dtex",
        &dtex_bytes(&graticule([0.4, 0.4, 0.4, 1.0]), true)?,
    )?;
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    let before: Vec<_> = Body::ALL
        .into_iter()
        .map(|b| session.view().map_texture(b))
        .collect();
    let report = session.load_maps(&mut device, &dir);
    assert_eq!(report.loaded, vec![Body::Moon]);
    assert!(report.problems.is_empty());
    for (body, was) in Body::ALL.into_iter().zip(before) {
        let now = session.view().map_texture(body);
        if body == Body::Moon {
            assert_ne!(now, was, "the Moon has a new texture");
            assert!(now.is_some());
        } else {
            assert_eq!(now, was, "{body:?} keeps its picture");
        }
    }
    Ok(())
}

#[test]
fn a_bad_file_is_reported_and_the_test_picture_stays() -> Result<(), String> {
    let dir = folder()?;
    write(&dir, "mars.dtex", b"garbage")?;
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    let before = session.view().map_texture(Body::Mars);
    let report = session.load_maps(&mut device, &dir);
    assert!(report.loaded.is_empty());
    assert_eq!(report.problems.len(), 1);
    assert_eq!(report.problems[0].0, Body::Mars);
    assert_eq!(session.view().map_texture(Body::Mars), before);
    Ok(())
}

#[test]
fn no_folder_at_all_changes_nothing() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    let before: Vec<_> = Body::ALL
        .into_iter()
        .map(|b| session.view().map_texture(b))
        .collect();
    let report = session.load_maps(&mut device, Path::new("no/such/folder/for/maps"));
    assert!(report.loaded.is_empty() && report.problems.is_empty());
    let after: Vec<_> = Body::ALL
        .into_iter()
        .map(|b| session.view().map_texture(b))
        .collect();
    assert_eq!(before, after);
    Ok(())
}

#[test]
fn the_old_picture_is_given_back_to_the_device() -> Result<(), String> {
    let dir = folder()?;
    write(
        &dir,
        "moon.dtex",
        &dtex_bytes(&graticule([0.4, 0.4, 0.4, 1.0]), true)?,
    )?;
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    let old = session.view().map_texture(Body::Moon).ok_or("no map")?;
    let _ = session.load_maps(&mut device, &dir);
    // The old handle no longer names a live texture: writing to it is an error.
    let area = render::desc::Rect {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    };
    assert!(
        device
            .write_texture_level(old, 0, area, &[0, 0, 0, 255])
            .is_err()
    );
    Ok(())
}

// ---- the command line ----

fn args(list: &[&str]) -> Result<Args, ArgsError> {
    Args::parse(list.iter().map(|s| (*s).to_owned()))
}

#[test]
fn maps_names_a_folder_and_needs_a_value() -> Result<(), String> {
    assert_eq!(ok(args(&[]))?.maps, None);
    assert_eq!(
        ok(args(&["--maps", "some/dir"]))?.maps,
        Some(PathBuf::from("some/dir"))
    );
    assert_eq!(args(&["--maps"]), Err(ArgsError::MissingPath("--maps")));
    assert!(USAGE.contains("--maps"));
    Ok(())
}

#[test]
fn the_texture_on_the_device_is_the_picture_turned_for_the_sphere() -> Result<(), String> {
    let dir = folder()?;
    let map = graticule([0.4, 0.4, 0.4, 1.0]);
    write(&dir, "moon.dtex", &dtex_bytes(&map, true)?)?;
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    let _ = session.load_maps(&mut device, &dir);
    let texture = session.view().map_texture(Body::Moon).ok_or("no map")?;
    let want = map.for_sphere();
    let mut got = vec![0; want.rgba().len()];
    ok(device.read_back(texture, &mut got))?;
    assert_eq!(
        got,
        want.rgba(),
        "the device holds the turned picture, not the map"
    );
    assert_ne!(got, map.rgba(), "the turn changes something");
    Ok(())
}

#[test]
fn a_picture_taller_than_the_texture_limit_is_refused() -> Result<(), String> {
    let dir = folder()?;
    let tall = ok(Texels::from_rgba(1, 4097, vec![0; 4097 * 4]).ok_or("no picture"))?;
    write(&dir, "moon.dtex", &dtex_bytes(&tall, true)?)?;
    assert!(read_map(&dir, Body::Moon).ok_or("nothing")?.is_err());
    Ok(())
}

#[test]
fn the_srgb_flag_of_the_file_changes_nothing_in_the_picture() -> Result<(), String> {
    let dir = folder()?;
    let map = graticule([0.5, 0.5, 0.5, 1.0]);
    write(&dir, "moon.dtex", &dtex_bytes(&map, false)?)?;
    assert_eq!(ok(read_map(&dir, Body::Moon).ok_or("nothing")?)?, map);
    Ok(())
}

#[test]
fn one_good_and_one_bad_file_in_the_same_folder_are_told_apart() -> Result<(), String> {
    let dir = folder()?;
    write(
        &dir,
        "moon.dtex",
        &dtex_bytes(&graticule([0.4, 0.4, 0.4, 1.0]), true)?,
    )?;
    write(&dir, "mars.dtex", b"garbage")?;
    let mut device = NullDevice::with_capacity(1024);
    let mut session = session(&mut device)?;
    let report = session.load_maps(&mut device, &dir);
    assert_eq!(report.loaded, vec![Body::Moon]);
    assert_eq!(report.problems.len(), 1);
    assert_eq!(report.problems[0].0, Body::Mars);
    // The text says what is wrong in words, not as a debug dump of an error value.
    assert!(
        !report.problems[0].1.contains("Render("),
        "{}",
        report.problems[0].1
    );
    assert!(report.problems[0].1.contains("map file refused"));
    Ok(())
}

#[test]
fn a_run_on_the_null_device_never_reads_the_files() -> Result<(), String> {
    let dir = folder()?;
    write(
        &dir,
        "moon.dtex",
        &dtex_bytes(&graticule([0.4, 0.4, 0.4, 1.0]), true)?,
    )?;
    let plain = Job {
        demo: true,
        ..Job::default()
    };
    let with_folder = Job {
        maps: Some(dir),
        ..plain.clone()
    };
    let a = ok(run_null_job(Some(30), &plain))?;
    let b = ok(run_null_job(Some(30), &with_folder))?;
    assert_eq!(a.state_hash, b.state_hash);
    Ok(())
}

#[test]
fn a_map_is_an_srgb_texture_so_it_cannot_be_drawn_into() -> Result<(), String> {
    let mut device = NullDevice::with_capacity(1024);
    let texture = ok(app_space_courier::imagery::upload(
        &mut device,
        &graticule([0.4, 0.4, 0.4, 1.0]),
    ))?;
    let surface = ok(device.create_surface(SurfaceDesc {
        native_token: 2,
        width: 16,
        height: 16,
    }))?;
    let mut stream = render::stream::CommandStream::new();
    stream.begin_pass(render::desc::PassDesc {
        target: render::desc::RenderTarget::Texture(texture),
        clear_color: Some([0.0; 4]),
        clear_depth: None,
        depth: None,
    });
    stream.end_pass();
    let frame = ok(device.begin_frame(surface))?;
    // Only an sRGB texture is refused as a target, and the refusal is the proof of the format.
    assert_eq!(
        device.submit(frame, &stream).map(|_| ()),
        Err(render::error::RenderError::InvalidDescription)
    );
    Ok(())
}

#[test]
fn the_chain_of_a_map_is_averaged_in_linear_light_so_a_far_body_is_not_too_dark()
-> Result<(), String> {
    // A checker of black and white codes: the one texel at the end is half the light of white,
    // code 188; the mean of the codes (127 or 128) is what 9-25 left and is too dark.
    let texels = Texels::from_rgba(
        2,
        2,
        [
            0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255,
        ]
        .to_vec(),
    )
    .ok_or("texels")?;
    let chain = app_space_courier::imagery::map_chain(&texels).ok_or("no chain")?;
    assert_eq!(chain.len(), 2);
    assert_eq!(chain.first().map(Vec::as_slice), Some(texels.rgba()));
    assert_eq!(
        chain.last().map(Vec::as_slice),
        Some(&[188, 188, 188, 255][..])
    );
    Ok(())
}

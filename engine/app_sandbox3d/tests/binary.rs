//! The built program: a bad command line is refused on any machine; the headless run (`--null`)
//! needs no window and no GPU and exits 0 with the same state hash every time; a run in a window
//! needs GLFW, a display and an OpenGL 4.5 driver (`--vulkan`: a Vulkan 1.3 driver). Without them it exits
//! with code 3 and the test reports `not run`; `DUCK_REQUIRE_GL=1` (OpenGL window), `DUCK_REQUIRE_VK=1`
//! (Vulkan window) or `DUCK_REQUIRE_GLFW=1` (both) makes that a failure.

use std::path::PathBuf;
use std::process::{Command, Output};

const EXIT_FAILED: i32 = 1;

const EXIT_USAGE: i32 = 2;
const EXIT_NO_DEVICE: i32 = 3;

fn run(args: &[&str]) -> Output {
    let program = env!("CARGO_BIN_EXE_app_sandbox3d");
    let output = Command::new(program).args(args).output();
    assert!(output.is_ok(), "{output:?}");
    output.unwrap_or_else(|_| unreachable!())
}

fn required(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| !value.is_empty() && value != "0")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
fn a_bad_command_line_exits_two_with_the_usage_of_this_program() {
    for bad in [
        &["--frames", "0"][..],
        &["--nope"][..],
        &["--null"][..],
        &["--vulkan", "--null", "--frames", "3"][..],
        &["--scene", "pyramid"][..],
        &["--model", "a.dmesh"][..],
        &["--hull", "a.hull"][..],
    ] {
        let output = run(bad);
        assert_eq!(output.status.code(), Some(EXIT_USAGE), "{bad:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("usage: app_sandbox3d"), "{stderr}");
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn the_headless_run_draws_every_frame_and_exits_zero_with_a_stable_hash() {
    let first = run(&["--null", "--frames", "200"]);
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    let line = stdout(&first);
    assert!(line.starts_with("drew 200 frames, state hash "), "{line}");
    assert_eq!(stdout(&run(&["--null", "--frames", "200"])), line);
    assert_ne!(stdout(&run(&["--null", "--frames", "201"])), line);
}

#[test]
fn three_frames_are_drawn_in_a_window_where_a_device_exists() {
    let output = run(&["--frames", "3"]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    match output.status.code() {
        Some(0) => assert!(stdout.starts_with("drew 3 frames"), "{stdout} {stderr}"),
        Some(EXIT_NO_DEVICE) => {
            assert!(stderr.starts_with("not run: device not set up"), "{stderr}");
            let strict = required("DUCK_REQUIRE_GL") || required("DUCK_REQUIRE_GLFW");
            assert!(!strict, "a device is required here: {stderr}");
            eprintln!("not run: {stderr}");
        }
        other => panic!("exit {other:?}: {stdout} {stderr}"),
    }
}

#[test]
fn three_frames_are_drawn_in_a_vulkan_window_where_a_device_exists() {
    let output = run(&["--vulkan", "--frames", "3"]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    match output.status.code() {
        Some(0) => assert!(stdout.starts_with("drew 3 frames"), "{stdout} {stderr}"),
        Some(EXIT_NO_DEVICE) => {
            assert!(stderr.starts_with("not run: device not set up"), "{stderr}");
            let strict = required("DUCK_REQUIRE_VK") || required("DUCK_REQUIRE_GLFW");
            assert!(!strict, "a device is required here: {stderr}");
            eprintln!("not run: {stderr}");
        }
        other => panic!("exit {other:?}: {stdout} {stderr}"),
    }
}

/// A folder of this test's own files, empty at the start.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("duck-9-47-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    dir
}

/// The 12 triangles of an indexed box of 8 corners.
const BOX_TRIANGLES: [u32; 36] = [
    0, 1, 3, 0, 3, 2, 4, 6, 7, 4, 7, 5, 0, 4, 5, 0, 5, 1, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6, 4, 1, 5,
    7, 1, 7, 3,
];

/// The corner `k` of a unit box, moved by `shift` along x.
fn corner(k: u32, shift: f32) -> [f32; 3] {
    let side = |bit: u32| if (k >> bit) & 1 == 1 { 0.5 } else { -0.5 };
    [side(0) + shift, side(1), side(2)]
}

/// A `dmesh` of a unit box and a hull file of the same box moved by `shift` along x: with no shift
/// they belong together (card 9-56), with one they do not.
fn write_box_model_shifted(dir: &std::path::Path, shift: f32) -> (PathBuf, PathBuf) {
    use assets::dmesh::{IndexType, Vertex, encode_into, encoded_len};
    let vertices: Vec<Vertex> = (0..8)
        .map(|k| Vertex {
            position: corner(k, 0.0),
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
        })
        .collect();
    let len = encoded_len(8, BOX_TRIANGLES.len(), IndexType::U16).unwrap_or(0);
    let mut bytes = vec![0_u8; len];
    assert!(encode_into(&mut bytes, &vertices, &BOX_TRIANGLES, IndexType::U16).is_ok());
    let (mesh, hull) = (dir.join("m.dmesh"), dir.join("m.hull"));
    assert!(std::fs::write(&mesh, bytes).is_ok());
    let corners = (0..8)
        .map(|k| {
            let [x, y, z] = corner(k, shift);
            format!("v {x} {y} {z}")
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        );
    assert!(std::fs::write(&hull, corners).is_ok());
    (mesh, hull)
}

/// A `dmesh` of a unit box and the hull file of the same box.
fn write_box_model(dir: &std::path::Path) -> (PathBuf, PathBuf) {
    write_box_model_shifted(dir, 0.0)
}

fn path(p: &std::path::Path) -> &str {
    p.to_str().unwrap_or_default()
}

#[test]
fn a_hull_that_does_not_belong_to_the_mesh_exits_one_before_any_window() {
    // Card 9-56: the same box a metre away along x.
    let dir = scratch("mismatch");
    let (mesh, hull) = write_box_model_shifted(&dir, 1.0);
    let output = run(&[
        "--null",
        "--frames",
        "2",
        "--model",
        path(&mesh),
        "--hull",
        path(&hull),
    ]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("does not belong to the mesh"), "{stderr}");
    assert!(stderr.contains("x axis"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_model_is_dropped_by_the_headless_run_and_changes_the_hash() {
    let dir = scratch("good");
    let (mesh, hull) = write_box_model(&dir);
    let plain = stdout(&run(&["--null", "--frames", "900"]));
    let with = run(&[
        "--null",
        "--frames",
        "900",
        "--model",
        path(&mesh),
        "--hull",
        path(&hull),
    ]);
    assert_eq!(with.status.code(), Some(0), "{with:?}");
    let line = stdout(&with);
    assert!(line.starts_with("drew 900 frames, state hash "), "{line}");
    assert_ne!(line, plain, "the stream drops the model too");
    let again = run(&[
        "--null",
        "--frames",
        "900",
        "--model",
        path(&mesh),
        "--hull",
        path(&hull),
    ]);
    assert_eq!(stdout(&again), line);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_model_that_cannot_be_read_exits_one_naming_the_file_before_any_window() {
    let dir = scratch("bad");
    let (mesh, hull) = write_box_model(&dir);
    let missing = dir.join("nothing.hull");
    let junk = dir.join("junk.dmesh");
    let flat = dir.join("flat.hull");
    let binary = dir.join("binary.hull");
    assert!(std::fs::write(&junk, b"not a mesh").is_ok());
    assert!(std::fs::write(&flat, "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\n").is_ok());
    assert!(std::fs::write(&binary, [0xff_u8, 0xfe, 0x00]).is_ok());
    let cases: [(&PathBuf, &PathBuf, &PathBuf); 5] = [
        (&mesh, &missing, &missing),
        (&junk, &hull, &junk),
        (&mesh, &flat, &flat),
        (&mesh, &binary, &binary),
        (&dir, &hull, &dir),
    ];
    for (mesh, hull, named) in cases {
        let output = run(&[
            "--null",
            "--frames",
            "3",
            "--model",
            path(mesh),
            "--hull",
            path(hull),
        ]);
        assert_eq!(output.status.code(), Some(EXIT_FAILED), "{mesh:?} {hull:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(path(named)), "{stderr}");
        assert!(output.stdout.is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

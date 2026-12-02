//! The built program: a bad command line is refused on any machine; a real run needs GLFW, a
//! display and a driver. Without them it exits with code 3 and the test reports `not run`;
//! `DUCK_REQUIRE_GL`, `DUCK_REQUIRE_VK` or `DUCK_REQUIRE_GLFW` make that a failure. On the Vulkan
//! device a validation message fails the run (exit 1).

mod support;

use std::process::{Command, Output};

const EXIT_USAGE: i32 = 2;
const EXIT_NO_DEVICE: i32 = 3;

fn run(args: &[&str]) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_app_mesh_sample"))
        .args(args)
        .output();
    assert!(output.is_ok(), "{output:?}");
    output.unwrap_or_else(|_| unreachable!())
}

fn required(name: &str) -> bool {
    std::env::var(name).is_ok_and(|value| !value.is_empty() && value != "0")
}

#[test]
fn a_bad_frame_count_exits_two_with_the_usage() {
    let output = run(&["--frames", "0"]);
    assert_eq!(output.status.code(), Some(EXIT_USAGE));
    assert!(output.stdout.is_empty());
}

#[test]
fn a_refused_shared_argument_prints_the_usage_that_names_mesh() {
    let output = run(&["--frames", "0"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--mesh FILE.dmesh"), "{stderr}");
}

#[test]
fn an_unknown_backend_exits_two() {
    let output = run(&["--backend", "metal"]);
    assert_eq!(output.status.code(), Some(EXIT_USAGE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--backend gl|vulkan"), "{stderr}");
}

fn three_frames(backend: &str, need: &str) {
    let output = run(&["--frames", "3", "--backend", backend]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    match output.status.code() {
        Some(0) => assert_eq!(stdout.trim(), "drew 3 frames", "{stderr}"),
        Some(EXIT_NO_DEVICE) => {
            assert!(
                !required(need) && !required("DUCK_REQUIRE_GLFW"),
                "a {backend} device is required here but is not set up: {stderr}"
            );
            assert!(
                stderr.starts_with("not run: device not set up ("),
                "{stderr}"
            );
            eprintln!("{}", stderr.trim());
        }
        other => panic!("exit code {other:?}: {stdout} {stderr}"),
    }
}

#[test]
fn three_frames_are_drawn_on_gl_where_a_device_exists() {
    three_frames("gl", "DUCK_REQUIRE_GL");
}

#[test]
fn three_frames_are_drawn_on_vulkan_where_a_device_exists() {
    three_frames("vulkan", "DUCK_REQUIRE_VK");
}

const EXIT_FAILED: i32 = 1;

/// A file in the temp folder, removed when dropped.
struct TempFile(std::path::PathBuf);

impl TempFile {
    fn with(name: &str, bytes: &[u8]) -> Self {
        // A counter in the name: tests of one process run at the same time and each removes its
        // file when it is dropped (card 9-55).
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("duck-mesh-{}-{number}-{name}", std::process::id()));
        assert!(std::fs::write(&path, bytes).is_ok());
        Self(path)
    }

    fn path(&self) -> &str {
        self.0.to_str().unwrap_or_default()
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn two_temp_files_of_one_name_do_not_share_a_path() {
    // Card 9-55: the two device tests that write "wide.dmesh" run in one process at the same time;
    // one that shared the path of the other lost its file when the other finished.
    let first = TempFile::with("same.dmesh", b"one");
    let second = TempFile::with("same.dmesh", b"two");
    assert_ne!(first.path(), second.path());
    assert_eq!(
        std::fs::read(first.path()).ok().as_deref(),
        Some(&b"one"[..])
    );
}

#[test]
fn a_mesh_argument_without_a_path_exits_two() {
    let output = run(&["--mesh"]);
    assert_eq!(output.status.code(), Some(EXIT_USAGE));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--mesh needs"), "{stderr}");
}

#[test]
fn a_mesh_file_that_is_not_there_fails_before_any_window() {
    let output = run(&["--mesh", "no-such-file.dmesh", "--frames", "1"]);
    assert_eq!(output.status.code(), Some(EXIT_FAILED));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no-such-file.dmesh"), "{stderr}");
}

#[test]
fn a_mesh_file_that_is_not_a_dmesh_fails_before_any_window() {
    let file = TempFile::with("garbage.dmesh", b"not a mesh at all");
    let output = run(&["--mesh", file.path(), "--frames", "1"]);
    assert_eq!(output.status.code(), Some(EXIT_FAILED));
}

#[test]
fn a_mesh_path_that_is_a_folder_fails_before_any_window() {
    let folder = std::env::temp_dir();
    let output = run(&[
        "--mesh",
        folder.to_str().unwrap_or_default(),
        "--frames",
        "1",
    ]);
    assert_eq!(output.status.code(), Some(EXIT_FAILED));
    assert!(String::from_utf8_lossy(&output.stderr).contains("not a file"));
}

#[test]
fn a_file_larger_than_any_dmesh_is_refused_before_it_is_read() {
    let file = TempFile::with("huge.dmesh", b"");
    let opened = std::fs::OpenOptions::new().write(true).open(file.path());
    assert!(opened.as_ref().is_ok_and(|f| f.set_len(200 << 20).is_ok()));
    let output = run(&["--mesh", file.path(), "--frames", "1"]);
    assert_eq!(output.status.code(), Some(EXIT_FAILED));
    assert!(String::from_utf8_lossy(&output.stderr).contains("too large"));
}

fn wide_mesh_frames(backend: &str, need: &str) {
    let bytes = support::grid_file(support::WIDE_SIDE, assets::dmesh::IndexType::U32);
    let file = TempFile::with("wide.dmesh", &bytes);
    let output = run(&["--mesh", file.path(), "--frames", "3", "--backend", backend]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    match output.status.code() {
        Some(0) => assert_eq!(stdout.trim(), "drew 3 frames", "{stderr}"),
        Some(EXIT_NO_DEVICE) => {
            assert!(
                !required(need) && !required("DUCK_REQUIRE_GLFW"),
                "a {backend} device is required here but is not set up: {stderr}"
            );
            eprintln!("{}", stderr.trim());
        }
        other => panic!("exit code {other:?}: {stdout} {stderr}"),
    }
}

#[test]
fn a_mesh_of_more_than_65536_vertices_is_drawn_on_gl_where_a_device_exists() {
    wide_mesh_frames("gl", "DUCK_REQUIRE_GL");
}

#[test]
fn a_mesh_of_more_than_65536_vertices_is_drawn_on_vulkan_where_a_device_exists() {
    wide_mesh_frames("vulkan", "DUCK_REQUIRE_VK");
}

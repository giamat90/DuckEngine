//! Runs the built `tools_assetc` binary: the exit status is the contract of `main`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("assetc-bin-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn exit_ok(args: &[&str]) -> bool {
    Command::new(env!("CARGO_BIN_EXE_tools_assetc"))
        .args(args)
        .output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

#[test]
fn exits_zero_on_success_and_nonzero_on_failure() {
    let dir = scratch("exit");
    let input = dir.join("in.ppm");
    let output = dir.join("out.dtex");
    let mut bytes = b"P6\n1 1\n255\n".to_vec();
    bytes.extend_from_slice(&[1, 2, 3]);
    assert!(fs::write(&input, bytes).is_ok());
    let (i, o) = (input.to_str().unwrap_or(""), output.to_str().unwrap_or(""));
    assert!(exit_ok(&[i, o]));
    assert!(output.exists());
    assert!(!exit_ok(&[]));
    assert!(!exit_ok(&["missing-file.ppm", o]));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn an_output_named_hull_exits_zero_for_a_solid_and_nonzero_for_a_flat_mesh() {
    let dir = scratch("hull");
    let cube = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nv 0 0 1\nv 1 0 1\nv 0 1 1\nv 1 1 1\nf 1 2 4 3\nf 5 6 8 7\n";
    let flat = "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";
    let (solid, plane) = (dir.join("solid.obj"), dir.join("flat.obj"));
    assert!(fs::write(&solid, cube).is_ok() && fs::write(&plane, flat).is_ok());
    let out = dir.join("solid.hull");
    let flat_out = dir.join("flat.hull");
    let path = |p: &PathBuf| p.to_str().unwrap_or("").to_string();
    assert!(exit_ok(&[&path(&solid), &path(&out)]));
    assert!(out.exists());
    assert!(!exit_ok(&[&path(&plane), &path(&flat_out)]));
    assert!(!flat_out.exists());
    let _ = fs::remove_dir_all(&dir);
}

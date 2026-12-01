use super::*;
use std::fs;
use std::path::PathBuf;

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("assetc-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn parses_plain_and_flagged_arguments() {
    let a = parse_args(&args(&["in.ppm", "out.dtex"])).unwrap_or_else(|_| unreachable!());
    assert_eq!(
        (a.input.as_str(), a.output.as_str()),
        ("in.ppm", "out.dtex")
    );
    assert_eq!(
        a.options,
        Options {
            srgb: false,
            mips: true
        }
    );
    let b =
        parse_args(&args(&["--srgb", "in", "out", "--no-mips"])).unwrap_or_else(|_| unreachable!());
    assert_eq!(
        b.options,
        Options {
            srgb: true,
            mips: false
        }
    );
}

#[test]
fn rejects_wrong_argument_lists() {
    assert_eq!(parse_args(&args(&[])), Err(CliError::Usage));
    assert_eq!(parse_args(&args(&["only"])), Err(CliError::Usage));
    assert_eq!(parse_args(&args(&["a", "b", "c"])), Err(CliError::Usage));
    assert_eq!(
        parse_args(&args(&["a", "b", "--bogus"])),
        Err(CliError::Usage)
    );
    // Two paths and an unknown flag: the flag must be refused, not taken as a path.
    assert_eq!(parse_args(&args(&["--bogus", "b"])), Err(CliError::Usage));
}

#[test]
fn run_converts_a_file() {
    let dir = scratch("ok");
    let input = dir.join("a.ppm");
    let output = dir.join("a.dtex");
    let mut bytes = b"P6\n2 2\n255\n".to_vec();
    bytes.extend_from_slice(&[10; 12]);
    fs::write(&input, bytes).unwrap_or_else(|_| unreachable!());
    let result = run(&args(&[
        input.to_str().unwrap_or(""),
        output.to_str().unwrap_or(""),
    ]));
    assert_eq!(result, Ok(()));
    let written = fs::read(&output).unwrap_or_else(|_| unreachable!());
    assert_eq!(&written[0..4], b"DTEX");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn run_reports_a_missing_input_and_a_bad_image() {
    let dir = scratch("bad");
    let missing = dir.join("missing.ppm");
    let out = dir.join("o.dtex");
    let (m, o) = (missing.to_str().unwrap_or(""), out.to_str().unwrap_or(""));
    assert_eq!(run(&args(&[m, o])), Err(CliError::Read));
    let junk = dir.join("junk.bin");
    fs::write(&junk, b"junk").unwrap_or_else(|_| unreachable!());
    assert_eq!(
        run(&args(&[junk.to_str().unwrap_or(""), o])),
        Err(CliError::Convert(ConvertError::UnknownFormat))
    );
    assert!(!out.exists());
    let unwritable = dir.join("no-such-dir").join("o.dtex");
    let mut bytes = b"P6\n1 1\n255\n".to_vec();
    bytes.extend_from_slice(&[1, 2, 3]);
    let good = dir.join("g.ppm");
    fs::write(&good, bytes).unwrap_or_else(|_| unreachable!());
    assert_eq!(
        run(&args(&[
            good.to_str().unwrap_or(""),
            unwritable.to_str().unwrap_or("")
        ])),
        Err(CliError::Write)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn every_cli_error_has_a_message() {
    for e in [
        CliError::Usage,
        CliError::Read,
        CliError::Write,
        CliError::Convert(ConvertError::BadHeader),
    ] {
        assert!(!e.to_string().is_empty());
    }
}

#[test]
fn an_output_named_dmesh_converts_an_obj_file() {
    let dir = scratch("mesh");
    let input = dir.join("a.obj");
    let output = dir.join("a.dmesh");
    fs::write(&input, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap_or_else(|_| unreachable!());
    let result = run(&args(&[
        input.to_str().unwrap_or(""),
        output.to_str().unwrap_or(""),
    ]));
    assert_eq!(result, Ok(()));
    let written = fs::read(&output).unwrap_or_else(|_| unreachable!());
    assert_eq!(&written[0..4], b"DMSH");
    // The same input to a dtex output is an image conversion, which an OBJ file is not.
    let as_texture = dir.join("a.dtex");
    assert_eq!(
        run(&args(&[
            input.to_str().unwrap_or(""),
            as_texture.to_str().unwrap_or("")
        ])),
        Err(CliError::Convert(ConvertError::UnknownFormat))
    );
    // A bad mesh writes nothing.
    let bad = dir.join("bad.obj");
    fs::write(&bad, "v 0 0\n").unwrap_or_else(|_| unreachable!());
    let bad_out = dir.join("bad.dmesh");
    assert_eq!(
        run(&args(&[
            bad.to_str().unwrap_or(""),
            bad_out.to_str().unwrap_or("")
        ])),
        Err(CliError::Convert(ConvertError::MeshSyntax(1)))
    );
    assert!(!bad_out.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_usage_text_names_both_conversions() {
    assert!(USAGE.contains(".dtex") && USAGE.contains(".dmesh") && USAGE.contains(".obj"));
}

#[test]
fn texture_flags_with_a_mesh_output_are_refused() {
    let dir = scratch("flags");
    let input = dir.join("a.obj");
    fs::write(&input, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap_or_else(|_| unreachable!());
    let output = dir.join("a.dmesh");
    for flag in ["--srgb", "--no-mips"] {
        assert_eq!(
            run(&args(&[
                flag,
                input.to_str().unwrap_or(""),
                output.to_str().unwrap_or("")
            ])),
            Err(CliError::Usage)
        );
    }
    assert!(!output.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_mesh_extension_is_matched_in_any_case() {
    let dir = scratch("case");
    let input = dir.join("a.obj");
    fs::write(
        &input,
        "v 0 0 0
v 1 0 0
v 0 1 0
f 1 2 3
",
    )
    .unwrap_or_else(|_| unreachable!());
    let output = dir.join("A.DMESH");
    let result = run(&args(&[
        input.to_str().unwrap_or(""),
        output.to_str().unwrap_or(""),
    ]));
    assert_eq!(result, Ok(()));
    assert!(
        !is_mesh_output("model.dmeshx") && !is_mesh_output("dmesh") && is_mesh_output("m.dMesh")
    );
    let _ = fs::remove_dir_all(&dir);
}

const CUBE_OBJ: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nv 0 0 1\nv 1 0 1\nv 0 1 1\nv 1 1 1\nf 1 2 4 3\nf 5 6 8 7\n";

#[test]
fn an_output_named_hull_writes_hull_points_of_an_obj_file() {
    let dir = scratch("hull");
    let input = dir.join("a.obj");
    let output = dir.join("a.hull");
    fs::write(&input, CUBE_OBJ).unwrap_or_else(|_| unreachable!());
    let result = run(&args(&[
        input.to_str().unwrap_or(""),
        output.to_str().unwrap_or(""),
    ]));
    assert_eq!(result, Ok(()));
    let text = fs::read_to_string(&output).unwrap_or_else(|_| unreachable!());
    assert!(text.starts_with("# assetc hull:"));
    assert_eq!(text.lines().filter(|l| l.starts_with("v ")).count(), 8);
    // A flat mesh has no hull and writes nothing.
    let flat = dir.join("flat.obj");
    fs::write(&flat, "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap_or_else(|_| unreachable!());
    let flat_out = dir.join("flat.hull");
    assert_eq!(
        run(&args(&[
            flat.to_str().unwrap_or(""),
            flat_out.to_str().unwrap_or("")
        ])),
        Err(CliError::Convert(ConvertError::NoVolume))
    );
    assert!(!flat_out.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn texture_flags_with_a_hull_output_are_refused() {
    let dir = scratch("hullflags");
    let input = dir.join("a.obj");
    fs::write(&input, CUBE_OBJ).unwrap_or_else(|_| unreachable!());
    let output = dir.join("a.hull");
    assert_eq!(
        run(&args(&[
            "--srgb",
            input.to_str().unwrap_or(""),
            output.to_str().unwrap_or("")
        ])),
        Err(CliError::Usage)
    );
    assert!(!output.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_hull_extension_is_matched_in_any_case_and_the_usage_names_it() {
    assert!(is_hull_output("m.HULL") && is_hull_output("a/b.hull"));
    assert!(!is_hull_output("m.hullx") && !is_hull_output("hull") && !is_hull_output("m.dmesh"));
    assert!(USAGE.contains(".hull"));
}

use super::*;

fn split(args: &[&str]) -> Result<(Option<String>, Vec<String>), MeshArgError> {
    split_mesh_arg(args.iter().map(|a| (*a).to_owned()))
}

fn rest(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

#[test]
fn no_mesh_argument_leaves_the_arguments_alone() {
    assert_eq!(
        split(&["--frames", "5", "--backend", "gl"]),
        Ok((None, rest(&["--frames", "5", "--backend", "gl"])))
    );
    assert_eq!(split(&[]), Ok((None, Vec::new())));
}

#[test]
fn the_mesh_path_is_taken_out_wherever_it_stands() {
    let want = Ok((Some("a.dmesh".to_owned()), rest(&["--frames", "5"])));
    assert_eq!(split(&["--mesh", "a.dmesh", "--frames", "5"]), want);
    assert_eq!(split(&["--frames", "5", "--mesh", "a.dmesh"]), want);
}

#[test]
fn a_mesh_without_a_path_is_refused() {
    assert_eq!(split(&["--mesh"]), Err(MeshArgError::MissingPath));
    assert_eq!(
        split(&["--frames", "5", "--mesh"]),
        Err(MeshArgError::MissingPath)
    );
}

#[test]
fn a_second_mesh_is_refused() {
    assert_eq!(
        split(&["--mesh", "a.dmesh", "--mesh", "b.dmesh"]),
        Err(MeshArgError::Repeated)
    );
}

#[test]
fn the_errors_name_the_option() {
    assert!(MeshArgError::MissingPath.to_string().contains("--mesh"));
    assert!(MeshArgError::Repeated.to_string().contains("--mesh"));
}

//! The `--mesh FILE.dmesh` argument of the mesh sample (card 8-138). The shared argument parser of
//! the samples does not know it, so the sample takes it out first and hands the rest on.

use std::fmt;

/// The command line of the mesh sample.
pub const USAGE: &str =
    "usage: app_mesh_sample [--frames N] [--backend gl|vulkan] [--mesh FILE.dmesh]";

/// Why the `--mesh` argument was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshArgError {
    /// `--mesh` was the last argument.
    MissingPath,
    /// `--mesh` was given twice.
    Repeated,
}

impl fmt::Display for MeshArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPath => write!(f, "--mesh needs the path of a .dmesh file"),
            Self::Repeated => write!(f, "--mesh was given twice"),
        }
    }
}

impl std::error::Error for MeshArgError {}

/// The path after `--mesh`, if any, and the other arguments in their order.
///
/// # Errors
/// [`MeshArgError::MissingPath`] when `--mesh` ends the arguments, [`MeshArgError::Repeated`] when
/// it comes twice.
pub fn split_mesh_arg<I: IntoIterator<Item = String>>(
    args: I,
) -> Result<(Option<String>, Vec<String>), MeshArgError> {
    let mut path = None;
    let mut rest = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg != "--mesh" {
            rest.push(arg);
            continue;
        }
        let value = args.next().ok_or(MeshArgError::MissingPath)?;
        if path.replace(value).is_some() {
            return Err(MeshArgError::Repeated);
        }
    }
    Ok((path, rest))
}

#[cfg(test)]
mod tests;

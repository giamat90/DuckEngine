//! The command line: `assetc [--srgb] [--no-mips] <image> <output.dtex>` or
//! `assetc <input.obj> <output.dmesh>`; the extension of the output picks the conversion.

use crate::ConvertError;
use crate::convert::{Options, convert};
use crate::mesh::convert_obj;
use core::fmt;
use std::fs;

/// Usage text printed on a wrong command line.
pub const USAGE: &str = "usage: assetc [--srgb] [--no-mips] <input.ppm|input.pam> <output.dtex> | assetc <input.obj> <output.dmesh>";

/// The extension of an output that asks for a mesh conversion.
const MESH_EXTENSION: &str = "dmesh";

/// Whether `output` asks for a mesh conversion (its extension, in any case).
fn is_mesh_output(output: &str) -> bool {
    std::path::Path::new(output)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(MESH_EXTENSION))
}

/// Why a run failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliError {
    /// The arguments were not understood.
    Usage,
    /// The input file could not be read.
    Read,
    /// The output file could not be written.
    Write,
    /// The conversion failed.
    Convert(ConvertError),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage => f.write_str(USAGE),
            Self::Read => f.write_str("cannot read the input file"),
            Self::Write => f.write_str("cannot write the output file"),
            Self::Convert(e) => write!(f, "conversion failed: {e}"),
        }
    }
}

impl std::error::Error for CliError {}

/// Parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    /// Source image path.
    pub input: String,
    /// Destination path.
    pub output: String,
    /// Conversion options.
    pub options: Options,
}

/// Parses the arguments after the program name.
///
/// # Errors
/// [`CliError::Usage`] for an unknown flag or a count of paths other than two.
pub fn parse_args(args: &[String]) -> Result<Args, CliError> {
    let mut options = Options::DEFAULT;
    let mut paths = Vec::new();
    for arg in args {
        match arg.as_str() {
            "--srgb" => options.srgb = true,
            "--no-mips" => options.mips = false,
            flag if flag.starts_with("--") => return Err(CliError::Usage),
            path => paths.push(path.to_string()),
        }
    }
    match <[String; 2]>::try_from(paths) {
        Ok([input, output]) => Ok(Args {
            input,
            output,
            options,
        }),
        Err(_) => Err(CliError::Usage),
    }
}

/// Runs one conversion. Nothing is written when the conversion fails.
///
/// # Errors
/// See [`CliError`].
pub fn run(args: &[String]) -> Result<(), CliError> {
    let args = parse_args(args)?;
    let mesh = is_mesh_output(&args.output);
    if mesh && args.options != Options::DEFAULT {
        return Err(CliError::Usage);
    }
    let source = fs::read(&args.input).map_err(|_| CliError::Read)?;
    let converted = if mesh {
        convert_obj(&source)
    } else {
        convert(&source, args.options)
    }
    .map_err(CliError::Convert)?;
    fs::write(&args.output, converted).map_err(|_| CliError::Write)
}

#[cfg(test)]
mod tests;

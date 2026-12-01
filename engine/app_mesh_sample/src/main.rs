//! The mesh sample: `app_mesh_sample [--frames N] [--backend gl|vulkan] [--mesh FILE.dmesh]`.
//!
//! Opens a window and draws a spinning textured cube with a depth buffer until the window is closed
//! or `N` frames are drawn. With `--mesh` it draws a `dmesh` file (made by `assetc`, card 8-138)
//! instead of the cube, moved to the origin and scaled to the cube's size. Needs GLFW
//! (`DUCK_GLFW_LIB` or `glfw3.dll` / `libglfw.so.3`), a display and an OpenGL 4.5 or Vulkan 1.3 driver; without them it prints `not run: device not set up (...)`
//! and exits with code 3. Exit codes as in `app_sprite_sample`: 0 done, 1 failed, 2 bad arguments,
//! 3 no device.

use app_mesh_sample::app;
use app_mesh_sample::mesh_arg::{USAGE, split_mesh_arg};
use app_sprite_sample::cli::{EXIT_OK, EXIT_USAGE, execute_with_usage};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let (mesh, rest) = match split_mesh_arg(
        std::env::args_os()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned()),
    ) {
        Ok(split) => split,
        Err(error) => {
            eprintln!("error: {error}\n{USAGE}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let outcome = execute_with_usage(rest, USAGE, |args| {
        app::run_with_mesh(args, mesh.as_deref().map(Path::new))
    });
    if outcome.code == EXIT_OK {
        println!("{}", outcome.message);
    } else {
        eprintln!("{}", outcome.message);
    }
    ExitCode::from(outcome.code)
}

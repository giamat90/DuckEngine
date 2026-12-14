//! The space courier game: `app_space_courier [--frames N] [--null] [--vulkan]`.
//!
//! Opens a window with the astronaut, the dock and the goal; so far the astronaut flies a scripted
//! demo (push, coast, brake) and Escape or closing the window ends it. `--null` runs the same loop
//! on the Null render device without a window (needs `--frames`); `--vulkan` draws with the Vulkan
//! 1.3 device instead of OpenGL 4.5 (not with `--null`). Needs GLFW (`DUCK_GLFW_LIB` or
//! `glfw3.dll` / `libglfw.so.3`), a display and an OpenGL 4.5 driver for the window; without them
//! it prints `not run: device not set up (...)` and exits with code 3.
//! Exit codes: 0 done, 1 failed, 2 bad arguments, 3 no device.

use app_space_courier::app;
use app_space_courier::cli::{EXIT_OK, execute};
use std::process::ExitCode;

fn main() -> ExitCode {
    let outcome = execute(
        std::env::args_os()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned()),
        app::run,
    );
    if outcome.code == EXIT_OK {
        println!("{}", outcome.message);
    } else {
        eprintln!("{}", outcome.message);
    }
    ExitCode::from(outcome.code)
}

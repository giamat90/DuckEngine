//! The demolition game: `app_demolition [--frames N] [--null] [--vulkan] [--script]`.
//!
//! Opens a window with a tower of 300 boxes and a cannon. The arrow keys turn and lift the cannon,
//! Q and E take power off and add it, Space or the primary button fires (eight shots), R starts
//! again, the secondary button and a drag orbit the camera, the wheel zooms, Escape or closing the
//! window ends it. `--script` fires a fixed set of shots by itself, one physics step per frame;
//! `--null` runs the same loop on the Null render device without a window (needs `--frames`);
//! `--vulkan` draws with the Vulkan 1.3 device instead of OpenGL 4.5 (not with `--null`). Needs
//! GLFW (`DUCK_GLFW_LIB` or `glfw3.dll` / `libglfw.so.3`), a display and an OpenGL 4.5 driver for
//! the window; without them it prints `not run: device not set up (...)` and exits with code 3.
//! Exit codes: 0 done, 1 failed, 2 bad arguments, 3 no device.

use app_demolition::app;
use app_demolition::cli::{EXIT_OK, execute};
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

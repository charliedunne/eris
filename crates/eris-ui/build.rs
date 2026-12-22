//! Build script: compiles the Slint UI (`src/ui/app.slint`).

fn main() {
    slint_build::compile("src/ui/app.slint").expect("slint UI compilation failed");
}

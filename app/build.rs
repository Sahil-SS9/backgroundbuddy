//! The pages have to be built before the program that carries them.
fn main() {
    let page = "ui/dist/app.html";
    println!("cargo:rerun-if-changed={page}");
    if !std::path::Path::new(page).exists() {
        panic!("{page} is missing. Build it first: cd app/ui && npm ci && node build.mjs");
    }
}

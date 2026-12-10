use resvg::{tiny_skia, usvg};
use std::{env, error::Error, fs, path::Path};

const LOGO: &str = "ui/icons/cargo-ui-logo-def.svg";
const APP_NAME: &str = "Cargo UI";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

pub fn build() -> Result<()> {
    let target = env::var("CARGO_CFG_TARGET_OS")?;
    if target != env::consts::OS {
        return Ok(());
    }

    println!("cargo:rerun-if-changed={LOGO}");
    let out = env::var_os("OUT_DIR").ok_or("Cargo did not set OUT_DIR")?;
    let tree = usvg::Tree::from_data(&fs::read(LOGO)?, &usvg::Options::default())?;
    write_icon(Path::new(&out), &tree)
}

fn png(tree: &usvg::Tree, pixels: u32) -> Result<Vec<u8>> {
    let mut image = tiny_skia::Pixmap::new(pixels, pixels).ok_or("invalid icon size")?;
    let size = tree.size();
    let pixels = pixels as f32;
    let scale = pixels / size.width().max(size.height());
    let x = (pixels - size.width() * scale) / 2.0;
    let y = (pixels - size.height() * scale) / 2.0;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(x, y);
    resvg::render(tree, transform, &mut image.as_mut());
    Ok(image.encode_png()?)
}

#[cfg(windows)]
fn write_icon(out: &Path, tree: &usvg::Tree) -> Result<()> {
    // ICO stores a directory of square images followed by the PNG data.
    let sizes = [16, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0];
    ico.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = (6 + sizes.len() * 16) as u32;
    let mut images = Vec::new();
    for size in sizes {
        let image = png(tree, size)?;
        let len = image.len() as u32;
        // The ICO header encodes 256 pixels as 0.
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend(len.to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += len;
        images.extend(image);
    }
    ico.extend(images);
    let icon = out.join("cargo-ui.ico");
    fs::write(&icon, ico)?;

    winresource::WindowsResource::new()
        .set_icon(icon.to_str().ok_or("icon path is not UTF-8")?)
        .set("ProductName", APP_NAME)
        .set("FileDescription", APP_NAME)
        .set("InternalName", env!("CARGO_PKG_NAME"))
        .set("OriginalFilename", "cargo-ui.exe")
        .compile()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn write_icon(out: &Path, tree: &usvg::Tree) -> Result<()> {
    let iconset = out.join(format!("{APP_NAME}.iconset"));
    fs::create_dir_all(&iconset)?;
    for size in [16, 32, 128, 256, 512] {
        for (scale, suffix) in [(1, ""), (2, "@2x")] {
            let path = iconset.join(format!("icon_{size}x{size}{suffix}.png"));
            fs::write(path, png(tree, size * scale)?)?;
        }
    }
    Ok(())
}

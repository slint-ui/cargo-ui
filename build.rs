fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-light".into())
        .with_bundled_translations("translations")
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .embed_resources(slint_build::EmbedResourcesKind::EmbedFiles);
    slint_build::compile_with_config("ui/main.slint", config).unwrap();
    compile_rust_translations();
    #[cfg(any(windows, target_os = "macos"))]
    native_icon::build().expect("could not create the native Cargo UI icon");
}

#[cfg(any(windows, target_os = "macos"))]
#[path = "packaging/native_icon.rs"]
mod native_icon;

fn compile_rust_translations() {
    use std::{fmt::Write, path::PathBuf};

    let catalog = rspolib::pofile("translations/fr/LC_MESSAGES/cargo-ui.po")
        .expect("could not read the French translation catalogue");
    let mut entries = catalog.translated_entries();
    entries.sort_unstable_by(|a, b| a.msgid.cmp(&b.msgid));
    let mut code = String::from("&[\n");
    for entry in entries {
        if let Some(translation) = &entry.msgstr {
            writeln!(code, "    ({:?}, {translation:?}),", entry.msgid).unwrap();
        }
    }
    code.push(']');
    let directory = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(directory.join("translations.rs"), code).unwrap();
}

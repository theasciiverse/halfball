fn main() {
    println!("cargo:rerun-if-changed=src/audio.c");
    println!("cargo:rerun-if-changed=vendor/miniaudio.h");
    cc::Build::new().file("src/audio.c").include("vendor").warnings(false).opt_level(2).compile("hbaudio");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => {
            for l in ["dl", "pthread", "m"] {
                println!("cargo:rustc-link-lib={l}");
            }
        }
        Ok("macos") => {
            for f in ["CoreFoundation", "CoreAudio", "AudioToolbox"] {
                println!("cargo:rustc-link-lib=framework={f}");
            }
        }
        _ => {}
    }
}

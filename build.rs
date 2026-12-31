fn main() {
    println!("cargo:rerun-if-changed=web-experiment.manifest");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some()
        && std::env::var_os("CARGO_FEATURE_WEB_EXPERIMENT").is_some()
    {
        embed_manifest::embed_manifest_file("web-experiment.manifest")
            .expect("could not embed web experiment manifest");
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            configure_gnu_manifest().expect("could not configure GNU manifest linking");
        }
    }
}

fn configure_gnu_manifest() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, fs, io, path::PathBuf, process::Command};

    let target = env::var("TARGET")?;
    let linker_key = format!(
        "CARGO_TARGET_{}_LINKER",
        target.replace('-', "_").to_uppercase()
    );
    println!("cargo:rerun-if-env-changed={linker_key}");
    println!("cargo:rerun-if-env-changed=RUSTC_LINKER");
    println!("cargo:rerun-if-env-changed=PATH");
    let linker = env::var_os("RUSTC_LINKER")
        .or_else(|| env::var_os(&linker_key))
        .unwrap_or_else(|| {
            let host = env::var("HOST").unwrap_or_default();
            if host.contains("windows") {
                "gcc".into()
            } else if target.starts_with("i686-") {
                "i686-w64-mingw32-gcc".into()
            } else {
                "x86_64-w64-mingw32-gcc".into()
            }
        });
    let output = Command::new(linker).arg("-dumpspecs").output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            "GNU manifest linking requires a GCC-compatible linker driver",
        )
        .into());
    }
    let specs = String::from_utf8(output.stdout)?;
    let endfile = specs
        .lines()
        .skip_while(|line| line.trim() != "*endfile:")
        .nth(1)
        .ok_or_else(|| io::Error::other("GCC endfile spec is unavailable"))?;
    let rule = "%{!shared:%:if-exists(default-manifest.o%s)}";
    if endfile.contains(rule) {
        let modified = endfile.replace(rule, "");
        let path = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR is missing")?)
            .join("no-default-manifest.specs");
        fs::write(&path, format!("*endfile:\n{modified}\n"))?;
        println!("cargo:rustc-link-arg-bins=-specs={}", path.display());
    } else if endfile.contains("default-manifest.o") {
        return Err(io::Error::other("unrecognized GCC default-manifest rule").into());
    }
    Ok(())
}

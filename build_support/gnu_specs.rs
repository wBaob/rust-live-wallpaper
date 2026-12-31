//! Selectively remove GCC's default manifest from its endfile spec.
use std::io;

pub fn without_default_manifest(specs: &str) -> io::Result<Option<String>> {
    let endfile = specs
        .lines()
        .skip_while(|line| line.trim() != "*endfile:")
        .nth(1)
        .ok_or_else(|| io::Error::other("GCC endfile spec is unavailable"))?;
    let rule = "%{!shared:%:if-exists(default-manifest.o%s)}";
    match endfile.matches(rule).count() {
        1 => Ok(Some(format!("*endfile:\n{}\n", endfile.replace(rule, "")))),
        0 if !endfile.contains("default-manifest.o") => Ok(None),
        _ => Err(io::Error::other("unrecognized GCC default-manifest rule")),
    }
}

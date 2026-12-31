#[path = "../build_support/gnu_specs.rs"]
mod gnu_specs;

#[test]
fn removes_only_the_known_default_manifest_rule() {
    let input = "*startfile:\nfirst\n\n*endfile:\n%{mdaz-ftz:crtfastmath.o%s} %{!shared:%:if-exists(default-manifest.o%s)} crtend.o%s\n\n*other:\nlast\n";
    assert_eq!(
        gnu_specs::without_default_manifest(input).unwrap().unwrap(),
        "*endfile:\n%{mdaz-ftz:crtfastmath.o%s}  crtend.o%s\n"
    );
}

#[test]
fn accepts_specs_without_a_default_manifest() {
    assert!(
        gnu_specs::without_default_manifest("*endfile:\ncrtend.o%s\n")
            .unwrap()
            .is_none()
    );
}

#[test]
fn rejects_missing_or_unrecognized_rules() {
    assert!(gnu_specs::without_default_manifest("*startfile:\nfirst\n").is_err());
    assert!(
        gnu_specs::without_default_manifest("*endfile:\n%{shared:default-manifest.o%s}\n").is_err()
    );
    assert!(gnu_specs::without_default_manifest("*endfile:\n%{!shared:%:if-exists(default-manifest.o%s)} %{!shared:%:if-exists(default-manifest.o%s)}\n").is_err());
}

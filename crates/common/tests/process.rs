use zestshell_common::process::{output, quote};

#[test]
fn words_are_quoted_for_the_shell() {
    let text = output("sh", &["-c", &format!("printf %s {}", quote("a 'b' $c"))]).unwrap();
    assert_eq!(text, "a 'b' $c");
}

#[test]
fn a_failure_tells_the_first_line() {
    let error = output("sh", &["-c", "echo wrong >&2; exit 1"]).unwrap_err();
    assert_eq!(error, "sh: wrong");
    assert!(output("/no/program", &[]).is_err());
}

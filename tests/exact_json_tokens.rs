use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_path(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("hashbytes-exact-tokens-{label}-{nanos}"))
}

fn run_hashbytes(input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hashbytes"))
        .args(["--no-witness", "--jobs", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("hashbytes should start");
    child
        .stdin
        .take()
        .expect("stdin should be piped")
        .write_all(input.as_bytes())
        .expect("manifest should write");
    child.wait_with_output().expect("hashbytes should finish")
}

#[test]
fn hash_uses_core_exact_numbers_and_released_duplicate_rendering() {
    let data_path = unique_path("payload");
    std::fs::write(&data_path, b"exact token payload\n").expect("payload writes");
    let mut input = format!(
        r#"{{"version":"vacuum.v0","path":"{}","nested":{{"z":1.50,"a":[1e3,-0,9007199254740992.1]}},"string":"1.50","duplicate":1,"duplicate":2}}"#,
        data_path.display()
    );
    input.push('\n');

    let mut child = Command::new(env!("CARGO_BIN_EXE_hashbytes"))
        .args(["--no-witness", "--jobs", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("hashbytes should start");
    child
        .stdin
        .take()
        .expect("stdin should be piped")
        .write_all(input.as_bytes())
        .expect("manifest should write");
    let output = child.wait_with_output().expect("hashbytes should finish");

    assert_eq!(output.status.code(), Some(0), "stderr: {:?}", output.stderr);
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(
        stdout.contains(r#""z":1.5"#),
        "ordinary decimal changed: {stdout}"
    );
    assert!(
        stdout.contains("1000.0"),
        "ordinary exponent changed: {stdout}"
    );
    assert!(
        stdout.contains("-0.0"),
        "negative-zero rendering changed: {stdout}"
    );
    assert!(
        stdout.contains("9007199254740992.1"),
        "high-precision token lost: {stdout}"
    );
    assert!(
        stdout.contains(r#""string":"1.50""#),
        "string changed: {stdout}"
    );
    assert_eq!(stdout.matches("\"duplicate\"").count(), 1, "{stdout}");
    assert!(stdout.contains("\"duplicate\":2"), "{stdout}");
}

#[test]
fn hash_uses_exact_numbers_for_skipped_and_partial_records() {
    let missing_path = unique_path("missing");
    let input = format!(
        r#"{{"version":"vacuum.v0","path":"{}","_skipped":true,"nested":{{"value":9007199254740992.2}}}}
{{"version":"vacuum.v0","path":"{}","nested":{{"value":1.50,"array":[-0,1e3]}}}}
"#,
        missing_path.display(),
        missing_path.display()
    );

    let mut child = Command::new(env!("CARGO_BIN_EXE_hashbytes"))
        .args(["--no-witness", "--jobs", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("hashbytes should start");
    child
        .stdin
        .take()
        .expect("stdin should be piped")
        .write_all(input.as_bytes())
        .expect("manifest should write");
    let output = child.wait_with_output().expect("hashbytes should finish");

    assert_eq!(output.status.code(), Some(1), "stderr: {:?}", output.stderr);
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains("9007199254740992.2"), "{stdout}");
    assert!(stdout.contains("1.5"), "{stdout}");
    assert!(stdout.contains("[-0.0,1000.0]"), "{stdout}");
}

#[test]
fn out_of_range_json_number_is_a_typed_input_refusal() {
    let input = r#"{"version":"vacuum.v0","path":"/not-read/when-parse-fails","value":1e1025}
"#;
    let mut child = Command::new(env!("CARGO_BIN_EXE_hashbytes"))
        .args(["--no-witness", "--jobs", "1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("hashbytes should start");
    child
        .stdin
        .take()
        .expect("stdin should be piped")
        .write_all(input.as_bytes())
        .expect("manifest should write");
    let output = child.wait_with_output().expect("hashbytes should finish");

    assert_eq!(output.status.code(), Some(2), "stderr: {:?}", output.stderr);
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains("E_BAD_INPUT"), "{stdout}");
}

#[test]
fn duplicate_keys_are_last_wins_at_every_level() {
    let first_path = unique_path("duplicate-first");
    let second_path = unique_path("duplicate-second");
    std::fs::write(&first_path, b"first\n").expect("first payload writes");
    std::fs::write(&second_path, b"second\n").expect("second payload writes");
    let input = format!(
        r#"{{"version":"vacuum.v0","path":"{}","path":"{}","_skipped":true,"_skipped":false,"nested":{{"value":1,"value":2}},"array":[{{"value":3,"value":4}}]}}
"#,
        first_path.display(),
        second_path.display()
    );

    let output = run_hashbytes(&input);
    assert_eq!(output.status.code(), Some(0), "stderr: {:?}", output.stderr);
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert_eq!(stdout.matches("\"path\"").count(), 1, "{stdout}");
    assert!(stdout.contains(&format!("\"path\":\"{}\"", second_path.display())));
    assert!(!stdout.contains(&first_path.to_string_lossy().to_string()));
    assert!(stdout.contains("\"_skipped\":false"), "{stdout}");
    assert_eq!(stdout.matches("\"_skipped\"").count(), 1, "{stdout}");
    assert!(stdout.contains("\"nested\":{\"value\":2}"), "{stdout}");
    assert!(stdout.contains("\"array\":[{\"value\":4}]"), "{stdout}");
}

#[test]
fn strings_and_keys_use_released_json_rendering() {
    let data_path = unique_path("string-rendering");
    std::fs::write(&data_path, b"string rendering\n").expect("payload writes");
    let input = format!(
        r#"{{"version":"vacuum.v0","path":"{}","é":"\u00e9","slash":"a\/b","\u0041":"\u0041"}}
"#,
        data_path.display()
    );

    let output = run_hashbytes(&input);
    assert_eq!(output.status.code(), Some(0), "stderr: {:?}", output.stderr);
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains("\"é\":\"é\""), "{stdout}");
    assert!(stdout.contains("\"slash\":\"a/b\""), "{stdout}");
    assert!(stdout.contains("\"A\":\"A\""), "{stdout}");
    assert!(!stdout.contains("\\u00e9"), "{stdout}");
    assert!(!stdout.contains("\\u0041"), "{stdout}");
    assert!(!stdout.contains("a\\\\/b"), "{stdout}");
}

#[test]
fn ordinary_numbers_keep_released_form_while_changed_values_stay_exact() {
    let data_path = unique_path("number-rendering");
    std::fs::write(&data_path, b"number rendering\n").expect("payload writes");
    let input = format!(
        r#"{{"version":"vacuum.v0","path":"{}","ordinary_fraction":1.50,"ordinary_exp":1e2,"ordinary_negative_zero":-0,"large_precision":9007199254740992.1,"large_integer":123456789012345678901234567890}}
"#,
        data_path.display()
    );

    let output = run_hashbytes(&input);
    assert_eq!(output.status.code(), Some(0), "stderr: {:?}", output.stderr);
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains("\"ordinary_exp\":100.0"), "{stdout}");
    assert!(stdout.contains("\"ordinary_fraction\":1.5"), "{stdout}");
    assert!(
        stdout.contains("\"ordinary_negative_zero\":-0.0"),
        "{stdout}"
    );
    assert!(
        stdout.contains("\"large_precision\":9007199254740992.1"),
        "{stdout}"
    );
    assert!(
        stdout.contains("\"large_integer\":1.2345678901234567890123456789e+29"),
        "{stdout}"
    );
}

#[test]
fn finite_in_bounds_large_exponent_is_accepted_exactly() {
    let data_path = unique_path("large-exponent");
    std::fs::write(&data_path, b"large exponent\n").expect("payload writes");
    let input = format!(
        r#"{{"version":"vacuum.v0","path":"{}","value":1e400}}
"#,
        data_path.display()
    );
    let output = run_hashbytes(&input);
    assert_eq!(output.status.code(), Some(0), "stderr: {:?}", output.stderr);
    let stdout = String::from_utf8(output.stdout).expect("stdout should be UTF-8");
    assert!(stdout.contains("\"value\":1e+400"), "{stdout}");
}

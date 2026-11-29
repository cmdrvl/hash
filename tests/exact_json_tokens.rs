use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_path(label: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("hashbytes-exact-tokens-{label}-{nanos}"))
}

#[test]
fn hash_preserves_nested_array_number_tokens_and_duplicate_keys() {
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
        stdout.contains("1.50"),
        "nested decimal token lost: {stdout}"
    );
    assert!(
        stdout.contains("1e3"),
        "nested exponent token lost: {stdout}"
    );
    assert!(stdout.contains("-0"), "negative-zero token lost: {stdout}");
    assert!(
        stdout.contains("9007199254740992.1"),
        "high-precision token lost: {stdout}"
    );
    assert!(
        stdout.contains(r#""string":"1.50""#),
        "string changed: {stdout}"
    );
    assert_eq!(stdout.matches("\"duplicate\"").count(), 2, "{stdout}");
}

#[test]
fn hash_preserves_raw_tokens_for_skipped_and_partial_records() {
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
    assert!(stdout.contains("1.50"), "{stdout}");
    assert!(stdout.contains("[-0,1e3]"), "{stdout}");
}

#[test]
fn out_of_range_json_number_is_a_typed_input_refusal() {
    let input = r#"{"version":"vacuum.v0","path":"/not-read/when-parse-fails","value":1e400}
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

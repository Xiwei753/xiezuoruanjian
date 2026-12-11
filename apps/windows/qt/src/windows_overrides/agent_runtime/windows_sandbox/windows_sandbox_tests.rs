use super::{build_cmd_command_line, is_batch_file, quote_arg, quote_arg_cmd};

#[test]
fn quote_arg_no_special() {
    assert_eq!(quote_arg("hello"), "hello");
}

#[test]
fn quote_arg_empty() {
    assert_eq!(quote_arg(""), "\"\"");
}

#[test]
fn quote_arg_space() {
    assert_eq!(quote_arg("hello world"), "\"hello world\"");
}

#[test]
fn quote_arg_backslash() {
    assert_eq!(quote_arg("C:\\path"), "\"C:\\path\"");
}

#[test]
fn quote_arg_trailing_backslash() {
    assert_eq!(quote_arg("C:\\path\\"), "\"C:\\path\\\\\"");
}

#[test]
fn quote_arg_quote_after_backslash() {
    assert_eq!(quote_arg("a\\\"b"), "\"a\\\\\\\"b\"");
}

#[test]
fn quote_arg_multiple_backslashes_before_quote() {
    assert_eq!(quote_arg("a\\\\\"b"), "\"a\\\\\\\\\\\"b\"");
}

#[test]
fn quote_arg_quote_only() {
    assert_eq!(quote_arg("\""), "\"\\\"\"");
}

#[test]
fn is_batch_file_cmd() {
    assert!(is_batch_file("foo.cmd"));
    assert!(is_batch_file("foo.CMD"));
    assert!(is_batch_file("C:\\path\\to\\script.cmd"));
}

#[test]
fn is_batch_file_bat() {
    assert!(is_batch_file("foo.bat"));
    assert!(is_batch_file("foo.BAT"));
    assert!(is_batch_file("C:\\path\\to\\script.bat"));
}

#[test]
fn is_batch_file_not_batch() {
    assert!(!is_batch_file("foo.exe"));
    assert!(!is_batch_file("foo.sh"));
    assert!(!is_batch_file("foo"));
    assert!(!is_batch_file("foo.cmd.txt"));
}

#[test]
fn quote_arg_cmd_simple() {
    assert_eq!(quote_arg_cmd("hello"), "hello");
}

#[test]
fn quote_arg_cmd_empty() {
    assert_eq!(quote_arg_cmd(""), "^\"^\"");
}

#[test]
fn quote_arg_cmd_space() {
    assert_eq!(quote_arg_cmd("hello world"), "^\"hello world^\"");
}

#[test]
fn quote_arg_cmd_percent() {
    assert_eq!(quote_arg_cmd("foo%bar%"), "foo%%bar%%");
}

#[test]
fn quote_arg_cmd_ampersand() {
    assert_eq!(quote_arg_cmd("a&b"), "a^&b");
}

#[test]
fn quote_arg_cmd_pipe() {
    assert_eq!(quote_arg_cmd("a|b"), "a^|b");
}

#[test]
fn quote_arg_cmd_angle_brackets() {
    assert_eq!(quote_arg_cmd("a<b>c"), "a^<b^>c");
}

#[test]
fn quote_arg_cmd_caret() {
    assert_eq!(quote_arg_cmd("a^b"), "a^^b");
}

#[test]
fn quote_arg_cmd_parens() {
    assert_eq!(quote_arg_cmd("a(b)c"), "a^(b^)c");
}

#[test]
fn quote_arg_cmd_exclamation() {
    assert_eq!(quote_arg_cmd("a!b"), "a^!b");
}

#[test]
fn quote_arg_cmd_quote() {
    assert_eq!(quote_arg_cmd("a\"b"), "a^\"b");
}

#[test]
fn quote_arg_cmd_space_with_special() {
    assert_eq!(quote_arg_cmd("a b&c"), "^\"a b^&c^\"");
}

#[test]
fn build_cmd_command_line_simple() {
    let result = build_cmd_command_line("script.cmd", &[]);
    assert_eq!(result, "cmd.exe /d /s /c ^\"script.cmd^\"");
}

#[test]
fn build_cmd_command_line_with_args() {
    let result =
        build_cmd_command_line("script.cmd", &["arg1".to_string(), "arg2".to_string()]);
    assert_eq!(result, "cmd.exe /d /s /c ^\"script.cmd arg1 arg2^\"");
}

#[test]
fn build_cmd_command_line_with_special_args() {
    let result = build_cmd_command_line("script.cmd", &["a&b".to_string()]);
    assert_eq!(result, "cmd.exe /d /s /c ^\"script.cmd a^&b^\"");
}

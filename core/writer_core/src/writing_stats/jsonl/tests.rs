use super::*;

fn temp_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "sujian-stats-jsonl-{}-{}",
        name,
        uuid::Uuid::new_v4()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir.join("events.jsonl")
}

#[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
struct TestEvent {
    event_id: String,
    value: u32,
}

#[test]
fn strict_read_reports_line_number() {
    let path = temp_file("strict");
    fs::write(&path, "{\"event_id\":\"a\",\"value\":1}\nnot json\n").unwrap();
    let error = match read_jsonl::<TestEvent>(&path) {
        Ok(_) => panic!("strict read should reject invalid JSON"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains("line 2"), "{error}");
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn id_scan_keeps_empty_id_lines() {
    let path = temp_file("ids");
    fs::write(
        &path,
        "{\"event_id\":\"a\",\"value\":1}\n{\"event_id\":\"\",\"value\":2}\n",
    )
    .unwrap();
    let scan = read_jsonl_ids::<TestEvent, _>(&path, |event| event.event_id.as_str()).unwrap();
    assert!(scan.ids.contains("a"));
    assert_eq!(scan.lines_without_id, vec![2]);
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn append_adds_separator_after_complete_record_without_newline() {
    let path = temp_file("separator");
    fs::write(&path, "{\"event_id\":\"a\",\"value\":1}").unwrap();
    append_jsonl_lines(&path, &["{\"event_id\":\"b\",\"value\":2}".to_string()]).unwrap();
    let records = read_jsonl::<TestEvent>(&path).unwrap();
    assert_eq!(records.len(), 2);
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn append_refuses_unproven_fragment() {
    let path = temp_file("fragment");
    fs::write(&path, "{\"event_id\":\"a\",\"val").unwrap();
    assert!(append_jsonl_lines(&path, &["{\"event_id\":\"b\",\"value\":2}".to_string()]).is_err());
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn empty_append_confirms_existing_file() {
    let path = temp_file("confirm");
    fs::write(&path, "{\"event_id\":\"a\",\"value\":1}").unwrap();
    append_jsonl_lines(&path, &[]).unwrap();
    let content = fs::read_to_string(&path).unwrap();
    assert_eq!(content, "{\"event_id\":\"a\",\"value\":1}\n");
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn repair_truncates_proven_prefix_only() {
    let path = temp_file("repair");
    let expected = "{\"event_id\":\"b\",\"value\":2}".to_string();
    fs::write(&path, "{\"event_id\":\"a\",\"value\":1}\n{\"event_i").unwrap();
    repair_tail_fragment::<TestEvent>(&path, std::slice::from_ref(&expected)).unwrap();
    append_jsonl_lines(&path, &[expected]).unwrap();
    let records = read_jsonl::<TestEvent>(&path).unwrap();
    assert_eq!(records.len(), 2);
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn repair_handles_multibyte_fragment_cut_mid_character() {
    let path = temp_file("utf8");
    let expected = "{\"event_id\":\"中\",\"value\":2}".to_string();
    // 截断在“中”的 UTF-8 字节中间，旧实现会在 from_utf8 处直接报错。
    let cut = expected.find('中').unwrap() + 1;
    fs::write(&path, &expected.as_bytes()[..cut]).unwrap();
    read_jsonl_ids_repairing_tail::<TestEvent, _>(
        &path,
        |event| event.event_id.as_str(),
        std::slice::from_ref(&expected),
    )
    .unwrap();
    append_jsonl_lines(&path, &[expected]).unwrap();
    let records = read_jsonl::<TestEvent>(&path).unwrap();
    assert_eq!(records.len(), 1);
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn id_payload_mismatch_is_rejected() {
    let path = temp_file("mismatch");
    fs::write(&path, "{\"event_id\":\"a\",\"value\":1}\n").unwrap();
    let expected = "{\"event_id\":\"a\",\"value\":9}".to_string();
    let error = read_jsonl_ids_repairing_tail::<TestEvent, _>(
        &path,
        |event| event.event_id.as_str(),
        std::slice::from_ref(&expected),
    )
    .unwrap_err();
    assert!(error.to_string().contains("different payload"), "{error}");
    let _ = fs::remove_dir_all(path.parent().unwrap());
}

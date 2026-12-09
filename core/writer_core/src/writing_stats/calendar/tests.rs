use super::*;

#[test]
fn date_shift_outside_supported_range_returns_error() {
    assert!(shift_date("2026-12-09", i64::MAX).is_err());
    assert!(shift_date("2026-12-09", i64::MIN).is_err());
    let max = NaiveDate::MAX.format("%Y-%m-%d").to_string();
    assert!(shift_date(&max, 1).is_err());
    let min = NaiveDate::MIN.format("%Y-%m-%d").to_string();
    assert!(shift_date(&min, -1).is_err());
}

/// UTC+8 的本地 10 月 6 日 00:30 == UTC 10 月 5 日 16:30。
const TS_UTC8_LOCAL_0030: i64 = 1_791_217_800_000;
/// UTC-8 的本地 10 月 5 日 23:30 == UTC 10 月 6 日 07:30。
const TS_UTC8_LOCAL_2330: i64 = 1_791_271_800_000;

#[test]
fn test_local_date_utc_plus_8_0030_crosses_utc_date() {
    assert_eq!(utc_date_at(TS_UTC8_LOCAL_0030).unwrap(), "2026-10-05");
    assert_eq!(
        local_date_from_offset(TS_UTC8_LOCAL_0030, 8 * 3600).unwrap(),
        "2026-10-06"
    );
}

#[test]
fn test_local_date_utc_minus_8_2330_crosses_utc_date() {
    assert_eq!(utc_date_at(TS_UTC8_LOCAL_2330).unwrap(), "2026-10-06");
    assert_eq!(
        local_date_from_offset(TS_UTC8_LOCAL_2330, -8 * 3600).unwrap(),
        "2026-10-05"
    );
}

#[test]
fn test_local_date_matches_local_timezone() {
    // 本机口径必须和「用本机当前偏移换算」一致。
    let ts = chrono::Utc::now().timestamp_millis();
    assert_eq!(
        local_date_at(ts).unwrap(),
        local_date_from_offset(ts, local_utc_offset_seconds()).unwrap()
    );
}

#[test]
fn test_shift_date_crosses_month_and_year() {
    assert_eq!(shift_date("2026-10-01", -1).unwrap(), "2026-09-30");
    assert_eq!(shift_date("2026-12-31", 1).unwrap(), "2027-01-01");
}

#[test]
fn test_shift_date_rejects_garbage() {
    assert!(shift_date("not-a-date", 1).is_err());
}

#[test]
fn test_week_start_date_monday_based() {
    // 2026-10-17 是周六，本周起始为周一 2026-10-12。
    assert_eq!(week_start_date("2026-10-17").unwrap(), "2026-10-12");
    // 周一自身就是起始日。
    assert_eq!(week_start_date("2026-10-12").unwrap(), "2026-10-12");
}

#[test]
fn test_month_start_date() {
    assert_eq!(month_start_date("2026-10-17").unwrap(), "2026-10-01");
    assert_eq!(month_start_date("2026-01-31").unwrap(), "2026-01-01");
}

// ── #944 Explorer：预设与自选区间 ──

#[test]
fn test_parse_explorer_query_accepts_fixed_presets() {
    for (raw, expected) in [
        ("last7Days", StatsPreset::Last7Days),
        ("last30Days", StatsPreset::Last30Days),
        ("last6Months", StatsPreset::Last6Months),
        ("lifetime", StatsPreset::Lifetime),
    ] {
        let (preset, custom) = parse_explorer_query(raw, None, None).unwrap();
        assert_eq!(preset, expected);
        assert_eq!(preset.as_str(), raw);
        assert!(custom.is_none());
    }
}

#[test]
fn test_parse_explorer_query_rejects_unknown_preset() {
    assert!(parse_explorer_query("lastWeek", None, None).is_err());
    assert!(parse_explorer_query("", None, None).is_err());
}

#[test]
fn test_parse_explorer_query_custom_requires_both_ends() {
    let range = parse_explorer_query("custom", Some("2026-05-01"), Some("2026-05-31"))
        .unwrap()
        .1
        .unwrap();
    assert_eq!(range.start_date, "2026-05-01");
    assert_eq!(range.end_date, "2026-05-31");

    // custom 未选日期 / 只给一端 / 格式错 / 起止颠倒：一律报错。
    assert!(parse_explorer_query("custom", None, None).is_err());
    assert!(parse_explorer_query("custom", Some("2026-05-01"), None).is_err());
    assert!(parse_explorer_query("custom", None, Some("2026-05-31")).is_err());
    assert!(parse_explorer_query("custom", Some("not-a-date"), Some("2026-05-31")).is_err());
    assert!(parse_explorer_query("custom", Some("2026-05-31"), Some("2026-05-01")).is_err());
}

#[test]
fn test_parse_explorer_query_custom_dates_optional_for_other_presets() {
    // 其他预设下自选日期是可选的：给一半照样报错，两端都给就带着走。
    assert!(parse_explorer_query("last7Days", Some("2026-05-01"), None).is_err());
    let (preset, custom) =
        parse_explorer_query("last7Days", Some("2026-05-01"), Some("2026-05-02")).unwrap();
    assert_eq!(preset, StatsPreset::Last7Days);
    assert_eq!(custom.unwrap().start_date, "2026-05-01");
}

#[test]
fn test_parse_explorer_query_normalizes_non_padded_dates() {
    let range = parse_explorer_query("custom", Some("2026-5-1"), Some("2026-5-9"))
        .unwrap()
        .1
        .unwrap();
    assert_eq!(range.start_date, "2026-05-01");
    assert_eq!(range.end_date, "2026-05-09");
}

#[test]
fn test_resolve_range_presets_include_today() {
    let today = "2026-10-18";
    let last7 = resolve_range(StatsPreset::Last7Days, today, None, None).unwrap();
    assert_eq!(last7.start_date, "2026-10-12");
    assert_eq!(last7.end_date, "2026-10-18");
    assert_eq!(
        day_span_inclusive(&last7.start_date, &last7.end_date).unwrap(),
        7
    );

    let last30 = resolve_range(StatsPreset::Last30Days, today, None, None).unwrap();
    assert_eq!(last30.start_date, "2026-09-19");
    assert_eq!(
        day_span_inclusive(&last30.start_date, &last30.end_date).unwrap(),
        30
    );

    let last6 = resolve_range(StatsPreset::Last6Months, today, None, None).unwrap();
    assert_eq!(last6.start_date, "2026-04-18");
    assert_eq!(last6.end_date, "2026-10-18");
}

#[test]
fn test_last6_months_clamps_month_end() {
    // 8-31 往前 6 个日历月 = 2-28（2026 不是闰年），不是 3-03。
    let range = resolve_range(StatsPreset::Last6Months, "2026-08-31", None, None).unwrap();
    assert_eq!(range.start_date, "2026-02-28");
}

#[test]
fn test_shift_months_clamps_and_crosses_year() {
    assert_eq!(shift_months("2026-03-31", -1).unwrap(), "2026-02-28");
    assert_eq!(shift_months("2026-01-31", -1).unwrap(), "2025-12-31");
    assert_eq!(shift_months("2026-11-30", 1).unwrap(), "2026-12-30");
    assert_eq!(shift_months("2026-12-31", 1).unwrap(), "2027-01-31");
    assert!(shift_months("2026-02-30", 1).is_err());
}

#[test]
fn test_lifetime_range_uses_first_writing_date() {
    let range = lifetime_range("2026-10-18", Some("2025-12-24"));
    assert_eq!(range.start_date, "2025-12-24");
    assert_eq!(range.end_date, "2026-10-18");

    // 没有任何人工输入：退化成 今天..今天。
    let empty = lifetime_range("2026-10-18", None);
    assert_eq!(empty.start_date, "2026-10-18");
    assert_eq!(empty.end_date, "2026-10-18");

    // 未来日期（时钟漂移）不产出反向区间。
    let skewed = lifetime_range("2026-10-18", Some("2027-01-01"));
    assert_eq!(skewed.start_date, "2026-10-18");
}

#[test]
fn test_day_span_inclusive_counts_both_ends() {
    assert_eq!(day_span_inclusive("2026-10-18", "2026-10-18").unwrap(), 1);
    assert_eq!(day_span_inclusive("2026-10-12", "2026-10-18").unwrap(), 7);
    assert_eq!(day_span_inclusive("2025-10-18", "2026-10-18").unwrap(), 366);
    assert!(day_span_inclusive("2026-10-18", "2026-10-17").is_err());
    assert!(day_span_inclusive("bad", "2026-10-17").is_err());
}

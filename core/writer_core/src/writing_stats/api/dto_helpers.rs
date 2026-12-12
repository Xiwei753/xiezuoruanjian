//! 统计 DTO 转换辅助。

use super::*;

pub(super) fn date_range_dto(range: &DateRange) -> DateRangeDto {
    DateRangeDto {
        start_date: range.start_date.clone(),
        end_date: range.end_date.clone(),
    }
}

pub(super) fn record_dto(record: Option<&StatsRecord>) -> WritingStatsRecordDto {
    match record {
        Some(record) => WritingStatsRecordDto {
            date: Some(record.date.clone()),
            end_date: record.end_date.clone(),
            value: Some(record.value),
        },
        None => WritingStatsRecordDto {
            date: None,
            end_date: None,
            value: None,
        },
    }
}

pub(super) fn records_dto(stats: &RangeStatsAgg) -> WritingStatsRecordsDto {
    WritingStatsRecordsDto {
        best_day: record_dto(stats.best_day.as_ref()),
        fastest_hour: record_dto(stats.fastest_hour.as_ref()),
        longest_session: record_dto(stats.longest_session.as_ref()),
        longest_streak: record_dto(stats.longest_streak.as_ref()),
    }
}


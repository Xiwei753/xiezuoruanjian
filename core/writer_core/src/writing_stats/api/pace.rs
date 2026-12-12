//! 本机实时字速采样与检查点。

use super::*;

impl StatsApi {
    fn elapsed_pace_dir(&self) -> std::path::PathBuf {
        self.store
            .app_data_root()
            .join("stats")
            .join("elapsed-pace.local")
    }

    /// 仅保存本次会话的时钟区间，字数仍从既有事实记录读取。
    pub(crate) fn checkpoint_elapsed_pace(&self, launched_at_ms: i64, now_ms: i64) -> Result<()> {
        self.sample_and_checkpoint_elapsed_pace(launched_at_ms, now_ms)
            .map(|_| ())
    }

    pub(crate) fn sample_and_checkpoint_elapsed_pace(
        &self,
        launched_at_ms: i64,
        now_ms: i64,
    ) -> Result<WritingSessionPaceDto> {
        let (first, chars) = self.session_pace_sample(launched_at_ms, now_ms)?;
        let Some(first_ms) = first else {
            return Ok(WritingSessionPaceDto::default());
        };
        let dir = self.elapsed_pace_dir();
        std::fs::create_dir_all(&dir)?;
        crate::storage::atomic_write_string(
            &dir.join(format!("{launched_at_ms}.json")),
            &serde_json::to_string(&(first_ms, now_ms))?,
        )?;
        Ok(writing_session_pace(first_ms, now_ms, chars))
    }

    pub(crate) fn elapsed_pace_days(
        &self,
        events: &[WritingInputEvent],
    ) -> Result<std::collections::BTreeMap<String, (u64, u64)>> {
        let Some(device_id) = self.store.load_origin_device_id() else {
            return Ok(Default::default());
        };
        let files = match std::fs::read_dir(self.elapsed_pace_dir()) {
            Ok(files) => files,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
            Err(e) => return Err(e.into()),
        };
        let mut intervals: Vec<(i64, i64)> = Vec::new();
        for file in files {
            let path = file?.path();
            if path.extension().is_some_and(|ext| ext == "json") {
                intervals.push(serde_json::from_str(&std::fs::read_to_string(path)?)?);
            }
        }
        intervals.sort_unstable();
        let mut union: Vec<(i64, i64)> = Vec::new();
        for (start, end) in intervals {
            if let Some(last) = union.last_mut().filter(|last| start <= last.1) {
                last.1 = last.1.max(end);
            } else {
                union.push((start, end));
            }
        }
        let mut days = std::collections::BTreeMap::<String, (u64, u64)>::new();
        for &(start, end) in &union {
            let mut cursor = start;
            while cursor < end {
                let day = chrono::DateTime::from_timestamp_millis(cursor)
                    .ok_or_else(|| crate::Error::Other("invalid elapsed pace timestamp".into()))?
                    .with_timezone(&chrono::Local)
                    .format("%Y-%m-%d")
                    .to_string();
                let next = crate::writing_stats::session::next_local_midnight_ms(cursor)?
                    .unwrap_or(end)
                    .min(end);
                days.entry(day).or_default().1 += next.abs_diff(cursor);
                cursor = next;
            }
        }
        for event in events
            .iter()
            .filter(|event| counts_for_pace(event, &device_id))
        {
            let time = event.timestamp_ms;
            let index = union.partition_point(|&(start, _)| start <= time);
            if index > 0 && time <= union[index - 1].1 {
                days.entry(event.business_date()).or_default().0 += u64::from(event.inserted_chars);
            }
        }
        Ok(days)
    }

    /// 本机本次启动的会话速度；从第一笔已验证输入开始，切换作品或休息不停表。
    pub(crate) fn get_session_pace_at(
        &self,
        launched_at_ms: i64,
        now_ms: i64,
    ) -> Result<WritingSessionPaceDto> {
        let (first_ms, chars_typed) = self.session_pace_sample(launched_at_ms, now_ms)?;
        let Some(first_ms) = first_ms else {
            return Ok(WritingSessionPaceDto::default());
        };
        Ok(writing_session_pace(first_ms, now_ms, chars_typed))
    }

    fn session_pace_sample(&self, launched_at_ms: i64, now_ms: i64) -> Result<(Option<i64>, u64)> {
        self.ensure_migrated()?;
        let Some(device_id) = self.store.load_origin_device_id() else {
            return Ok((None, 0));
        };
        if now_ms < launched_at_ms {
            return Ok((None, 0));
        }
        let events = self.load_global_events_in_window(launched_at_ms, now_ms, Some(&device_id))?;
        Ok(events
            .iter()
            .filter(|event| counts_for_pace(event, &device_id))
            .fold((None, 0u64), |(first_ms, chars), event| {
                let first_ms = first_ms.unwrap_or(event.timestamp_ms);
                (
                    Some(first_ms.min(event.timestamp_ms)),
                    chars + u64::from(event.inserted_chars),
                )
            }))
    }
}

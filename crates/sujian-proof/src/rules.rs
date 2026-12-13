// SPDX-License-Identifier: GPL-3.0-only

use std::io::{self, BufRead};

// Rule entries are data, not a second language model. Literal particle rules
// are deliberately narrow; no general classifier guesses 的/地/得 from one
// character of context. The default table is project-authored data, not a
// ported detector or frequency model.
//
// Rule detection deliberately has no "two identical adjacent Han characters
// must be a typo" rule: AA, AABB, AABC and ABB are ordinary Chinese word
// formations (好好学习, 正正经经, 津津有味, 亮晶晶), and spoken repetition in
// running prose is a rhetorical device, not an error. Deciding that one
// character was typed twice needs whole-sentence model evidence (see
// corrector.rs) and is never inferred from adjacency alone.

/// 例外短语两侧各取多少个字符作为上下文。
///
/// 窗口只用于判断“例外短语是否靠近匹配点”：太大容易把远处无关文字里的词
/// 当成例外，太小则比窗口更长的例外短语永远匹配不到。左右必须取同样多的
/// 字符；旧实现左侧用 `rev().nth(8)` 实际取到第 9 个字符，比右侧多一格。
const EXCEPTION_CONTEXT_CHARS: usize = 8;

#[derive(Clone, Debug)]
pub struct RuleSet {
    literal_rules: Vec<LiteralRule>,
    enable_punctuation_runs: bool,
}

#[derive(Clone, Debug)]
struct LiteralRule {
    id: String,
    source: String,
    replacement: String,
    severity: String,
    exceptions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RuleMatch {
    pub(crate) start_byte: usize,
    pub(crate) end_byte: usize,
    pub(crate) original: String,
    pub(crate) replacement: String,
    pub(crate) rule_id: String,
    pub(crate) severity: String,
}

impl Default for RuleSet {
    fn default() -> Self {
        Self::with_common_rules()
    }
}

impl RuleSet {
    pub fn empty() -> Self {
        Self {
            literal_rules: Vec::new(),
            enable_punctuation_runs: false,
        }
    }

    /// A compact, conservative baseline. The primary correction path is the
    /// neural model; this table only contains layout-level evidence that does
    /// not depend on a language model. Applications can add licensed literal
    /// rules with `load_tsv`.
    pub fn with_common_rules() -> Self {
        Self {
            literal_rules: Vec::new(),
            enable_punctuation_runs: true,
        }
    }

    pub fn add_literal<I, S>(
        &mut self,
        id: impl Into<String>,
        source: impl Into<String>,
        replacement: impl Into<String>,
        severity: impl Into<String>,
        exceptions: I,
    ) where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let source = source.into();
        let replacement = replacement.into();
        if source.is_empty() || source == replacement {
            return;
        }
        self.literal_rules.push(LiteralRule {
            id: id.into(),
            source,
            replacement,
            severity: normalize_severity(&severity.into()),
            exceptions: exceptions.into_iter().map(Into::into).collect(),
        });
        self.literal_rules.sort_by(|left, right| {
            right
                .source
                .chars()
                .count()
                .cmp(&left.source.chars().count())
                .then_with(|| left.id.cmp(&right.id))
        });
    }

    /// Load TSV rows: `rule_id<TAB>source<TAB>replacement<TAB>severity`
    /// followed by zero or more context phrases that suppress the rule.
    /// Severity accepts `error`, `warning`, or `hint`.
    pub fn load_tsv<R: BufRead>(&mut self, reader: R) -> io::Result<()> {
        for (line_idx, line) in reader.lines().enumerate() {
            let line = line?;
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields = line.split('\t').collect::<Vec<_>>();
            if fields.len() < 4 || fields[..4].iter().any(|field| field.is_empty()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "rule TSV line {} requires id, source, replacement, severity",
                        line_idx + 1
                    ),
                ));
            }
            let severity = fields[3].trim();
            if !matches!(severity, "error" | "warning" | "hint") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("rule TSV line {} has unknown severity", line_idx + 1),
                ));
            }
            self.add_literal(
                fields[0].trim(),
                fields[1],
                fields[2],
                severity,
                fields[4..]
                    .iter()
                    .map(|item| item.trim())
                    .filter(|item| !item.is_empty()),
            );
        }
        Ok(())
    }

    pub(crate) fn detect(&self, text: &str) -> Vec<RuleMatch> {
        let mut matches = Vec::new();
        for rule in &self.literal_rules {
            let occurrences = text
                .match_indices(&rule.source)
                .filter(|(start, original)| {
                    !self.is_exempt(text, *start, original.len(), &rule.exceptions)
                });
            for (start_byte, original) in occurrences {
                matches.push(RuleMatch {
                    start_byte,
                    end_byte: start_byte + original.len(),
                    original: original.to_owned(),
                    replacement: rule.replacement.clone(),
                    rule_id: rule.id.clone(),
                    severity: rule.severity.clone(),
                });
            }
        }
        if self.enable_punctuation_runs {
            matches.extend(detect_repeated_punctuation(text));
        }
        matches.sort_by(|left, right| {
            severity_rank(&left.severity)
                .cmp(&severity_rank(&right.severity))
                .then_with(|| {
                    (right.end_byte - right.start_byte).cmp(&(left.end_byte - left.start_byte))
                })
                .then_with(|| left.start_byte.cmp(&right.start_byte))
                .then_with(|| left.rule_id.cmp(&right.rule_id))
        });
        matches
    }

    /// 匹配点附近是否出现规则自带的例外短语。
    ///
    /// 只在匹配点左右各取 `EXCEPTION_CONTEXT_CHARS` 个字符；例外短语本身更长
    /// 时，窗口至少放宽到能完整容纳该短语，否则长例外永远匹配不到。窗口仍以
    /// 匹配点为中心，所以“靠近匹配点”的要求不变。
    fn is_exempt(&self, text: &str, start: usize, len: usize, exceptions: &[String]) -> bool {
        if exceptions.is_empty() {
            return false;
        }
        let after_match = start + len;
        exceptions.iter().any(|exception| {
            // 每个例外短语各自决定窗口宽度：短语比固定窗口长时必须能完整装下。
            let context_chars = EXCEPTION_CONTEXT_CHARS.max(exception.chars().count());
            let context_start = context_start_before(text, start, context_chars);
            let context_end = context_end_after(text, after_match, context_chars);
            text[context_start..context_end].contains(exception)
        })
    }
}

/// `at` 之前 `chars` 个字符的起始字节；不足 `chars` 个时从全文开头开始。
///
/// `chars` 按至少 1 个字符处理：调用方总是传入非零的上下文宽度。
fn context_start_before(text: &str, at: usize, chars: usize) -> usize {
    let chars = chars.max(1);
    text[..at]
        .char_indices()
        .rev()
        .nth(chars - 1)
        .map_or(0, |(byte, _)| byte)
}

/// `at` 之后 `chars` 个字符的结束字节；不足 `chars` 个时到全文末尾为止。
///
/// `chars` 按至少 1 个字符处理，与 `context_start_before` 保持一致。
fn context_end_after(text: &str, at: usize, chars: usize) -> usize {
    let chars = chars.max(1);
    text[at..]
        .char_indices()
        .nth(chars)
        .map_or(text.len(), |(byte, _)| at + byte)
}

fn detect_repeated_punctuation(text: &str) -> Vec<RuleMatch> {
    let mut result = Vec::new();
    let chars = text.char_indices().collect::<Vec<_>>();
    let mut index = 0;
    while index < chars.len() {
        let (start, ch) = chars[index];
        if !matches!(
            ch,
            '，' | '。' | '！' | '？' | '；' | '：' | ',' | '!' | '?' | ';' | ':'
        ) {
            index += 1;
            continue;
        }
        let mut end = index + 1;
        while end < chars.len() && chars[end].1 == ch {
            end += 1;
        }
        if end - index > 1 {
            let end_byte = if end < chars.len() {
                chars[end].0
            } else {
                text.len()
            };
            let original = &text[start..end_byte];
            result.push(RuleMatch {
                start_byte: start,
                end_byte,
                original: original.to_owned(),
                replacement: ch.to_string(),
                rule_id: "punctuation.repeated".to_owned(),
                // Repeated punctuation can be expressive, so this stays a hint.
                severity: "hint".to_owned(),
            });
        }
        index = end;
    }
    result
}

fn normalize_severity(severity: &str) -> String {
    match severity {
        "error" | "warning" | "hint" => severity.to_owned(),
        _ => "warning".to_owned(),
    }
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::RuleSet;

    fn detect(text: &str) -> Vec<super::RuleMatch> {
        RuleSet::with_common_rules().detect(text)
    }

    /// AA, AABB, AABC and ABB formations, kinship words, and spoken
    /// repetition are ordinary Chinese; none of them is a typo merely because
    /// two Han characters are adjacent and identical.
    #[test]
    fn adjacent_repeated_han_is_not_flagged() {
        for text in [
            "好好学习。",
            "她说话正正经经。",
            "慢慢走。",
            "明明白白地讲。",
            "人人都有机会。",
            "她说“我我我”时有些结巴。",
            "今天的的天气很好。",
            "正正好好。",
            "普普通通。",
            "平平常常。",
            "津津有味。",
            "高高在上。",
            "念念不忘。",
            "亮晶晶。",
            "静悄悄。",
            "看看再说。",
        ] {
            let matches = detect(text);
            assert!(
                matches
                    .iter()
                    .all(|matched| matched.rule_id != "character.repeated"),
                "{text} must not report a repeated-character typo: {matches:?}"
            );
            assert!(
                matches.is_empty(),
                "{text} produced unexpected rule matches: {matches:?}"
            );
        }
    }

    #[test]
    fn explicit_literal_rules_still_fire() {
        let mut rules = RuleSet::empty();
        rules.add_literal(
            "fixed.should",
            "因该",
            "应该",
            "error",
            Vec::<String>::new(),
        );
        rules.add_literal(
            "fixed.already",
            "以经",
            "已经",
            "error",
            Vec::<String>::new(),
        );
        let matches = rules.detect("这因该以经算好了。");
        assert_eq!(matches.len(), 2, "unexpected matches: {matches:?}");
        assert_eq!(matches[0].rule_id, "fixed.should");
        assert_eq!(matches[0].original, "因该");
        assert_eq!(matches[0].replacement, "应该");
        assert_eq!(matches[0].severity, "error");
        assert_eq!(matches[1].rule_id, "fixed.already");
        assert_eq!(matches[1].original, "以经");
        assert_eq!(matches[1].replacement, "已经");
        assert_eq!(matches[1].severity, "error");
    }

    #[test]
    fn repeated_punctuation_remains_a_hint() {
        let matches = detect("真的吗？？");
        assert_eq!(matches.len(), 1, "unexpected matches: {matches:?}");
        assert_eq!(matches[0].rule_id, "punctuation.repeated");
        assert_eq!(matches[0].severity, "hint");
        assert_eq!(matches[0].replacement, "？");
    }

    fn rule_with_exceptions(exceptions: &[&str]) -> RuleSet {
        let mut rules = RuleSet::empty();
        rules.add_literal(
            "fixed.should",
            "因该",
            "应该",
            "error",
            exceptions.iter().copied(),
        );
        rules
    }

    /// 例外窗口左右对称：第 8 个字符内的例外生效，第 9 个字符处不再算
    /// “靠近匹配点”。旧实现左侧多取一格，会把左侧第 9 个字符的例外也吞掉。
    #[test]
    fn exception_context_is_symmetric_on_both_sides() {
        let rules = rule_with_exceptions(&["本来"]);
        for text in [
            "本来因该",
            "本来一二三四五六因该",
            "因该本来",
            "因该一二三四五六本来",
        ] {
            let matches = rules.detect(text);
            assert!(matches.is_empty(), "{text} 的例外应生效: {matches:?}");
        }
        for text in ["本来一二三四五六七因该", "因该一二三四五六七本来"] {
            let matches = rules.detect(text);
            assert_eq!(matches.len(), 1, "{text} 的例外已超出窗口: {matches:?}");
        }
    }

    /// 例外短语比固定窗口长时，窗口至少放宽到短语长度，否则长例外永远
    /// 匹配不到；但窗口之外仍然不豁免。
    #[test]
    fn long_exception_phrase_gets_a_window_wide_enough_to_match() {
        let long = "一二三四五六本来七八九十";
        assert_eq!(long.chars().count(), 12);
        let rules = rule_with_exceptions(&[long]);
        for text in [format!("{long}因该"), format!("因该{long}")] {
            let matches = rules.detect(&text);
            assert!(matches.is_empty(), "{text} 的长例外应生效: {matches:?}");
        }
        let far = format!("{long}一二三四五六七八九十十一十二因该");
        assert_eq!(rules.detect(&far).len(), 1, "窗口之外的例外不应生效");
    }
}

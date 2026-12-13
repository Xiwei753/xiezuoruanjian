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

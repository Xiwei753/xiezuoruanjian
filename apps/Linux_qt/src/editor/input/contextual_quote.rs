//! Resolve the ordinary double-quote key from committed text at the insertion point.

pub(crate) fn contextual_double_quote(text: &str, insertion: usize) -> &'static str {
    let mut closing = 0usize;
    // These are the hard paragraph boundaries in Core's document model.
    // Visual wrapping never enters the committed text.
    for c in text[..insertion].chars().rev() {
        match c {
            '\n' | '\u{2029}' => break,
            '”' => closing += 1,
            '“' if closing == 0 => return "”",
            '“' => closing -= 1,
            _ => {}
        }
    }
    "“"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_chinese_quotation_after_dialogue_intro() {
        for prefix in ["", "　　", "她说：", "她低声说", "他问——"] {
            assert_eq!(contextual_double_quote(prefix, prefix.len()), "“");
        }
    }

    #[test]
    fn closes_unmatched_opening_at_the_insert_position() {
        let prefix = "她说：“前半句话 后半句话，连着写。”又说：“最后一句。";
        let text = format!("{prefix}不参与判断的右边”");
        assert_eq!(contextual_double_quote(&text, prefix.len()), "”");
    }

    #[test]
    fn ignores_previous_paragraph_even_when_its_quote_is_unclosed() {
        for separator in ["\n", "\r\n", "\u{2029}"] {
            let text = format!("“引文的第一段{separator}　　");
            assert_eq!(contextual_double_quote(&text, text.len()), "“");
        }
    }

    #[test]
    fn final_paragraph_of_a_long_quotation_closes_its_own_quote() {
        let text = "“引文的第一段\n“引文的第二段\n“最后一段。";
        assert_eq!(contextual_double_quote(text, text.len()), "”");
    }

    #[test]
    fn balanced_quotes_and_nested_single_quotes_do_not_toggle_state() {
        let balanced = "“先前的‘内引文’。”接着说：";
        let unbalanced = "“先前的‘内引文’，还没说完。";
        assert_eq!(contextual_double_quote(balanced, balanced.len()), "“");
        assert_eq!(contextual_double_quote(unbalanced, unbalanced.len()), "”");
    }

    #[test]
    fn moving_the_caret_uses_document_context_and_utf8_byte_offset() {
        let prefix = "🙂她说：";
        let text = format!("{prefix}“下一句。");
        assert_eq!(contextual_double_quote(&text, text.len()), "”");
        assert_eq!(contextual_double_quote(&text, prefix.len()), "“");
    }

    #[test]
    fn replacing_selection_uses_its_start_not_the_current_head() {
        let prefix = "“删到这里";
        let text = format!("{prefix}”（选中右引号之后的内容）");
        assert_eq!(contextual_double_quote(&text, prefix.len()), "”");
        assert_eq!(contextual_double_quote(&text, text.len()), "“");
    }
}
